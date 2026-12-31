//! How fast each fan turns. Nothing here touches the hardware: a reading goes in, orders come out.

use serde::{Deserialize, Serialize};

use crate::{
    problem::Problem,
    sample::{Fan, Sample},
};

/// The fan outputs of the motherboard this was checked on.
pub const OUTPUTS: usize = 7;
/// The one it keeps for a pump.
pub const PUMP_OUTPUT: usize = 6;

/// The temperatures at which a curve has a point.
const DEGREES: [f32; 5] = [35., 50., 65., 75., 85.];
/// How much a fan may slow down from one reading to the next. It speeds up at once.
const FALL: u8 = 5;
/// An ordinary fan does not turn that fast, a pump does.
const PUMP_SPEED: f32 = 2800.;
/// The processor is too hot to try anything with the fans.
const WARM: f32 = 75.;

/// What is plugged in. It decides the lowest speed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Fan,
    /// The fans of a watercooling radiator.
    Radiator,
    Pump,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    #[default]
    Cpu,
    Gpu,
}

/// The curve of one output.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    pub index: usize,
    pub kind: Kind,
    pub source: Source,
    /// The speed, in percent, at 35, 50, 65, 75 and 85 °C.
    pub points: [u8; 5],
}

/// A speed to ask of the helper, which checks it again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Order {
    pub index: usize,
    pub kind: Kind,
    pub duty: u8,
}

pub fn floor(index: usize, kind: Kind) -> u8 {
    match kind {
        _ if index == PUMP_OUTPUT => 80,
        Kind::Fan => 40,
        Kind::Radiator => 50,
        Kind::Pump => 80,
    }
}

fn at(points: &[u8; 5], temperature: f32) -> u8 {
    let last = DEGREES.len() - 1;
    if temperature <= DEGREES[0] {
        return points[0];
    }
    for i in 1..=last {
        if temperature < DEGREES[i] {
            let share = (temperature - DEGREES[i - 1]) / (DEGREES[i] - DEGREES[i - 1]);
            let (low, high) = (f32::from(points[i - 1]), f32::from(points[i]));
            return (low + share * (high - low)).round() as u8;
        }
    }
    points[last]
}

impl Curve {
    /// The one offered first: quiet when cool, scaled to what the fan may do.
    pub fn usual(fan: &Fan) -> Self {
        let kind = if like_a_pump(fan) {
            Kind::Pump
        } else {
            Kind::Fan
        };
        let low = u16::from(floor(fan.index, kind));
        let scaled = |point: u16| (low + ((100 - low) * (point - 40) + 30) / 60) as u8;
        Self {
            index: fan.index,
            kind,
            source: Source::Cpu,
            points: [40, 50, 65, 82, 100].map(scaled),
        }
    }

    /// Rising, never under the lowest speed, and at full speed when it is hot.
    pub fn valid(&self) -> bool {
        self.index < OUTPUTS
            && self.points.is_sorted()
            && self.points[0] >= floor(self.index, self.kind)
            && self.points[4] == 100
            // What cools the processor cannot follow anything else.
            && (self.kind == Kind::Fan || self.source == Source::Cpu)
    }

    fn duty(&self, sample: &Sample) -> Result<u8, Problem> {
        if !self.valid() {
            return Err(Problem::Curve);
        }
        let cpu = sample.cpu.temperature.ok_or(Problem::Stale)?;
        turning(sample, self.index)?;
        match self.source {
            Source::Cpu => Ok(at(&self.points, cpu)),
            Source::Gpu => {
                let gpu = sample.graphics().ok_or(Problem::Graphics)?;
                // A cool graphics card must not leave a hot processor without air.
                let low = floor(self.index, self.kind);
                let guard = [low, low, low, low.max(85), 100];
                Ok(at(&self.points, gpu).max(at(&guard, cpu)))
            }
        }
    }
}

fn turning(sample: &Sample, index: usize) -> Result<&Fan, Problem> {
    sample
        .fan(index)
        .filter(|fan| fan.rpm.is_some_and(|rpm| rpm > 0.) && fan.duty.is_some())
        .ok_or(Problem::Still)
}

/// Whether this output looks like the one of a pump, which must be treated as such.
fn like_a_pump(fan: &Fan) -> bool {
    fan.index == PUMP_OUTPUT || fan.rpm.is_some_and(|rpm| rpm >= PUMP_SPEED)
}

#[derive(Clone, Copy)]
struct Rule {
    curve: Curve,
    sent: Option<u8>,
}

/// The curves in force.
#[derive(Default)]
pub struct Engine {
    rules: [Option<Rule>; OUTPUTS],
}

impl Engine {
    pub fn active(&self) -> bool {
        self.rules.iter().any(Option::is_some)
    }

