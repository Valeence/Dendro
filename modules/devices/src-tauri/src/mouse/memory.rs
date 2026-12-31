//! The five profiles kept in the mouse. The memory is made of sectors of 255 bytes with a checksum:
//! the first one says which profiles are available, and each of the others holds one. Only the bytes
//! we know are changed, and only one sector at a time.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use super::{keyboard, Click, Link, Reading, Sensor, HZ, LAYOUT, PROFILES};
use crate::{
    bus::Bus,
    files,
    problem::{Problem, Result},
};

const SIZE: usize = 255;
const NOTHING: Mapping = [255; 4];
const LEFT_CLICK: Mapping = [128, 1, 0, 1];
/// How long to leave the memory alone after a write.
const REST: Duration = Duration::from_secs(8);

/// What a button does.
pub type Mapping = [u8; 4];

/// Every action that is not a key of the keyboard. The page gives them names.
const ACTIONS: [Mapping; 24] = [
    LEFT_CLICK,
    [128, 1, 0, 2],
    [128, 1, 0, 4],
    [128, 1, 0, 8],
    [128, 1, 0, 16],
    [128, 3, 0, 181],
    [128, 3, 0, 182],
    [128, 3, 0, 205],
    [128, 3, 0, 226],
    [128, 3, 0, 233],
    [128, 3, 0, 234],
    [144, 3, 0, 0],
    [144, 4, 0, 0],
    [144, 5, 0, 0],
    [144, 6, 0, 0],
    [144, 7, 0, 0],
    [144, 8, 0, 0],
    [144, 9, 0, 0],
    [144, 10, 0, 0],
    [144, 11, 0, 0],
    [144, 12, 0, 0],
    [144, 16, 0, 0],
    [144, 17, 0, 0],
    NOTHING,
];

/// One profile.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bank {
    /// From 1 to 5.
    pub number: u8,
    /// Whether the mouse offers it when it goes from one profile to the next.
    pub enabled: bool,
    /// The place of the sensitivity in use at first.
    pub default: u8,
    /// The place of the one used while DPI Shift is held, or 255.
    pub shift: u8,
    pub stages: [Option<Sensor>; 5],
    pub rate: [u16; 2],
    pub clicks: [Click; 2],
    /// The five buttons, then the same while G-Shift is held.
    pub keys: [[Mapping; 5]; 2],
    /// Straightens the lines, 0 or 1.
    pub snap: u8,
    /// Ignores small moves of the wheel, in tens of milliseconds.
    pub wheel: u8,
    /// Seconds without moving before the mouse rests, then sleeps.
    pub standby: u16,
    pub sleep: u16,
}

fn checksum(bytes: &[u8]) -> [u8; 2] {
    bytes
        .iter()
        .fold(0xffff_u16, |mut state, &byte| {
            state ^= u16::from(byte) << 8;
            for _ in 0..8 {
                state = if state & 0x8000 != 0 {
                    (state << 1) ^ 0x1021
                } else {
                    state << 1
                };
            }
            state
        })
        .to_be_bytes()
}

pub(super) fn seal(sector: &mut [u8]) {
    let sum = checksum(&sector[..SIZE - 2]);
    sector[SIZE - 2..].copy_from_slice(&sum);
}

pub(super) fn sound(sector: &[u8]) -> bool {
    sector.len() == SIZE && checksum(&sector[..SIZE - 2]) == sector[SIZE - 2..]
}

fn sound_directory(directory: &[u8]) -> bool {
    sound(directory)
        && (1..=5).all(|n: u8| {
            let at = usize::from(n - 1) * 4;
            matches!(directory[at..at + 4], [0, number, 0 | 1, 255] if number == n)
        })
        && (0..5).any(|i| directory[i * 4 + 2] == 1)
        && directory[20..24] == [255; 4]
}

fn number(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}

fn stage(sector: &[u8], i: usize) -> Option<Sensor> {
    let bytes = &sector[4 + i * 5..];
    (bytes[4] != 0).then(|| Sensor {
        x: number(bytes),
        y: number(&bytes[2..]),
        lod: bytes[4],
    })
}

