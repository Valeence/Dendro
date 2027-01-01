//! What ASUS publishes for one of its motherboards. Its list names the chip of each driver in a
//! title or in the name of a file, and never the same way twice.

use serde_json::Value;

use super::{compare, words, Answer, Chip, Page, Part, Pc, Published, Silent, Sites, Standing};
use crate::bios::date;
use crate::policy::Device;

const LIST: &str = "https://www.asus.com/support/api/product.asmx/GetPDDrivers?website=global";
const LARGEST: usize = 8 * 1024 * 1024;

/// A driver in the list.
#[derive(Clone, Debug, Default)]
pub struct File {
    /// Such as `LAN`.
    pub group: String,
    pub title: String,
    pub version: String,
    pub date: String,
    /// The name of its archive.
    pub name: String,
    /// Where the archive is, with the model of the board at the end.
    pub link: String,
    pub digest: String,
    /// Several drivers in one archive.
    pub bundle: bool,
}

/// `None` when the name of the board cannot be one of ASUS.
fn list(model: &str, eleven: bool) -> Option<String> {
    let system = if eleven { 52 } else { 45 };
    Some(format!(
        "{LIST}&model={}&cpu=&osid={system}",
        encode(model)?
    ))
}

fn encode(model: &str) -> Option<String> {
    let known = |c: u8| c.is_ascii_alphanumeric() || b" -_.()+/".contains(&c);
    let fits = !model.is_empty() && model.len() <= 64 && model.bytes().all(known);
    fits.then(|| {
        model
            .replace('+', "%2B")
            .replace('/', "%2F")
            .replace(' ', "%20")
    })
}

/// The stable drivers of an answer, the newest first.
fn files(answer: &[u8]) -> Vec<File> {
    let answer: Value = serde_json::from_slice(answer).unwrap_or_default();
    let groups = answer["Result"]["Obj"].as_array();
    let mut files: Vec<_> = groups
        .into_iter()
        .flatten()
        .flat_map(|group| {
            let files = group["Files"].as_array();
            files.into_iter().flatten().map(move |file| (group, file))
        })
        .filter(|(_, file)| file["IsRelease"] == "1")
        .map(|(group, file)| {
            let text = |value: &Value| value.as_str().unwrap_or_default().trim().to_owned();
            File {
                group: text(&group["Name"]),
                title: text(&file["Title"]),
                version: text(&file["Version"]),
                date: date(&text(&file["ReleaseDate"])),
                name: text(&file["Id"]).rsplit('@').next().unwrap_or("").into(),
                link: text(&file["DownloadUrl"]["Global"]),
                digest: text(&file["sha256"]).to_ascii_lowercase(),
                bundle: file["comboPackage"] != false,
            }
        })
        .filter(|file| !file.title.to_ascii_lowercase().contains("beta"))
        .collect();
    files.sort_by(|one, other| other.date.cmp(&one.date));
    files
}

impl File {
    fn words(&self) -> Vec<String> {
        // The version looks like the number of a chip.
        let title = self.title.replace(&self.version, " ");
        words(&title).chain(words(&self.name)).collect()
    }

    /// Some drivers for Windows 11 are in the list of Windows 10.
    fn is_for(&self, eleven: bool) -> bool {
        // Two drivers on one line, and no way to know which one the version is of.
        if self.title.contains("<br") {
            return false;
        }
        let title = self.title.to_ascii_uppercase().replace([' ', '_'], "");
        let name = self.name.to_ascii_uppercase();
        let ten = ["WINDOWS10", "WIN10"].iter().any(|one| title.contains(one));
        let both = ["10/11", "WINDOWS11", "WIN11"];
        match (ten, both.iter().any(|one| title.contains(one))) {
            (false, false) if eleven => !name.contains("_W10_") || name.contains("WIN11"),
            (false, false) => !name.contains("_W11_") || name.contains("WIN10"),
            (ten, newer) => {
                if eleven {
                    newer
                } else {
                    ten
                }
            }
        }
    }

