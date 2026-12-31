//! What the user has said of each fan, in `fans.json`.

use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

use crate::curves::Curve;

const FILE: &str = "fans.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    /// Empty until the user gives one.
    pub name: String,
    /// Whether it takes over as soon as the sensors are read.
    pub on: bool,
    #[serde(flatten)]
    pub curve: Curve,
}

impl Saved {
    fn valid(&self) -> bool {
        self.curve.valid() && self.name.chars().count() <= 40
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub fans: Vec<Saved>,
}

impl Settings {
    pub fn load(folder: &Path) -> Self {
        let path = folder.join(FILE);
        let read = fs::read(&path).ok();
        let mut found: Self = match read.as_deref().map(serde_json::from_slice) {
            Some(Ok(settings)) => settings,
            Some(Err(_)) => {
                // Kept aside, because the next change writes a new one.
                let _ = fs::copy(&path, folder.join("fans.damaged.json"));
                Self::default()
            }
            None => Self::default(),
        };
        found.fans.retain(Saved::valid);
        found
    }

    pub fn save(&self, folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)?;
        // Written beside then renamed: a power cut leaves the previous file or the new one.
        let fresh = folder.join("fans.json.new");
        fs::write(&fresh, serde_json::to_vec_pretty(self)?)?;
        fs::rename(fresh, folder.join(FILE))
    }

    pub fn get(&self, index: usize) -> Option<&Saved> {
        self.fans.iter().find(|fan| fan.curve.index == index)
    }

    /// The settings with this one added or replaced, or `None` when it makes no sense.
    pub fn with(&self, mut fan: Saved) -> Option<Self> {
        fan.name = fan.name.trim().into();
        if !fan.valid() {
            return None;
        }
        let mut next = self.clone();
        next.fans
            .retain(|known| known.curve.index != fan.curve.index);
        next.fans.push(fan);
        Some(next)
    }

    /// The settings with this fan left to the motherboard.
    pub fn off(&self, index: usize) -> Self {
        let mut next = self.clone();
        for fan in &mut next.fans {
            fan.on &= fan.curve.index != index;
        }
        next
    }

    /// The curves to take up again.
    pub fn on(&self) -> Vec<Curve> {
        let on = self.fans.iter().filter(|fan| fan.on);
        on.map(|fan| fan.curve).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curves::{Kind, Source};

    fn fan(index: usize, name: &str) -> Saved {
        Saved {
            name: name.into(),
            on: true,
            curve: Curve {
                index,
                kind: Kind::Fan,
                source: Source::Cpu,
                points: [40, 50, 65, 82, 100],
            },
        }
    }

    #[test]
    fn fans_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(folder.path()), Settings::default());
        let settings = Settings::default()
            .with(fan(0, " Front "))
            .unwrap()
            .with(fan(1, ""))
            .unwrap()
            .off(1);
        settings.save(folder.path()).unwrap();
        let read = Settings::load(folder.path());
        assert_eq!(read, settings);
        assert_eq!(read.get(0).unwrap().name, "Front");
        assert_eq!(read.on().len(), 1);
        assert_eq!(read.with(fan(0, "Back")).unwrap().fans.len(), 2);
    }

    #[test]
    fn a_dangerous_curve_is_never_read_back() {
        let folder = tempfile::tempdir().unwrap();
        assert!(Settings::default().with(fan(6, "Pump")).is_none());
        let settings = Settings {
            fans: vec![fan(6, "Pump"), fan(2, "Side")],
        };
        settings.save(folder.path()).unwrap();
        assert_eq!(Settings::load(folder.path()).fans, [fan(2, "Side")]);
    }

    #[test]
    fn a_damaged_file_is_kept_aside() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(FILE), "{ \"fans\": ").unwrap();
        assert_eq!(Settings::load(folder.path()), Settings::default());
        assert!(folder.path().join("fans.damaged.json").exists());
    }
}
