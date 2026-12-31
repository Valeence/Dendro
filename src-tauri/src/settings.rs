//! What Dendro remembers, in `settings.json`.

use std::{fs, io, path::Path};

use dendro_link::Brightness;
use serde::{Deserialize, Serialize};

const FILE: &str = "settings.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// `fr` or `en`. Empty until it is known.
    pub language: String,
    pub brightness: Brightness,
    /// Set just before an update, so Dendro shows itself once it has been replaced.
    pub updated: bool,
}

impl Settings {
    /// A missing or damaged file gives the default settings.
    pub fn load(folder: &Path) -> Self {
        let mut settings: Self = fs::read(folder.join(FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        settings.brightness.level = settings.brightness.level.clamp(10, 100);
        settings.brightness.on &= settings.brightness.resume;
        settings
    }

    pub fn save(&self, folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)?;
        // Written beside then renamed: a power cut leaves the previous file or the new one.
        let fresh = folder.join("settings.json.new");
        fs::write(&fresh, serde_json::to_vec_pretty(self)?)?;
        fs::rename(fresh, folder.join(FILE))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filter_left_on_comes_back_only_when_asked() {
        let folder = tempfile::tempdir().unwrap();
        let mut settings = Settings {
            language: "en".into(),
            brightness: Brightness {
                level: 40,
                on: true,
                resume: true,
            },
            updated: false,
        };
        settings.save(folder.path()).unwrap();
        assert_eq!(Settings::load(folder.path()), settings);

        settings.brightness.resume = false;
        settings.save(folder.path()).unwrap();
        let loaded = Settings::load(folder.path());
        assert!(!loaded.brightness.on);
        assert_eq!(loaded.brightness.level, 40);
    }

    #[test]
    fn a_damaged_file_gives_the_default_settings() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(folder.path()), Settings::default());
        fs::write(folder.path().join(FILE), "{ \"language\": ").unwrap();
        assert_eq!(Settings::load(folder.path()), Settings::default());
    }
}
