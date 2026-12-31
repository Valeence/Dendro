//! The Logitech PRO X3 SUPERSTRIKE, which speaks HID++ 2.0. Its receiver is the one of other mice
//! too, so the model is confirmed each time a port is opened, and the features are looked up rather
//! than assumed.

pub mod keyboard;
pub mod memory;
#[cfg(test)]
pub mod tests;

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    bus::Bus,
    problem::{Problem, Result},
};

const MODEL: &str = "PRO X3 SUPERSTRIKE";
const NAME: u16 = 0x0005;
const BATTERY: u16 = 0x1004;
const HITS: u16 = 0x1b0c;
const DPI: u16 = 0x2202;
const RATE: u16 = 0x8061;
const SURFACE: u16 = 0x8090;
const PROFILES: u16 = 0x8100;

const TIMEOUT: Duration = Duration::from_millis(330);

/// Where the mouse answers: behind its receiver, or at the end of its cable.
pub const WIRELESS: u8 = 1;
pub const WIRED: u8 = 255;

pub const HZ: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];

/// What the memory says of itself when it has the layout written in `memory.rs`.
const LAYOUT: [u8; 9] = [1, 8, 1, 5, 1, 5, 16, 0, 255];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sensor {
    pub x: u16,
    pub y: u16,
    /// The height at which the mouse stops tracking, from 1 to 3.
    pub lod: u8,
}

impl Sensor {
    fn plausible(self) -> bool {
        (100..=48000).contains(&self.x)
            && (100..=48000).contains(&self.y)
            && (1..=3).contains(&self.lod)
    }
}

/// One of the two main buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Click {
    /// How deep the click happens, from 1 to 10.
    pub point: u8,
    /// How far the button comes back before the next click, from 1 to 5.
    pub rapid: u8,
    /// Whether `rapid` is in use.
    pub enabled: bool,
    /// The strength of the haptic feedback, from 0 to 5.
    pub force: u8,
}

impl Click {
    fn valid(self) -> bool {
        (1..=10).contains(&self.point) && (1..=5).contains(&self.rapid) && self.force <= 5
    }

    fn decode(bytes: &[u8]) -> Result<Self> {
        let click = Self {
            point: bytes[0] >> 2,
            rapid: bytes[1] >> 2,
            enabled: bytes[1] & 1 != 0,
            force: bytes[2] >> 2,
        };
        // Bits we do not know would be lost when writing.
        if !click.valid() || click.bytes() != bytes[..3] {
            return Err(Problem::Unexpected);
        }
        Ok(click)
    }

    fn bytes(self) -> [u8; 3] {
        [
            self.point * 4,
            self.rapid * 4 + u8::from(self.enabled),
            self.force * 4,
        ]
    }
}

/// The settings in use, which the memory of the mouse does not hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tune {
    pub sensor: Sensor,
    /// Left, then right.
    pub clicks: [Click; 2],
    /// Reports per second, wired then wireless.
    pub rate: [u16; 2],
    pub surface: u8,
}

