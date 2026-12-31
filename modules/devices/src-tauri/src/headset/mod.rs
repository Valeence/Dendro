//! The base of the ASTRO A50 X, which has a protocol of its own. Everything is read from and sent to
//! the base: it answers even while the headset is off.

#[cfg(test)]
pub mod tests;

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    bus::Bus,
    problem::{Problem, Result},
};

const BATTERY: u8 = 6;
const VOLUME: u8 = 8;
const SIDE: u8 = 9;
const MIX: u8 = 10;
const STREAM: u8 = 12;
const EQ: u8 = 13;
const LED: u8 = 15;
const GATE: u8 = 20;

const TIMEOUT: Duration = Duration::from_millis(330);
const GATES: [u8; 4] = [0, 1, 2, 4];

/// The two equalisers.
const MIC: usize = 0;
const HEAD: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Band {
    pub hz: u16,
    /// 32 is a Q of 1.
    pub q: u16,
    /// In steps of 0.05 dB.
    pub gain: i16,
}

pub type Curve = [Band; 10];

fn valid_curve(curve: &Curve) -> bool {
    curve.iter().all(|band| {
        (20..=20000).contains(&band.hz)
            && (1..=255).contains(&band.q)
            && (-120..=120).contains(&band.gain)
    })
}

/// One of the sounds the base sends to its stream port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    /// From 0 to 32.
    pub level: u8,
    pub mute: bool,
}

/// The port itself, then the microphone, the game, Bluetooth and the voices.
pub type Mixer = [Channel; 5];

/// Every setting. `None` is one the base did not give, and which is left alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tune {
    /// From 0 to 21, as the wheel of the headset.
    pub volume: Option<u8>,
    /// How much of our own voice we hear, from 0 to 6.
    pub side: Option<u8>,
    /// The light of the base, in percent.
    pub light: Option<u8>,
    /// The noise gate: off, night, home and tournament are 0, 1, 2 and 4.
    pub gate: Option<u8>,
    /// Microphone, then headset.
    pub eq: [Option<Curve>; 2],
    pub mixer: Option<Mixer>,
}

impl Tune {
    pub fn plausible(&self) -> bool {
        self.volume.is_none_or(|v| v <= 21)
            && self.side.is_none_or(|v| v <= 6)
            && self.light.is_none_or(|v| v <= 100)
            && self.gate.is_none_or(|v| GATES.contains(&v))
            && self.eq.iter().flatten().all(valid_curve)
            && self
                .mixer
                .is_none_or(|mixer| mixer.iter().all(|channel| channel.level <= 32))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub battery: Option<u8>,
    /// Whether the headset rests on its base.
    pub docked: bool,
    /// Between the game and the voices, from 0 to 12. It is set on the headset.
    pub mix: Option<u8>,
    pub tune: Tune,
}

// --- Packets ---

fn packet(op: u8, sub: u8, data: &[u8]) -> Result<[u8; 64]> {
    if data.len() > 58 {
        return Err(Problem::Invalid);
    }
    let mut frame = [0; 64];
    frame[..6].copy_from_slice(&[2, 12, data.len() as u8 + 3, 0, op, sub]);
    frame[6..6 + data.len()].copy_from_slice(data);
    Ok(frame)
}

fn response(bytes: &[u8], op: u8, sub: u8) -> Option<&[u8]> {
    if bytes.len() < 6 || bytes[..2] != [2, 12] || bytes[2] < 3 || bytes[3..6] != [0, op, sub] {
        return None;
    }
    bytes.get(6..3 + usize::from(bytes[2]))
}

fn parse_eq(raw: &[u8]) -> Result<Curve> {
    if raw.len() != 51 || raw[0] != 0 {
        return Err(Problem::Unexpected);
    }
    let curve = std::array::from_fn(|i| {
        let bytes = &raw[1 + 5 * i..];
        Band {
            hz: u16::from_be_bytes([bytes[0], bytes[1]]),
            q: u16::from_le_bytes([bytes[2], bytes[3]]),
            gain: i16::from(bytes[4]) - 120,
        }
    });
    if valid_curve(&curve) {
        Ok(curve)
    } else {
        Err(Problem::Unexpected)
    }
}

fn encode_eq(target: usize, curve: &Curve) -> Vec<u8> {
    let mut data = vec![target as u8, 3, 0];
    for band in curve {
        data.extend(band.hz.to_be_bytes());
        data.extend(band.q.to_le_bytes());
        data.push((120 + band.gain) as u8);
    }
    data
}

fn parse_mix(data: &[u8]) -> Result<Mixer> {
    if data.len() != 15 || data[2] != 4 || [data[3], data[6], data[9], data[12]] != [0, 1, 2, 3] {
        return Err(Problem::Unexpected);
    }
    let places = [0, 4, 7, 10, 13];
    if places.iter().any(|&at| data[at] > 32 || data[at + 1] > 1) {
        return Err(Problem::Unexpected);
    }
    Ok(places.map(|at| Channel {
        level: data[at],
        mute: data[at + 1] != 0,
    }))
}

fn encode_mix(mixer: &Mixer) -> Vec<u8> {
    let mut data = vec![0];
    for (i, channel) in mixer.iter().enumerate() {
        match i {
            0 => {}
            1 => data.extend([4, 0]),
            _ => data.push(i as u8 - 1),
        }
        data.extend([channel.level, u8::from(channel.mute)]);
    }
    data
}

// --- Settings, one packet each ---

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Light,
    Gate,
    Side,
    Mixer,
    Eq(usize),
    Volume,
}

/// In the order they are written.
const FIELDS: [Field; 7] = [
    Field::Light,
    Field::Gate,
    Field::Side,
    Field::Mixer,
    Field::Eq(MIC),
    Field::Eq(HEAD),
    Field::Volume,
];