    fn chips(&self, maker: Chip) -> Vec<String> {
        models(maker, &self.words())
    }
}

/// The numbers of the chips of a maker: `8922AE`, `7925`, `I226`, `NCM865`.
fn models(maker: Chip, words: &[String]) -> Vec<String> {
    let digits = |word: &str, count: usize| {
        word.len() >= count && word.bytes().take(count).all(|c| c.is_ascii_digit())
    };
    let mut models: Vec<String> = Vec::new();
    let mut last = false;
    for word in words {
        let model = match maker {
            Chip::Realtek => {
                let word = word.strip_prefix("RTL").unwrap_or(word);
                let letters = word.get(4..).unwrap_or("0");
                (word.starts_with('8')
                    && digits(word, 4)
                    && letters.len() <= 2
                    && letters.bytes().all(|c| c.is_ascii_uppercase()))
                .then(|| word.to_owned())
            }
            Chip::MediaTek => {
                let word = word.strip_prefix("MT").unwrap_or(word);
                let short = last && word.len() == 2 && digits(word, 2);
                if short {
                    // `7925_27` is both 7925 and 7927.
                    Some(format!("79{word}"))
                } else {
                    (word.len() == 4 && word.starts_with("79") && digits(word, 4))
                        .then(|| word.to_owned())
                }
            }
            Chip::Intel => word
                .strip_prefix("I2")
                .filter(|rest| rest.len() == 2 && digits(rest, 2))
                .map(|_| word.clone()),
            Chip::Qualcomm => word
                .strip_prefix("NCM")
                .filter(|rest| rest.len() == 3 && digits(rest, 3))
                .map(|_| word.clone()),
            _ => None,
        };
        last = model.is_some();
        models.extend(model);
    }
    models
}

/// The same number, and the same letters when both have some.
fn is_same(one: &str, other: &str) -> bool {
    one == other
        || (one.len() == 4 && other.starts_with(one))
        || (other.len() == 4 && one.starts_with(other))
}

/// The chip of a device, from its name, then from its identifiers.
fn model(maker: Chip, device: &Device) -> Option<String> {
    let named = models(maker, &words(&device.name).collect::<Vec<_>>());
    if let Some(model) = named.into_iter().next() {
        return Some(model);
    }
    let id = device.hardware.first()?.to_ascii_uppercase();
    let number = id.split_once("DEV_")?.1.get(..4)?.to_owned();
    let model = match (maker, number.as_str()) {
        (Chip::Realtek, "8168") => "8111",
        (Chip::Realtek, "8125" | "8126" | "8127" | "8922") => &number,
        (Chip::MediaTek, "7961" | "0608") => "7921",
        (Chip::MediaTek, "7922" | "0616") => "7922",
        (Chip::MediaTek, "7925" | "0717") => "7925",
        (Chip::MediaTek, "7927" | "6639" | "0738") => "7927",
        (Chip::Qualcomm, "1107") => "NCM865",
        _ => return None,
    };
    Some(model.to_owned())
}

