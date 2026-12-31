//! The Mac the user has added, in `mac.json`. Nothing secret is in it.

use std::{fs, io, net::Ipv4Addr, path::Path};

use serde::{Deserialize, Serialize};

use crate::{identity, wake::Wake, wireguard::Outside};

const FILE: &str = "mac.json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mac {
    pub address: String,
    pub user: String,
    /// The Mac proves who it is with this at every connection.
    pub fingerprint: String,
    /// What the Mac calls itself.
    #[serde(default)]
    pub name: String,
    /// Its name on the local network. It stays when its address changes.
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub wake: Option<Wake>,
    #[serde(default)]
    pub outside: Option<Outside>,
}

impl Mac {
    fn valid(&self) -> bool {
        is_address(&self.address)
            && is_user(&self.user)
            && identity::is_fingerprint(&self.fingerprint)
            && (self.host.is_empty() || is_address(&self.host))
            && self.outside.as_ref().is_none_or(Outside::valid)
    }

    /// `None` when no Mac was added, or when the file makes no sense.
    pub fn load(folder: &Path) -> Option<Self> {
        let path = folder.join(FILE);
        let read = fs::read(&path).ok()?;
        match serde_json::from_slice::<Self>(&read) {
            Ok(mac) if mac.valid() => Some(mac),
            _ => {
                // Kept aside, because the next change writes a new one.
                let _ = fs::copy(&path, folder.join("mac.damaged.json"));
                None
            }
        }
    }

    pub fn save(&self, folder: &Path) -> io::Result<()> {
        write(&folder.join(FILE), &serde_json::to_vec_pretty(self)?)
    }

    pub fn forget(folder: &Path) -> io::Result<()> {
        remove(&folder.join(FILE))
    }
}

/// Written beside then renamed: a power cut leaves the previous file or the new one.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut fresh = path.as_os_str().to_owned();
    fresh.push(".new");
    fs::write(&fresh, bytes)?;
    fs::rename(fresh, path)
}

pub fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// A Mac of the home network, never a server of the Internet.
pub fn is_near(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local() || matches!(ip.octets(), [100, 64..=127, ..])
}

/// `192.168.1.20`, `mac-mini` or `mac-mini.local`.
pub fn is_address(text: &str) -> bool {
    if let Ok(ip) = text.parse::<Ipv4Addr>() {
        return is_near(ip);
    }
    let name = text
        .strip_suffix(".local")
        .or_else(|| text.strip_suffix(".home"))
        .or_else(|| text.strip_suffix(".lan"))
        .unwrap_or(text);
    !name.is_empty()
        && name.len() <= 63
        && !name.starts_with('-')
        && !name.bytes().all(|b| b.is_ascii_digit())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub fn is_user(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && !text.starts_with('-')
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mac() -> Mac {
        Mac {
            address: "192.168.1.20".into(),
            user: "marie".into(),
            fingerprint: format!("SHA256:{}", "a".repeat(43)),
            name: "Mac de Marie".into(),
            host: "mac-de-marie.local".into(),
            wake: None,
            outside: None,
        }
    }

    #[test]
    fn a_mac_is_kept_then_forgotten() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(Mac::load(folder.path()), None);
        Mac::forget(folder.path()).unwrap();
        mac().save(folder.path()).unwrap();
        assert_eq!(Mac::load(folder.path()), Some(mac()));
        Mac::forget(folder.path()).unwrap();
        assert_eq!(Mac::load(folder.path()), None);
        assert!(!folder.path().join("mac.damaged.json").exists());
    }

    #[test]
    fn a_file_that_makes_no_sense_is_kept_aside() {
        let folder = tempfile::tempdir().unwrap();
        for bad in [
            Mac {
                address: "example.org".into(),
                ..mac()
            },
            Mac {
                user: "a b".into(),
                ..mac()
            },
            Mac {
                fingerprint: String::new(),
                ..mac()
            },
        ] {
            bad.save(folder.path()).unwrap();
            assert_eq!(Mac::load(folder.path()), None);
        }
        assert!(folder.path().join("mac.damaged.json").exists());
    }

    #[test]
    fn only_a_neighbour_is_an_address() {
        for good in [
            "192.168.1.20",
            "10.0.0.4",
            "100.64.0.2",
            "169.254.3.4",
            "mac",
            "mac-1.local",
        ] {
            assert!(is_address(good), "{good}");
        }
        for bad in [
            "",
            "8.8.8.8",
            "example.org",
            "-mac",
            "mac local",
            "192.168.1",
            "300.1.1.1",
            ".local",
            "a/b",
            "127.0.0.1",
        ] {
            assert!(!is_address(bad), "{bad}");
        }
        assert!(is_user("marie.d-2_x") && !is_user("-l") && !is_user("a@b") && !is_user(""));
    }
}
