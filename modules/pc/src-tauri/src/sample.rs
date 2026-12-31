//! What the helper answers to `read`.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::{curves::OUTPUTS, problem::Problem};

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Chip {
    pub name: String,
    /// Only the first NVIDIA card can lead a curve: the only case that was checked.
    pub nvidia: bool,
    pub temperature: Option<f32>,
    pub watts: Option<f32>,
    pub mhz: Option<f32>,
    pub rpm: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Drive {
    pub name: String,
    pub temperature: Option<f32>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Fan {
    pub index: usize,
    /// Empty when the motherboard is the one whose fans can be set.
    pub name: String,
    pub rpm: Option<f32>,
    pub duty: Option<f32>,
}

/// Whether the fans can be set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Control {
    /// Not on this motherboard.
    #[default]
    None,
    Ready,
    /// Not while another program does it.
    Conflict,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Sample {
    pub cpu: Chip,
    pub gpus: Vec<Chip>,
    pub board: Option<f32>,
    pub drives: Vec<Drive>,
    pub fans: Vec<Fan>,
    pub control: Control,
}

fn within(value: Option<f32>, low: f32, high: f32) -> bool {
    value.is_none_or(|value| (low..=high).contains(&value))
}

impl Sample {
    pub fn parse(text: &str) -> Result<Self, Problem> {
        let sample: Self = serde_json::from_str(text).map_err(|_| Problem::Hardware)?;
        let chips = std::iter::once(&sample.cpu).chain(&sample.gpus);
        let mut seen = HashSet::new();
        let sound = chips.clone().all(|chip| within(chip.temperature, 1., 130.))
            && sample.fans.iter().all(|fan| {
                seen.insert(fan.index)
                    && within(fan.rpm, 0., 30_000.)
                    && within(fan.duty, 0., 100.)
                    && (sample.control == Control::None || fan.index < OUTPUTS)
            });
        sound.then_some(sample).ok_or(Problem::Hardware)
    }

    pub fn fan(&self, index: usize) -> Option<&Fan> {
        self.fans.iter().find(|fan| fan.index == index)
    }

    /// The temperature a curve on the graphics card follows.
    pub fn graphics(&self) -> Option<f32> {
        self.gpus.iter().find(|gpu| gpu.nvidia)?.temperature
    }
}

#[cfg(test)]
pub fn example() -> Sample {
    Sample::parse(
        r#"{"gpus":[
            {"name":"AMD Radeon(TM) Graphics","nvidia":false,"temperature":44,"watts":null,"mhz":600,"rpm":null},
            {"name":"NVIDIA GeForce RTX 4080","nvidia":true,"temperature":42,"watts":68.5,"mhz":1350,"rpm":0}],
          "cpu":{"name":"AMD Ryzen 7 9800X3D","temperature":54,"watts":61.2,"mhz":5210},
          "board":null,
          "fans":[
            {"index":0,"name":"","rpm":922,"duty":52},
            {"index":1,"name":"","rpm":1210,"duty":51},
            {"index":2,"name":"","rpm":780,"duty":47},
            {"index":3,"name":"","rpm":760,"duty":50},
            {"index":4,"name":"","rpm":0,"duty":60},
            {"index":5,"name":"","rpm":null,"duty":null},
            {"index":6,"name":"","rpm":3030,"duty":80}],
          "drives":[{"name":"Samsung SSD 990 PRO 2TB","temperature":47}],
          "control":"ready"}"#,
    )
    .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty(fans: &str, control: &str) -> String {
        format!(
            r#"{{"cpu":{{}},"gpus":[],"board":null,"drives":[],"fans":[{fans}],"control":"{control}"}}"#
        )
    }

    #[test]
    fn a_reading_is_understood() {
        let sample = example();
        assert_eq!(sample.graphics(), Some(42.));
        assert_eq!(sample.fan(3).unwrap().rpm, Some(760.));
        assert!(sample.fan(7).is_none());
        let bare = Sample::parse(&empty("", "none")).unwrap();
        assert_eq!((bare.cpu.temperature, bare.graphics()), (None, None));
    }

    #[test]
    fn a_reading_that_makes_no_sense_is_refused() {
        let fan = |index: u32, rpm: &str, duty: &str| {
            format!(r#"{{"index":{index},"name":"Fan","rpm":{rpm},"duty":{duty}}}"#)
        };
        assert!(Sample::parse(&empty(&fan(33, "900", "40"), "none")).is_ok());
        for wrong in [
            "{}".into(),
            "OK".into(),
            empty(&fan(7, "900", "40"), "ready"),
            empty(&fan(1, "-1", "40"), "ready"),
            empty(&fan(1, "50000", "40"), "ready"),
            empty(&fan(1, "900", "101"), "ready"),
            empty(
                &[fan(1, "900", "40"), fan(1, "800", "40")].join(","),
                "ready",
            ),
            empty("", "ready").replace(r#""cpu":{}"#, r#""cpu":{"temperature":140}"#),
            empty("", "ready").replace(r#""cpu":{}"#, r#""cpu":{"temperature":-3}"#),
        ] {
            assert!(Sample::parse(&wrong).is_err(), "{wrong}");
        }
    }
}
