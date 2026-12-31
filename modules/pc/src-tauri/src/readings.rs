//! Puts together what Windows says of each part and what the helper adds.

use std::collections::HashMap;

use serde::Serialize;

use crate::sample::Sample;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    #[default]
    Cpu,
    Gpu,
    Memory,
    Drive,
    Board,
}

/// One line of the page.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Reading {
    pub id: String,
    pub part: Part,
    pub name: String,
    pub temperature: Option<f32>,
    /// In percent.
    pub load: Option<f32>,
    pub watts: Option<f32>,
    pub mhz: Option<f32>,
    pub rpm: Option<f32>,
    /// In bytes, for the memory and the drives.
    pub used: Option<u64>,
    pub total: Option<u64>,
}

/// The same part does not have quite the same name everywhere.
fn plain(name: &str) -> String {
    let name = name.to_lowercase().replace("(r)", "").replace("(tm)", "");
    let words = name.split(|c: char| !c.is_alphanumeric());
    words
        .filter(|word| !matches!(*word, "nvidia" | "amd" | "intel"))
        .collect()
}

/// For each of these parts, which of the others it is.
fn pair(names: &[&str], others: &[&str]) -> Vec<Option<usize>> {
    if names.len() == 1 && others.len() == 1 {
        return vec![Some(0)];
    }
    let mut left: Vec<_> = others.iter().map(|name| Some(plain(name))).collect();
    let mut find = |name: &&str| {
        let name = plain(name);
        let index = left
            .iter()
            .position(|other| other.as_ref() == Some(&name))?;
        // Two drives of the same model are two drives.
        left[index] = None;
        Some(index)
    };
    names.iter().map(&mut find).collect()
}

/// Adds the measures of the helper to those of Windows.
pub fn complete(mut readings: Vec<Reading>, sample: &Sample) -> Vec<Reading> {
    let mut names: HashMap<&str, Vec<&str>> = HashMap::new();
    for reading in &readings {
        let list = match reading.part {
            Part::Gpu => "gpu",
            Part::Drive => "drive",
            _ => continue,
        };
        names.entry(list).or_default().push(&reading.name);
    }
    let pairs = |list: &str, others: Vec<&str>| {
        pair(names.get(list).map_or(&[], Vec::as_slice), &others).into_iter()
    };
    let mut gpus = pairs("gpu", sample.gpus.iter().map(|g| &*g.name).collect());
    let mut drives = pairs("drive", sample.drives.iter().map(|d| &*d.name).collect());
    for reading in &mut readings {
        let chip = match reading.part {
            Part::Cpu => Some(&sample.cpu),
            Part::Gpu => gpus.next().flatten().map(|index| &sample.gpus[index]),
            Part::Drive => {
                let drive = drives.next().flatten().map(|index| &sample.drives[index]);
                reading.temperature = reading
                    .temperature
                    .or_else(|| drive.and_then(|drive| drive.temperature));
                None
            }
            Part::Board => {
                reading.temperature = sample.board;
                None
            }
            Part::Memory => None,
        };
        if let Some(chip) = chip {
            reading.temperature = chip.temperature.or(reading.temperature);
            reading.rpm = chip.rpm.or(reading.rpm);
            reading.watts = chip.watts;
            reading.mhz = chip.mhz;
        }
    }
    readings
}

/// The graphics card and the engine named by Windows in a counter such as
/// `pid_1234_luid_0x00000000_0x0000C8A2_phys_0_eng_5_engtype_VideoDecode`.
fn engine(instance: &str) -> Option<(u64, u32)> {
    let mut words = instance.split('_').skip_while(|word| *word != "luid");
    let mut hex = || u64::from_str_radix(words.next()?.strip_prefix("0x")?, 16).ok();
    // The word `luid` itself comes first.
    let _ = hex();
    let luid = (hex()? << 32) | hex()?;
    let number = words.skip_while(|word| *word != "eng").nth(1)?;
    Some((luid, number.parse().ok()?))
}

/// How busy each card is: its busiest engine, all programs together, as the Task Manager shows.
pub fn graphics_load<'a>(counters: impl IntoIterator<Item = (&'a str, f64)>) -> HashMap<u64, f32> {
    let mut engines: HashMap<(u64, u32), f64> = HashMap::new();
    for (instance, value) in counters {
        if let Some(engine) = engine(instance) {
            *engines.entry(engine).or_default() += value;
        }
    }
    let mut cards = HashMap::new();
    for ((luid, _), value) in engines {
        let load = cards.entry(luid).or_insert(0f32);
        *load = load.max(value.clamp(0., 100.) as f32);
    }
    cards
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::example;

    fn reading(part: Part, name: &str) -> Reading {
        Reading {
            part,
            name: name.into(),
            load: Some(10.),
            ..Default::default()
        }
    }

    #[test]
    fn measures_join_the_right_part() {
        let found = complete(
            vec![
                reading(Part::Cpu, "AMD Ryzen 7 9800X3D 8-Core Processor"),
                reading(Part::Gpu, "NVIDIA GeForce RTX 4080"),
                reading(Part::Gpu, "AMD Radeon(TM) Graphics"),
                reading(Part::Gpu, "Another"),
                reading(Part::Drive, "samsung ssd 990 pro 2tb"),
            ],
            &example(),
        );
        assert_eq!(found[0].temperature, Some(54.));
        assert_eq!(found[1].watts, Some(68.5));
        assert_eq!(found[1].load, Some(10.));
        assert_eq!(found[2].temperature, Some(44.));
        assert_eq!(found[3].temperature, None);
        assert_eq!(found[4].temperature, Some(47.));
    }

    #[test]
    fn twins_and_lone_parts_are_told_apart() {
        assert_eq!(
            pair(&["SSD A", "SSD A", "B"], &["b", "ssd a", "SSD-A"]),
            [Some(1), Some(2), Some(0)]
        );
        assert_eq!(pair(&["WDC WD40"], &["WD Blue"]), [Some(0)]);
        assert_eq!(pair(&["A"], &["B", "C"]), [None]);
        assert!(pair(&[], &["B"]).is_empty());
    }

    #[test]
    fn what_windows_measured_is_not_lost() {
        let mut drive = reading(Part::Drive, "Disk");
        drive.temperature = Some(33.);
        let mut gpu = reading(Part::Gpu, "Card");
        gpu.temperature = Some(50.);
        let found = complete(vec![drive.clone(), gpu.clone()], &Sample::default());
        assert_eq!(found, [drive, gpu]);
    }

    #[test]
    fn the_busiest_engine_counts() {
        let instance = |pid, luid, number, kind| {
            format!("pid_{pid}_luid_0x00000000_0x{luid:08X}_phys_0_eng_{number}_engtype_{kind}")
        };
        let counters = [
            (instance(4, 0xC8A2, 0, "3D"), 20.),
            (instance(8, 0xC8A2, 0, "3D"), 15.5),
            (instance(8, 0xC8A2, 5, "VideoDecode"), 30.),
            (instance(8, 0x99, 0, "3D"), 140.),
            ("_Total".into(), 90.),
        ];
        let load = graphics_load(counters.iter().map(|(name, value)| (name.as_str(), *value)));
        assert_eq!(load, HashMap::from([(0xC8A2, 35.5), (0x99, 100.)]));
        assert_eq!(engine("pid_1_luid_0x1"), None);
    }
}
