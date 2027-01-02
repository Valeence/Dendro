//! Looks for the driver of each component with those who make it. Windows Update often has an
//! older one, or none at all.
//!
//! The only things about this PC that are sent are the model of its motherboard, to ASUS, and the
//! number NVIDIA gives to the model of the graphics card.

mod amd;
pub mod asus;
mod intel;
mod nvidia;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use serde::Serialize;

use crate::hardware::tidy;
use crate::makers;
use crate::policy::{version, Device};

/// What is known of the PC before asking anyone.
pub struct Pc<'a> {
    pub devices: &'a [Device],
    pub processor: String,
    /// The id of the maker of the motherboard in `makers`, and how it names it.
    pub maker: Option<&'static str>,
    pub model: String,
    /// Windows 11 rather than Windows 10.
    pub eleven: bool,
    /// The versions AMD gives to its own programs, which are not those of the drivers.
    pub adrenalin: String,
    pub chipset: String,
}

/// An official page, in each language of Dendro.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    french: String,
    english: String,
}

impl Page {
    pub fn address(&self, language: &str) -> &str {
        if language == "fr" {
            &self.french
        } else {
            &self.english
        }
    }

    fn of(maker: &str) -> Option<Self> {
        makers::by_id(maker).map(|maker| Self {
            french: maker.page("fr").into(),
            english: maker.page("en").into(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Part {
    Graphics,
    Chipset,
    Ethernet,
    Wifi,
    Bluetooth,
    Sound,
    Video,
}

/// How the installed driver compares with the latest one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Standing {
    Current,
    Newer,
    /// The two versions are not written the same way, so nothing is concluded.
    Latest,
    /// The site did not answer.
    Silent,
    /// Its maker publishes nothing Dendro can read: the user has to look.
    Look,
    /// Only Windows Update was asked.
    Windows,
}

/// What a maker publishes for a component.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Published {
    version: String,
    date: String,
    page: Page,
    standing: Standing,
}

/// The maker could not be reached.
#[derive(Debug, PartialEq, Eq)]
struct Silent;

/// `None` when the maker answers, but knows nothing of this component.
type Answer = Result<Option<Published>, Silent>;

#[derive(Clone, Debug)]
pub struct Line {
    pub part: Part,
    pub name: String,
    /// The `id` of the device. Empty for a chipset, which is several.
    pub device: String,
    /// The id in `makers` of the site that was asked, or where the user can look.
    pub site: Option<&'static str>,
    pub from: String,
    pub to: String,
    pub date: String,
    pub standing: Standing,
    pub page: Option<Page>,
}

impl Line {
    fn new(part: Part, device: &Device, from: String) -> Self {
        Self {
            part,
            name: tidy(&device.name),
            device: device.id.clone(),
            site: None,
            from,
            to: String::new(),
            date: String::new(),
            standing: Standing::Windows,
            page: None,
        }
    }

    /// Without a version, the line still leads to the site.
    fn answered(mut self, site: &'static str, answer: Answer) -> Self {
        self.site = Some(site);
        match answer {
            Ok(Some(published)) => {
                self.standing = published.standing;
                self.to = published.version;
                self.date = published.date;
                self.page = Some(published.page);
            }
            Ok(None) => {
                self.standing = Standing::Look;
                self.page = Page::of(site);
            }
            Err(Silent) => {
                self.standing = Standing::Silent;
                self.page = Page::of(site);
            }
        }
        self
    }
}

/// Compares two versions of the same maker. `installed` is empty when it cannot be compared.
fn compare(published: &str, installed: &str) -> Standing {
    match (version(published), version(installed)) {
        (Some(published), Some(installed)) if published > installed => Standing::Newer,
        (Some(_), Some(_)) => Standing::Current,
        _ => Standing::Latest,
    }
}

/// Reads each address once, even when several components need it.
pub struct Sites<'a> {
    fetch: &'a dyn Fn(&str, usize) -> Option<Vec<u8>>,
    kept: RefCell<HashMap<String, Option<Rc<[u8]>>>>,
}

impl<'a> Sites<'a> {
    /// `fetch` is given an address and the largest answer it may keep.
    pub fn new(fetch: &'a dyn Fn(&str, usize) -> Option<Vec<u8>>) -> Self {
        Self {
            fetch,
            kept: RefCell::default(),
        }
    }

    fn read(&self, address: &str, largest: usize) -> Result<Rc<[u8]>, Silent> {
        let mut kept = self.kept.borrow_mut();
        kept.entry(address.to_owned())
            .or_insert_with(|| (self.fetch)(address, largest).map(Rc::from))
            .clone()
            .ok_or(Silent)
    }
}

/// Who made the chip of a device, which is often not who sold it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chip {
    Nvidia,
    Amd,
    Intel,
    Realtek,
    MediaTek,
    Qualcomm,
    /// Makes no chip: these are the drivers that come with Windows.
    Microsoft,
}

impl Chip {
    const ALL: [Self; 7] = [
        Self::Nvidia,
        Self::Amd,
        Self::Intel,
        Self::Realtek,
        Self::MediaTek,
        Self::Qualcomm,
        Self::Microsoft,
    ];

