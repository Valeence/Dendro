//! The three Realtek chips of the ASUS TUF GAMING B850-PLUS WIFI, the only ones whose driver Dendro
//! installs from the site of ASUS instead of Windows Update. Everywhere else, it only says that a
//! driver is there.

mod archive;
#[cfg(windows)]
pub mod package;

use crate::bios;
use crate::policy::{is_token, version, Candidate, Device, Offer, Scan};
use crate::sources::asus::File;
use crate::sources::Pc;

const DOWNLOADS: &str = "https://dlcdnets.asus.com/pub/ASUS/mb/";

/// A driver to download from ASUS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub address: String,
    /// The SHA-256 of the archive.
    pub digest: String,
    pub version: [u16; 4],
    pub bluetooth: bool,
}

struct Chip {
    class: &'static str,
    id: &'static str,
    name: &'static str,
    /// Where ASUS lists its driver, the folder of its archive and how its name starts.
    group: &'static str,
    folder: &'static str,
    start: &'static str,
}

const CHIPS: [Chip; 3] = [
    Chip {
        class: "Net",
        id: r"PCI\VEN_10EC&DEV_8922&SUBSYS_60111A3B&",
        name: "Wi-Fi",
        group: "Wireless",
        folder: "08WIRELESS",
        start: "DRV_WiFi_RTK_8922AE_",
    },
    Chip {
        class: "Net",
        id: r"PCI\VEN_10EC&DEV_8125&SUBSYS_88E11043&",
        name: "Ethernet",
        group: "LAN",
        folder: "04LAN",
        start: "DRV_LAN_Realtek_8125_",
    },
    Chip {
        class: "Bluetooth",
        id: r"USB\VID_13D3&PID_3617\",
        name: "Bluetooth",
        group: "Bluetooth",
        folder: "02BT",
        start: "DRV_BT_RTK_8922AE_",
    },
];

impl Chip {
    fn of(device: &Device) -> Option<&'static Self> {
        let id = device.id.to_ascii_uppercase();
        CHIPS
            .iter()
            .find(|chip| device.class.eq_ignore_ascii_case(chip.class) && id.starts_with(chip.id))
    }

    /// The newest driver ASUS has for this chip, if it is described as it always was.
    fn package(&self, files: &[File], model: &str) -> Option<(Package, String)> {
        let file = files
            .iter()
            .find(|file| file.group == self.group && file.name.starts_with(self.start))?;
        let known = |c: u8| c.is_ascii_alphanumeric() || b"_.-".contains(&c);
        let sound = file.name.len() <= 150
            && file.name.ends_with(".zip")
            && file.name.contains("_W11_64_")
            && file.name.bytes().all(known)
            && is_token(&file.digest, 64)
            && !file.bundle;
        let address = format!("{DOWNLOADS}{}/{}", self.folder, file.name);
        let link = file.link.replace("%20", " ");
        let expected = link == address || link == format!("{address}?model={model}");
        let package = Package {
            address,
            digest: file.digest.clone(),
            version: number(&file.version)?,
            bluetooth: self.class == "Bluetooth",
        };
        (sound && expected).then(|| (package, file.version.clone()))
    }
}

/// As Windows writes it in a driver.
fn number(text: &str) -> Option<[u16; 4]> {
    let mut number = [0; 4];
    for (to, from) in number.iter_mut().zip(version(text)?) {
        *to = from.try_into().ok()?;
    }
    Some(number)
}

/// Whether this PC has the only motherboard these drivers were checked with.
pub fn is_known(pc: &Pc) -> bool {
    pc.eleven && bios::is_known(pc.maker, &pc.model)
}

/// Puts the drivers of ASUS after those of Windows Update. Both sides call it, so both find the
/// same keys. The packages are in the order of the added offers.
pub fn add(scan: &mut Scan, files: &[File], model: &str) -> Vec<Package> {
    let mut packages = Vec::new();
    for (index, device) in scan.devices.iter().enumerate() {
        let Some((package, candidate)) = offer(device, files, model)
            .map(|(package, offer)| (package, Candidate::assess(offer, &scan.devices)))
            .filter(|(_, candidate)| candidate.allowed() && candidate.device == Some(index))
        else {
            continue;
        };
        // The same driver from Windows Update comes first.
        let offered = scan.offers.iter().any(|other| {
            other.allowed()
                && other.device == candidate.device
                && other.offer.version() == candidate.offer.version()
        });
        if !offered {
            scan.offers.push(candidate);
            packages.push(package);
        }
    }
    packages
}

