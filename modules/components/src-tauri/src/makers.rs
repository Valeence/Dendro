//! Official support pages. The page of the module only ever names one of them; the addresses are
//! all here.

pub struct Maker {
    pub id: &'static str,
    /// How firmware writes the maker of a motherboard or of a whole PC, in capitals.
    names: &'static [&'static str],
    french: &'static str,
    english: &'static str,
}

impl Maker {
    pub fn page(&self, language: &str) -> &'static str {
        if language == "fr" {
            self.french
        } else {
            self.english
        }
    }
}

const MAKERS: &[Maker] = &[
    Maker {
        id: "nvidia",
        names: &[],
        french: "https://www.nvidia.com/fr-fr/drivers/",
        english: "https://www.nvidia.com/en-us/drivers/",
    },
    Maker {
        id: "amd",
        names: &[],
        french: "https://www.amd.com/fr/support/download/drivers.html",
        english: "https://www.amd.com/en/support/download/drivers.html",
    },
    Maker {
        id: "intel",
        names: &["INTEL", "INTEL CORPORATION"],
        french: "https://www.intel.fr/content/www/fr/fr/download-center/home.html",
        english: "https://www.intel.com/content/www/us/en/download-center/home.html",
    },
    Maker {
        id: "asus",
        names: &["ASUS", "ASUSTEK COMPUTER INC", "ASUSTEK COMPUTER INC."],
        french: "https://www.asus.com/fr/support/download-center/",
        english: "https://www.asus.com/support/download-center/",
    },
    Maker {
        id: "gigabyte",
        names: &[
            "GIGABYTE",
            "GIGABYTE TECHNOLOGY CO., LTD",
            "GIGABYTE TECHNOLOGY CO., LTD.",
        ],
        french: "https://www.gigabyte.com/fr/Support",
        english: "https://www.gigabyte.com/Support",
    },
    Maker {
        id: "msi",
        names: &[
            "MSI",
            "MICRO-STAR INTERNATIONAL CO., LTD",
            "MICRO-STAR INTERNATIONAL CO., LTD.",
        ],
        french: "https://fr.msi.com/support/download",
        english: "https://www.msi.com/support/download",
    },
    Maker {
        id: "asrock",
        names: &["ASROCK", "ASROCK INC."],
        french: "https://www.asrock.com/support/index.fr.asp",
        english: "https://www.asrock.com/support/index.asp",
    },
    Maker {
        id: "dell",
        names: &["DELL", "DELL INC", "DELL INC."],
        french: "https://www.dell.com/support/home/fr-fr",
        english: "https://www.dell.com/support/home/en-us",
    },
    Maker {
        id: "hp",
        names: &["HP", "HP INC.", "HEWLETT-PACKARD"],
        french: "https://support.hp.com/fr-fr/drivers",
        english: "https://support.hp.com/us-en/drivers",
    },
    Maker {
        id: "lenovo",
        names: &["LENOVO"],
        french: "https://pcsupport.lenovo.com/fr/fr",
        english: "https://pcsupport.lenovo.com/us/en",
    },
    Maker {
        id: "acer",
        names: &["ACER", "ACER INC.", "ACER INCORPORATED"],
        french: "https://www.acer.com/fr-fr/support/drivers-and-manuals",
        english: "https://www.acer.com/us-en/support/drivers-and-manuals",
    },
    Maker {
        id: "microsoft",
        names: &["MICROSOFT CORPORATION"],
        french: "https://support.microsoft.com/fr-fr/surface/drivers-firmware/download-drivers-and-firmware-for-surface",
        english: "https://support.microsoft.com/en-us/surface/drivers-firmware/download-drivers-and-firmware-for-surface",
    },
    Maker {
        id: "huawei",
        names: &["HUAWEI", "HUAWEI TECHNOLOGIES CO., LTD."],
        french: "https://consumer.huawei.com/fr/support/",
        english: "https://consumer.huawei.com/en/support/",
    },
    Maker {
        id: "dynabook",
        names: &["DYNABOOK", "DYNABOOK INC.", "TOSHIBA", "TOSHIBA CORPORATION"],
        french: "https://support.dynabook.com/drivers",
        english: "https://support.dynabook.com/drivers",
    },
    Maker {
        id: "lg",
        names: &["LG ELECTRONICS", "LG ELECTRONICS INC", "LG ELECTRONICS INC."],
        french: "https://www.lg.com/fr/support/",
        english: "https://www.lg.com/us/support",
    },
    Maker {
        id: "razer",
        names: &["RAZER", "RAZER INC.", "RAZER USA LTD."],
        french: "https://mysupport.razer.com/",
        english: "https://mysupport.razer.com/",
    },
];

pub fn by_id(id: &str) -> Option<&'static Maker> {
    MAKERS.iter().find(|maker| maker.id == id)
}

/// Whole names only: a maker is never guessed from a part of its name.
pub fn of_board(name: &str) -> Option<&'static Maker> {
    let name = name.trim().to_ascii_uppercase();
    MAKERS
        .iter()
        .find(|maker| maker.names.contains(&name.as_str()))
}

/// From the vendor in the hardware identifiers of the card, such as `PCI\VEN_10DE&DEV_2C02`.
pub fn of_graphics(hardware: &[String]) -> Option<&'static Maker> {
    let id = hardware.first()?.to_ascii_uppercase();
    by_id(match id.strip_prefix(r"PCI\VEN_")?.get(..5)? {
        "10DE&" => "nvidia",
        "1002&" => "amd",
        "8086&" => "intel",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOSTS: &[&str] = &[
        "www.nvidia.com",
        "www.amd.com",
        "www.intel.fr",
        "www.intel.com",
        "www.asus.com",
        "www.gigabyte.com",
        "fr.msi.com",
        "www.msi.com",
        "www.asrock.com",
        "www.dell.com",
        "support.hp.com",
        "pcsupport.lenovo.com",
        "www.acer.com",
        "support.microsoft.com",
        "consumer.huawei.com",
        "support.dynabook.com",
        "www.lg.com",
        "mysupport.razer.com",
    ];

    #[test]
    fn only_known_hosts_are_opened_and_over_https() {
        for maker in MAKERS {
            for language in ["fr", "en"] {
                let page = maker.page(language);
                let host = page.strip_prefix("https://").unwrap().split('/').next();
                assert!(HOSTS.contains(&host.unwrap()), "{page}");
                assert!(page.bytes().all(|c| c.is_ascii_graphic()), "{page}");
            }
            assert_eq!(MAKERS.iter().filter(|one| one.id == maker.id).count(), 1);
        }
        assert!(by_id("https://example.com").is_none());
    }

    #[test]
    fn a_maker_is_recognised_by_its_whole_identity() {
        let id = |maker: Option<&Maker>| maker.map(|maker| maker.id);
        assert_eq!(id(of_board(" ASUSTeK COMPUTER INC. ")), Some("asus"));
        assert_eq!(
            id(of_board("Micro-Star International Co., Ltd.")),
            Some("msi")
        );
        assert_eq!(id(of_board("Asus lookalike")), None);
        assert_eq!(id(of_board("")), None);
        let graphics = |hardware: &str| id(of_graphics(&[hardware.into()]));
        assert_eq!(graphics(r"PCI\VEN_10DE&DEV_2C02&SUBSYS_1"), Some("nvidia"));
        assert_eq!(graphics(r"pci\ven_1002&dev_1"), Some("amd"));
        assert_eq!(graphics(r"PCI\VEN_1234&DEV_1"), None);
        assert_eq!(graphics(r"ROOT\DISPLAY"), None);
    }
}