    pub fn curve(&self, index: usize) -> Option<&Curve> {
        Some(&self.rules.get(index)?.as_ref()?.curve)
    }

    pub fn remove(&mut self, index: usize) {
        if let Some(rule) = self.rules.get_mut(index) {
            *rule = None;
        }
    }

    pub fn clear(&mut self) {
        self.rules = Default::default();
    }

    /// Whether this curve could start now.
    pub fn check(curve: &Curve, sample: &Sample) -> Result<(), Problem> {
        curve.duty(sample)?;
        let fan = turning(sample, curve.index)?;
        if curve.kind != Kind::Pump && like_a_pump(fan) {
            return Err(Problem::Protected);
        }
        Ok(())
    }

    /// The orders that follow from a reading, with these curves added or replaced. All or none:
    /// one missing measure leaves everything as it was.
    pub fn update(&mut self, sample: &Sample, changes: &[Curve]) -> Result<Vec<Order>, Problem> {
        let mut next = self.rules;
        for curve in changes {
            let known = next.get(curve.index).ok_or(Problem::Curve)?;
            // One that already runs may have sped up since.
            if known.is_none() {
                Self::check(curve, sample)?;
            }
            next[curve.index] = Some(Rule {
                curve: *curve,
                sent: known.and_then(|rule| rule.sent),
            });
        }
        let mut orders = Vec::new();
        for rule in next.iter_mut().flatten() {
            let wanted = rule.curve.duty(sample)?;
            let measured = turning(sample, rule.curve.index)?.duty.unwrap_or(100.);
            // Even at the start, a fan slows down little by little from where it really is.
            let before = rule.sent.unwrap_or(measured.round() as u8);
            let duty = wanted.max(before.saturating_sub(FALL));
            if rule.sent != Some(duty) {
                orders.push(Order {
                    index: rule.curve.index,
                    kind: rule.curve.kind,
                    duty,
                });
                rule.sent = Some(duty);
            }
        }
        self.rules = next;
        Ok(orders)
    }

