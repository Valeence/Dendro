//! What the page shows about the PC. No serial number and no name of the PC are ever read, since
//! the summary is made to be shared.

use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Hardware {
    pub processor: Processor,
    pub graphics: Vec<Card>,
    pub board: Board,
    pub memory: Memory,
    pub drives: Vec<Drive>,
    pub screens: Vec<Screen>,
    pub network: Vec<Card>,
    /// With the cards that capture video, which Windows puts in the same class.
    pub sound: Vec<Card>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Processor {
    pub name: String,
    pub cores: usize,
    pub threads: usize,
    pub megahertz: u32,
}

/// A graphics card, a network adapter, a sound device or a capture card.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Card {
    pub name: String,
    pub provider: String,
    pub version: String,
    /// Such as `2026-11-03`.
    pub date: String,
    /// Its own memory, in bytes.
    pub memory: Option<u64>,
    /// Which maker has a support page.
    pub support: Option<&'static str>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    pub maker: String,
    pub model: String,
    /// The PC itself, when it was sold as a whole.
    pub system: String,
    pub bios: String,
    pub bios_date: String,
    pub support: Option<&'static str>,
    /// Whether Dendro can look for the latest version of its BIOS.
    pub updates: bool,
    /// Whether Windows can restart into the BIOS.
    pub uefi: bool,
    /// Whether BitLocker may ask for its recovery key after a change to the BIOS.
    pub encrypted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Memory {
    /// In bytes.
    pub total: u64,
    pub modules: Vec<Module>,
    pub slots: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Module {
    pub size: u64,
    pub kind: &'static str,
    /// In MT/s, as it runs now.
    pub speed: u32,
    pub maker: String,
    pub part: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DriveKind {
    Nvme,
    Ssd,
    Disk,
    Usb,
    Other,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Drive {
    pub name: String,
    pub size: u64,
    pub kind: DriveKind,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Screen {
    /// Empty for the screen of a laptop, which has no name.
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// Images per second, rounded.
    pub refresh: u32,
}

/// Drops what makers of PCs leave when they forget to fill in a name.
pub fn clean(text: &str) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let lower = words.to_ascii_lowercase();
    let placeholder = matches!(
        lower.as_str(),
        "system manufacturer"
            | "system product name"
            | "system version"
            | "default string"
            | "not applicable"
            | "not specified"
            | "not available"
            | "undefined"
            | "unknown"
            | "none"
            | "n/a"
            | "oem"
            | "o.e.m."
            | "base board product name"
            | "base board manufacturer"
    ) || lower.starts_with("to be filled")
        || lower
            .bytes()
            .all(|c| matches!(c, b'0' | b'x' | b'.' | b'-'));
    if placeholder {
        String::new()
    } else {
        words
    }
}

/// Without the marks makers put in the middle of names, and the speed Intel puts at the end.
pub fn tidy(name: &str) -> String {
    let mut name = name.to_owned();
    for mark in ["(R)", "(r)", "(TM)", "(tm)", "(C)", "®", "™"] {
        name = name.replace(mark, "");
    }
    let name = name.split(" CPU @ ").next().unwrap_or_default();
    clean(name)
}

/// What a drive answers about itself: its name and its bus, never its serial number.
pub struct Identity {
    pub name: String,
    pub bus: u32,
    pub nvme: bool,
}

pub fn identity(descriptor: &[u8]) -> Option<Identity> {
    let number = |at: usize| {
        let bytes = descriptor.get(at..at + 4)?;
        Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    };
    let text = |at: usize| {
        let start = number(at).unwrap_or(0) as usize;
        let rest = descriptor.get(start..).filter(|_| start > 0);
        let text = rest.unwrap_or_default().split(|&byte| byte == 0).next();
        clean(&String::from_utf8_lossy(text.unwrap_or_default()))
    };
    let (vendor, product, bus) = (text(12), text(16), number(28)?);
    let nvme = bus == NVME || vendor.eq_ignore_ascii_case("nvme");
    // Elsewhere, the vendor is only the kind of the drive, such as `ATA`.
    let name = if bus == USB && !product.starts_with(&vendor) {
        format!("{vendor} {product}")
    } else {
        product
    };
    Some(Identity {
        name: name.trim().to_owned(),
        bus,
        nvme,
    })
}

pub const USB: u32 = 7;
const NVME: u32 = 17;

/// `11/03/2026`, as firmware writes it, becomes `2026-11-03`.
pub fn bios_date(text: &str) -> String {
    let mut parts = text.trim().split('/').map(str::parse::<u32>);
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(Ok(month @ 1..=12)), Some(Ok(day @ 1..=31)), Some(Ok(year @ 1980..=9999)), None) => {
            format!("{year:04}-{month:02}-{day:02}")
        }
        _ => String::new(),
    }
}

/// Days as Windows counts them, in tenths of a microsecond since 1601.
pub fn driver_date(filetime: u64) -> String {
    let days = (filetime / 864_000_000_000) as i64 - 134_774;
    // Civil date from a number of days, by eras of 400 years starting on the first of March.
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = (shifted_month + 2) % 12 + 1;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    if (1990..=9999).contains(&year) {
        format!("{year:04}-{month:02}-{day:02}")
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_nobody_filled_in_are_dropped() {
        for text in [
            "To Be Filled By O.E.M.",
            "System Product Name",
            " Default  string ",
            "x.x",
            "0000",
            "",
        ] {
            assert_eq!(clean(text), "", "{text}");
        }
        assert_eq!(clean(" ROG STRIX  B650E-F "), "ROG STRIX B650E-F");
        assert_eq!(clean("B650 PLUS"), "B650 PLUS");
    }

    #[test]
    fn names_lose_their_marks() {
        assert_eq!(
            tidy("Intel(R) Core(TM) i7-9700K CPU @ 3.60GHz"),
            "Intel Core i7-9700K"
        );
        assert_eq!(
            tidy("AMD Ryzen 7 9800X3D 8-Core Processor  "),
            "AMD Ryzen 7 9800X3D 8-Core Processor"
        );
    }

    #[test]
    fn a_drive_is_named_without_its_serial_number() {
        let descriptor = |vendor: &str, bus: u32| {
            let mut bytes = vec![0; 40];
            for (at, text) in [(12, vendor), (16, "Example 990 "), (24, "SERIAL")] {
                let start = bytes.len() as u32;
                bytes[at..at + 4].copy_from_slice(&start.to_le_bytes());
                bytes.extend(text.as_bytes());
                bytes.push(0);
            }
            bytes[28..32].copy_from_slice(&bus.to_le_bytes());
            bytes
        };
        let read = |vendor, bus| {
            let found = identity(&descriptor(vendor, bus)).unwrap();
            (found.name, found.nvme)
        };
        assert_eq!(read("", 17), ("Example 990".into(), true));
        assert_eq!(read("NVMe", 8), ("Example 990".into(), true));
        assert_eq!(read("ATA", 11), ("Example 990".into(), false));
        assert_eq!(read("Brand", 7), ("Brand Example 990".into(), false));
        assert_eq!(identity(&[0; 40]).unwrap().name, "");
        assert!(identity(&[0; 12]).is_none());
        assert_eq!(identity(&[255; 32]).unwrap().name, "");
    }

    #[test]
    fn dates_read_the_same_everywhere() {
        assert_eq!(bios_date("11/03/2026"), "2026-11-03");
        assert_eq!(bios_date("2026-11-03"), "");
        assert_eq!(bios_date("13/03/2026"), "");
        assert_eq!(bios_date(""), "");
        let from_1970 = |days: u64| driver_date((days + 134_774) * 864_000_000_000);
        assert_eq!(from_1970(20_454), "2026-01-01");
        assert_eq!(from_1970(19_782), "2024-02-29");
        assert_eq!(from_1970(20_453), "2025-12-31");
        assert_eq!(driver_date(0), "");
    }
}