/// Where the action of a button is written.
fn place(layer: usize, key: usize) -> usize {
    48 + 64 * layer + 4 * key
}

impl Bank {
    fn decode(n: u8, directory: &[u8], sector: &[u8]) -> Result<Self> {
        if !(1..=5).contains(&n) || !sound_directory(directory) || !sound(sector) {
            return Err(Problem::MemoryUnknown);
        }
        let rate = |at: usize| {
            HZ.get(usize::from(sector[at]))
                .copied()
                .ok_or(Problem::MemoryUnknown)
        };
        let bank = Self {
            number: n,
            enabled: directory[usize::from(n) * 4 - 2] == 1,
            default: sector[2],
            shift: sector[3],
            stages: std::array::from_fn(|i| stage(sector, i)),
            rate: [rate(1)?, rate(0)?],
            clicks: [
                Click::decode(&sector[38..41])?,
                Click::decode(&sector[41..44])?,
            ],
            keys: std::array::from_fn(|layer| {
                std::array::from_fn(|key| {
                    let at = place(layer, key);
                    std::array::from_fn(|i| sector[at + i])
                })
            }),
            snap: sector[34],
            wheel: sector[37],
            standby: number(&sector[44..]),
            sleep: number(&sector[46..]),
        };
        bank.plausible()
            .then_some(bank)
            .ok_or(Problem::MemoryUnknown)
    }

    fn plausible(&self) -> bool {
        let used = |i: u8| matches!(self.stages.get(usize::from(i)), Some(Some(_)));
        self.stages.iter().flatten().all(|stage| stage.plausible())
            && used(self.default)
            && (self.shift == 255 || used(self.shift))
            && self.clicks.into_iter().all(Click::valid)
            && self.rate.iter().all(|rate| HZ.contains(rate))
    }

    /// The sector with this profile, byte for byte the same where nothing changes.
    fn encode(&self, sector: &[u8], directory: &[u8], mouse: &Reading) -> Result<Vec<u8>> {
        let old = Self::decode(self.number, directory, sector)?;
        // Without a left click, nothing on the page could be clicked to bring it back.
        if self.keys[0][0] != LEFT_CLICK {
            return Err(Problem::LeftClick);
        }
        if !self.plausible() || self.enabled != old.enabled {
            return Err(Problem::Invalid);
        }
        let mut next = sector.to_vec();
        for (i, stage) in self.stages.iter().enumerate() {
            if *stage == old.stages[i] {
                continue;
            }
            let bytes = &mut next[4 + i * 5..9 + i * 5];
            match stage {
                Some(sensor) if mouse.has_dpi(*sensor) => {
                    bytes[..2].copy_from_slice(&sensor.x.to_le_bytes());
                    bytes[2..4].copy_from_slice(&sensor.y.to_le_bytes());
                    bytes[4] = sensor.lod;
                }
                Some(_) => return Err(Problem::Invalid),
                None => bytes.fill(0),
            }
        }
        next[2] = self.default;
        next[3] = self.shift;
        if self.snap != old.snap {
            if old.snap > 1 || self.snap > 1 {
                return Err(Problem::Invalid);
            }
            next[34] = self.snap;
        }
        if self.wheel != old.wheel {
            // 255 is what an older firmware left there.
            if !matches!(self.wheel, 0 | 10..=100) || !matches!(old.wheel, 0 | 10..=100 | 255) {
                return Err(Problem::Invalid);
            }
            next[37] = self.wheel;
        }
        if (self.standby, self.sleep) != (old.standby, old.sleep) {
            if !(10..=3600).contains(&self.standby)
                || !(60..=7200).contains(&self.sleep)
                || self.standby >= self.sleep
                || old.standby == u16::MAX
                || old.sleep == u16::MAX
            {
                return Err(Problem::Delays);
            }
            next[44..46].copy_from_slice(&self.standby.to_le_bytes());
            next[46..48].copy_from_slice(&self.sleep.to_le_bytes());
        }
        for i in 0..2 {
            if self.rate[i] != old.rate[i] {
                if !mouse.has_rate(i, self.rate[i]) {
                    return Err(Problem::Invalid);
                }
                let code = HZ.iter().position(|rate| *rate == self.rate[i]);
                next[1 - i] = code.ok_or(Problem::Invalid)? as u8;
            }
            next[38 + i * 3..41 + i * 3].copy_from_slice(&self.clicks[i].bytes());
            for (key, mapping) in self.keys[i].iter().enumerate() {
                if old.keys[i][key] == *mapping {
                    continue;
                }
                if !ACTIONS.contains(mapping) && !keyboard::valid(*mapping) {
                    return Err(Problem::Invalid);
                }
                let at = place(i, key);
                next[at..at + 4].copy_from_slice(mapping);
            }
        }
        seal(&mut next);
        if Self::decode(self.number, directory, &next)? != *self {
            return Err(Problem::Invalid);
        }
        Ok(next)
    }
}

