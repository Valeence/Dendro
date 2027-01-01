//! The drivers of Intel, from the list its own update program reads.

use std::io::{Cursor, Read};

use serde_json::Value;

use super::{compare, Answer, Page, Published, Sites};
use crate::policy::version;

const LIST: &str = "https://dsadata.intel.com/data/en";
const ENTRY: &str = "software-configurations.json";
const PAGES: &str = "https://www.intel.com/content/www/us/en/download/";
const LARGEST: usize = 8 * 1024 * 1024;
const LARGEST_ENTRY: u64 = 32 * 1024 * 1024;

pub fn search(
    category: &str,
    hardware: &[String],
    installed: &str,
    eleven: bool,
    sites: &Sites,
) -> Answer {
    let list = sites.read(LIST, LARGEST)?;
    let Some(list) = unpack(&list) else {
        return Ok(None);
    };
    let found = latest(&list, category, hardware, eleven);
    Ok(found.and_then(|(version, date, page)| {
        Some(Published {
            standing: compare(&version, installed),
            version,
            date,
            page: match page {
                Some(page) => Page {
                    french: page.clone(),
                    english: page,
                },
                None => Page::of("intel")?,
            },
        })
    }))
}

fn unpack(archive: &[u8]) -> Option<Value> {
    let mut archive = zip::ZipArchive::new(Cursor::new(archive)).ok()?;
    let entry = archive.by_name(ENTRY).ok()?;
    let mut text = Vec::new();
    entry.take(LARGEST_ENTRY).read_to_end(&mut text).ok()?;
    serde_json::from_slice(&text).ok()
}

/// The highest version for this device, with its date and its page.
fn latest(
    list: &Value,
    category: &str,
    hardware: &[String],
    eleven: bool,
) -> Option<(String, String, Option<String>)> {
    let configurations = list.as_array()?.iter().filter(|one| one["IsBeta"] != true);
    let found = configurations.flat_map(|configuration| {
        let components = configuration["Components"].as_array();
        components
            .into_iter()
            .flatten()
            .filter(|component| {
                component["Category"] == category
                    && component["DetectionType"] == "Default"
                    // Those versions are only compared in part, which Dendro does not do.
                    && component["VersionComparisonMask"]
                        .as_str()
                        .is_none_or(str::is_empty)
                    && is_for_system(configuration, component, eleven)
                    && is_for_device(component, hardware)
            })
            .filter_map(move |component| {
                let text = component["Version"].as_str()?;
                Some((version(text)?, text, configuration))
            })
    });
    let (_, number, configuration) = found.max_by_key(|(version, ..)| *version)?;
    let date = configuration["DisplayReleaseDate"].as_str();
    let page = configuration["Url"].as_str().filter(|page| {
        page.starts_with(PAGES)
            && page
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b":/.-_".contains(&c))
    });
    Some((
        number.to_owned(),
        // Followed by an hour that means nothing.
        date.and_then(|date| date.get(..10))
            .map(|date| crate::bios::date(&date.replace('-', "/")))
            .unwrap_or_default(),
        page.map(str::to_owned),
    ))
}

/// A component says which systems it is for, or else its files do.
fn is_for_system(configuration: &Value, component: &Value, eleven: bool) -> bool {
    let start = if eleven { "windows-11-" } else { "windows-10-" };
    let fits = |systems: &Value| {
        systems.as_array().is_some_and(|systems| {
            systems
                .iter()
                .filter_map(Value::as_str)
                .any(|system| system.starts_with(start) && system.ends_with("-64"))
        })
    };
    let own = &component["OperatingSystemOverrides"];
    if own.as_array().is_some_and(|own| !own.is_empty()) {
        return fits(own);
    }
    let files = configuration["Files"].as_array();
    files.is_some_and(|files| files.iter().any(|file| fits(&file["OperatingSystems"])))
}

fn is_for_device(component: &Value, hardware: &[String]) -> bool {
    let values = component["DetectionValues"].as_array();
    values
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .any(|value| {
            hardware.iter().any(|id| {
                let id = id.split_once('\\').map_or("", |(_, id)| id);
                is_same(value, id)
            })
        })
}

/// `VEN_8086&DEV_2725&SUBSYS_*8086` leaves the first four digits open.
fn is_same(value: &str, id: &str) -> bool {
    match value.split_once('*') {
        None => value.eq_ignore_ascii_case(id),
        Some((start, end)) => {
            id.len() == start.len() + 4 + end.len()
                && id.is_ascii()
                && id[..start.len()].eq_ignore_ascii_case(start)
                && id[start.len() + 4..].eq_ignore_ascii_case(end)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn component(version: &str, value: &str, systems: &[&str]) -> Value {
        json!({
            "Category": "LAN", "Version": version, "VersionComparisonMask": null,
            "DetectionType": "Default", "DetectionValues": [value],
            "OperatingSystemOverrides": systems,
        })
    }

    #[test]
    fn the_highest_version_for_the_device_and_the_system_is_kept() {
        let eleven = ["windows-11-25h2-64"];
        let list = json!([{
            "DisplayReleaseDate": "2026-12-08T00:00:00Z",
            "Url": format!("{PAGES}1/2/lan.html"),
            "IsBeta": false,
            "Files": [{ "OperatingSystems": ["windows-10-22h2-64"] }],
            "Components": [
                component("2.1.5.7", "VEN_8086&DEV_99F3", &eleven),
                component("2.1.10.3", "VEN_8086&DEV_99F3&SUBSYS_*8086", &eleven),
                component("9.9.9.9", "VEN_8086&DEV_99F4", &eleven),
                component("1.0.0.1", "VEN_8086&DEV_99F3", &[]),
            ],
        }]);
        let hardware = [
            r"PCI\VEN_8086&DEV_99F3&SUBSYS_00008086&REV_04".to_owned(),
            r"PCI\VEN_8086&DEV_99F3&SUBSYS_00008086".to_owned(),
            r"PCI\VEN_8086&DEV_99F3".to_owned(),
        ];
        let (version, date, page) = latest(&list, "LAN", &hardware, true).unwrap();
        assert_eq!(
            (version.as_str(), date.as_str()),
            ("2.1.10.3", "2026-12-08")
        );
        assert!(page.unwrap().ends_with("/lan.html"));
        assert_eq!(latest(&list, "LAN", &hardware, false).unwrap().0, "1.0.0.1");
        assert_eq!(
            latest(&list, "LAN", &hardware[1..2], true).unwrap().0,
            "2.1.10.3"
        );
        assert!(latest(&list, "Wireless", &hardware, true).is_none());
        assert!(latest(&json!({}), "LAN", &hardware, true).is_none());
    }

    #[test]
    fn a_page_from_elsewhere_is_not_kept() {
        for page in [
            "https://example.com/",
            "https://www.intel.com/content/www/us/en/download/1\" x",
        ] {
            let list = json!([{
                "Url": page,
                "Components": [component("1.2", "VID_8087&PID_9932", &["windows-11-25h2-64"])],
            }]);
            let hardware = [r"USB\VID_8087&PID_9932".to_owned()];
            assert_eq!(latest(&list, "LAN", &hardware, true).unwrap().2, None);
        }
    }
}