pub(super) fn search(part: Part, chip: Chip, device: &Device, pc: &Pc, sites: &Sites) -> Answer {
    let group = match part {
        Part::Ethernet => "LAN",
        Part::Wifi => "Wireless",
        Part::Bluetooth => "Bluetooth",
        _ => "Audio",
    };
    let files: Vec<_> = read(pc, sites)?
        .into_iter()
        .filter(|file| file.group == group && file.is_for(pc.eleven))
        .filter(|file| {
            file.words().iter().any(|word| chip.is_named(word)) || !file.chips(chip).is_empty()
        })
        .collect();
    let files = if part == Part::Sound {
        // The same maker has one driver for the sound over USB and another for the rest.
        let usb = device.id.to_ascii_uppercase().starts_with(r"USB\");
        files
            .into_iter()
            .filter(|file| file.version.starts_with("6.0.") != usb)
            .collect()
    } else {
        // Bluetooth does not say its chip, which it shares with the Wi-Fi.
        let wifi = || {
            pc.devices
                .iter()
                .filter(|other| other.class.eq_ignore_ascii_case("Net"))
                .filter(|other| super::is_wifi(other) && Chip::of(other) == Some(chip))
                .find_map(|other| model(chip, other))
        };
        let model = model(chip, device).or_else(|| (part == Part::Bluetooth).then(wifi)?);
        for_chip(files, chip, model.as_deref())
    };
    Ok(newest(&files, chip.installed(device), &pc.model))
}

/// Keeps the files that name this chip. One that names none is kept too, when no other file of
/// the same maker is for another chip.
fn for_chip(files: Vec<File>, maker: Chip, chip: Option<&str>) -> Vec<File> {
    let mut alone = true;
    let mut kept = Vec::new();
    for file in files {
        let chips = file.chips(maker);
        let ours = chip.is_some_and(|chip| chips.iter().any(|one| is_same(one, chip)));
        alone &= ours || chips.is_empty();
        if ours || chips.is_empty() {
            kept.push((ours, file));
        }
    }
    kept.retain(|(ours, _)| *ours || alone);
    kept.into_iter().map(|(_, file)| file).collect()
}

/// The chipset of Intel. ASUS lists other small drivers in the same group.
pub(super) fn chipset(pc: &Pc, sites: &Sites) -> Answer {
    let files: Vec<_> = read(pc, sites)?
        .into_iter()
        .filter(|file| file.group == "Chipset" && file.is_for(pc.eleven))
        .filter(|file| {
            let words: Vec<_> = words(&file.title).collect();
            let has = |word: &str| words.iter().any(|one| one == word);
            has("INTEL") && has("CHIPSET")
        })
        .collect();
    Ok(newest(&files, "", &pc.model))
}

/// Every driver for the board of this PC, or none when ASUS does not answer.
pub fn all(pc: &Pc, sites: &Sites) -> Vec<File> {
    read(pc, sites).unwrap_or_default()
}

fn read(pc: &Pc, sites: &Sites) -> Result<Vec<File>, Silent> {
    match list(&pc.model, pc.eleven) {
        Some(address) => Ok(files(&sites.read(&address, LARGEST)?)),
        None => Ok(Vec::new()),
    }
}

fn newest(files: &[File], installed: &str, model: &str) -> Option<Published> {
    let file = files.first()?;
    let first = |version: &str| version.split('.').next().unwrap_or_default().to_owned();
    let standing = if first(&file.version) == first(installed) {
        compare(&file.version, installed)
    } else if files.iter().any(|one| one.version == installed) {
        Standing::Newer
    } else {
        // The makers of chips sometimes start to count again.
        Standing::Latest
    };
    let place = encode(model)?.to_ascii_lowercase();
    let page = |language: &str| {
        format!("https://www.asus.com/{language}supportonly/{place}/helpdesk_download/")
    };
    Some(Published {
        version: file.version.clone(),
        date: file.date.clone(),
        page: Page {
            french: page("fr/"),
            english: page(""),
        },
        standing,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(title: &str, name: &str, version: &str) -> File {
        File {
            title: title.into(),
            name: name.into(),
            version: version.into(),
            ..Default::default()
        }
    }

    #[test]
    fn chips_are_read_however_asus_writes_them() {
        for (maker, title, name, version, chips) in [
            (
                Chip::Realtek,
                "RTL 8125 LAN driver 1125.1.2.3",
                "DRV_LAN_Realtek_8125_W11_64_V1125123.zip",
                "1125.1.2.3",
                &["8125", "8125"][..],
            ),
            (
                Chip::Realtek,
                "Realtek RTL8922AE WiFi driver v8102.2.3.4",
                "x.zip",
                "8102.2.3.4",
                &["8922AE"],
            ),
            (
                Chip::Realtek,
                "Realtek Audio Driver",
                "DRV_Audio_RTK_W11_64_20260101R.zip",
                "6.0.1.1",
                &[],
            ),
            (
                Chip::MediaTek,
                "MTK WiFi Driver",
                "DRV_WiFi_MTK_MT7925_27_TP_W11_64.zip",
                "5.7.0.1",
                &["7925", "7927"],
            ),
            (
                Chip::MediaTek,
                "MTK_7921_7922_7902 WiFi driver",
                "x.zip",
                "3.4.0.1",
                &["7921", "7922", "7902"],
            ),
            (
                Chip::Intel,
                "Intel I225/I226 LAN driver",
                "x.zip",
                "2.1.5.7",
                &["I225", "I226"],
            ),
            (
                Chip::Qualcomm,
                "QCA WiFi Driver",
                "DRV_WiFi_QCA_NCM865_TP.zip",
                "3.1.0.1",
                &["NCM865"],
            ),
        ] {
            assert_eq!(file(title, name, version).chips(maker), chips, "{title}");
        }
        assert!(is_same("8111H", "8111") && is_same("8922AE", "8922AE"));
        assert!(!is_same("8852AE", "8852BE") && !is_same("8125", "8126"));
    }

    #[test]
    fn a_driver_for_another_windows_is_left_out() {
        let on = |title: &str, name: &str| {
            let file = file(title, name, "1.2");
            (file.is_for(false), file.is_for(true))
        };
        assert_eq!(on("LAN for Windows 11 64-bit.", ""), (false, true));
        assert_eq!(on("LAN for windows10 64-bit", ""), (true, false));
        assert_eq!(
            on("LAN for Windows 10/11 64-bit.", "A_W11_64_.zip"),
            (true, true)
        );
        assert_eq!(on("LAN for Windows 10 64-bit& Win11", ""), (true, true));
        assert_eq!(on("LAN", "DRV_W10_64_V1.zip"), (true, false));
        assert_eq!(on("LAN", "LAN_V1_WIN10_WIN11_64-bit.zip"), (true, true));
        assert_eq!(
            on("LAN for Windows 11<br/>LAN for Windows 10", ""),
            (false, false)
        );
    }

    #[test]
    fn a_file_without_a_chip_is_only_kept_when_there_is_no_doubt() {
        let kept = |files: &[&str], chip: Option<&str>| {
            let files = files.iter().map(|title| file(title, "", "1.2")).collect();
            let kept = for_chip(files, Chip::MediaTek, chip).into_iter();
            kept.map(|file| file.title).collect::<Vec<_>>()
        };
        let (named, other, none) = ("MT7922", "MT7925", "MediaTek");
        assert_eq!(kept(&[none, named], Some("7922")), [none, named]);
        assert_eq!(kept(&[none, named, other], Some("7922")), [named]);
        assert!(kept(&[none, other], Some("7922")).is_empty());
        assert_eq!(kept(&[none], None), [none]);
        assert!(kept(&[none, named], None).is_empty());
    }

    #[test]
    fn a_version_counted_otherwise_is_not_compared() {
        let files = [file("", "", "246.1.2.3"), file("", "", "18.4.5.6")];
        let standing = |installed| newest(&files, installed, "PRIME X1").unwrap().standing;
        assert_eq!(standing("246.1.2.3"), Standing::Current);
        assert_eq!(standing("246.1.1.9"), Standing::Newer);
        assert_eq!(standing("18.4.5.6"), Standing::Newer);
        assert_eq!(standing("18.4.5.7"), Standing::Latest);
        assert_eq!(standing(""), Standing::Latest);
    }

    #[test]
    fn the_name_of_the_board_cannot_change_the_address() {
        let address = list("PRIME X1-A", true).unwrap();
        assert!(address.ends_with("&model=PRIME%20X1-A&cpu=&osid=52"));
        for model in ["", "A&osid=1", "A#", "é", "A?b"] {
            assert!(list(model, true).is_none(), "{model}");
        }
    }
}
