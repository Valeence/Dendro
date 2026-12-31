//! The names of the files, which come from the other computer and are never trusted.

use crate::Result;

/// Whether a name of the Mac can be shown and used. The characters that reverse the direction of a
/// text are refused, because they make a program look like a picture.
pub fn is_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && name.len() <= 255
        && !name.contains('/')
        && !name.chars().any(|c| {
            // The last one stands for what could not be read: the name would lead nowhere.
            c.is_control()
                || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{fffd}')
        })
}

pub fn is_folder(path: &str) -> bool {
    path.len() <= 4096
        && path.starts_with('/')
        && path.split('/').all(|part| part.is_empty() || is_name(part))
}

pub fn child(folder: &str, name: &str) -> Result<String> {
    if !is_folder(folder) || !is_name(name) {
        return Err("name");
    }
    Ok(format!("{}/{name}", folder.trim_end_matches('/')))
}

/// `photo.jpg`, then `photo 2.jpg`, as macOS does.
pub fn numbered(name: &str, number: u32) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => format!("{stem} {number}.{extension}"),
        _ => format!("{name} {number}"),
    }
}

/// The name Windows proposes for a file of the Mac.
pub fn for_windows(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let clean = clean.trim_end_matches(['.', ' ']);
    let stem = clean.split('.').next().unwrap_or("").trim().to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
        || (stem.chars().count() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    if stem.is_empty() || device {
        format!("mac-{clean}")
    } else {
        clean.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_stays_in_its_folder() {
        for good in ["photo.jpg", "a b", ".zshrc", "$(rm -rf)", "été", "-l"] {
            assert!(is_name(good), "{good}");
        }
        for bad in [
            "",
            ".",
            "..",
            "a/b",
            "a\nb",
            "gpj.\u{202e}exe",
            "a\u{fffd}",
            &"a".repeat(256),
        ] {
            assert!(!is_name(bad), "{bad}");
        }
        assert_eq!(child("/Users/marie/", "a").unwrap(), "/Users/marie/a");
        assert_eq!(child("/", "a").unwrap(), "/a");
        for folder in ["", "Users", "/Users/../marie", "/a\n"] {
            assert!(child(folder, "a").is_err());
        }
    }

    #[test]
    fn a_second_file_gets_a_number() {
        assert_eq!(numbered("photo.jpg", 2), "photo 2.jpg");
        assert_eq!(numbered("archive.tar.gz", 3), "archive.tar 3.gz");
        assert_eq!(numbered(".zshrc", 2), ".zshrc 2");
        assert_eq!(numbered("notes", 2), "notes 2");
    }

    #[test]
    fn windows_gets_a_name_it_accepts() {
        assert_eq!(for_windows("a:b?.txt"), "a_b_.txt");
        assert_eq!(for_windows("notes. "), "notes");
        assert_eq!(for_windows("con.txt"), "mac-con.txt");
        assert_eq!(for_windows("COM1"), "mac-COM1");
        assert_eq!(for_windows("computer.txt"), "computer.txt");
        assert_eq!(for_windows("..."), "mac-");
    }
}