/// All the sectors, as they were read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Image {
    directory: Vec<u8>,
    slots: Vec<Vec<u8>>,
}

impl Image {
    /// `None` when the profile holds something we do not know.
    pub fn bank(&self, i: usize) -> Option<Bank> {
        Bank::decode(i as u8 + 1, &self.directory, self.slots.get(i)?).ok()
    }

    fn sound(&self) -> bool {
        self.slots.len() == 5
            && sound_directory(&self.directory)
            && self.slots.iter().all(|slot| sound(slot))
    }

    fn sector(&self, n: u8) -> &[u8] {
        match n {
            0 => &self.directory,
            _ => &self.slots[usize::from(n) - 1],
        }
    }

    /// The only sector to write, with its number.
    fn prepare(&self, wanted: &Bank, mouse: &Reading) -> Result<(u8, Vec<u8>)> {
        if !self.sound() || !(1..=5).contains(&wanted.number) {
            return Err(Problem::MemoryUnknown);
        }
        let i = usize::from(wanted.number) - 1;
        let old = self.bank(i).ok_or(Problem::MemoryUnknown)?;
        if old.enabled == wanted.enabled {
            let sector = wanted.encode(&self.slots[i], &self.directory, mouse)?;
            return Ok((wanted.number, sector));
        }
        // It is written in another sector, so it cannot change along with the rest.
        let alone = Bank {
            enabled: wanted.enabled,
            ..old
        };
        if alone != *wanted {
            return Err(Problem::Invalid);
        }
        if mouse.onboard && mouse.profile == wanted.number {
            return Err(Problem::ActiveProfile);
        }
        let mut next = self.directory.clone();
        next[4 * i + 2] = u8::from(wanted.enabled);
        seal(&mut next);
        if !sound_directory(&next) {
            return Err(Problem::LastProfile);
        }
        Ok((0, next))
    }
}

// --- Copies ---

/// The copy made before the last write of a sector.
fn copy_name(n: u8) -> String {
    format!("memory-before-{n}.json")
}

fn read_copy(folder: &Path, name: &str) -> Option<Image> {
    files::read::<Image>(&folder.join(name))
        .ok()
        .flatten()
        .filter(Image::sound)
}

fn keep_copy(folder: &Path, image: &Image, n: u8) -> Result<()> {
    let keep = |name: &str| {
        files::write(folder, name, image).map_err(|_| Problem::Backup)?;
        // Read again, since it is all that is left if the write goes wrong.
        if read_copy(folder, name).as_ref() == Some(image) {
            Ok(())
        } else {
            Err(Problem::Backup)
        }
    };
    // The mouse as it was before Dendro is never replaced.
    let first = "memory-original.json";
    if !folder.join(first).exists() {
        keep(first)?;
    }
    keep(&copy_name(n))
}

/// A profile as it was before its last write.
pub fn previous(folder: &Path, i: usize) -> Option<Bank> {
    read_copy(folder, &copy_name(i as u8 + 1))?.bank(i)
}

