//! Which driver may be installed on which device. The search and the elevated side both follow
//! these rules. Names and titles are only shown: a driver is matched by hardware identifiers.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// How many drivers can be installed at once.
pub const MAX_SELECTION: usize = 8;

/// The code Windows gives a device that has no driver.
const NO_DRIVER: u32 = 28;

#[derive(Default, Clone, Debug)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub class: String,
    pub hardware: Vec<String>,
    pub compatible: Vec<String>,
    pub provider: String,
    pub inf: String,
    pub version: String,
    /// Such as `2026-11-03`. Shown only.
    pub date: String,
    /// Where Windows keeps the settings of its driver, such as `{4d36e968-…}\0000`.
    pub driver: String,
    pub code: u32,
}

impl Device {
    /// Whether its previous driver may be put back. What Windows needs to start is left alone.
    pub fn can_go_back(&self) -> bool {
        self.code == 0
            && self.oem().is_some()
            && !self.version.is_empty()
            && !self.id.is_empty()
            && !self.hardware.is_empty()
            && !is_firmware(&self.name)
            && !is_firmware(&self.id)
            && matches!(
                self.class.to_ascii_lowercase().as_str(),
                "display"
                    | "net"
                    | "bluetooth"
                    | "media"
                    | "camera"
                    | "image"
                    | "printer"
                    | "monitor"
                    | "mouse"
                    | "keyboard"
            )
    }

