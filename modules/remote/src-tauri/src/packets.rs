//! What the companion of the Mac and this PC say to each other. The image and the actions of the
//! user go through the same SSH connection as the rest.

use serde::{Deserialize, Serialize};

use crate::Result;

/// The largest image accepted, compressed.
const MOST: usize = 8 * 1024 * 1024;

pub const HELLO: u8 = b'C';
pub const PICTURE: u8 = b'I';
pub const PULSE: u8 = b'H';
/// An image that needs no other, then those that follow it.
pub const KEY: u8 = b'K';
pub const DELTA: u8 = b'V';
const PROBLEM: u8 = b'E';

fn reason(code: &[u8]) -> &'static str {
    match code {
        b"recording" => "screen-recording",
        b"accessibility" => "screen-accessibility",
        b"key" => "screen-key",
        b"locked" => "screen-locked",
        b"display" => "screen-display",
        b"busy" => "screen-busy",
        b"stopped" => "screen-stopped",
        _ => "screen",
    }
}

/// Puts back together the packets that SSH cuts or joins.
#[derive(Default)]
pub struct Packets(Vec<u8>);

impl Packets {
    pub fn receive(&mut self, bytes: &[u8]) -> Result<()> {
        // One image and what can follow it in the same message.
        if self.0.len() + bytes.len() > MOST + 256 * 1024 {
            return Err("screen");
        }
        self.0.extend_from_slice(bytes);
        Ok(())
    }