impl Field {
    fn differs(self, a: &Tune, b: &Tune) -> bool {
        match self {
            Self::Light => a.light != b.light,
            Self::Gate => a.gate != b.gate,
            Self::Side => a.side != b.side,
            Self::Mixer => a.mixer != b.mixer,
            Self::Eq(i) => a.eq[i] != b.eq[i],
            Self::Volume => a.volume != b.volume,
        }
    }

    fn request(self, tune: &Tune) -> Result<[u8; 64]> {
        if !tune.plausible() {
            return Err(Problem::Invalid);
        }
        let known = |value: Option<u8>| value.ok_or(Problem::Invalid);
        match self {
            Self::Light => packet(LED, 0x1c, &[known(tune.light)?]),
            Self::Gate => packet(GATE, 0x2d, &[known(tune.gate)?]),
            Self::Side => packet(SIDE, 0x1c, &[1, 255, known(tune.side)?]),
            Self::Mixer => {
                let mixer = tune.mixer.ok_or(Problem::Invalid)?;
                packet(STREAM, 0x6d, &encode_mix(&mixer))
            }
            Self::Eq(i) => {
                let curve = tune.eq[i].ok_or(Problem::Invalid)?;
                packet(EQ, 0x2c, &encode_eq(i, &curve))
            }
            Self::Volume => packet(VOLUME, 0x1b, &[255, known(tune.volume)?]),
        }
    }
}

pub struct Link<B>(pub B);

impl<B: Bus> Link<B> {
    fn call(&mut self, op: u8, sub: u8, data: &[u8]) -> Result<Vec<u8>> {
        let request = packet(op, sub, data)?;
        let mine = |answer: &[u8]| response(answer, op, sub).is_some();
        let answer = self.0.transact(&request, mine, TIMEOUT)?;
        response(&answer, op, sub)
            .map(<[u8]>::to_vec)
            .ok_or(Problem::Unexpected)
    }

    fn get(&mut self, op: u8) -> Result<Vec<u8>> {
        self.call(op, 12, &[])
    }

    /// Reads one setting into `tune`, which stays as it was when the answer makes no sense.
    fn field(&mut self, field: Field, tune: &mut Tune) -> Result<()> {
        let mut next = *tune;
        match field {
            Field::Light => next.light = Some(byte(&self.get(LED)?, 0)?),
            Field::Gate => next.gate = Some(byte(&self.get(GATE)?, 0)?),
            Field::Side => {
                let data = self.get(SIDE)?;
                if data.len() != 4 || data[..3] != [1, 1, 255] {
                    return Err(Problem::Unexpected);
                }
                next.side = Some(data[3]);
            }
            Field::Mixer => next.mixer = Some(parse_mix(&self.call(STREAM, 0x5e, &[0])?)?),
            Field::Eq(i) => next.eq[i] = Some(parse_eq(&self.call(EQ, 0x1c, &[i as u8, 3])?)?),
            Field::Volume => next.volume = Some(byte(&self.get(VOLUME)?, 2)?),
        }
        if !next.plausible() {
            return Err(Problem::Unexpected);
        }
        *tune = next;
        Ok(())
    }

    pub fn read(&mut self) -> Result<Reading> {
        let battery = self.get(BATTERY)?;
        if battery.len() != 3 {
            return Err(Problem::Unexpected);
        }
        let mut tune = Tune::default();
        for field in FIELDS {
            // What the base does not give is not offered on the page.
            let _ = self.field(field, &mut tune);
        }
        Ok(Reading {
            battery: (battery[0] <= 100).then_some(battery[0]),
            docked: battery[2] != 0,
            mix: self
                .get(MIX)
                .ok()
                .and_then(|data| data.first().copied())
                .filter(|mix| *mix <= 12),
            tune,
        })
    }

    /// Sends a setting and waits until the base gives it back.
    fn put(&mut self, field: Field, tune: &Tune) -> Result<()> {
        self.0.send(&field.request(tune)?, TIMEOUT)?;
        for wait in [35, 110, 240] {
            std::thread::sleep(Duration::from_millis(wait));
            let mut check = Tune::default();
            if self.field(field, &mut check).is_ok() && !field.differs(tune, &check) {
                return Ok(());
            }
        }
        Err(Problem::Refused)
    }

    /// Writes only what changed, and puts it back in reverse order when the base does not follow.
    pub fn apply(&mut self, shown: &Tune, wanted: &Tune) -> Result<Reading> {
        let current = self.read()?;
        let changes: Vec<_> = FIELDS
            .into_iter()
            .filter(|field| field.differs(shown, wanted))
            .collect();
        for field in &changes {
            if field.differs(&current.tune, shown) {
                return Err(Problem::Changed);
            }
            // Both ways must be possible before anything is sent.
            field.request(shown)?;
            field.request(wanted)?;
        }
        if changes.is_empty() {
            return Ok(current);
        }
        let mut attempted = 0;
        let mut write = || {
            for &field in &changes {
                attempted += 1;
                self.put(field, wanted)?;
            }
            // A setting can undo the one before it.
            let after = self.read()?;
            if changes
                .iter()
                .any(|field| field.differs(wanted, &after.tune))
            {
                return Err(Problem::Refused);
            }
            Ok(after)
        };
        if let Ok(after) = write() {
            return Ok(after);
        }
        let mut restored = true;
        for &field in changes[..attempted].iter().rev() {
            restored &= self.put(field, shown).is_ok();
        }
        Err(if restored {
            Problem::Restored
        } else {
            Problem::Partial
        })
    }
}

fn byte(data: &[u8], at: usize) -> Result<u8> {
    data.get(at).copied().ok_or(Problem::Unexpected)
}
