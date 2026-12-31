//! Memory modules, as the firmware describes them in its SMBIOS table.

use crate::hardware::{clean, Module};

const MEMORY_DEVICE: u8 = 17;
const END: u8 = 127;
/// Some firmware lists its own chip among the modules.
const FLASH: u8 = 9;

/// The modules in place and how many slots there are. `raw` is what Windows returns: a header of
/// eight bytes, then the structures.
pub fn memory(raw: &[u8]) -> (Vec<Module>, usize) {
    let mut modules = Vec::new();
    let mut slots = 0;
    let length = raw.get(4..8).map_or(0, |bytes| {
        u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize
    });
    let mut rest = raw.get(8..).unwrap_or_default();
    rest = &rest[..rest.len().min(length)];
    while let Some(&[kind, size]) = rest.first_chunk::<2>() {
        let size = usize::from(size);
        if size < 4 || size > rest.len() || kind == END {
            break;
        }
        let (fields, strings) = rest.split_at(size);
        // Two zeros end the strings that follow each structure.
        let Some(end) = strings.windows(2).position(|pair| pair == [0, 0]) else {
            break;
        };
        if kind == MEMORY_DEVICE && fields.get(0x12) != Some(&FLASH) {
            slots += 1;
            modules.extend(module(fields, &strings[..end]));
        }
        rest = &strings[end + 2..];
    }
    (modules, slots)
}

fn module(fields: &[u8], strings: &[u8]) -> Option<Module> {
    let word = |at: usize| {
        fields
            .get(at..at + 2)
            .map_or(0, |bytes| u16::from_le_bytes([bytes[0], bytes[1]]))
    };
    let double = |at: usize| u32::from(word(at)) | u32::from(word(at + 2)) << 16;
    let text = |at: usize| {
        let number = usize::from(*fields.get(at).unwrap_or(&0));
        let found = number
            .checked_sub(1)
            .and_then(|index| strings.split(|&byte| byte == 0).nth(index));
        clean(&String::from_utf8_lossy(found.unwrap_or_default()))
    };
    let size = match word(0x0C) {
        0 | 0xFFFF => return None,
        0x7FFF => u64::from(double(0x1C) & 0x7FFF_FFFF) << 20,
        kilobytes if kilobytes & 0x8000 != 0 => u64::from(kilobytes & 0x7FFF) << 10,
        megabytes => u64::from(megabytes) << 20,
    };
    let kind = match fields.get(0x12) {
        Some(18) => "DDR",
        Some(19) => "DDR2",
        Some(24) => "DDR3",
        Some(26) => "DDR4",
        Some(27) => "LPDDR",
        Some(28) => "LPDDR2",
        Some(29) => "LPDDR3",
        Some(30) => "LPDDR4",
        Some(34) => "DDR5",
        Some(35) => "LPDDR5",
        _ => "",
    };
    let speed = match word(0x20) {
        0 | 0xFFFF => word(0x15),
        configured => configured,
    };
    let maker = text(0x17);
    Some(Module {
        size,
        kind,
        speed: if speed == 0xFFFF { 0 } else { speed.into() },
        // Some firmware gives the number of the maker instead of its name.
        maker: if maker.bytes().all(|c| c.is_ascii_hexdigit()) {
            String::new()
        } else {
            maker
        },
        part: text(0x1A),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(size: u16, extended: u32, strings: &[&str]) -> Vec<u8> {
        let mut fields = vec![0; 0x22];
        fields[0] = MEMORY_DEVICE;
        fields[1] = 0x22;
        fields[0x0C..0x0E].copy_from_slice(&size.to_le_bytes());
        fields[0x12] = 34;
        fields[0x15..0x17].copy_from_slice(&5600u16.to_le_bytes());
        fields[0x17] = 1;
        fields[0x18] = 2;
        fields[0x1A] = 3;
        fields[0x1C..0x20].copy_from_slice(&extended.to_le_bytes());
        fields[0x20..0x22].copy_from_slice(&6000u16.to_le_bytes());
        for string in strings {
            fields.extend(string.as_bytes());
            fields.push(0);
        }
        if strings.is_empty() {
            fields.push(0);
        }
        fields.push(0);
        fields
    }

    fn table(structures: &[Vec<u8>]) -> Vec<u8> {
        let body = structures.concat();
        let mut raw = vec![0, 3, 2, 0];
        raw.extend((body.len() as u32).to_le_bytes());
        raw.extend(body);
        raw
    }

    #[test]
    fn modules_are_read_without_their_serial_number() {
        let raw = table(&[
            vec![0, 4, 0, 0, b'B', 0, 0],
            device(0x4000, 0, &["G Skill", "SERIAL", "F5-6000 "]),
            device(0, 0, &[]),
            device(0x7FFF, 0x0000_8000, &["04CD", "SERIAL", "Unknown"]),
            vec![END, 4, 0, 0, 0, 0],
        ]);
        let (modules, slots) = memory(&raw);
        assert_eq!(slots, 3);
        assert_eq!(
            modules[0],
            Module {
                size: 16 << 30,
                kind: "DDR5",
                speed: 6000,
                maker: "G Skill".into(),
                part: "F5-6000".into()
            }
        );
        assert_eq!(modules[1].size, 32 << 30);
        assert_eq!(
            (modules[1].maker.as_str(), modules[1].part.as_str()),
            ("", "")
        );
        assert!(!format!("{modules:?}").contains("SERIAL"));
    }

    #[test]
    fn a_damaged_table_is_read_as_far_as_it_makes_sense() {
        let whole = table(&[
            device(0x2000, 0, &["A", "B", "C"]),
            device(0x2000, 0, &["A"]),
        ]);
        for length in 0..whole.len() {
            assert!(memory(&whole[..length]).0.len() <= 2);
        }
        assert_eq!(memory(&[0, 0, 0, 0, 255, 255, 255, 255, 17, 2, 0, 0]).1, 0);
    }
}