// --- The mouse ---

impl<B: Bus> Link<B> {
    fn sector(&mut self, n: u8) -> Result<Vec<u8>> {
        let mut sector = vec![0; SIZE];
        for block in 0..16 {
            // The last block overlaps the one before, since 255 is not a multiple of 16.
            let at = (16 * block).min(SIZE - 16);
            let bytes = self.call(PROFILES, 5, &[0, n, 0, at as u8])?;
            sector[at..at + 16].copy_from_slice(&bytes);
        }
        Ok(sector)
    }

    pub fn image(&mut self) -> Result<Image> {
        if self.call(PROFILES, 0, &[])?[..9] != LAYOUT {
            return Err(Problem::MemoryUnknown);
        }
        let image = Image {
            directory: self.sector(0)?,
            slots: (1..=5).map(|n| self.sector(n)).collect::<Result<_>>()?,
        };
        if image.sound() {
            Ok(image)
        } else {
            Err(Problem::MemoryUnknown)
        }
    }

    fn send_sector(&mut self, n: u8, sector: &[u8]) -> Result<()> {
        self.call(PROFILES, 6, &[0, n, 0, 0, 0, SIZE as u8])?;
        for chunk in sector.chunks(16) {
            let mut block = [255; 16];
            block[..chunk.len()].copy_from_slice(chunk);
            self.call(PROFILES, 7, &block)?;
        }
        self.call(PROFILES, 8, &[]).map(|_| ())
    }

    /// Writes a sector and reads it again whole. What the mouse holds decides, not its answers.
    pub(super) fn write_sector(&mut self, n: u8, old: &[u8], next: &[u8]) -> Result<()> {
        if n > 5 || !sound(old) || !sound(next) || (n == 0 && !sound_directory(next)) {
            return Err(Problem::Invalid);
        }
        let _ = self.send_sector(n, next);
        std::thread::sleep(Duration::from_millis(100));
        let held = self.sector(n).map_err(|_| Problem::MemoryPartial)?;
        if held == next {
            return Ok(());
        }
        if held != old {
            // One attempt only: a memory that refuses should not be worn out.
            let _ = self.send_sector(n, old);
            std::thread::sleep(Duration::from_millis(100));
            if self.sector(n).as_deref() != Ok(old) {
                return Err(Problem::MemoryPartial);
            }
        }
        Err(Problem::Restored)
    }

    /// Checks that the mouse is still as the page showed it.
    fn unchanged(&mut self, shown: &Reading, memory: &Image) -> Result<Reading> {
        let now = self.read()?;
        if !now.memory {
            return Err(Problem::MemoryUnknown);
        }
        if !now.same_as(shown) || self.image()? != *memory {
            return Err(Problem::Changed);
        }
        Ok(now)
    }

    /// Makes the mouse follow one of its profiles.
    pub fn activate(
        &mut self,
        shown: &Reading,
        memory: &Image,
        i: usize,
        ready: impl Fn() -> Result<()>,
    ) -> Result<Reading> {
        let before = self.unchanged(shown, memory)?;
        let bank = memory
            .bank(i)
            .filter(|bank| bank.enabled)
            .ok_or(Problem::Invalid)?;
        ready()?;
        self.try_activate(bank.number)
            .map_err(|_| self.back_to(&before))
    }

    fn try_activate(&mut self, number: u8) -> Result<Reading> {
        self.set_onboard(true)?;
        self.call(PROFILES, 3, &[0, number])?;
        std::thread::sleep(Duration::from_millis(70));
        let after = self.read()?;
        super::confirmed(after.onboard && after.profile == number)?;
        Ok(after)
    }