    /// Whether it captures video. Windows puts these cards in the same class as the sound, but the
    /// PCI bus gives 01 and 03 to the sound alone.
    pub fn is_video_capture(&self) -> bool {
        let multimedia = |id: &String| {
            let id = id.to_ascii_uppercase();
            let (_, kind) = id.split_once("CC_04")?;
            Some(!kind.starts_with("01") && !kind.starts_with("03"))
        };
        self.class.eq_ignore_ascii_case("MEDIA")
            && self.id.to_ascii_uppercase().starts_with(r"PCI\")
            && self
                .hardware
                .iter()
                .chain(&self.compatible)
                .find_map(multimedia)
                == Some(true)
    }

    pub fn has_no_driver(&self) -> bool {
        self.code == NO_DRIVER
    }

    /// The name Windows gave the driver, `oem12.inf`, when it is not one of its own.
    pub fn oem(&self) -> Option<String> {
        let lower = self.inf.to_ascii_lowercase();
        let number = lower.strip_prefix("oem")?.strip_suffix(".inf")?;
        (!number.is_empty() && number.len() <= 10 && number.bytes().all(|c| c.is_ascii_digit()))
            .then_some(lower)
    }

    /// Changes as soon as the device or its driver does.
    pub fn fingerprint(&self) -> String {
        digest(&[
            &self.id.to_ascii_uppercase(),
            &self.class,
            &self.version,
            &self.provider,
            &self.inf,
            &self.code.to_string(),
            &self.hardware.join("\n"),
            &self.compatible.join("\n"),
        ])
    }
}

fn digest(fields: &[&str]) -> String {
    let mut sha = Sha256::new();
    for field in fields {
        sha.update((field.len() as u64).to_le_bytes());
        sha.update(field.as_bytes());
    }
    hex(&sha.finalize())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Whether the text is `length` lowercase hexadecimal digits.
pub fn is_token(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

/// A driver offered for this PC.
#[derive(Default, Clone, Debug)]
pub struct Offer {
    pub id: String,
    pub revision: i32,
    pub title: String,
    pub class: String,
    pub maker: String,
    pub ids: Vec<String>,
    /// The id in `makers` of the site it comes from, when it is not Windows Update.
    pub site: Option<&'static str>,
    pub optional: bool,
    pub beta: bool,
    pub licensed: bool,
    pub assisted: bool,
    pub bundle: bool,
    pub firmware: bool,
}

impl Offer {
    /// Windows Update only gives the version at the end of the title.
    pub fn version(&self) -> Option<&str> {
        self.title
            .split_whitespace()
            .next_back()
            .filter(|word| version(word).is_some())
    }

    fn refusal(&self, devices: &[Device], matches: &[usize], exact: bool) -> Option<Reason> {
        use Reason::*;
        if self.firmware
            || is_firmware(&self.title)
            || is_firmware(&self.class)
            || self.ids.iter().any(|id| is_firmware(id))
        {
            return Some(Firmware);
        }
        if self.ids.is_empty() || self.ids.iter().any(|id| id.is_empty()) {
            return Some(Uncertain);
        }
        if matches.is_empty() {
            return Some(Absent);
        }
        if matches.len() != 1 || !exact {
            return Some(Uncertain);
        }
        let device = &devices[matches[0]];
        if is_firmware(&device.class) || is_firmware(&device.name) || is_firmware(&device.id) {
            return Some(Firmware);
        }
        if self.beta {
            return Some(Beta);
        }
        if !self.licensed {
            return Some(License);
        }
        if self.assisted || self.bundle || self.class.is_empty() || self.maker.trim().is_empty() {
            return Some(Assisted);
        }
        if !matches!(device.code, 0 | NO_DRIVER) {
            return Some(Problem);
        }
        if is_sensitive(&device.class) || is_sensitive(&self.class) {
            return Some(Sensitive);
        }
        if device.has_no_driver() {
            return None;
        }
        if device.inf.is_empty()
            || device.version.is_empty()
            || (device.inf.to_ascii_lowercase().starts_with("oem") && device.oem().is_none())
        {
            return Some(Assisted);
        }
        if device.provider.eq_ignore_ascii_case(self.maker.trim()) {
            let offered = self.version().and_then(version);
            if let (Some(installed), Some(offered)) = (version(&device.version), offered) {
                if offered <= installed {
                    return Some(Older);
                }
            }
        }
        None
    }
}

/// A mistake there can keep Windows from starting.
fn is_sensitive(class: &str) -> bool {
    matches!(
        class.to_ascii_lowercase().as_str(),
        "hdc"
            | "scsiadapter"
            | "volume"
            | "volumesnapshot"
            | "diskdrive"
            | "securitydevices"
            | "computer"
            | "processor"
            | "storage"
            | "system"
            | "battery"
    )
}

pub fn is_firmware(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "firmware",
        "microprogramme",
        "micrologiciel",
        "uefi",
        "bios",
        "resource_{",
        "microcode",
        "fwpayload",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

/// Two to four numbers between points.
pub fn version(text: &str) -> Option<[u32; 4]> {
    let mut parts = [0; 4];
    let mut count = 0;
    for part in text.split('.') {
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *parts.get_mut(count)? = part.parse().ok()?;
        count += 1;
    }
    (count >= 2).then_some(parts)
}

/// Why an offer cannot be installed from here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Reason {
    Absent,
    Uncertain,
    Firmware,
    Beta,
    License,
    Assisted,
    Sensitive,
    Older,
    Problem,
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub offer: Offer,
    /// Its place in the devices of the scan, when there is only one it can be for.
    pub device: Option<usize>,
    pub reason: Option<Reason>,
    /// Names the offer, its revision and the state of the device. Empty when it is refused.
    pub key: String,
}

impl Candidate {
    pub fn assess(offer: Offer, devices: &[Device]) -> Self {
        let mut matched = BTreeSet::new();
        let mut exact = true;
        for id in &offer.ids {
            let mut found = false;
            for (index, device) in devices.iter().enumerate() {
                if device.hardware.iter().any(|s| s.eq_ignore_ascii_case(id)) {
                    matched.insert(index);
                    found = true;
                } else if device.compatible.iter().any(|s| s.eq_ignore_ascii_case(id)) {
                    matched.insert(index);
                    exact = false;
                }
            }
            exact &= found;
        }
        let matches: Vec<_> = matched.into_iter().collect();
        let reason = offer.refusal(devices, &matches, exact);
        let device = matches.first().copied().filter(|_| matches.len() == 1);
        let key = match device.filter(|_| reason.is_none()) {
            Some(index) => digest(&[
                &offer.id.to_ascii_uppercase(),
                &offer.revision.to_string(),
                &offer.title,
                &offer.maker,
                &offer.class,
                &offer.ids.join("\n"),
                if offer.optional { "optional" } else { "normal" },
                &devices[index].fingerprint(),
            ]),
            None => String::new(),
        };
        Self {
            offer,
            device,
            reason,
            key,
        }
    }

    pub fn allowed(&self) -> bool {
        self.reason.is_none() && self.device.is_some() && is_token(&self.key, 64)
    }
}

/// What is offered, with the devices it was compared with.
#[derive(Default, Clone, Debug)]
pub struct Scan {
    pub devices: Vec<Device>,
    pub offers: Vec<Candidate>,
    /// Some of the answer is missing, so nothing of it may be installed.
    pub partial: bool,
    /// Windows has to be restarted first.
    pub restart: bool,
}

impl Scan {
    /// The device an offer is for.
    pub fn device_of(&self, offer: usize) -> Option<&Device> {
        self.devices.get(self.offers.get(offer)?.device?)
    }

    /// The offers these keys stand for, or `None` unless every one of them is allowed, once, on a
    /// device of its own.
    pub fn plan(&self, keys: &[String]) -> Option<Vec<usize>> {
        if self.partial || self.restart || keys.is_empty() || keys.len() > MAX_SELECTION {
            return None;
        }
        let mut devices = BTreeSet::new();
        let mut indices = Vec::new();
        for key in keys {
            let mut matching = self
                .offers
                .iter()
                .enumerate()
                .filter(|(_, candidate)| candidate.allowed() && candidate.key == *key);
            let (index, candidate) = matching.next()?;
            if matching.next().is_some() || !devices.insert(candidate.device?) {
                return None;
            }
            indices.push(index);
        }
        Some(indices)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn example(count: usize) -> Scan {
        let mut scan = Scan::default();
        for i in 0..count {
            let device = Device {
                id: format!(r"PCI\VEN_1234&DEV_{i:04}\TEST"),
                name: format!("Network {i}"),
                class: "Net".into(),
                hardware: vec![format!(r"PCI\VEN_1234&DEV_{i:04}")],
                compatible: vec![r"PCI\CC_0200".into()],
                version: "1.2.3.4".into(),
                provider: "Example".into(),
                inf: format!("oem{i}.inf"),
                ..Default::default()
            };
            let offer = Offer {
                id: format!("id{i}"),
                title: "Example - Net - 2.0.0.0".into(),
                revision: 1,
                ids: device.hardware.clone(),
                class: "Net".into(),
                maker: device.provider.clone(),
                licensed: true,
                ..Default::default()
            };
            scan.devices.push(device);
            scan.offers.push(Candidate::assess(offer, &scan.devices));
        }
        scan
    }

    #[test]
    fn a_driver_needs_one_exact_device() {
        let Scan {
            mut devices,
            offers,
            ..
        } = example(2);
        let offer = offers[0].offer.clone();
        assert!(Candidate::assess(offer.clone(), &devices).allowed());
        devices[1].hardware = devices[0].hardware.clone();
        let refusal = |offer: Offer, devices: &[Device]| Candidate::assess(offer, devices).reason;
        assert_eq!(refusal(offer.clone(), &devices), Some(Reason::Uncertain));

        let one = &devices[..1];
        let mut compatible = offer.clone();
        compatible.ids = vec![one[0].compatible[0].clone()];
        assert_eq!(refusal(compatible, one), Some(Reason::Uncertain));
        let mut wider = offer.clone();
        wider.ids.push("USB\\VID_0001".into());
        assert_eq!(refusal(wider, one), Some(Reason::Uncertain));
        assert_eq!(refusal(offer.clone(), &[]), Some(Reason::Absent));
        let mut lower = offer;
        lower.ids[0].make_ascii_lowercase();
        assert!(Candidate::assess(lower, one).allowed());
    }

    #[test]
    fn firmware_tests_licences_and_sensitive_hardware_are_refused() {
        let scan = example(1);
        let base = || scan.offers[0].offer.clone();
        for (offer, reason) in [
            (
                Offer {
                    title: "UEFI System Firmware".into(),
                    ..base()
                },
                Reason::Firmware,
            ),
            (
                Offer {
                    firmware: true,
                    ..base()
                },
                Reason::Firmware,
            ),
            (
                Offer {
                    beta: true,
                    ..base()
                },
                Reason::Beta,
            ),
            (
                Offer {
                    licensed: false,
                    ..base()
                },
                Reason::License,
            ),
            (
                Offer {
                    bundle: true,
                    ..base()
                },
                Reason::Assisted,
            ),
            (
                Offer {
                    title: "Example - Net - 1.2.3.4".into(),
                    ..base()
                },
                Reason::Older,
            ),
            (
                Offer {
                    title: "Example - Net - 1.2.3.1".into(),
                    ..base()
                },
                Reason::Older,
            ),
        ] {
            let candidate = Candidate::assess(offer, &scan.devices);
            assert_eq!(candidate.reason, Some(reason));
            assert!(!candidate.allowed() && candidate.key.is_empty());
        }
        for (class, reason) in [
            ("SCSIAdapter", Reason::Sensitive),
            ("Firmware", Reason::Firmware),
            ("System", Reason::Sensitive),
        ] {
            let mut devices = scan.devices.clone();
            devices[0].class = class.into();
            assert_eq!(Candidate::assess(base(), &devices).reason, Some(reason));
        }
        let mut devices = scan.devices.clone();
        devices[0].code = 22;
        assert_eq!(
            Candidate::assess(base(), &devices).reason,
            Some(Reason::Problem)
        );
        devices[0].code = NO_DRIVER;
        devices[0].version.clear();
        devices[0].inf.clear();
        assert!(Candidate::assess(base(), &devices).allowed());
    }

    #[test]
    fn a_key_stops_working_when_anything_changes() {
        let mut scan = example(2);
        let keys = vec![scan.offers[0].key.clone(), scan.offers[1].key.clone()];
        assert_eq!(scan.plan(&keys), Some(vec![0, 1]));
        scan.offers.reverse();
        assert_eq!(scan.plan(&keys), Some(vec![1, 0]));
        assert!(scan.plan(&[keys[0].clone(), keys[0].clone()]).is_none());
        assert!(scan.plan(&vec![keys[0].clone(); 9]).is_none());
        scan.restart = true;
        assert!(scan.plan(&keys).is_none());
        scan.restart = false;
        scan.partial = true;
        assert!(scan.plan(&keys).is_none());

        let offer = &scan.offers[1].offer;
        let key = |offer: &Offer, change: fn(&mut Device)| {
            let mut devices = scan.devices.clone();
            change(&mut devices[0]);
            Candidate::assess(offer.clone(), &devices).key
        };
        assert_eq!(key(offer, |_| ()), keys[0]);
        assert_ne!(key(offer, |d| d.hardware.push("PCI\\X".into())), keys[0]);
        assert_ne!(key(offer, |d| d.version = "1.2.3.6".into()), keys[0]);
        assert_ne!(key(offer, |d| d.id.push('0')), keys[0]);
        let revised = Offer {
            revision: 2,
            ..offer.clone()
        };
        assert_ne!(key(&revised, |_| ()), keys[0]);
        let optional = Offer {
            optional: true,
            ..offer.clone()
        };
        assert_ne!(key(&optional, |_| ()), keys[0]);
    }

    #[test]
    fn only_names_given_by_windows_can_be_backed_up() {
        let named = |inf: &str| Device {
            inf: inf.into(),
            ..Default::default()
        };
        for inf in [
            r"..\oem22.inf",
            "oem1.inf.exe",
            "oem*.inf",
            "oem.inf",
            "oem2.inf ",
            "oem1/2.inf",
        ] {
            assert_eq!(named(inf).oem(), None);
        }
        assert_eq!(named("OEM21.INF").oem().as_deref(), Some("oem21.inf"));
    }
}