    /// How the chips of this maker are numbered, and how drivers and their files name it.
    fn signs(self) -> (&'static [&'static str], &'static [&'static str]) {
        match self {
            Self::Nvidia => (&["VEN_10DE"], &["NVIDIA"]),
            Self::Amd => (&["VEN_1002", "VEN_1022"], &["AMD", "ADVANCED"]),
            Self::Intel => (&["VEN_8086", "VID_8087"], &["INTEL"]),
            Self::Realtek => (&["VEN_10EC", "VID_0BDA"], &["REALTEK", "RTK"]),
            Self::MediaTek => (&["VEN_14C3", "VID_0E8D"], &["MEDIATEK", "MTK"]),
            Self::Qualcomm => (
                &["VEN_168C", "VEN_17CB", "VID_0CF3"],
                &["QUALCOMM", "QCA", "ATHEROS"],
            ),
            Self::Microsoft => (&[], &["MICROSOFT"]),
        }
    }

    /// Whether one of the words is how this maker is called.
    fn is_named(self, text: &str) -> bool {
        words(text).any(|word| self.signs().1.contains(&word.as_str()))
    }

    fn of(device: &Device) -> Option<Self> {
        let id = device.hardware.first()?.to_ascii_uppercase();
        let numbered = |chip: &Self| chip.signs().0.iter().any(|sign| id.contains(sign));
        let named = |chip: &Self| chip.is_named(&device.provider);
        let mut chips = Self::ALL.into_iter();
        chips.clone().find(numbered).or_else(|| chips.find(named))
    }

    /// The installed version, when its driver comes from the maker of the chip. Windows has
    /// drivers of its own for some, with versions of their own.
    fn installed(self, device: &Device) -> &str {
        if self.is_named(&device.provider) {
            &device.version
        } else {
            ""
        }
    }
}

/// In capitals, without what separates them.
fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_uppercase)
}

/// One line for each component that has a driver of its own.
pub fn search(pc: &Pc, sites: &Sites) -> Vec<Line> {
    let mut lines = Vec::new();
    lines.extend(graphics(pc, sites));
    lines.extend(chipset(pc, sites));
    lines.extend(others(pc, sites));
    // Two devices of the same card would say the same thing twice.
    let mut seen = Vec::new();
    lines.retain(|line| {
        let same = (line.part, line.name.clone(), line.from.clone());
        let new = !seen.contains(&same);
        seen.push(same);
        new
    });
    lines
}

fn of_class<'a>(pc: &'a Pc, class: &'a str, buses: &'a [&str]) -> impl Iterator<Item = &'a Device> {
    pc.devices.iter().filter(move |device| {
        let bus = device.id.split('\\').next().unwrap_or_default();
        device.class.eq_ignore_ascii_case(class)
            && buses.iter().any(|one| one.eq_ignore_ascii_case(bus))
    })
}

fn graphics(pc: &Pc, sites: &Sites) -> Vec<Line> {
    of_class(pc, "Display", &["PCI"])
        .map(|device| {
            let line = |from: &str| Line::new(Part::Graphics, device, from.into());
            match Chip::of(device) {
                Some(chip @ Chip::Nvidia) => {
                    let installed = nvidia::own_version(chip.installed(device));
                    let answer = nvidia::search(&device.name, &installed, pc.eleven, sites);
                    line(if installed.is_empty() {
                        &device.version
                    } else {
                        &installed
                    })
                    .answered("nvidia", answer)
                }
                Some(Chip::Amd) => {
                    let answer = amd::graphics(&device.name, &pc.processor, &pc.adrenalin, sites);
                    line(if pc.adrenalin.is_empty() {
                        &device.version
                    } else {
                        &pc.adrenalin
                    })
                    .answered("amd", answer)
                }
                Some(chip @ Chip::Intel) => {
                    let installed = chip.installed(device);
                    let answer =
                        intel::search("Graphics", &device.hardware, installed, pc.eleven, sites);
                    line(&device.version).answered("intel", answer)
                }
                _ => line(&device.version),
            }
        })
        .collect()
}

