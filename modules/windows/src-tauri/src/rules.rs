//! The rules the user has saved, in `rules.json`.

use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

use crate::placement::{Align, Rect};

const FILE: &str = "rules.json";

/// The rule of the windows that have none of their own. It cannot be deleted.
pub const DEFAULT: &str = "default";

/// Which windows a rule is for, and what it does to them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub name: String,
    /// The program, such as `chrome.exe`. Empty for any.
    pub exe: String,
    /// What the title contains. Empty for any.
    pub title: String,
    pub width: i32,
    pub height: i32,
    pub align: Align,
    pub borderless: bool,
    /// Applied by itself when the window comes to the front.
    pub auto: bool,
    /// Applied by itself only when the window covers the screen.
    pub full_only: bool,
}

impl Rule {
    fn valid(&self) -> bool {
        let short = |text: &str| text.chars().count() <= 260;
        !self.id.is_empty()
            && !self.name.trim().is_empty()
            && [&self.id, &self.name, &self.exe, &self.title]
                .iter()
                .all(|text| short(text))
            && (320..=16384).contains(&self.width)
            && (200..=8640).contains(&self.height)
            && !self
                .exe
                .contains(['\\', '/', ':', '"', '<', '>', '|', '?', '*'])
            && (self.id == DEFAULT || !self.exe.trim().is_empty() || !self.title.trim().is_empty())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rules {
    pub rules: Vec<Rule>,
}

impl Rules {
    /// A missing or damaged file leaves only the default rule, made for this screen.
    pub fn load(folder: &Path, screen: Rect) -> Self {
        let path = folder.join(FILE);
        let read = fs::read(&path).ok();
        let mut found: Self = match read.as_deref().map(serde_json::from_slice) {
            Some(Ok(rules)) => rules,
            Some(Err(_)) => {
                // Kept aside, because the next change writes a new one.
                let _ = fs::copy(&path, folder.join("rules.damaged.json"));
                Self::default()
            }
            None => Self::default(),
        };
        found.rules.retain(Rule::valid);
        if !found.rules.iter().any(|rule| rule.id == DEFAULT) {
            found.rules.push(default_rule(screen));
        }
        found
    }

    pub fn save(&self, folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)?;
        // Written beside then renamed: a power cut leaves the previous file or the new one.
        let fresh = folder.join("rules.json.new");
        fs::write(&fresh, serde_json::to_vec_pretty(self)?)?;
        fs::rename(fresh, folder.join(FILE))
    }

    pub fn get(&self, id: &str) -> Option<&Rule> {
        self.rules.iter().find(|rule| rule.id == id)
    }

    /// The rules with this one added or replaced, or `None` when it makes no sense.
    pub fn with(&self, mut rule: Rule) -> Option<Self> {
        rule.name = rule.name.trim().into();
        rule.exe = rule.exe.trim().into();
        rule.title = rule.title.trim().into();
        if rule.id == DEFAULT {
            // It would otherwise move every window.
            rule.auto = false;
            rule.exe.clear();
            rule.title.clear();
        }
        if !rule.valid() {
            return None;
        }
        let mut next = self.clone();
        match next.rules.iter_mut().find(|known| known.id == rule.id) {
            Some(known) => *known = rule,
            // The default rule stays last.
            None => next.rules.insert(next.rules.len().saturating_sub(1), rule),
        }
        Some(next)
    }

    pub fn without(&self, id: &str) -> Self {
        let mut next = self.clone();
        next.rules
            .retain(|rule| rule.id != id || rule.id == DEFAULT);
        next
    }
}

/// 16:9 on a wide screen, three quarters of any other.
fn default_rule(screen: Rect) -> Rule {
    let (width, height) = if screen.width <= 0 || screen.height <= 0 {
        (1280, 720)
    } else if screen.width * 9 > screen.height * 16 {
        (screen.height * 16 / 9, screen.height)
    } else {
        (screen.width * 3 / 4, screen.height)
    };
    Rule {
        id: DEFAULT.into(),
        name: DEFAULT.into(),
        exe: String::new(),
        title: String::new(),
        width: width.clamp(320, 16384),
        height: height.clamp(200, 8640),
        align: Align::Center,
        borderless: false,
        auto: false,
        full_only: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDE: Rect = Rect {
        x: 0,
        y: 0,
        width: 5120,
        height: 1440,
    };

    fn rule(id: &str, exe: &str) -> Rule {
        Rule {
            id: id.into(),
            name: format!(" {id} "),
            exe: exe.into(),
            auto: true,
            ..default_rule(WIDE)
        }
    }

    #[test]
    fn the_first_rule_suits_the_screen() {
        let folder = tempfile::tempdir().unwrap();
        let rules = Rules::load(folder.path(), WIDE).rules;
        assert_eq!(rules.len(), 1);
        assert_eq!((rules[0].width, rules[0].height), (2560, 1440));
        let usual = Rect {
            width: 1920,
            height: 1080,
            ..WIDE
        };
        let rules = Rules::load(folder.path(), usual).rules;
        assert_eq!((rules[0].width, rules[0].height), (1440, 1080));
    }

    #[test]
    fn rules_are_kept_and_the_default_one_stays() {
        let folder = tempfile::tempdir().unwrap();
        let rules = Rules::load(folder.path(), WIDE)
            .with(rule("game", " game.exe "))
            .unwrap()
            .with(rule(DEFAULT, "game.exe"))
            .unwrap();
        rules.save(folder.path()).unwrap();
        let read = Rules::load(folder.path(), WIDE);
        assert_eq!(read, rules);
        assert_eq!(read.rules[0].name, "game");
        assert_eq!(read.rules[0].exe, "game.exe");
        let default = read.get(DEFAULT).unwrap();
        assert!(!default.auto && default.exe.is_empty());
        assert_eq!(read.without(DEFAULT), read);
        assert_eq!(read.without("game").rules.len(), 1);
    }

    #[test]
    fn a_rule_that_makes_no_sense_is_refused() {
        let rules = Rules::default();
        assert!(rules.with(rule("any", "")).is_none());
        assert!(rules.with(rule("path", "C:\\game.exe")).is_none());
        assert!(rules
            .with(Rule {
                width: 10,
                ..rule("small", "a.exe")
            })
            .is_none());
        assert!(rules
            .with(Rule {
                name: "  ".into(),
                ..rule("nameless", "a.exe")
            })
            .is_none());
    }

    #[test]
    fn a_damaged_file_is_kept_aside() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join(FILE), "{ \"rules\": ").unwrap();
        assert_eq!(Rules::load(folder.path(), WIDE).rules.len(), 1);
        assert!(folder.path().join("rules.damaged.json").exists());
    }
}
