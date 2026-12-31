//! The settings the user has saved under a name, in `profiles.json`, and the files that carry them
//! to someone else.

use std::{fs, path::Path};

use serde::{Deserialize, Serialize};

use crate::{
    files, headset, mouse,
    problem::{Problem, Result},
};

const FILE: &str = "profiles.json";
const KIND: &str = "dendro-devices-profile";
const MOST: usize = 64;
const NAME: usize = 42;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    pub mouse: Option<mouse::Tune>,
    pub headset: Option<headset::Tune>,
}

/// A profile in a file of its own.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Sheet {
    kind: String,
    version: u8,
    profile: Profile,
}

impl Profile {
    fn checked(mut self) -> Result<Self> {
        self.name = self.name.trim().into();
        let length = self.name.chars().count();
        if length == 0 || length > NAME || self.name.chars().any(char::is_control) {
            return Err(Problem::Name);
        }
        if let Some(tune) = &mut self.headset {
            // It follows the wheel, and coming back to a loud one would hurt.
            tune.volume = None;
        }
        let empty = self.mouse.is_none()
            && self
                .headset
                .is_none_or(|tune| tune == headset::Tune::default());
        if empty
            || !self.mouse.is_none_or(|tune| tune.plausible())
            || !self.headset.is_none_or(|tune| tune.plausible())
        {
            return Err(Problem::Invalid);
        }
        Ok(self)
    }
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shelf {
    pub profiles: Vec<Profile>,
}

impl Shelf {
    /// A missing or damaged file leaves no profile.
    pub fn load(folder: &Path) -> Self {
        let path = folder.join(FILE);
        let mut shelf: Self = match files::read(&path) {
            Ok(found) => found.unwrap_or_default(),
            Err(_) => {
                // Kept aside, because the next change writes a new one.
                let _ = fs::copy(&path, folder.join("profiles.damaged.json"));
                Self::default()
            }
        };
        shelf
            .profiles
            .retain(|profile| profile.clone().checked().as_ref() == Ok(profile));
        shelf
    }

    pub fn save(&self, folder: &Path) -> Result<()> {
        files::write(folder, FILE, self).map_err(|_| Problem::Profiles)
    }

    /// The profiles with this one, in the place of the one called `old` if there is one.
    pub fn with(&self, profile: Profile, old: Option<&str>) -> Result<Self> {
        let profile = profile.checked()?;
        let mut next = self.clone();
        let place = next
            .profiles
            .iter()
            .position(|known| old == Some(known.name.as_str()));
        let taken = next
            .profiles
            .iter()
            .enumerate()
            .any(|(i, known)| Some(i) != place && same(&known.name, &profile.name));
        if taken {
            return Err(Problem::NameTaken);
        }
        match place {
            Some(place) => next.profiles[place] = profile,
            None if next.profiles.len() >= MOST => return Err(Problem::TooMany),
            None => next.profiles.push(profile),
        }
        Ok(next)
    }

    pub fn without(&self, name: &str) -> Self {
        let mut next = self.clone();
        next.profiles.retain(|profile| profile.name != name);
        next
    }

    pub fn export(&self, name: &str, path: &Path) -> Result<()> {
        let profile = self
            .profiles
            .iter()
            .find(|profile| profile.name == name)
            .ok_or(Problem::Profiles)?;
        let sheet = Sheet {
            kind: KIND.into(),
            version: 1,
            profile: profile.clone(),
        };
        let text = serde_json::to_vec_pretty(&sheet).map_err(|_| Problem::Profiles)?;
        fs::write(path, text).map_err(|_| Problem::Profiles)
    }

    /// The profiles with the one of a file, under another name when its own is taken.
    pub fn import(&self, path: &Path) -> Result<Self> {
        let sheet: Sheet = files::read(path)
            .ok()
            .flatten()
            .filter(|sheet: &Sheet| sheet.kind == KIND && sheet.version == 1)
            .ok_or(Problem::BadFile)?;
        let mut profile = sheet.profile.checked().map_err(|_| Problem::BadFile)?;
        let name = profile.name.clone();
        let free = |wanted: &str| !self.profiles.iter().any(|known| same(&known.name, wanted));
        for count in 2.. {
            if free(&profile.name) {
                break;
            }
            let start: String = name.chars().take(NAME - 4).collect();
            profile.name = format!("{} {count}", start.trim_end());
        }
        self.with(profile, None)
    }
}

/// A name Windows accepts for the file of a profile.
pub fn file_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c })
        .collect();
    format!("{}.json", safe.trim_end_matches(['.', ' ']))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str) -> Profile {
        Profile {
            name: name.into(),
            mouse: Some(mouse::tests::sample()),
            headset: Some(headset::tests::sample()),
        }
    }

    #[test]
    fn profiles_are_kept_under_their_name() {
        let folder = tempfile::tempdir().unwrap();
        let shelf = Shelf::load(folder.path())
            .with(profile(" Bureau "), None)
            .unwrap()
            .with(profile("FPS"), None)
            .unwrap();
        shelf.save(folder.path()).unwrap();
        assert_eq!(Shelf::load(folder.path()), shelf);
        assert_eq!(shelf.profiles[0].name, "Bureau");
        assert_eq!(shelf.profiles[0].headset.unwrap().volume, None);
        assert_eq!(shelf.with(profile("bureau"), None), Err(Problem::NameTaken));
        let renamed = shelf.with(profile("Travail"), Some("Bureau")).unwrap();
        assert_eq!(renamed.profiles[0].name, "Travail");
        assert!(shelf.with(profile("BUREAU"), Some("Bureau")).is_ok());
        assert_eq!(renamed.without("Travail").profiles.len(), 1);
    }

    #[test]
    fn a_profile_that_makes_no_sense_is_refused() {
        let shelf = Shelf::default();
        for name in ["", "  ", "a\nb", &"a".repeat(43)] {
            assert_eq!(shelf.with(profile(name), None), Err(Problem::Name));
        }
        let mut wrong = profile("A");
        wrong.mouse.as_mut().unwrap().rate[0] = 3;
        assert_eq!(shelf.with(wrong, None), Err(Problem::Invalid));
        let empty = Profile {
            name: "A".into(),
            mouse: None,
            headset: Some(headset::Tune {
                volume: Some(3),
                ..Default::default()
            }),
        };
        assert_eq!(shelf.with(empty, None), Err(Problem::Invalid));
    }

    #[test]
    fn a_damaged_file_is_kept_aside() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(FILE), "{").unwrap();
        assert_eq!(Shelf::load(folder.path()), Shelf::default());
        assert!(folder.path().join("profiles.damaged.json").exists());
    }

    #[test]
    fn a_file_brings_a_profile_to_another_pc() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("profile.json");
        let shelf = Shelf::default().with(profile("FPS"), None).unwrap();
        shelf.export("FPS", &path).unwrap();
        let other = Shelf::default().import(&path).unwrap();
        assert_eq!(other, shelf);
        let twice = other.import(&path).unwrap();
        assert_eq!(twice.profiles[1].name, "FPS 2");
        assert_eq!(twice.import(&path).unwrap().profiles[2].name, "FPS 3");
        for text in ["", "{}", r#"{"kind":"other","version":1,"profile":null}"#] {
            fs::write(&path, text).unwrap();
            assert_eq!(shelf.import(&path), Err(Problem::BadFile));
        }
    }

    #[test]
    fn a_file_name_windows_accepts() {
        assert_eq!(file_name("Jeu / nuit?"), "Jeu - nuit-.json");
        assert_eq!(file_name("Fin..."), "Fin.json");
    }
}
