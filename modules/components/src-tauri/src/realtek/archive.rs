//! Takes the files of a driver out of an archive of ASUS, and leaves its installers there.

use std::fs::{self, File};
use std::io::{self, Cursor, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::policy::hex;

pub const LARGEST: usize = 64 * 1024 * 1024;
const LARGEST_FOLDER: u64 = 192 * 1024 * 1024;
/// Windows does not read an INF further.
const LONGEST_PATH: usize = 259;

/// The Bluetooth driver comes with a service that Windows installs by itself.
pub const SERVICE: &str = "RtkBtManServ.exe";

/// A name that cannot leave the folder it is put in.
pub fn relative(name: &str) -> Option<PathBuf> {
    if name.is_empty() || name.len() > 180 {
        return None;
    }
    let mut path = PathBuf::new();
    for piece in name.split(['/', '\\']) {
        let known = |c: u8| c.is_ascii_alphanumeric() || b". _-()[]+".contains(&c);
        if piece.is_empty()
            || piece.ends_with([' ', '.'])
            || piece.starts_with(' ')
            || !piece.bytes().all(known)
            || is_reserved(piece)
        {
            return None;
        }
        path.push(piece);
    }
    Some(path)
}

/// Windows opens something else under these names.
fn is_reserved(piece: &str) -> bool {
    let stem = piece.split('.').next().unwrap_or_default().trim();
    let stem = stem.to_ascii_uppercase();
    let port = stem.strip_prefix("COM").or(stem.strip_prefix("LPT"));
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || port.is_some_and(|number| number.len() == 1 && number.as_bytes()[0].is_ascii_digit())
}

fn is_service(path: &Path) -> bool {
    let is = |part: Option<&std::ffi::OsStr>, name: &str| {
        part.is_some_and(|part| part.eq_ignore_ascii_case(name))
    };
    is(path.parent().map(Path::as_os_str), "x64") && is(path.file_name(), SERVICE)
}

/// Writes the files of the driver in `folder`, and answers where its INF files are. `None` when
/// the archive is not the one ASUS describes, or holds something odd.
pub fn extract(
    archive: &[u8],
    digest: &str,
    folder: &Path,
    bluetooth: bool,
) -> Option<Vec<PathBuf>> {
    if hex(&Sha256::digest(archive)) != digest {
        return None;
    }
    let mut archive = zip::ZipArchive::new(Cursor::new(archive)).ok()?;
    if archive.len() > 1024 {
        return None;
    }
    let mut total = 0u64;
    let mut found = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).ok()?;
        if entry.is_symlink() {
            return None;
        }
        if entry.is_dir() {
            continue;
        }
        let relative = relative(entry.name().ok()?.as_ref())?;
        let extension = relative.extension().unwrap_or_default();
        let extension = extension.to_string_lossy().to_ascii_lowercase();
        let driver = ["inf", "cat", "sys", "bin", "dat", "dll", "mui"];
        if !driver.contains(&extension.as_str()) && !(bluetooth && is_service(&relative)) {
            continue;
        }
        let path = folder.join(relative);
        let size = entry.size();
        total = total.checked_add(size)?;
        if path.to_string_lossy().encode_utf16().count() >= LONGEST_PATH || total > LARGEST_FOLDER {
            return None;
        }
        fs::create_dir_all(path.parent()?).ok()?;
        let mut file = File::create_new(&path).ok()?;
        if io::copy(&mut (&mut entry).take(size + 1), &mut file).ok()? != size {
            return None;
        }
        if extension == "inf" {
            found.push(path);
        }
    }
    (1..=32).contains(&found.len()).then_some(found)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    #[test]
    fn a_name_cannot_leave_its_folder() {
        for name in [
            r"..\oem.inf",
            "/oem.inf",
            "driver//oem.inf",
            "drivers/../a.sys",
            r"C:\a.inf",
            "x/COM1.sys",
            "aux.dll",
            "foo.inf:stream",
            "dir./a.inf",
            "foo.inf ",
            "//host/share/f.inf",
            r"\\?\D:\f.inf",
        ] {
            assert!(relative(name).is_none(), "{name}");
        }
        assert!(relative(r"Net\W11_64\v1.2.3\Realtek Driver (x64).inf").is_some());
    }

    fn example() -> (Vec<u8>, String) {
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for name in [
            "Net/wifi.inf",
            "Net/wifi.cat",
            "setup.exe",
            "pnputil.exe",
            "SilentInstall.cmd",
            "x64/RtkBtManServ.exe",
            "x64/other.exe",
            "x64/sub/RtkBtManServ.exe",
            "RtkBtManServ.exe",
            "autorun.ps1",
        ] {
            let options = zip::write::SimpleFileOptions::default();
            zip.start_file(name, options).unwrap();
            zip.write_all(b"test").unwrap();
        }
        let bytes = zip.finish().unwrap().into_inner();
        let digest = hex(&Sha256::digest(&bytes));
        (bytes, digest)
    }

    fn files(folder: &Path) -> Vec<String> {
        let mut found = Vec::new();
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                found.extend(files(&path));
            } else {
                found.push(path.file_name().unwrap().to_string_lossy().into_owned());
            }
        }
        found.sort();
        found
    }

    #[test]
    fn nothing_that_installs_is_taken_out() {
        let (archive, digest) = example();
        let folder = tempfile::tempdir().unwrap();
        let inside = folder.path().join("net");
        let found = extract(&archive, &digest, &inside, false).unwrap();
        assert_eq!(found, [inside.join("Net").join("wifi.inf")]);
        assert_eq!(files(&inside), ["wifi.cat", "wifi.inf"]);

        let inside = folder.path().join("bluetooth");
        extract(&archive, &digest, &inside, true).unwrap();
        assert_eq!(files(&inside), [SERVICE, "wifi.cat", "wifi.inf"]);
        assert!(inside.join("x64").join(SERVICE).is_file());
    }

    #[test]
    fn another_archive_is_not_even_opened() {
        let folder = tempfile::tempdir().unwrap();
        let inside = folder.path().join("net");
        assert!(extract(&example().0, &"a".repeat(64), &inside, false).is_none());
        assert!(!inside.exists());
    }
}