    /// Writes a profile in the memory. `last` is when the memory was last written.
    pub fn program(
        &mut self,
        shown: &Reading,
        memory: &Image,
        wanted: &Bank,
        folder: &Path,
        last: &mut Option<Instant>,
        ready: impl Fn() -> Result<()>,
    ) -> Result<()> {
        let now = self.unchanged(shown, memory)?;
        // It must not run out in the middle.
        if now.wireless && now.battery.unwrap_or(0) <= 20 {
            return Err(Problem::LowBattery);
        }
        let (n, sector) = memory.prepare(wanted, &now)?;
        let old = memory.sector(n);
        if old == sector {
            return Err(Problem::MemorySame);
        }
        if last.is_some_and(|time| time.elapsed() < REST) {
            return Err(Problem::TooSoon);
        }
        keep_copy(folder, memory, n)?;
        ready()?;
        *last = Some(Instant::now());
        self.write_sector(n, old, &sector)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::tests::{fake, Tear},
        *,
    };

    fn go() -> Result<()> {
        Ok(())
    }

    #[test]
    fn unknown_bytes_are_kept() {
        let mut link = fake();
        let mouse = link.read().unwrap();
        let image = link.image().unwrap();
        let mut bank = image.bank(2).unwrap();
        let original = &image.slots[2];
        assert_eq!(image.prepare(&bank, &mouse).unwrap().1, *original);
        bank.stages[0] = Some(Sensor {
            x: 400,
            y: 400,
            lod: 2,
        });
        bank.keys[0][3] = [144, 6, 0, 0];
        bank.keys[1][1] = [128, 2, 1, 27];
        bank.default = 1;
        bank.shift = 4;
        bank.clicks[1].force = 1;
        bank.rate = [500, 8000];
        let (n, updated) = image.prepare(&bank, &mouse).unwrap();
        assert_eq!(n, 3);
        assert!(sound(&updated));
        for j in 0..253 {
            if !(j < 9 || j == 43 || (60..64).contains(&j) || (116..120).contains(&j)) {
                assert_eq!(original[j], updated[j]);
            }
        }
        link.write_sector(n, original, &updated).unwrap();
        assert_eq!(link.bus.writes, 1);
        assert_eq!(link.image().unwrap().bank(2), Some(bank));
        assert_eq!(link.bus.flash[0], image.directory);
        for i in [1, 2, 4, 5] {
            assert_eq!(link.bus.flash[i], image.slots[i - 1]);
        }
    }

    #[test]
    fn the_left_click_the_active_and_the_last_profile_are_protected() {
        let mut link = fake();
        let mut mouse = link.read().unwrap();
        let mut image = link.image().unwrap();
        let mut bank = image.bank(0).unwrap();
        bank.keys[0][0] = NOTHING;
        assert_eq!(image.prepare(&bank, &mouse), Err(Problem::LeftClick));
        bank = image.bank(0).unwrap();
        bank.enabled = false;
        assert_eq!(image.prepare(&bank, &mouse), Err(Problem::LastProfile));
        let mut second = image.bank(1).unwrap();
        second.enabled = true;
        let (n, directory) = image.prepare(&second, &mouse).unwrap();
        assert_eq!(n, 0);
        image.directory = directory;
        assert!(image.prepare(&bank, &mouse).is_ok());
        mouse.onboard = true;
        mouse.profile = 1;
        assert_eq!(image.prepare(&bank, &mouse), Err(Problem::ActiveProfile));
        let whole = image.slots[1].clone();
        image.slots[1][80] ^= 1;
        assert!(image.bank(1).is_none());
        assert!(link.write_sector(2, &whole, &image.slots[1]).is_err());
        assert_eq!(link.bus.writes, 0);
    }

    #[test]
    fn values_out_of_range_are_refused() {
        let mut link = fake();
        let mouse = link.read().unwrap();
        let image = link.image().unwrap();
        let refused = |change: fn(&mut Bank)| {
            let mut bank = image.bank(0).unwrap();
            change(&mut bank);
            image.prepare(&bank, &mouse).unwrap_err()
        };
        assert_eq!(refused(|b| b.default = 5), Problem::Invalid);
        assert_eq!(refused(|b| b.stages[0] = None), Problem::Invalid);
        assert_eq!(refused(|b| b.wheel = 5), Problem::Invalid);
        assert_eq!(refused(|b| b.snap = 2), Problem::Invalid);
        assert_eq!(refused(|b| b.standby = b.sleep), Problem::Delays);
        assert_eq!(refused(|b| b.keys[0][2] = [0, 2, 0, 5]), Problem::Invalid);
        assert_eq!(refused(|b| b.clicks[0].point = 11), Problem::Invalid);
    }

