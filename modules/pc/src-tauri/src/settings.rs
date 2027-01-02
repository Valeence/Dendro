//! What the user has said of each fan, and where it sits in the tower, in `fans.json`.

use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

use crate::curves::{Curve, OUTPUTS};

const FILE: &str = "fans.json";

/// The output that runs each fan of the tower drawn in the page. The pump is the last one, and has
/// its own output on the motherboard.
pub type Places = [Option<usize>; 7];
const USUAL: Places = [None, None, None, None, None, None, Some(6)];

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
    /// Nothing until the user links a fan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub places: Option<Places>,
}

/// What the user had already linked in the former Dendro App.
pub fn former(folder: &Path) -> Option<Places> {
    #[derive(Deserialize)]
    struct Former {
        ids: Vec<String>,
    }
    let text = fs::read(folder.join("ventilation-autonome.json")).ok()?;
    let Former { ids } = serde_json::from_slice(&text).ok()?;
    let mut places = USUAL;
    for (place, id) in places.iter_mut().zip(&ids) {
        let output = id.strip_prefix("PanoramaG9/NCT6701D/");
        let output = output.and_then(|output| output.parse().ok());
        *place = output.filter(|&output| output < OUTPUTS).or(*place);
    }
    Some(places)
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
        for place in found.places.iter_mut().flatten() {
            *place = place.filter(|&output| output < OUTPUTS);
        }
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

    pub fn places(&self) -> Places {
        self.places.unwrap_or(USUAL)
    }

    /// The settings with the fan of this place linked to an output, or to none.
    pub fn placed(&self, place: usize, output: Option<usize>) -> Option<Self> {
        if output.is_some_and(|output| output >= OUTPUTS) {
            return None;
        }
        let mut places = self.places();
        *places.get_mut(place)? = output;
        Some(Self {
            places: Some(places),
            ..self.clone()
        })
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
            ..Default::default()
        };
        settings.save(folder.path()).unwrap();
        assert_eq!(Settings::load(folder.path()).fans, [fan(2, "Side")]);
    }

    #[test]
    fn the_places_are_kept() {
        let folder = tempfile::tempdir().unwrap();
        let settings = Settings::default();
        assert_eq!(settings.places()[6], Some(6));
        assert!(settings.placed(7, Some(0)).is_none());
        assert!(settings.placed(0, Some(OUTPUTS)).is_none());
        // Two fans can share an output.
        let settings = settings.placed(0, Some(1)).unwrap();
        let settings = settings.placed(1, Some(1)).unwrap();
        let settings = settings.placed(6, None).unwrap();
        settings.save(folder.path()).unwrap();
        let read = Settings::load(folder.path());
        let none = None;
        assert_eq!(
            read.places(),
            [Some(1), Some(1), none, none, none, none, none]
        );
        // A file written before the tower was there.
        fs::write(folder.path().join(FILE), r#"{ "fans": [] }"#).unwrap();
        assert_eq!(Settings::load(folder.path()), Settings::default());
        fs::write(
            folder.path().join(FILE),
            r#"{ "fans": [], "places": [9, 2, null, null, null, null, 6] }"#,
        )
        .unwrap();
        let places = Settings::load(folder.path()).places();
        assert_eq!((places[0], places[1]), (None, Some(2)));
    }

    #[test]
    fn the_places_of_the_former_app_are_taken_up() {
        let folder = tempfile::tempdir().unwrap();
        assert!(former(folder.path()).is_none());
        fs::write(
            folder.path().join("ventilation-autonome.json"),
            r#"{"ids":["PanoramaG9/NCT6701D/1","PanoramaG9/NCT6701D/1","","PanoramaG9/NCT6701D/12","?","",""],
                "saved":[null,null,null,null,null,null,null]}"#,
        )
        .unwrap();
        let mut places = USUAL;
        (places[0], places[1]) = (Some(1), Some(1));
        assert_eq!(former(folder.path()), Some(places));
    }

    #[test]
    fn a_damaged_file_is_kept_aside() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(FILE), "{ \"fans\": ").unwrap();
        assert_eq!(Settings::load(folder.path()), Settings::default());
        assert!(folder.path().join("fans.damaged.json").exists());
    }
}
