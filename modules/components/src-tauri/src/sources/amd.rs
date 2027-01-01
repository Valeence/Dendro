//! The drivers of AMD, read from the page it has for each product.

use super::{compare, Answer, Page, Published, Sites};
use crate::policy::version;

const SITE: &str = "https://www.amd.com";
const INDEX: &str = "https://www.amd.com/en/support/download/drivers.html";
const PRODUCTS: &str = "/en/support/downloads/drivers.html/";
const LARGEST: usize = 8 * 1024 * 1024;

/// For a graphics card, or for the graphics inside the processor.
pub fn graphics(card: &str, processor: &str, installed: &str, sites: &Sites) -> Answer {
    let index = sites.read(INDEX, LARGEST)?;
    let index = String::from_utf8_lossy(&index);
    let name = slug(&card.replace("(TM)", " "));
    let short = name.strip_prefix("amd-").unwrap_or(&name);
    let path = if is_integrated(short) {
        product(&index, "processors/", &[&slug(processor)])
    } else {
        product(&index, "graphics/", &[&format!("amd-{short}"), short])
    };
    read(path, "Adrenalin Edition", installed, sites)
}

/// `model` is such as `B850` or `X870E`.
pub fn chipset(model: &str, installed: &str, sites: &Sites) -> Answer {
    let index = sites.read(INDEX, LARGEST)?;
    let index = String::from_utf8_lossy(&index);
    let model = model.to_ascii_lowercase();
    let exact = |model: &str| {
        product(&index, "chipsets/", &[model])
            .filter(|path| path.ends_with(&format!("/{model}.html")))
    };
    let path = exact(&model).or_else(|| exact(model.trim_end_matches('e')));
    read(path, "Chipset Drivers", installed, sites)
}

fn read(path: Option<&str>, program: &str, installed: &str, sites: &Sites) -> Answer {
    let Some(path) = path else {
        return Ok(None);
    };
    let english = format!("{SITE}{path}");
    let page = sites.read(&english, LARGEST)?;
    let found = release(&String::from_utf8_lossy(&page), program);
    Ok(found.map(|(version, date)| Published {
        standing: compare(&version, installed),
        version,
        date,
        page: Page {
            french: english.replacen("/en/", "/fr/", 1),
            english,
        },
    }))
}

/// `AMD Radeon RX 9990 XT` becomes `amd-radeon-rx-9990-xt`, as in the addresses of AMD.
fn slug(name: &str) -> String {
    super::words(name)
        .map(|word| word.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("-")
}

/// `Radeon Graphics`, `Radeon 780M Graphics` and `Radeon RX Vega 8 Graphics` are not cards.
fn is_integrated(slug: &str) -> bool {
    let words: Vec<_> = slug.split('-').collect();
    let mobile = |word: &str| {
        word.strip_suffix('m')
            .is_some_and(|number| number.len() == 3 && number.bytes().all(|c| c.is_ascii_digit()))
    };
    match words[..] {
        ["radeon", "graphics"] => true,
        ["radeon", model] | ["radeon", model, "graphics"] => mobile(model),
        ["radeon", "vega", _, "graphics"] | ["radeon", "rx", "vega", _, "graphics"] => true,
        _ => false,
    }
}

/// The address of the product whose name is the start of one of these, the longest one.
fn product<'a>(index: &'a str, family: &str, names: &[&str]) -> Option<&'a str> {
    let pages = index.match_indices(PRODUCTS).filter_map(|(at, _)| {
        let rest = &index[at..];
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || "/.-_".contains(c)))?;
        let path = &rest[..end];
        let inside = path[PRODUCTS.len()..].strip_prefix(family)?;
        let name = inside.strip_suffix(".html")?.rsplit('/').next()?;
        let fits = names.iter().any(|one| {
            one.strip_prefix(name)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('-'))
        });
        // A family is not a product: a real one has a number.
        let real = name.bytes().any(|c| c.is_ascii_digit()) && !path.contains("..");
        (fits && real).then_some((name.len(), path))
    });
    pages
        .max_by_key(|(length, _)| *length)
        .map(|(_, path)| path)
}

