//! An imitation of the mouse, with the settings and the memory it answers with.

use super::*;
use memory::{seal, sound};

/// How a write in the memory goes wrong.
pub enum Tear {
    Refuse,
    Half,
    Silent,
}

pub struct Fake {
    pub battery: u8,
    pub flash: Vec<Vec<u8>>,
    pub writes: u32,
    pub tear: Option<Tear>,
    tune: Tune,
    staging: (usize, Vec<u8>),
    fail_click: bool,
    other_model: bool,
    onboard: bool,
}

fn sectors() -> Vec<Vec<u8>> {
    let mut sectors = vec![vec![255; 255]; 6];
    for n in 1..=5 {
        sectors[0][(n - 1) * 4..n * 4].copy_from_slice(&[0, n as u8, u8::from(n == 1), 255]);
        let sector = &mut sectors[n];
        sector[..4].copy_from_slice(&[3, 3, 0, 0]);
        for (i, dpi) in [800_u16, 1200, 1600, 2400, 3200].iter().enumerate() {
            let [a, b] = dpi.to_le_bytes();
            sector[4 + 5 * i..9 + 5 * i].copy_from_slice(&[a, b, a, b, 2]);
            sector[48 + 4 * i..52 + 4 * i].copy_from_slice(&[128, 1, 0, 1 << i]);
        }
        sector[34] = 0;
        sector[38..44].copy_from_slice(&[20, 8, 12, 20, 8, 12]);
        sector[44..48].copy_from_slice(&[60, 0, 44, 1]);
    }
    for sector in &mut sectors {
        seal(sector);
    }
    sectors
}

pub fn sample() -> Tune {
    let click = Click {
        point: 5,
        rapid: 2,
        enabled: false,
        force: 3,
    };
    Tune {
        sensor: Sensor {
            x: 800,
            y: 800,
            lod: 2,
        },
        clicks: [click; 2],
        rate: [1000; 2],
        surface: 0,
    }
}

pub fn fake() -> Link<Fake> {
    let bus = Fake {
        battery: 82,
        flash: sectors(),
        writes: 0,
        tear: None,
        tune: sample(),
        staging: (0, Vec::new()),
        fail_click: false,
        other_model: false,
        onboard: false,
    };
    Link::new(bus, WIRELESS)
}

impl Bus for Fake {
    fn send(&mut self, _: &[u8], _: Duration) -> Result<()> {
        panic!("the mouse always answers")
    }

    fn transact(
        &mut self,
        request: &[u8],
        matches: impl Fn(&[u8]) -> bool,
        _: Duration,
    ) -> Result<Vec<u8>> {
        assert_eq!(request.len(), 20);
        assert!(request[3] & 15 > 0);
        let mut answer = vec![0; 20];
        answer[..4].copy_from_slice(&request[..4]);
        let features = [0, NAME, BATTERY, DPI, HITS, PROFILES, RATE, SURFACE];
        let args = &request[4..];
        let tune = &mut self.tune;
        let name = if self.other_model { "PRO X 2" } else { MODEL };
        match (features[usize::from(request[2])], request[3] >> 4) {
            (0, 0) => {
                let feature = u16::from_be_bytes([args[0], args[1]]);
                answer[4] = features.iter().position(|id| *id == feature).unwrap() as u8;
            }
            (NAME, 0) => answer[4] = name.len() as u8,
            (NAME, 1) => {
                let rest = &name.as_bytes()[usize::from(args[0])..];
                let count = rest.len().min(16);
                answer[4..4 + count].copy_from_slice(&rest[..count]);
            }
            (BATTERY, 1) => answer[4] = self.battery,
            (DPI, 2) => answer[7..13].copy_from_slice(&[0, 100, 224, 100, 0xbb, 0x80]),
            (DPI, 5) => {
                answer[5..7].copy_from_slice(&tune.sensor.x.to_be_bytes());
                answer[9..11].copy_from_slice(&tune.sensor.y.to_be_bytes());
                answer[13] = tune.sensor.lod;
            }
            (DPI, 6) => {
                self.writes += 1;
                tune.sensor = Sensor {
                    x: u16::from_be_bytes([args[1], args[2]]),
                    y: u16::from_be_bytes([args[3], args[4]]),
                    lod: args[5],
                };
            }
            (HITS, 0) => answer[5..9].copy_from_slice(&[3, 40, 20, 20]),
            (HITS, 1) => {
                self.writes += 1;
                if std::mem::take(&mut self.fail_click) {
                    return Err(Problem::Slow);
                }
                tune.clicks[usize::from(args[0])] = Click::decode(&args[1..4])?;
            }
            (HITS, 2) => {
                answer[4] = args[0];
                answer[5..8].copy_from_slice(&tune.clicks[usize::from(args[0])].bytes());
            }
            (RATE, 1) => answer[5] = 127,
            (RATE, 2) => {
                let rate = tune.rate[usize::from(args[0])];
                answer[4] = HZ.iter().position(|known| *known == rate).unwrap() as u8;
            }
            (RATE, 3) => {
                self.writes += 1;
                tune.rate[usize::from(request[1] != WIRED)] = HZ[usize::from(args[0])];
            }
            (SURFACE, 0) => answer[5] = 0x80 | tune.surface << 1,
            (SURFACE, 1) => {
                assert_eq!(args[1] & 0x80, 0x80);
                assert_eq!(args[3], 6);
                self.writes += 1;
                tune.surface = (args[1] & 6) >> 1;
            }
            (PROFILES, 0) => answer[4..13].copy_from_slice(&LAYOUT),
            (PROFILES, 1) => {
                self.writes += 1;
                self.onboard = args[0] == 1;
            }
            (PROFILES, 2) => answer[4] = if self.onboard { 1 } else { 2 },
            (PROFILES, 3) => assert_eq!(args[..2], [0, 1]),
            (PROFILES, 4) => answer[5] = 1,
            (PROFILES, 11) => {}
            (PROFILES, 5) => {
                let at = usize::from(args[3]);
                answer[4..].copy_from_slice(&self.flash[usize::from(args[1])][at..at + 16]);
            }
            (PROFILES, 6) => {
                assert_eq!(args[..6], [0, args[1], 0, 0, 0, 255]);
                self.staging = (usize::from(args[1]), Vec::new());
                if matches!(self.tear, Some(Tear::Refuse)) {
                    self.tear = None;
                    return Err(Problem::Slow);
                }
            }
            (PROFILES, 7) => self.staging.1.extend_from_slice(args),
            (PROFILES, 8) => {
                self.writes += 1;
                assert_eq!(self.staging.1.len(), 256);
                assert_eq!(self.staging.1.pop(), Some(255));
                assert!(sound(&self.staging.1));
                let sector = &mut self.flash[self.staging.0];
                match self.tear.take() {
                    Some(Tear::Half) => {
                        sector[..100].copy_from_slice(&self.staging.1[..100]);
                        sector[100..].fill(255);
                        return Err(Problem::Slow);
                    }
                    tear => {
                        *sector = std::mem::take(&mut self.staging.1);
                        if tear.is_some() {
                            return Err(Problem::Slow);
                        }
                    }
                }
            }
            other => panic!("unexpected command {other:?}"),
        }
        assert!(!matches(&answer[..19]));
        assert!(matches(&answer));
        Ok(answer)
    }
}

