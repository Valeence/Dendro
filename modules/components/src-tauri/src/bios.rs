//! The BIOS of the one motherboard Dendro can look up, the ASUS TUF GAMING B850-PLUS WIFI: which
//! version ASUS offers, and the file that holds it. Dendro never writes to the BIOS itself. The
//! user starts the update from the BIOS, which checks the signature of the file.

use std::collections::BTreeSet;
use std::io::{Cursor, Read};

use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::policy::hex;

pub const CATALOGUE: &str = "https://www.asus.com/support/api/product.asmx/GetPDBIOS?website=global&model=TUF%20GAMING%20B850-PLUS%20WIFI&cpu=";
pub const LARGEST_CATALOGUE: usize = 4 * 1024 * 1024;
pub const LARGEST_ARCHIVE: usize = 40 * 1024 * 1024;

const MODEL: &str = "TUF GAMING B850-PLUS WIFI";
const STEM: &str = "TUF-GAMING-B850-PLUS-WIFI-ASUS-";
const DOWNLOADS: &str = "https://dlcdnets.asus.com/pub/ASUS/mb/BIOS/";
/// The 32 MB of the chip, after the header of ASUS.
const IMAGE: u64 = 32 * 1024 * 1024 + 4096;

/// `maker` is the id of the maker in `makers`.
pub fn is_known(maker: Option<&str>, model: &str) -> bool {
    maker == Some("asus") && model.trim().eq_ignore_ascii_case(MODEL)
}

/// Versions of this board are four digits.
fn number(version: &str) -> Option<u16> {
    let digits = version.len() == 4 && version.bytes().all(|c| c.is_ascii_digit());
    version.parse().ok().filter(|&number| digits && number != 0)
}

/// How a published version compares with the installed one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Standing {
    Newer,
    Same,
    Older,
    /// The installed one is not written like those of ASUS.
    Unknown,
}