/// Only a working Realtek driver is replaced, and only by a newer one.
fn offer(device: &Device, files: &[File], model: &str) -> Option<(Package, Offer)> {
    let chip = Chip::of(device)?;
    let (package, version) = chip.package(files, model)?;
    let installed = number(&device.version)?;
    let realtek = device.provider.to_ascii_lowercase().starts_with("realtek");
    if device.code != 0 || !realtek || device.oem().is_none() || package.version <= installed {
        return None;
    }
    let offer = Offer {
        id: format!("ASUS-{}-{}", chip.group, package.digest),
        title: format!("Realtek {} {version}", chip.name),
        class: device.class.clone(),
        maker: device.provider.clone(),
        ids: vec![device.hardware.first()?.clone()],
        site: Some("asus"),
        optional: true,
        licensed: true,
        ..Default::default()
    };
    Some((package, offer))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "TUF GAMING B850-PLUS WIFI";

    fn device() -> Device {
        Device {
            id: r"USB\VID_13D3&PID_3617\1".into(),
            name: "Realtek Bluetooth Adapter".into(),
            class: "Bluetooth".into(),
            hardware: vec![r"USB\VID_13D3&PID_3617".into()],
            version: "18.0.0.1".into(),
            provider: "Realtek Semiconductor Corp.".into(),
            inf: "oem11.inf".into(),
            ..Default::default()
        }
    }

    fn file() -> File {
        let name = "DRV_BT_RTK_8922AE_EXAMPLE_W11_64_V19.zip";
        File {
            group: "Bluetooth".into(),
            version: "19.0.0.0".into(),
            name: name.into(),
            link: format!("{DOWNLOADS}02BT/{name}?model={MODEL}"),
            digest: "a".repeat(64),
            ..Default::default()
        }
    }

    fn added(device: Device, files: &[File]) -> (Scan, Vec<Package>) {
        let mut scan = Scan {
            devices: vec![device],
            ..Default::default()
        };
        let packages = add(&mut scan, files, MODEL);
        assert_eq!(scan.offers.len(), packages.len());
        (scan, packages)
    }

    #[test]
    fn the_driver_of_a_known_chip_is_offered() {
        let (scan, packages) = added(device(), &[file()]);
        assert_eq!(scan.offers[0].offer.version(), Some("19.0.0.0"));
        assert_eq!(packages[0].version, [19, 0, 0, 0]);
        assert!(packages[0].bluetooth && packages[0].address.ends_with("_V19.zip"));
        assert_eq!(scan.plan(&[scan.offers[0].key.clone()]), Some(vec![0]));
        // The other side reads everything again and has to find the same key.
        let (again, _) = added(device(), &[file()]);
        assert_eq!(again.offers[0].key, scan.offers[0].key);
    }

    #[test]
    fn anything_unexpected_is_left_out() {
        let refused = |change: fn(&mut Device, &mut File)| {
            let (mut device, mut file) = (device(), file());
            change(&mut device, &mut file);
            added(device, &[file]).1.is_empty()
        };
        assert!(refused(|device, _| device.version = "19.0.0.0".into()));
        assert!(refused(|device, _| device.version = "19.0.0.1".into()));
        assert!(refused(
            |device, _| device.id = device.id.replace("3617", "3618")
        ));
        assert!(refused(|device, _| device.provider = "Microsoft".into()));
        assert!(refused(|device, _| device.inf = "bth.inf".into()));
        assert!(refused(|device, _| device.code = 10));
        assert!(refused(
            |_, file| file.link = "https://example.org/a.zip".into()
        ));
        assert!(refused(|_, file| file.link += "&other=1"));
        assert!(refused(|_, file| file.digest.clear()));
        assert!(refused(|_, file| file.bundle = true));
        assert!(refused(|_, file| file.version = "70000.0.0.0".into()));
        assert!(refused(
            |_, file| file.name = file.name.replace("W11", "W10")
        ));
    }

    #[test]
    fn the_same_driver_from_windows_update_comes_first() {
        let mut scan = Scan {
            devices: vec![device()],
            ..Default::default()
        };
        let same = Offer {
            id: "1".into(),
            title: "Realtek - Bluetooth - 19.0.0.0".into(),
            class: "Bluetooth".into(),
            maker: "Realtek Semiconductor Corp.".into(),
            ids: device().hardware,
            licensed: true,
            ..Default::default()
        };
        scan.offers.push(Candidate::assess(same, &scan.devices));
        assert!(add(&mut scan, &[file()], MODEL).is_empty());
        assert_eq!(scan.offers.len(), 1);
    }
}