#[test]
fn broken_sensitivity_ranges_are_refused() {
    assert_eq!(
        grid(&[0, 100, 224, 10, 0, 130, 0, 0]).unwrap(),
        [100, 110, 120, 130]
    );
    for bad in [
        &[0, 100, 224, 0, 0, 130][..],
        &[224, 10, 0, 130],
        &[0, 100, 224, 20, 0, 130],
        &[0, 100, 224, 10],
        &[0, 100, 0, 100],
    ] {
        assert!(grid(bad).is_err());
    }
    assert!(Click::decode(&[40, 21, 20]).is_ok());
    for bytes in [[0, 21, 20], [41, 21, 20], [4, 2, 20], [4, 4, 24], [4, 4, 3]] {
        assert!(Click::decode(&bytes).is_err());
    }
}

#[test]
fn settings_are_put_back_after_a_partial_error() {
    let mut link = fake();
    let before = link.read().unwrap();
    let mut wanted = before.tune;
    wanted.sensor = Sensor {
        x: 400,
        y: 600,
        lod: 3,
    };
    wanted.rate[1] = 2000;
    wanted.surface = 2;
    wanted.clicks[1].point = 1;
    wanted.clicks[0].enabled = true;
    link.bus.fail_click = true;
    assert_eq!(link.apply(&before, wanted), Err(Problem::Restored));
    assert_eq!(before, link.read().unwrap());
    assert_eq!(link.apply(&before, wanted).unwrap().tune, wanted);
    assert_eq!(link.bus.flash, sectors());
    let writes = link.bus.writes;
    assert_eq!(link.apply(&before, before.tune), Err(Problem::Changed));
    assert_eq!(link.bus.writes, writes);
}

#[test]
fn nothing_is_written_on_another_mouse_or_with_wrong_values() {
    let mut link = fake();
    let before = link.read().unwrap();
    let mut wanted = before.tune;
    wanted.sensor.x = 801;
    assert_eq!(link.apply(&before, wanted), Err(Problem::Invalid));
    wanted.sensor.x = 800;
    // The rate of the cable, while the mouse is wireless.
    wanted.rate[0] = 8000;
    assert_eq!(link.apply(&before, wanted), Err(Problem::Invalid));
    link.bus.other_model = true;
    assert_eq!(link.apply(&before, before.tune), Err(Problem::OtherModel));
    assert_eq!(link.bus.writes, 0);
}

#[test]
fn only_one_mouse_of_our_model_is_chosen() {
    let other = || {
        let mut link = fake();
        link.bus.other_model = true;
        link
    };
    assert_eq!(pick([other()]).err(), Some(Problem::OtherModel));
    assert_eq!(pick([fake(), fake()]).err(), Some(Problem::TwoMice));
    assert_eq!(pick(Vec::<Link<Fake>>::new()).err(), Some(Problem::Asleep));
    assert!(pick([other(), fake()]).is_ok());
}