impl Tune {
    pub fn plausible(&self) -> bool {
        self.sensor.plausible()
            && self.clicks.into_iter().all(Click::valid)
            && self.rate.iter().all(|rate| HZ.contains(rate))
            && self.surface <= 2
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reading {
    pub wireless: bool,
    pub battery: Option<u8>,
    pub charge: u8,
    /// Whether the mouse follows its memory rather than the settings sent to it.
    pub onboard: bool,
    /// The memory profile in use, from 1 to 5, when `onboard`.
    pub profile: u8,
    pub stage: u8,
    pub tune: Tune,
    /// One bit for each rate of `HZ`, wired then wireless.
    pub speeds: [u8; 2],
    /// Every sensitivity the sensor accepts, in order.
    pub dpi: Vec<u16>,
    /// Whether the memory has the layout we know.
    pub memory: bool,
}

impl Reading {
    fn has_dpi(&self, sensor: Sensor) -> bool {
        [sensor.x, sensor.y]
            .iter()
            .all(|dpi| self.dpi.binary_search(dpi).is_ok())
    }

    fn has_rate(&self, link: usize, rate: u16) -> bool {
        HZ.iter()
            .position(|known| *known == rate)
            .is_some_and(|bit| self.speeds[link] & (1 << bit) != 0)
    }

    fn allows(&self, tune: &Tune) -> bool {
        tune.plausible()
            && self.has_dpi(tune.sensor)
            && (0..2).all(|link| self.has_rate(link, tune.rate[link]))
    }

    /// Whether the mouse still does what the page showed. The battery may have changed.
    fn same_as(&self, other: &Self) -> bool {
        self.tune == other.tune
            && self.wireless == other.wireless
            && self.onboard == other.onboard
            && self.profile == other.profile
            && self.stage == other.stage
    }
}

/// The sensitivities, sent as values and as steps between two of them.
fn grid(bytes: &[u8]) -> Result<Vec<u16>> {
    let mut values = Vec::<u16>::new();
    let mut step = None;
    for pair in bytes.as_chunks().0 {
        let number = u16::from_be_bytes(*pair);
        if number == 0 {
            break;
        }
        if number & 0xe000 == 0xe000 {
            let size = number & 0x1fff;
            if size == 0 || step.is_some() || values.is_empty() {
                return Err(Problem::Unexpected);
            }
            step = Some(size);
            continue;
        }
        if !(100..=48000).contains(&number) || values.last().is_some_and(|&last| last >= number) {
            return Err(Problem::Unexpected);
        }
        if let Some(size) = step.take() {
            let from = *values.last().ok_or(Problem::Unexpected)?;
            if !(number - from).is_multiple_of(size) {
                return Err(Problem::Unexpected);
            }
            values.extend((from..number).step_by(size.into()).skip(1));
        }
        values.push(number);
    }
    if step.is_some() || !(2..=4096).contains(&values.len()) {
        return Err(Problem::Unexpected);
    }
    Ok(values)
}

pub struct Link<B> {
    bus: B,
    slot: u8,
    sequence: u8,
    features: Vec<(u16, u8)>,
}

/// The only mouse that is ours. Two of them could not be told apart.
pub fn pick<B: Bus>(links: impl IntoIterator<Item = Link<B>>) -> Result<Link<B>> {
    let mut chosen = None;
    let mut problem = Problem::Asleep;
    for mut link in links {
        match link.confirm() {
            Ok(()) if chosen.is_some() => return Err(Problem::TwoMice),
            Ok(()) => chosen = Some(link),
            Err(Problem::OtherModel) => problem = Problem::OtherModel,
            // A receiver whose mouse sleeps, or belongs to someone else.
            Err(_) => {}
        }
    }
    chosen.ok_or(problem)
}

impl<B: Bus> Link<B> {
    pub fn new(bus: B, slot: u8) -> Self {
        Self {
            bus,
            slot,
            sequence: 8,
            features: Vec::new(),
        }
    }

    fn wireless(&self) -> bool {
        self.slot != WIRED
    }

    fn frame(&mut self, feature: u8, function: u8, args: &[u8]) -> Result<[u8; 16]> {
        if args.len() > 16 || function > 15 {
            return Err(Problem::Invalid);
        }
        // Zero is for what the mouse says by itself, and low numbers for the maker's software.
        self.sequence = if self.sequence >= 14 {
            8
        } else {
            self.sequence + 1
        };
        let mut request = [0; 20];
        request[..4].copy_from_slice(&[0x11, self.slot, feature, function << 4 | self.sequence]);
        request[4..4 + args.len()].copy_from_slice(args);
        let matches = |answer: &[u8]| {
            answer.len() == 20
                && answer[..2] == request[..2]
                && (answer[2..4] == request[2..4]
                    || (answer[2] == 0xff && answer[3..5] == request[2..4]))
        };
        let answer = self.bus.transact(&request, matches, TIMEOUT)?;
        if !matches(&answer) {
            return Err(Problem::Unexpected);
        }
        if answer[2] == 0xff {
            return Err(Problem::Refused);
        }
        answer[4..].try_into().map_err(|_| Problem::Unexpected)
    }

    fn call(&mut self, feature: u16, function: u8, args: &[u8]) -> Result<[u8; 16]> {
        let known = self.features.iter().find(|(id, _)| *id == feature);
        let index = match known {
            Some((_, index)) => *index,
            None => {
                let index = self.frame(0, 0, &feature.to_be_bytes())?[0];
                if matches!(index, 0 | 255) {
                    return Err(Problem::Unexpected);
                }
                self.features.push((feature, index));
                index
            }
        };
        self.frame(index, function, args)
    }

    fn name(&mut self) -> Result<String> {
        let length = usize::from(self.call(NAME, 0, &[])?[0]);
        if !(4..=96).contains(&length) {
            return Err(Problem::OtherModel);
        }
        let mut bytes = Vec::with_capacity(length + 16);
        for at in (0..length).step_by(16) {
            bytes.extend(self.call(NAME, 1, &[at as u8])?);
        }
        bytes.truncate(length);
        String::from_utf8(bytes).map_err(|_| Problem::OtherModel)
    }

    fn confirm(&mut self) -> Result<()> {
        let plain = |name: &str| {
            name.chars()
                .filter(char::is_ascii_alphanumeric)
                .collect::<String>()
                .to_ascii_uppercase()
        };
        if plain(&self.name()?) == plain(MODEL) {
            Ok(())
        } else {
            Err(Problem::OtherModel)
        }
    }

    // --- Reading ---

    fn dpi(&mut self) -> Result<Vec<u16>> {
        let mut bytes = Vec::new();
        for page in 0..10 {
            let answer = self.call(DPI, 2, &[0, 0, page])?;
            if answer[..3] != [0, 0, page] {
                break;
            }
            bytes.extend_from_slice(&answer[3..]);
            if bytes.as_chunks().0.contains(&[0, 0]) {
                return grid(&bytes);
            }
        }
        Err(Problem::Unexpected)
    }

    fn onboard(&mut self) -> Result<bool> {
        match self.call(PROFILES, 2, &[])?[0] {
            1 => Ok(true),
            2 => Ok(false),
            _ => Err(Problem::Unexpected),
        }
    }

    fn sensor(&mut self) -> Result<Sensor> {
        let answer = self.call(DPI, 5, &[0])?;
        let sensor = Sensor {
            x: u16::from_be_bytes([answer[1], answer[2]]),
            y: u16::from_be_bytes([answer[5], answer[6]]),
            lod: answer[9],
        };
        sensor
            .plausible()
            .then_some(sensor)
            .ok_or(Problem::Unexpected)
    }

    fn click(&mut self, side: u8) -> Result<Click> {
        let answer = self.call(HITS, 2, &[side])?;
        if answer[0] != side {
            return Err(Problem::Unexpected);
        }
        Click::decode(&answer[1..4])
    }

    fn rate(&mut self, wireless: bool) -> Result<u16> {
        let answer = self.call(RATE, 2, &[u8::from(wireless)])?;
        HZ.get(usize::from(answer[0]))
            .copied()
            .ok_or(Problem::Unexpected)
    }

    fn tune(&mut self) -> Result<Tune> {
        let tune = Tune {
            sensor: self.sensor()?,
            clicks: [self.click(0)?, self.click(1)?],
            rate: [self.rate(false)?, self.rate(true)?],
            surface: self.call(SURFACE, 0, &[])?[1] >> 1 & 3,
        };
        tune.plausible().then_some(tune).ok_or(Problem::Unexpected)
    }

    pub fn read(&mut self) -> Result<Reading> {
        self.confirm()?;
        // Two buttons, 10 depths, 5 returns and 5 strengths. Another version could count otherwise.
        let limits = self.call(HITS, 0, &[])?;
        if limits[1] & 3 != 3 || limits[2..5] != [40, 20, 20] {
            return Err(Problem::Unexpected);
        }
        let battery = self.call(BATTERY, 1, &[]).ok();
        let onboard = self.onboard()?;
        let (profile, stage) = if onboard {
            (
                self.call(PROFILES, 4, &[])?[1],
                self.call(PROFILES, 11, &[])?[0],
            )
        } else {
            (0, 0)
        };
        Ok(Reading {
            wireless: self.wireless(),
            battery: battery.map(|b| b[0]).filter(|percent| *percent <= 100),
            charge: battery.map_or(0, |b| b[2]),
            onboard,
            profile,
            stage,
            dpi: self.dpi()?,
            speeds: [self.call(RATE, 1, &[0])?[1], self.call(RATE, 1, &[1])?[1]],
            memory: self.call(PROFILES, 0, &[])?[..9] == LAYOUT,
            tune: self.tune()?,
        })
    }

    // --- Writing. Each setting is read again before the next one. ---

    fn set_onboard(&mut self, onboard: bool) -> Result<()> {
        if self.onboard()? != onboard {
            self.call(PROFILES, 1, &[if onboard { 1 } else { 2 }])?;
            std::thread::sleep(Duration::from_millis(55));
            if self.onboard()? != onboard {
                return Err(Problem::Refused);
            }
        }
        Ok(())
    }

    fn set_sensor(&mut self, sensor: Sensor) -> Result<()> {
        let ([a, b], [c, d]) = (sensor.x.to_be_bytes(), sensor.y.to_be_bytes());
        self.call(DPI, 6, &[0, a, b, c, d, sensor.lod])?;
        confirmed(self.sensor()? == sensor)
    }

    fn set_click(&mut self, side: u8, click: Click) -> Result<()> {
        let [point, rapid, force] = click.bytes();
        self.call(HITS, 1, &[side, point, rapid, force])?;
        confirmed(self.click(side)? == click)
    }

    fn set_rate(&mut self, rate: u16) -> Result<()> {
        let code = HZ
            .iter()
            .position(|known| *known == rate)
            .ok_or(Problem::Invalid)?;
        self.call(RATE, 3, &[code as u8])?;
        // The link drops for a moment while it changes pace.
        for wait in [50, 120, 240, 480, 750] {
            std::thread::sleep(Duration::from_millis(wait));
            if self.rate(self.wireless()) == Ok(rate) {
                return Ok(());
            }
        }
        Err(Problem::Refused)
    }

    fn set_surface(&mut self, surface: u8) -> Result<()> {
        let before = self.call(SURFACE, 0, &[])?[1];
        self.call(SURFACE, 1, &[0, before & !6 | surface << 1, 0, 6])?;
        confirmed(self.call(SURFACE, 0, &[])?[1] & 6 == surface << 1)
    }

    fn set_tune(&mut self, now: &Tune, wanted: &Tune) -> Result<()> {
        // Only the rate of the link in use can be set.
        let link = usize::from(self.wireless());
        if !wanted.plausible() || wanted.rate[1 - link] != now.rate[1 - link] {
            return Err(Problem::Invalid);
        }
        if now.sensor != wanted.sensor {
            self.set_sensor(wanted.sensor)?;
        }
        for (side, click) in wanted.clicks.into_iter().enumerate() {
            if now.clicks[side] != click {
                self.set_click(side as u8, click)?;
            }
        }
        if now.surface != wanted.surface {
            self.set_surface(wanted.surface)?;
        }
        if now.rate[link] != wanted.rate[link] {
            self.set_rate(wanted.rate[link])?;
        }
        confirmed(self.tune()? == *wanted)
    }

    /// Replaces the settings the page showed, or puts them back when the mouse does not follow.
    pub fn apply(&mut self, shown: &Reading, wanted: Tune) -> Result<Reading> {
        let current = self.read()?;
        if !current.same_as(shown) {
            return Err(Problem::Changed);
        }
        let other = usize::from(!current.wireless);
        if !current.allows(&wanted) || wanted.rate[other] != current.tune.rate[other] {
            return Err(Problem::Invalid);
        }
        self.try_tune(wanted).map_err(|_| self.back_to(&current))
    }

    fn try_tune(&mut self, mut wanted: Tune) -> Result<Reading> {
        self.set_onboard(false)?;
        // Leaving the memory can bring back other values.
        let now = self.tune()?;
        let other = usize::from(!self.wireless());
        wanted.rate[other] = now.rate[other];
        self.set_tune(&now, &wanted)?;
        let after = self.read()?;
        confirmed(after.tune == wanted && !after.onboard)?;
        Ok(after)
    }

    /// Undoes a change that went wrong, and says how that went.
    fn back_to(&mut self, before: &Reading) -> Problem {
        match self.recover(before) {
            Ok(()) => Problem::Restored,
            Err(_) => Problem::Partial,
        }
    }

    /// Puts the mouse back as it was read.
    fn recover(&mut self, before: &Reading) -> Result<()> {
        self.confirm()?;
        self.set_onboard(false)?;
        let now = self.tune()?;
        let mut wanted = before.tune;
        let other = usize::from(!before.wireless);
        wanted.rate[other] = now.rate[other];
        self.set_tune(&now, &wanted)?;
        if before.onboard {
            self.set_onboard(true)?;
            if (1..=5).contains(&before.profile)
                && self.call(PROFILES, 4, &[])?[1] != before.profile
            {
                self.call(PROFILES, 3, &[0, before.profile])?;
            }
            if before.stage < 5 && self.call(PROFILES, 11, &[])?[0] != before.stage {
                self.call(PROFILES, 12, &[before.stage])?;
            }
        }
        let after = self.read()?;
        confirmed(after.tune == before.tune && after.onboard == before.onboard)
    }
}

fn confirmed(same: bool) -> Result<()> {
    if same {
        Ok(())
    } else {
        Err(Problem::Refused)
    }
}
