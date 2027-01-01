//! The drivers of GeForce cards. NVIDIA first gives the number of each card, then the latest
//! driver of the one that is asked.

use serde_json::Value;

use super::{compare, Answer, Page, Published, Sites};
use crate::policy::version;

const CARDS: &str = "https://www.nvidia.com/Download/API/lookupValueSearch.aspx?TypeID=3";
const DRIVER: &str = "https://gfwsl.geforce.com/services_toolkit/services/com/nvidia/services/AjaxDriverService.php?func=DriverManualLookup&languageCode=1033&numberOfResults=1&beta=0&isWHQL=1&dch=1";
const LARGEST: usize = 4 * 1024 * 1024;

/// Windows calls `32.0.16.2147` what NVIDIA calls `621.47`.
pub fn own_version(windows: &str) -> String {
    match version(windows) {
        Some([_, 0, branch @ 15..=19, build @ 0..=9999]) => {
            let number = (branch - 10) * 10_000 + build;
            format!("{}.{:02}", number / 100, number % 100)
        }
        _ => String::new(),
    }
}

pub fn search(card: &str, installed: &str, eleven: bool, sites: &Sites) -> Answer {
    let cards = sites.read(CARDS, LARGEST)?;
    let cards = String::from_utf8_lossy(&cards);
    let Some((number, twice)) = number(&cards, card) else {
        return Ok(None);
    };
    let system = if eleven { 135 } else { 57 };
    let answer = sites.read(&format!("{DRIVER}&pfid={number}&osID={system}"), LARGEST)?;
    Ok(driver(&answer, card).map(|(version, date, id)| Published {
        standing: compare(&version, installed),
        version,
        date,
        // The same name can be two cards, whose drivers are the same but not their pages.
        page: if twice {
            Page::of("nvidia").unwrap()
        } else {
            let page = |place| format!("https://www.nvidia.com/{place}/drivers/details/{id}/");
            Page {
                french: page("fr-fr"),
                english: page("en-us"),
            }
        },
    }))
}

/// A card is written with or without `NVIDIA`, and sometimes with its memory.
fn is_same(listed: &str, card: &str) -> bool {
    let plain = |name: &str| {
        let name = name.trim().to_ascii_uppercase();
        name.strip_prefix("NVIDIA ").unwrap_or(&name).to_owned()
    };
    let (listed, card) = (plain(listed), plain(card));
    let size = card
        .rsplit_once(' ')
        .filter(|(_, last)| last.strip_suffix("GB").is_some_and(is_digits));
    listed == card || size.is_some_and(|(short, _)| listed == short)
}

fn is_digits(text: &str) -> bool {
    !text.is_empty() && text.len() <= 9 && text.bytes().all(|c| c.is_ascii_digit())
}

/// The number of the card, and whether another one has the same name.
fn number<'a>(cards: &'a str, card: &str) -> Option<(&'a str, bool)> {
    let field = |entry: &'a str, open: &str, close: &str| {
        let (_, rest) = entry.split_once(open)?;
        Some(rest.split_once(close)?.0.trim())
    };
    let mut numbers = cards.split("<LookupValue ").skip(1).filter_map(|entry| {
        let name = field(entry, "<Name>", "</Name>")?;
        let value = field(entry, "<Value>", "</Value>")?;
        (is_same(name, card) && is_digits(value)).then_some(value)
    });
    let first = numbers.next()?;
    Some((first, numbers.any(|other| other != first)))
}

/// Its version, its date and the number of its page.
fn driver(answer: &[u8], card: &str) -> Option<(String, String, String)> {
    let answer: Value = serde_json::from_slice(answer).ok()?;
    let driver = &answer["IDS"][0]["downloadInfo"];
    let text = |value: &Value| value.as_str().unwrap_or_default().replace("%20", " ");
    let lists_card = driver["series"].as_array()?.iter().any(|series| {
        let products = series["products"].as_array();
        products.is_some_and(|products| {
            products
                .iter()
                .any(|product| is_same(&text(&product["productName"]), card))
        })
    });
    let stable = driver["IsBeta"] == "0" && driver["IsActive"] == "1";
    // For a card it does not know, NVIDIA answers with the driver of another kind.
    if !lists_card || !stable || !text(&driver["Name"]).contains("GeForce") {
        return None;
    }
    let number = text(&driver["Version"]);
    let page = text(&driver["DetailsURL"]);
    let id = page.trim_end_matches('/').rsplit('/').next()?;
    (version(&number).is_some() && is_digits(id))
        .then(|| (number, date(&text(&driver["ReleaseDateTime"])), id.into()))
}

/// `Tue Dec 01, 2026` becomes `2026-12-01`.
fn date(text: &str) -> String {
    let months = "JanFebMarAprMayJunJulAugSepOctNovDec";
    let parts: Vec<_> = text.split_whitespace().collect();
    if let [_, month, day, year] = parts[..] {
        let day = day.trim_end_matches(',');
        let month = months
            .find(month)
            .filter(|at| month.len() == 3 && at % 3 == 0);
        if let Some(at) = month.filter(|_| is_digits(day) && is_digits(year)) {
            return format!("{year}-{:02}-{day:0>2}", at / 3 + 1);
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_version_of_windows_becomes_the_one_of_nvidia() {
        assert_eq!(own_version("32.0.16.2147"), "621.47");
        assert_eq!(own_version("32.0.15.6603"), "566.03");
        for other in ["10.0.26100.1", "", "31.0.101.5186"] {
            assert_eq!(own_version(other), "", "{other}");
        }
    }

    #[test]
    fn a_card_is_found_by_its_whole_name() {
        let cards = r#"<LookupValue ParentID="1"><Name>GeForce RTX 9910</Name><Value>11</Value></LookupValue>
            <LookupValue ParentID="2" ><Name>NVIDIA GeForce RTX 9910 Ti</Name> <Value>12</Value></LookupValue>
            <LookupValue ParentID="3"><Name>GeForce GTX 9650</Name><Value>13</Value></LookupValue>
            <LookupValue ParentID="4"><Name>GeForce GTX 9650</Name><Value>14</Value></LookupValue>"#;
        assert_eq!(
            number(cards, "NVIDIA GeForce RTX 9910"),
            Some(("11", false))
        );
        assert_eq!(
            number(cards, "NVIDIA GeForce RTX 9910 Ti"),
            Some(("12", false))
        );
        assert_eq!(number(cards, "GeForce RTX 9910 16GB"), Some(("11", false)));
        assert_eq!(number(cards, "NVIDIA GeForce GTX 9650"), Some(("13", true)));
        assert_eq!(number(cards, "NVIDIA GeForce RTX 9910 SUPER"), None);
        assert_eq!(number("<html>", "NVIDIA GeForce RTX 9910"), None);
    }

    #[test]
    fn a_date_is_written_like_the_others() {
        assert_eq!(date("Tue Dec 01, 2026"), "2026-12-01");
        assert_eq!(date("Mon Jan 5, 2026"), "2026-01-05");
        assert_eq!(date("Mon anF 5, 2026"), "");
        assert_eq!(date("2026-01-05"), "");
    }
}