    /// Full speed for a moment, to find a fan by ear. Never a pump, never when it is hot.
    pub fn locate(&self, sample: &Sample, index: usize) -> Result<Order, Problem> {
        let fan = turning(sample, index)?;
        if like_a_pump(fan) {
            return Err(Problem::Protected);
        }
        match sample.cpu.temperature {
            None => Err(Problem::Stale),
            Some(cpu) if cpu >= WARM => Err(Problem::Hot),
            Some(_) if self.curve(index).is_some() => Err(Problem::NoControl),
            Some(_) => Ok(Order {
                index,
                kind: Kind::Fan,
                duty: 100,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::example;

    fn curve(index: usize, points: [u8; 5]) -> Curve {
        Curve {
            index,
            kind: Kind::Fan,
            source: Source::Cpu,
            points,
        }
    }

    const EVEN: [u8; 5] = [40, 50, 65, 82, 100];

    #[test]
    fn a_curve_goes_straight_from_point_to_point() {
        for (temperature, duty) in [
            (1., 40),
            (35., 40),
            (42.5, 45),
            (50., 50),
            (57.5, 58),
            (74.9, 82),
            (75., 82),
            (80., 91),
            (85., 100),
            (130., 100),
        ] {
            assert_eq!(at(&EVEN, temperature), duty, "{temperature}");
        }
    }

    #[test]
    fn the_usual_curve_suits_each_fan() {
        for fan in &example().fans {
            let curve = Curve::usual(fan);
            assert!(curve.valid());
            let pump = fan.index == PUMP_OUTPUT;
            assert_eq!(curve.kind == Kind::Pump, pump);
            let points = if pump { [80, 83, 88, 94, 100] } else { EVEN };
            assert_eq!(curve.points, points);
        }
    }

    #[test]
    fn a_curve_under_the_lowest_speed_is_refused() {
        assert!(curve(0, EVEN).valid());
        for points in [
            [39, 50, 65, 82, 100],
            [40, 50, 49, 82, 100],
            [40, 50, 65, 82, 99],
        ] {
            assert!(!curve(0, points).valid());
        }
        assert!(!curve(7, EVEN).valid());
        // The pump output keeps its own minimum, whatever it is said to be.
        assert!(!curve(6, EVEN).valid());
        let high = [80, 80, 85, 90, 100];
        assert!(curve(6, high).valid());
        for (kind, lowest) in [(Kind::Radiator, 50), (Kind::Pump, 80)] {
            let mut points = [lowest, 90, 90, 90, 100];
            let checked = |points, source| Curve {
                kind,
                source,
                ..curve(1, points)
            };
            assert!(checked(points, Source::Cpu).valid());
            assert!(!checked(points, Source::Gpu).valid());
            points[0] -= 1;
            assert!(!checked(points, Source::Cpu).valid());
        }
    }

    #[test]
    fn speeds_rise_at_once_and_fall_slowly() {
        let mut sample = example();
        let mut engine = Engine::default();
        assert!(engine.update(&sample, &[]).unwrap().is_empty());
        assert!(!engine.active());

        // At 54 °C the curve asks for 54 %, and the fan turns at 52 %.
        let duty = |orders: Vec<Order>| orders.iter().map(|o| o.duty).collect::<Vec<_>>();
        assert_eq!(
            duty(engine.update(&sample, &[curve(0, EVEN)]).unwrap()),
            [54]
        );
        assert_eq!(duty(engine.update(&sample, &[]).unwrap()), [0; 0]);
        sample.cpu.temperature = Some(85.);
        assert_eq!(duty(engine.update(&sample, &[]).unwrap()), [100]);
        sample.cpu.temperature = Some(35.);
        for expected in [95, 90, 85] {
            assert_eq!(duty(engine.update(&sample, &[]).unwrap()), [expected]);
        }
        // Taking control starts from the speed measured, not from the curve.
        let mut fresh = Engine::default();
        sample.fans[0].duty = Some(90.);
        assert_eq!(
            duty(fresh.update(&sample, &[curve(0, EVEN)]).unwrap()),
            [85]
        );
    }

    #[test]
    fn a_graphics_curve_still_protects_the_processor() {
        let mut sample = example();
        let follow = Curve {
            source: Source::Gpu,
            ..curve(0, EVEN)
        };
        for (cpu, gpu, duty) in [
            (40., 35., 40),
            (40., 75., 82),
            (65., 35., 40),
            (75., 35., 85),
            (85., 35., 100),
        ] {
            sample.cpu.temperature = Some(cpu);
            sample.gpus[1].temperature = Some(gpu);
            assert_eq!(follow.duty(&sample), Ok(duty), "{cpu} {gpu}");
        }
        sample.gpus[1].temperature = None;
        assert_eq!(follow.duty(&sample), Err(Problem::Graphics));
        // The other card does not count.
        assert!(sample.gpus[0].temperature.is_some());
    }

    #[test]
    fn one_missing_measure_changes_nothing() {
        let mut sample = example();
        let mut engine = Engine::default();
        engine.update(&sample, &[curve(0, EVEN)]).unwrap();
        assert_eq!(
            engine.update(&sample, &[curve(1, EVEN), curve(4, EVEN)]),
            Err(Problem::Still)
        );
        assert!(engine.curve(1).is_none() && engine.curve(0).is_some());
        sample.cpu.temperature = None;
        assert_eq!(engine.update(&sample, &[]), Err(Problem::Stale));
        sample.cpu.temperature = Some(50.);
        sample.fans[0].rpm = Some(0.);
        assert_eq!(engine.update(&sample, &[]), Err(Problem::Still));
        engine.remove(0);
        assert!(engine.update(&sample, &[]).unwrap().is_empty());
    }

    #[test]
    fn what_looks_like_a_pump_is_not_an_ordinary_fan() {
        let mut sample = example();
        let high = [80, 80, 85, 90, 100];
        let mut engine = Engine::default();
        assert_eq!(
            engine.update(&sample, &[curve(6, high)]),
            Err(Problem::Protected)
        );
        let pump = Curve {
            kind: Kind::Pump,
            ..curve(6, high)
        };
        assert!(engine.update(&sample, &[pump]).is_ok());

        // A fan that speeds up once under control is left alone.
        engine.update(&sample, &[curve(0, EVEN)]).unwrap();
        sample.fans[0].rpm = Some(3000.);
        assert!(engine.update(&sample, &[]).is_ok());
        assert!(engine
            .update(&sample, &[curve(0, [50, 50, 60, 80, 100])])
            .is_ok());
        sample.fans[1].rpm = Some(3000.);
        assert_eq!(
            engine.update(&sample, &[curve(1, EVEN)]),
            Err(Problem::Protected)
        );
    }

    #[test]
    fn only_a_free_fan_can_be_located() {
        let mut sample = example();
        let mut engine = Engine::default();
        assert_eq!(engine.locate(&sample, 0).unwrap().duty, 100);
        assert_eq!(engine.locate(&sample, 4), Err(Problem::Still));
        assert_eq!(engine.locate(&sample, 6), Err(Problem::Protected));
        engine.update(&sample, &[curve(0, EVEN)]).unwrap();
        assert_eq!(engine.locate(&sample, 0), Err(Problem::NoControl));
        sample.cpu.temperature = Some(75.);
        assert_eq!(engine.locate(&sample, 1), Err(Problem::Hot));
    }
}