pub fn standing(published: &str, installed: &str) -> Standing {
    match (number(published), number(installed.trim())) {
        (Some(published), Some(installed)) if published > installed => Standing::Newer,
        (Some(published), Some(installed)) if published < installed => Standing::Older,
        (Some(_), Some(_)) => Standing::Same,
        _ => Standing::Unknown,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    /// Such as `2026-11-03`, or empty.
    pub date: String,
    /// The SHA-256 of the archive.
    digest: String,
}

/// The newest stable version in the answer of ASUS.
pub fn latest(catalogue: &[u8]) -> Option<Release> {
    let catalogue: Value = serde_json::from_slice(catalogue).ok()?;
    let mut groups = catalogue["Result"]["Obj"]
        .as_array()?
        .iter()
        .filter(|group| group["Name"] == "BIOS");
    let files = groups.next()?["Files"].as_array()?;
    let newest = files.iter().filter_map(stable).max()?;
    let mut candidates = files.iter().filter(|file| stable(file) == Some(newest));
    let file = candidates.next()?;
    // Two answers to the same question: better none than the wrong one.
    if candidates.next().is_some() || groups.next().is_some() {
        return None;
    }
    let digest = file["sha256"].as_str()?.to_ascii_lowercase();
    let complete = digest.len() == 64 && digest.bytes().all(|c| c.is_ascii_hexdigit());
    complete.then(|| Release {
        version: file["Version"].as_str().unwrap_or_default().to_owned(),
        date: date(file["ReleaseDate"].as_str().unwrap_or_default()),
        digest,
    })
}

/// The number of a version, unless it is a test version or belongs to another board.
fn stable(file: &Value) -> Option<u16> {
    let title = file["Title"].as_str().unwrap_or_default().to_lowercase();
    if file["IsRelease"] != "1" || title.contains("beta") {
        return None;
    }
    let version = file["Version"].as_str()?;
    let (_, name) = file["Id"].as_str()?.rsplit_once('@')?;
    number(version).filter(|_| name.eq_ignore_ascii_case(&format!("{STEM}{version}.ZIP")))
}

/// `2026/11/03` becomes `2026-11-03`.
pub fn date(text: &str) -> String {
    let shape = text.len() == 10
        && text.bytes().enumerate().all(|(at, c)| match at {
            4 | 7 => c == b'/',
            _ => c.is_ascii_digit(),
        });
    if shape {
        text.replace('/', "-")
    } else {
        String::new()
    }
}

impl Release {
    /// Never an address found in the catalogue.
    pub fn address(&self) -> String {
        format!("{DOWNLOADS}{STEM}{}.ZIP", self.version)
    }

    pub fn file(&self) -> String {
        format!("{STEM}{}.CAP", self.version)
    }

    /// The image of the BIOS, if the archive is the one ASUS describes.
    pub fn image(&self, archive: &[u8]) -> Option<Vec<u8>> {
        self.extract(archive, IMAGE)
    }

    fn extract(&self, archive: &[u8], size: u64) -> Option<Vec<u8>> {
        if hex(&Sha256::digest(archive)) != self.digest {
            return None;
        }
        let mut zip = zip::ZipArchive::new(Cursor::new(archive)).ok()?;
        let image = self.file();
        let settings = format!("{STEM}{}.CFG", self.version);
        let (mut found, mut seen) = (None, BTreeSet::new());
        for index in 0..zip.len() {
            let file = zip.by_index_raw(index).ok()?;
            let name = file.name().ok()?.to_ascii_uppercase();
            if name == image && file.size() == size {
                found = Some(index);
            } else if name != settings && name != "BIOSRENAMER.EXE" {
                return None;
            }
            if !seen.insert(name) {
                return None;
            }
        }
        let mut bytes = Vec::with_capacity(size as usize);
        zip.by_index(found?)
            .ok()?
            .take(size + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        (bytes.len() as u64 == size).then_some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    fn file(version: &str) -> Value {
        json!({
            "Id": format!("1@66@{STEM}{version}.ZIP"),
            "Version": version,
            "IsRelease": "1",
            "ReleaseDate": "2026/11/03",
            "sha256": "AB".repeat(32),
        })
    }

    fn read(files: &[Value]) -> Option<Release> {
        let group = json!({ "Name": "BIOS", "Files": files });
        latest(
            json!({ "Result": { "Obj": [group] } })
                .to_string()
                .as_bytes(),
        )
    }

    #[test]
    fn only_this_board_is_known() {
        assert!(is_known(Some("asus"), "TUF GAMING B850-PLUS WIFI"));
        for (maker, model) in [
            (Some("asus"), "TUF GAMING B850M-PLUS WIFI"),
            (Some("asus"), "TUF GAMING B850-PLUS WIFI7"),
            (Some("msi"), "TUF GAMING B850-PLUS WIFI"),
            (None, "TUF GAMING B850-PLUS WIFI"),
        ] {
            assert!(!is_known(maker, model), "{maker:?} {model}");
        }
    }

    #[test]
    fn versions_are_compared_by_their_number() {
        assert_eq!(standing("1804", "0831"), Standing::Newer);
        assert_eq!(standing("1804", " 1804 "), Standing::Same);
        assert_eq!(standing("1804", "1999"), Standing::Older);
        for installed in ["", "H.C0", "180", "0000", "+804"] {
            assert_eq!(
                standing("1804", installed),
                Standing::Unknown,
                "{installed}"
            );
        }
    }

    #[test]
    fn the_newest_stable_version_of_the_board_is_chosen() {
        let change = |version: &str, key: &str, value: &str| {
            let mut file = file(version);
            file[key] = value.into();
            file
        };
        let release = read(&[
            file("0831"),
            change("1999", "IsRelease", "0"),
            change("1998", "Title", "BIOS Beta"),
            change("1997", "Id", "1@OTHER-BOARD-ASUS-1997.ZIP"),
            change("1996", "Version", "1995"),
            file("1817"),
            file("1804"),
        ])
        .unwrap();
        assert_eq!(release.version, "1817");
        assert_eq!(release.date, "2026-11-03");
        assert_eq!(release.digest, "ab".repeat(32));
        assert!(release.address().ends_with("-ASUS-1817.ZIP"));

        assert!(read(&[]).is_none());
        assert!(read(&[file("1817"), file("1817")]).is_none());
        assert!(read(&[change("1817", "sha256", "")]).is_none());
        assert_eq!(
            read(&[change("1817", "ReleaseDate", "soon")]).unwrap().date,
            ""
        );
        assert!(latest(b"<html>").is_none());
    }

    #[test]
    fn only_the_expected_image_leaves_the_archive() {
        let image = format!("{STEM}1817.CAP");
        let pack = |names: &[&str]| {
            let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
            for name in names {
                let options = zip::write::SimpleFileOptions::default();
                zip.start_file(*name, options).unwrap();
                zip.write_all(b"test").unwrap();
            }
            let archive = zip.finish().unwrap().into_inner();
            let release = Release {
                version: "1817".into(),
                date: String::new(),
                digest: hex(&Sha256::digest(&archive)),
            };
            (release, archive)
        };
        let settings = format!("{STEM}1817.CFG");
        let (release, mut archive) = pack(&["BIOSRenamer.exe", &image, &settings]);
        assert_eq!(release.extract(&archive, 4).unwrap(), b"test");
        assert!(release.extract(&archive, 3).is_none());
        assert!(release.extract(&archive, 5).is_none());
        archive[0] ^= 1;
        assert!(release.extract(&archive, 4).is_none());

        let lower = image.to_lowercase();
        for names in [
            &["BIOSRenamer.exe"][..],
            &["../other.cap"],
            &[&image, "other.exe"],
            &[&image, &lower],
        ] {
            let (release, archive) = pack(names);
            assert!(release.extract(&archive, 4).is_none(), "{names:?}");
        }
    }
}