/// The version and the date of a program, in the page of a product.
fn release(page: &str, program: &str) -> Option<(String, String)> {
    let releases: Vec<_> = page
        .split("<article")
        .skip(1)
        .filter(|article| {
            between(article, "<h4>", "</h4>").is_some_and(|name| name.contains(program))
        })
        .filter_map(|article| {
            let value = |title: &str| {
                let (_, rest) = article.split_once(title)?;
                // Empty for the program that finds the driver by itself.
                between(rest.split("<strong>").next()?, "<p>", "</p>")
            };
            let revision = value("Revision Number</strong>")?;
            let number = revision
                .split_whitespace()
                .find(|word| version(word).is_some())?;
            let date = value("Release Date</strong>").unwrap_or_default();
            Some((
                revision.contains("Recommended"),
                (number.to_owned(), day(date)),
            ))
        })
        .collect();
    let recommended = releases.iter().find(|(recommended, _)| *recommended);
    recommended
        .or(releases.first())
        .map(|(_, found)| found.clone())
}

fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(open)?;
    Some(rest.split_once(close)?.0.trim())
}

/// Already written like the others, unless AMD changes its mind.
fn day(text: &str) -> String {
    crate::bios::date(&text.replace('-', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_of_a_product_is_the_closest_one() {
        let index = [
            "graphics/radeon-rx.html",
            "graphics/radeon-rx/amd-radeon-rx-9990.html",
            "graphics/radeon-rx/amd-radeon-rx-9990-xt.html",
            "graphics/radeon-rx/radeon-rx-990.html",
            "processors/ryzen/amd-ryzen-9-9999x.html",
        ]
        .map(|path| format!("&#34;{SITE}{PRODUCTS}{path}&#34;"))
        .join(",");
        let card = |name: &str| {
            let name = slug(name);
            let short = name.strip_prefix("amd-").unwrap_or(&name).to_owned();
            product(&index, "graphics/", &[&format!("amd-{short}"), &short])
                .map(|path| path.rsplit('/').next().unwrap())
        };
        assert_eq!(
            card("AMD Radeon RX 9990 XT"),
            Some("amd-radeon-rx-9990-xt.html")
        );
        assert_eq!(card("AMD Radeon RX 9990"), Some("amd-radeon-rx-9990.html"));
        assert_eq!(card("Radeon RX 990 Series"), Some("radeon-rx-990.html"));
        assert_eq!(card("AMD Radeon RX 9980"), None);
        let processor = slug("AMD Ryzen 9 9999X 16-Core Processor");
        assert!(product(&index, "processors/", &[&processor]).is_some());
    }

    #[test]
    fn graphics_inside_a_processor_are_told_from_cards() {
        for name in [
            "AMD Radeon(TM) Graphics",
            "AMD Radeon 780M Graphics",
            "Radeon RX Vega 8 Graphics",
        ] {
            let name = slug(&name.replace("(TM)", " "));
            assert!(
                is_integrated(name.strip_prefix("amd-").unwrap_or(&name)),
                "{name}"
            );
        }
        for name in ["Radeon RX 9990 XT", "Radeon RX Vega", "Radeon HD 5450"] {
            assert!(!is_integrated(&slug(name)), "{name}");
        }
    }

    #[test]
    fn the_recommended_version_is_read() {
        let article = |title: &str, revision: &str| {
            format!(
                "<article class=\"x\"><h4>{title}</h4><strong>Revision Number</strong> {revision} \
                 <strong>File Size</strong> <p>9 MB</p> <strong>Release Date</strong> <p> 2026-12-16 </p></article>"
            )
        };
        let page = [
            article("Auto-Detect and Install", ""),
            article(
                "AMD Software: Adrenalin Edition",
                "<p>Adrenalin 99.2.1 (Optional)</p>",
            ),
            article(
                "AMD Software: Adrenalin Edition",
                "<p>Adrenalin 99.1.1 WHQL (Recommended)</p>",
            ),
            article("AMD Chipset Drivers", "<p>9.11.26.148</p>"),
        ]
        .concat();
        let found = |program| release(&page, program);
        let day = "2026-12-16".to_owned();
        assert_eq!(
            found("Adrenalin Edition"),
            Some(("99.1.1".into(), day.clone()))
        );
        assert_eq!(found("Chipset Drivers"), Some(("9.11.26.148".into(), day)));
        assert_eq!(found("Auto-Detect"), None);
    }
}