/// The chipset is many small devices, whose drivers come in one program.
fn chipset(pc: &Pc, sites: &Sites) -> Option<Line> {
    let holds = |vendor: &str| {
        pc.devices.iter().any(|device| {
            let id = device.hardware.first().map(|id| id.to_ascii_uppercase());
            id.is_some_and(|id| id.starts_with(vendor))
        })
    };
    let line = |name: &str, model: Option<&str>, from: &str| Line {
        part: Part::Chipset,
        name: format!("{name} {}", model.unwrap_or_default())
            .trim()
            .into(),
        ..Line::new(Part::Chipset, &Device::default(), from.into())
    };
    let processor = pc.processor.to_ascii_uppercase();
    if processor.contains("AMD") && holds(r"PCI\VEN_1022") {
        let model = words(&pc.model).find_map(|word| chipset_model(&word, b"ABXTW"));
        let answer = match &model {
            Some(model) => amd::chipset(model, &pc.chipset, sites),
            None => Ok(None),
        };
        Some(line("AMD", model.as_deref(), &pc.chipset).answered("amd", answer))
    } else if processor.contains("INTEL") && holds(r"PCI\VEN_8086") {
        let model = words(&pc.model).find_map(|word| chipset_model(&word, b"BHQWXZ"));
        let line = line("Intel", model.as_deref(), "");
        Some(if pc.maker == Some("asus") {
            line.answered("asus", asus::chipset(pc, sites))
        } else {
            line.answered(pc.maker.unwrap_or("intel"), Ok(None))
        })
    } else {
        None
    }
}

/// `B850` in `B850M`, `X870E` in `X870E`.
fn chipset_model(word: &str, letters: &[u8]) -> Option<String> {
    let bytes = word.as_bytes();
    let shape = bytes.len() >= 4
        && letters.contains(&bytes[0])
        && bytes[1..4].iter().all(u8::is_ascii_digit)
        && bytes.get(4).is_none_or(|c| !c.is_ascii_digit());
    let length = if bytes.get(4) == Some(&b'E') { 5 } else { 4 };
    shape.then(|| word[..length].to_owned())
}

fn is_wifi(device: &Device) -> bool {
    let name = device.name.to_ascii_lowercase();
    ["wi-fi", "wifi", "wireless", "wlan", "802.11"]
        .iter()
        .any(|word| name.contains(word))
}

/// The network, Bluetooth, the sound and video capture.
fn others(pc: &Pc, sites: &Sites) -> Vec<Line> {
    let network = of_class(pc, "Net", &["PCI", "USB", "SD", "PCMCIA"]).map(|device| {
        let wifi = is_wifi(device);
        (if wifi { Part::Wifi } else { Part::Ethernet }, device)
    });
    let bluetooth =
        of_class(pc, "Bluetooth", &["PCI", "USB"]).map(|device| (Part::Bluetooth, device));
    let sound = of_class(pc, "MEDIA", &["HDAUDIO", "INTELAUDIO", "USB", "PCI"]).map(|device| {
        let video = device.is_video_capture();
        (if video { Part::Video } else { Part::Sound }, device)
    });
    let mut found: Vec<_> = network.chain(bluetooth).chain(sound).collect();
    found.sort_by_key(|(part, _)| *part as usize);
    found
        .into_iter()
        .filter_map(|(part, device)| other(part, device, pc, sites))
        .collect()
}

fn other(part: Part, device: &Device, pc: &Pc, sites: &Sites) -> Option<Line> {
    let line = Line::new(part, device, device.version.clone());
    let windows = Chip::Microsoft.is_named(&device.provider);
    let plugged = device.id.to_ascii_uppercase().starts_with(r"USB\") && part != Part::Bluetooth;
    let chip = match Chip::of(device) {
        // Comes with the driver of the graphics card.
        Some(Chip::Nvidia | Chip::Amd | Chip::Intel)
            if matches!(part, Part::Sound | Part::Video) =>
        {
            return None
        }
        // What plugs in and works with the drivers of Windows has no other.
        None | Some(Chip::Microsoft) if windows => return None,
        Some(_) if windows && plugged => return None,
        None | Some(Chip::Microsoft) => return Some(line),
        Some(chip) => chip,
    };
    if chip == Chip::Intel {
        let category = match part {
            Part::Wifi => "Wireless",
            Part::Bluetooth => "Bluetooth",
            _ => "LAN",
        };
        let installed = chip.installed(device);
        let answer = intel::search(category, &device.hardware, installed, pc.eleven, sites);
        if answer != Ok(None) || pc.maker != Some("asus") {
            return Some(line.answered("intel", answer));
        }
    }
    let answer = match pc.maker {
        Some("asus") => asus::search(part, chip, device, pc, sites),
        _ => Ok(None),
    };
    Some(match pc.maker {
        // The maker of the motherboard knows nothing of what was added.
        _ if plugged && answer == Ok(None) => line,
        Some(maker) => line.answered(maker, answer),
        None => line,
    })
}

#[cfg(test)]
mod tests;