    #[test]
    fn a_copy_is_checked_before_use() {
        let folder = tempfile::tempdir().unwrap();
        let image = fake().image().unwrap();
        keep_copy(folder.path(), &image, 1).unwrap();
        assert_eq!(previous(folder.path(), 0), image.bank(0));
        std::fs::write(folder.path().join(copy_name(1)), b"{}").unwrap();
        assert!(previous(folder.path(), 0).is_none());
    }

    #[test]
    fn a_profile_is_written_once_everything_is_checked() {
        let folder = tempfile::tempdir().unwrap();
        let mut link = fake();
        let mouse = link.read().unwrap();
        let image = link.image().unwrap();
        let mut bank = image.bank(1).unwrap();
        bank.snap = 1;
        let mut last = None;

        let busy = || Err(Problem::Conflict);
        let result = link.program(&mouse, &image, &bank, folder.path(), &mut last, busy);
        assert_eq!(result, Err(Problem::Conflict));
        link.bus.battery = 20;
        let result = link.program(&mouse, &image, &bank, folder.path(), &mut last, go);
        assert_eq!(result, Err(Problem::LowBattery));
        link.bus.battery = 82;
        let mut old = image.clone();
        old.slots[4][100] = 0;
        seal(&mut old.slots[4]);
        let result = link.program(&mouse, &old, &bank, folder.path(), &mut last, go);
        assert_eq!(result, Err(Problem::Changed));
        assert_eq!(link.bus.writes, 0);

        link.program(&mouse, &image, &bank, folder.path(), &mut last, go)
            .unwrap();
        assert_eq!(link.bus.writes, 1);
        let image = link.image().unwrap();
        assert_eq!(image.bank(1), Some(bank.clone()));
        assert_eq!(previous(folder.path(), 1).unwrap().snap, 0);
        let result = link.program(&mouse, &image, &bank, folder.path(), &mut last, go);
        assert_eq!(result, Err(Problem::MemorySame));
        bank.snap = 0;
        let result = link.program(&mouse, &image, &bank, folder.path(), &mut last, go);
        assert_eq!(result, Err(Problem::TooSoon));
        assert_eq!(link.bus.writes, 1);
    }

    #[test]
    fn a_write_that_fails_leaves_the_sector_whole() {
        let mut link = fake();
        let mouse = link.read().unwrap();
        let image = link.image().unwrap();
        let mut bank = image.bank(1).unwrap();
        bank.snap = 1;
        let (n, next) = image.prepare(&bank, &mouse).unwrap();
        let old = image.sector(n);

        // Refused before anything is written, then written in part.
        for tear in [Tear::Refuse, Tear::Half] {
            link.bus.tear = Some(tear);
            assert_eq!(link.write_sector(n, old, &next), Err(Problem::Restored));
            assert_eq!(link.image().unwrap(), image);
        }
        // Only the answer is lost.
        link.bus.tear = Some(Tear::Silent);
        assert_eq!(link.write_sector(n, old, &next), Ok(()));
        assert_eq!(link.image().unwrap().bank(1), Some(bank));
    }

    #[test]
    fn a_profile_becomes_the_one_in_use() {
        let mut link = fake();
        let mouse = link.read().unwrap();
        let image = link.image().unwrap();
        // The second one is not offered by the mouse.
        assert_eq!(link.activate(&mouse, &image, 1, go), Err(Problem::Invalid));
        assert_eq!(link.bus.writes, 0);
        let after = link.activate(&mouse, &image, 0, go).unwrap();
        assert!(after.onboard);
        assert_eq!(after.profile, 1);
        // The page still shows the mouse as it was.
        assert_eq!(link.activate(&mouse, &image, 0, go), Err(Problem::Changed));
    }
}
