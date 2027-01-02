use std::cell::Cell;

use super::*;

fn device(class: &str, name: &str, id: &str, provider: &str, version: &str) -> Device {
    Device {
        id: format!("{id}\\1"),
        name: name.into(),
        class: class.into(),
        hardware: vec![id.into()],
        provider: provider.into(),
        version: version.into(),
        ..Default::default()
    }
}

fn pc(devices: &[Device]) -> Pc<'_> {
    Pc {
        devices,
        processor: "AMD Ryzen 9 9999X 16-Core Processor".into(),
        maker: Some("asus"),
        model: "PRIME B999E-A".into(),
        eleven: true,
        adrenalin: String::new(),
        chipset: String::new(),
    }
}

const LIST: &str = r#"{"Result":{"Obj":[{"Name":"LAN","Files":[
    {"Id":"1@DRV_LAN_Realtek_8125_W11_64_V1.zip","Version":"1125.30.1.2","IsRelease":"1",
     "Title":"Realtek RTL8125 LAN driver for Windows 11 64-bit.","ReleaseDate":"2026/12/18"}]}]}}"#;

#[test]
fn each_component_has_its_line() {
    let devices = [
        device(
            "Net",
            "Realtek Gaming 2.5GbE",
            r"PCI\VEN_10EC&DEV_8125",
            "Realtek",
            "1125.20.1.2",
        ),
        device(
            "Net",
            "Realtek Gaming 2.5GbE",
            r"PCI\VEN_10EC&DEV_8125",
            "Realtek",
            "1125.20.1.2",
        ),
        device("Net", "Wintun", r"ROOT\NET", "Example", "1.0"),
        device(
            "MEDIA",
            "USB Audio Device",
            r"USB\VID_9999",
            "Microsoft",
            "10.0.1.1",
        ),
        device(
            "MEDIA",
            "Studio interface",
            r"USB\VID_9998",
            "Example",
            "2.0.1",
        ),
        device(
            "MEDIA",
            "AMD High Definition Audio",
            r"HDAUDIO\FUNC_01&VEN_1002",
            "AMD",
            "10.0",
        ),
        device("System", "Bridge", r"PCI\VEN_1022&DEV_1", "AMD", "1.0"),
    ];
    let asked = Cell::new(0);
    let fetch = |address: &str, _: usize| {
        asked.set(asked.get() + 1);
        address
            .contains("asus.com")
            .then(|| LIST.as_bytes().to_vec())
    };
    let lines = search(&pc(&devices), &Sites::new(&fetch));
    let shown: Vec<_> = lines
        .iter()
        .map(|line| (line.name.as_str(), line.standing, line.to.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("AMD B999E", Standing::Silent, ""),
            ("Realtek Gaming 2.5GbE", Standing::Newer, "1125.30.1.2"),
            ("Studio interface", Standing::Windows, ""),
        ]
    );
    assert_eq!(asked.get(), 2, "each address is only read once");
    let page = lines[1].page.as_ref().unwrap();
    assert_eq!(
        page.address("fr"),
        "https://www.asus.com/fr/supportonly/prime%20b999e-a/helpdesk_download/"
    );
}

#[test]
fn another_maker_is_only_a_place_to_look() {
    let devices = [
        device(
            "Net",
            "Realtek Gaming 2.5GbE",
            r"PCI\VEN_10EC&DEV_8125",
            "Realtek",
            "1125.20.1.2",
        ),
        device(
            "Net",
            "Realtek USB GbE",
            r"USB\VID_0BDA&PID_8153",
            "Realtek",
            "1153.1.2.3",
        ),
    ];
    let pc = Pc {
        maker: Some("msi"),
        processor: String::new(),
        ..pc(&devices)
    };
    let lines = search(&pc, &Sites::new(&|_, _| panic!("nobody is asked")));
    assert_eq!(lines[0].standing, Standing::Look);
    assert_eq!(lines[0].site, Some("msi"));
    assert!(lines[0].page.is_some());
    assert_eq!(lines[1].standing, Standing::Windows);
    assert!(lines[1].page.is_none());
}

#[test]
fn a_driver_of_windows_is_not_compared() {
    let devices = [device(
        "Net",
        "Realtek Gaming 2.5GbE",
        r"PCI\VEN_10EC&DEV_8125",
        "Microsoft",
        "10.1.1.1",
    )];
    let fetch = |_: &str, _: usize| Some(LIST.as_bytes().to_vec());
    let lines = search(&pc(&devices), &Sites::new(&fetch));
    assert_eq!(lines[0].standing, Standing::Latest);
}

#[test]
fn a_chipset_is_read_in_the_name_of_the_board() {
    for (word, model) in [
        ("B850", Some("B850")),
        ("B650M", Some("B650")),
        ("X870E", Some("X870E")),
        ("A62", None),
        ("B8501", None),
        ("TUF", None),
    ] {
        assert_eq!(chipset_model(word, b"ABX").as_deref(), model, "{word}");
    }
}

#[test]
fn a_capture_card_is_not_taken_for_sound() {
    let card = |kind: &str| Device {
        compatible: vec![
            format!(r"PCI\VEN_9997&CC_{kind}00"),
            format!(r"PCI\CC_{kind}"),
        ],
        ..device("MEDIA", "Card", r"PCI\VEN_9997&DEV_1", "Example", "1.0")
    };
    let devices = [
        card("0400"),
        card("0480"),
        card("0401"),
        card("0403"),
        card(""),
    ];
    let fetch = |_: &str, _: usize| None;
    for (device, part) in devices.iter().zip([
        Part::Video,
        Part::Video,
        Part::Sound,
        Part::Sound,
        Part::Sound,
    ]) {
        let lines = search(&pc(std::slice::from_ref(device)), &Sites::new(&fetch));
        assert!(lines
            .iter()
            .any(|line| line.name == "Card" && line.part == part));
    }
}
