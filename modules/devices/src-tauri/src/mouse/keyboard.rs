//! The keys a mouse button can press: one key with its modifiers, which the mouse sends by itself.

use super::memory::Mapping;

/// Where the 26 letters are on a US keyboard, row by row.
#[cfg(any(windows, test))]
const ROWS: &[u8; 26] = b"QWERTYUIOPASDFGHJKLZXCVBNM";

/// A key of the main block, the function keys or the arrows, and nothing else.
pub fn valid(mapping: Mapping) -> bool {
    matches!(mapping, [128, 2, 0..=15, 4..=44 | 51 | 58..=69 | 72..=82])
}

/// The USB code of the key that types a letter, from its scan code. The code names a place on the
/// keyboard, which depends on the layout: A and Q are swapped in French.
#[cfg(any(windows, test))]
fn letter(upper: u8, scan: u32) -> u8 {
    let place = match scan {
        16..=25 => scan - 16,
        30..=38 => scan - 30 + 10,
        44..=50 => scan - 44 + 19,
        // M on a French keyboard.
        39 => return 51,
        _ => return upper - b'A' + 4,
    };
    ROWS[place as usize] - b'A' + 4
}

/// The codes of the letters A to Z with the keyboard in use.
#[cfg(windows)]
pub fn letters() -> Vec<u8> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VK_TO_VSC};
    (b'A'..=b'Z')
        .map(|upper| {
            letter(upper, unsafe {
                MapVirtualKeyW(upper.into(), MAPVK_VK_TO_VSC)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_single_key_with_modifiers() {
        for code in (4..=44).chain([51]).chain(58..=69).chain(72..=82) {
            assert!(valid([128, 2, 7, code]));
        }
        for bad in [
            [128, 2, 255, 4],
            [128, 2, 0, 0],
            [0, 2, 0, 5],
            [144, 2, 0, 6],
            [128, 2, 0, 222],
        ] {
            assert!(!valid(bad));
        }
    }

    #[test]
    fn letters_follow_the_layout() {
        // The same key is A in French and Q in English.
        assert_eq!(letter(b'A', 16), 20);
        assert_eq!(letter(b'Q', 16), 20);
        assert_eq!(letter(b'A', 30), 4);
        assert_eq!(letter(b'M', 39), 51);
        assert_eq!(letter(b'M', 50), 16);
        assert_eq!(letter(b'C', 0), 6);
    }
}