    /// The kind of the packet, followed by what it contains.
    pub fn next(&mut self) -> Result<Option<Vec<u8>>> {
        let Some((&[kind, a, b, c, d], _)) = self.0.split_first_chunk::<5>() else {
            return Ok(None);
        };
        let length = u32::from_be_bytes([a, b, c, d]) as usize;
        let expected = match kind {
            HELLO => length == 32,
            PICTURE => (1..=16384).contains(&length),
            PULSE => length == 0,
            KEY | DELTA => (5..=MOST).contains(&length),
            PROBLEM => (1..=64).contains(&length),
            _ => false,
        };
        if !expected {
            return Err("screen");
        }
        if self.0.len() < 5 + length {
            return Ok(None);
        }
        let rest = self.0.split_off(5 + length);
        let mut packet = std::mem::replace(&mut self.0, rest);
        packet.drain(1..5);
        match kind {
            PROBLEM => Err(reason(&packet[1..])),
            // Where an image starts, in the form Windows decodes.
            KEY | DELTA if packet[1..5] != [0, 0, 0, 1] => Err("screen"),
            _ => Ok(Some(packet)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Smooth,
    Sharp,
}

impl Quality {
    pub fn word(self) -> &'static str {
        match self {
            Self::Smooth => "smooth",
            Self::Sharp => "sharp",
        }
    }

    fn most_pixels(self) -> u32 {
        match self {
            Self::Smooth => 2560 * 1440,
            Self::Sharp => 3840 * 2160,
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
struct Display {
    id: u32,
    width: u32,
    height: u32,
}

/// The size of the image that comes, and the screens of the Mac.
#[derive(Debug, Deserialize, Serialize)]
pub struct Picture {
    width: u32,
    height: u32,
    display: u32,
    displays: Vec<Display>,
}

impl Picture {
    pub fn parse(bytes: &[u8], quality: Quality) -> Result<Self> {
        let picture: Self = serde_json::from_slice(bytes).map_err(|_| "screen")?;
        let side = |length: u32| (64..=4096).contains(&length) && length.is_multiple_of(2);
        let valid = side(picture.width)
            && side(picture.height)
            && picture.width * picture.height <= quality.most_pixels()
            && picture.displays.len() <= 16
            && picture
                .displays
                .iter()
                .any(|display| display.id == picture.display);
        if valid {
            Ok(picture)
        } else {
            Err("screen")
        }
    }
}

/// What the user does on the image. The places go from 0 to 1, whatever the size of the window.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "k", rename_all = "lowercase", deny_unknown_fields)]
pub enum Input {
    Move {
        x: f64,
        y: f64,
    },
    Down {
        x: f64,
        y: f64,
        b: u8,
        n: u8,
    },
    Up {
        x: f64,
        y: f64,
        b: u8,
        n: u8,
    },
    Scroll {
        x: f64,
        y: f64,
        dx: i32,
        dy: i32,
    },
    Key {
        code: u16,
        pressed: bool,
        #[serde(default)]
        again: bool,
    },
    Text {
        text: String,
    },
    Release {},
}

impl Input {
    fn valid(&self) -> bool {
        let inside = |x: &f64, y: &f64| (0.0..=1.0).contains(x) && (0.0..=1.0).contains(y);
        match self {
            Self::Move { x, y } => inside(x, y),
            Self::Down { x, y, b, n } | Self::Up { x, y, b, n } => {
                inside(x, y) && *b <= 2 && (1..=3).contains(n)
            }
            Self::Scroll { x, y, dx, dy } => {
                inside(x, y) && dx.unsigned_abs() <= 2000 && dy.unsigned_abs() <= 2000
            }
            Self::Key { code, .. } => *code < 127,
            Self::Text { text } => {
                !text.is_empty()
                    && text.encode_utf16().count() <= 64
                    && !text.chars().any(char::is_control)
            }
            Self::Release {} => true,
        }
    }

    /// One line for each.
    pub fn lines(inputs: &[Self]) -> Result<Vec<u8>> {
        if inputs.len() > 64 || !inputs.iter().all(Self::valid) {
            return Err("screen");
        }
        let mut bytes = Vec::new();
        for input in inputs {
            serde_json::to_writer(&mut bytes, input).map_err(|_| "screen")?;
            bytes.push(b'\n');
        }
        Ok(bytes)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn packet(kind: u8, body: &[u8]) -> Vec<u8> {
        let mut bytes = vec![kind];
        bytes.extend_from_slice(&(body.len() as u32).to_be_bytes());
        bytes.extend_from_slice(body);
        bytes
    }

    #[test]
    fn packets_can_come_in_pieces_or_together() {
        let all = [
            packet(HELLO, &[7; 32]),
            packet(KEY, &[0, 0, 0, 1, 103, 92]),
            packet(PULSE, &[]),
            packet(PROBLEM, b"stopped"),
        ]
        .concat();
        for size in 1..=all.len() {
            let mut packets = Packets::default();
            let mut kinds = Vec::new();
            let mut problem = None;
            for piece in all.chunks(size) {
                packets.receive(piece).unwrap();
                loop {
                    match packets.next() {
                        Ok(Some(packet)) => kinds.push((packet[0], packet.len())),
                        Ok(None) => break,
                        Err(reason) => {
                            problem = Some(reason);
                            break;
                        }
                    }
                }
            }
            assert_eq!(kinds, [(HELLO, 33), (KEY, 7), (PULSE, 1)]);
            assert_eq!(problem, Some("screen-stopped"));
        }
    }

    #[test]
    fn packets_that_make_no_sense_are_refused() {
        for (kind, length) in [
            (KEY, MOST + 1),
            (DELTA, 4),
            (HELLO, 31),
            (PICTURE, 65535),
            (PULSE, 1),
            (PROBLEM, 65),
            (b'X', 0),
        ] {
            let mut packets = Packets::default();
            packets.receive(&[kind]).unwrap();
            packets.receive(&(length as u32).to_be_bytes()).unwrap();
            assert_eq!(packets.next(), Err("screen"));
        }
        let mut packets = Packets::default();
        packets.receive(&packet(KEY, b"HTTP/1.1")).unwrap();
        assert_eq!(packets.next(), Err("screen"));
        assert!(Packets::default()
            .receive(&vec![0; 9 * 1024 * 1024])
            .is_err());
    }

    #[test]
    fn a_picture_fits_its_quality() {
        let parse = |width: u32, height: u32, display: u32, quality| {
            let text = format!(
                r#"{{"width":{width},"height":{height},"display":{display},
                "displays":[{{"id":7,"width":5120,"height":2880}}]}}"#
            );
            Picture::parse(text.as_bytes(), quality).is_ok()
        };
        assert!(parse(3840, 2160, 7, Quality::Sharp));
        assert!(!parse(3840, 2160, 7, Quality::Smooth));
        assert!(parse(1440, 2560, 7, Quality::Smooth));
        assert!(!parse(2560, 1440, 8, Quality::Smooth));
        assert!(!parse(2561, 1440, 7, Quality::Sharp));
        assert!(!parse(4098, 64, 7, Quality::Sharp));
        assert!(!parse(0, 0, 7, Quality::Sharp));
    }

    #[test]
    fn inputs_stay_on_the_image_and_on_their_line() {
        for good in [
            r#"{"k":"text","text":"Été"}"#,
            r#"{"k":"move","x":0.0,"y":1.0}"#,
            r#"{"k":"down","x":0.0,"y":1.0,"b":2,"n":3}"#,
            r#"{"k":"key","code":55,"pressed":true}"#,
            r#"{"k":"release"}"#,
        ] {
            let lines = Input::lines(&[serde_json::from_str(good).unwrap()]).unwrap();
            assert_eq!(lines.iter().filter(|byte| **byte == b'\n').count(), 1);
        }
        for bad in [
            r#"{"k":"text","text":"a\nstop"}"#,
            r#"{"k":"move","x":1.2,"y":1.0}"#,
            r#"{"k":"down","x":0,"y":0,"b":3,"n":1}"#,
            r#"{"k":"key","code":128,"pressed":true}"#,
            r#"{"k":"scroll","x":0,"y":0,"dx":0,"dy":-2147483648}"#,
        ] {
            let input: Input = serde_json::from_str(bad).unwrap();
            assert!(Input::lines(&[input]).is_err(), "{bad}");
        }
        assert!(serde_json::from_str::<Input>(r#"{"k":"release","s":1}"#).is_err());
        let many: Vec<_> = (0..65).map(|_| Input::Release {}).collect();
        assert!(Input::lines(&many).is_err());
    }
}
