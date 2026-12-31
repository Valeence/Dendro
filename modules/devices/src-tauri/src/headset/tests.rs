use super::*;

fn flat(target: usize) -> Curve {
    let hz = if target == MIC {
        [80, 150, 250, 400, 800, 1500, 2500, 5000, 10000, 19000]
    } else {
        [20, 50, 125, 250, 500, 1000, 2500, 5000, 10000, 20000]
    };
    hz.map(|hz| Band { hz, q: 22, gain: 0 })
}

pub fn sample() -> Tune {
    let channel = Channel {
        level: 16,
        mute: false,
    };
    Tune {
        volume: Some(7),
        gate: Some(2),
        side: Some(2),
        light: Some(25),
        eq: [Some(flat(MIC)), Some(flat(HEAD))],
        mixer: Some([channel; 5]),
    }
}

/// An imitation of the base.
struct Base {
    tune: Tune,
    writes: Vec<u8>,
    fail: Option<u8>,
    drop_light_after_gate: bool,
}

impl Bus for Base {
    fn send(&mut self, request: &[u8], _: Duration) -> Result<()> {
        assert_eq!(request.len(), 64);
        let op = request[4];
        self.writes.push(op);
        let args = &request[6..3 + usize::from(request[2])];
        let tune = &mut self.tune;
        match (op, request[5]) {
            (VOLUME, 0x1b) => {
                assert_eq!(args[0], 255);
                tune.volume = Some(args[1]);
            }
            (LED, 0x1c) => tune.light = Some(args[0]),
            (SIDE, 0x1c) => {
                assert_eq!(args[..2], [1, 255]);
                tune.side = Some(args[2]);
            }
            (GATE, 0x2d) => {
                tune.gate = Some(args[0]);
                if self.drop_light_after_gate {
                    tune.light = Some(0);
                }
            }
            (EQ, 0x2c) => {
                assert_eq!(args[1..3], [3, 0]);
                tune.eq[usize::from(args[0])] = Some(parse_eq(&args[2..])?);
            }
            (STREAM, 0x6d) => {
                assert_eq!(args[0], 0);
                tune.mixer = Some(parse_mix(&args[1..])?);
            }
            other => panic!("unexpected write {other:?}"),
        }
        if self.fail == Some(op) {
            self.fail = None;
            return Err(Problem::Slow);
        }
        Ok(())
    }

    fn transact(
        &mut self,
        request: &[u8],
        matches: impl Fn(&[u8]) -> bool,
        _: Duration,
    ) -> Result<Vec<u8>> {
        let tune = &self.tune;
        let data = match (request[4], request[5]) {
            (BATTERY, 12) => vec![74, 0, 1],
            (VOLUME, 12) => vec![1, 255, tune.volume.unwrap()],
            (SIDE, 12) => vec![1, 1, 255, tune.side.unwrap()],
            (MIX, 12) => vec![6],
            (STREAM, 0x5e) => encode_mix(&tune.mixer.unwrap())[1..].to_vec(),
            (LED, 12) => vec![tune.light.unwrap()],
            (GATE, 12) => vec![tune.gate.unwrap()],
            (EQ, 0x1c) => {
                let i = usize::from(request[6]);
                assert_eq!(request[7], 3);
                encode_eq(i, &tune.eq[i].unwrap())[2..].to_vec()
            }
            other => panic!("unexpected read {other:?}"),
        };
        let answer = packet(request[4], request[5], &data)?.to_vec();
        assert!(matches(&answer));
        assert!(!matches(&answer[..5]));
        Ok(answer)
    }
}

fn fake() -> Link<Base> {
    Link(Base {
        tune: sample(),
        writes: vec![],
        fail: None,
        drop_light_after_gate: false,
    })
}

#[test]
fn each_setting_is_checked_and_put_back_in_reverse() {
    let mut link = fake();
    let mut wanted = sample();
    wanted.volume = Some(5);
    wanted.side = Some(0);
    wanted.gate = Some(4);
    wanted.light = Some(30);
    wanted.eq[MIC].as_mut().unwrap()[2].gain = -55;
    wanted.eq[HEAD].as_mut().unwrap()[7].q = 49;
    wanted.mixer.as_mut().unwrap()[3].mute = true;
    link.0.fail = Some(STREAM);
    assert_eq!(link.apply(&sample(), &wanted), Err(Problem::Restored));
    assert_eq!(link.0.tune, sample());
    assert_eq!(
        link.0.writes,
        [LED, GATE, SIDE, STREAM, STREAM, SIDE, GATE, LED]
    );
    assert_eq!(link.apply(&sample(), &wanted).unwrap().tune, wanted);
    assert_eq!(link.0.writes.last(), Some(&VOLUME));
}

#[test]
fn a_setting_undone_by_the_next_one_is_noticed() {
    let mut link = fake();
    let mut wanted = sample();
    wanted.light = Some(30);
    wanted.gate = Some(4);
    link.0.drop_light_after_gate = true;
    assert_eq!(link.apply(&sample(), &wanted), Err(Problem::Restored));
    assert_eq!(link.0.tune, sample());
    assert_eq!(link.0.writes, [LED, GATE, GATE, LED]);
}

#[test]
fn nothing_is_written_when_a_value_is_wrong_or_has_changed() {
    let mut link = fake();
    let mut wanted = sample();
    wanted.volume = Some(22);
    assert_eq!(link.apply(&sample(), &wanted), Err(Problem::Invalid));
    wanted.volume = None;
    assert_eq!(link.apply(&sample(), &wanted), Err(Problem::Invalid));
    wanted.volume = Some(5);
    link.0.tune.volume = Some(6);
    assert_eq!(link.apply(&sample(), &wanted), Err(Problem::Changed));
    assert!(link.0.writes.is_empty());
    // The wheel of the headset does not prevent changing the rest.
    wanted = sample();
    wanted.light = Some(20);
    let after = link.apply(&sample(), &wanted).unwrap();
    assert_eq!(after.tune.volume, Some(6));
    assert_eq!(link.0.writes, [LED]);
}

#[test]
fn an_answer_that_makes_no_sense_is_not_shown() {
    let mut link = fake();
    link.0.tune.light = Some(101);
    let reading = link.read().unwrap();
    assert_eq!(reading.tune.light, None);
    assert_eq!(reading.tune.volume, Some(7));
}

#[test]
fn damaged_packets_are_refused() {
    let mut curve = flat(HEAD);
    curve[0].gain = -120;
    curve[9].gain = 120;
    let bytes = encode_eq(HEAD, &curve);
    assert_eq!(bytes.len(), 53);
    assert_eq!(bytes[7], 0);
    assert_eq!(bytes[52], 240);
    assert_eq!(parse_eq(&bytes[2..]), Ok(curve));
    curve[1].q = 0;
    assert!(!valid_curve(&curve));
    assert!(parse_eq(&bytes[..43]).is_err());
    assert!(parse_mix(&[0; 15]).is_err());
    let mut block = packet(LED, 12, &[25]).unwrap();
    for length in [0, 1, 2, 63, 255] {
        block[2] = length;
        assert!(response(&block, LED, 12).is_none());
    }
}
