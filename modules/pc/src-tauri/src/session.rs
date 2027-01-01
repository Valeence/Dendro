//! One session with the sensors, on a thread of its own: a reading each second, and the speeds
//! that follow from it.

use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

use tauri::{AppHandle, Manager};

use crate::{
    curves::{Curve, Engine},
    helper::Helper,
    keeper::{ended, notice, publish, visible, Keeper, Live, Notice},
    problem::Problem,
    sample::{Control, Sample},
    settings::Saved,
};

const TURN: Duration = Duration::from_secs(1);
/// How long a fan turns at full speed to be found.
const LOCATING: Duration = Duration::from_secs(5);

pub enum Request {
    Apply(Curve),
    /// Back to the motherboard.
    Release(usize),
    Locate(usize),
    Stop,
}

pub struct Job {
    pub request: Request,
    pub answer: Sender<Result<(), Problem>>,
}

struct Session<'a> {
    app: &'a AppHandle,
    helper: Helper,
    engine: Engine,
    locating: Option<(usize, Instant)>,
    sample: Sample,
    /// Turns without a reading.
    skipped: u8,
}

/// An error of any of these functions ends the session, and closing the link gives the fans back.
/// What was only refused comes in the inner result.
type Answer = Result<Result<(), Problem>, Problem>;

impl Session<'_> {
    fn busy(&self) -> bool {
        self.engine.active() || self.locating.is_some()
    }

    fn publish(&self) {
        let live = Live {
            sample: self.sample.clone(),
            on: std::array::from_fn(|index| self.engine.curve(index).is_some()),
            locating: self.locating.map(|(index, _)| index),
        };
        publish(self.app, live);
    }

    /// Reads, then sets the fans. Every reading does both, so that no curve is left behind.
    fn turn(&mut self, changes: &[Curve]) -> Answer {
        self.sample = self.helper.read()?;
        self.skipped = 0;
        let mut answer = match self.sample.control {
            _ if changes.is_empty() => Ok(()),
            Control::Ready => Ok(()),
            Control::Conflict => Err(Problem::Conflict),
            Control::None => Err(Problem::NoControl),
        };
        let changes = if answer.is_ok() { changes } else { &[] };
        let mut orders = self.engine.update(&self.sample, changes);
        if let (Err(problem), false) = (&orders, changes.is_empty()) {
            answer = Err(*problem);
            orders = self.engine.update(&self.sample, &[]);
        }
        match orders {
            Ok(orders) => {
                for order in &orders {
                    self.helper.set(order)?;
                }
            }
            Err(problem) => {
                // A measure is missing: a curve cannot be followed any more.
                self.helper.reset()?;
                self.engine.clear();
                self.locating = None;
                let released = true;
                notice(self.app, Notice { problem, released });
            }
        }
        Ok(answer)
    }

    fn tick(&mut self) -> Result<(), Problem> {
        if let Some((index, _)) = self.locating.filter(|(_, end)| *end <= Instant::now()) {
            self.locating = None;
            self.helper.release(index)?;
        }
        // Nobody is looking, and nothing depends on it.
        if !self.busy() && self.skipped < 10 && !visible(self.app) {
            self.skipped += 1;
            if self.skipped.is_multiple_of(3) {
                self.helper.idle()?;
            }
            return Ok(());
        }
        // Without a change, nothing can be refused.
        let _ = self.turn(&[])?;
        self.publish();
        Ok(())
    }

    /// Takes up the curves of the last time.
    fn resume(&mut self) -> Result<(), Problem> {
        let _ = self.turn(&[])?;
        let curves = self.app.state::<Keeper>().settings().on();
        if self.sample.control != Control::None && !curves.is_empty() {
            let (sound, refused): (Vec<_>, Vec<_>) = curves
                .into_iter()
                .map(|curve| (curve, Engine::check(&curve, &self.sample)))
                .partition(|(_, check)| check.is_ok());
            let sound: Vec<Curve> = sound.into_iter().map(|(curve, _)| curve).collect();
            let answer = self.turn(&sound)?;
            let refused = refused.into_iter().find_map(|(_, check)| check.err());
            if let Some(problem) = answer.err().or(refused) {
                let released = false;
                notice(self.app, Notice { problem, released });
            }
        }
        self.publish();
        Ok(())
    }

    fn apply(&mut self, curve: Curve) -> Answer {
        if !curve.valid() {
            return Ok(Err(Problem::Curve));
        }
        let index = curve.index;
        // The helper takes a fan as one kind only.
        let other = |known: &Curve| known.kind != curve.kind;
        let located = self.locating.is_some_and(|(found, _)| found == index);
        if located || self.engine.curve(index).is_some_and(other) {
            self.locating.take_if(|_| located);
            self.engine.remove(index);
            self.helper.release(index)?;
        }
        if let Err(problem) = self.turn(&[curve])? {
            return Ok(Err(problem));
        }
        Ok(self.app.state::<Keeper>().change(|settings| {
            let name = settings.get(index).map(|saved| saved.name.clone());
            settings.with(Saved {
                name: name.unwrap_or_default(),
                on: true,
                curve,
            })
        }))
    }

    fn release(&mut self, index: usize) -> Answer {
        self.helper.release(index)?;
        self.engine.remove(index);
        self.locating.take_if(|(found, _)| *found == index);
        let keeper = self.app.state::<Keeper>();
        Ok(keeper.change(|settings| Some(settings.off(index))))
    }

    fn locate(&mut self, index: usize) -> Answer {
        if let Some((before, _)) = self.locating.take() {
            self.helper.release(before)?;
            if before == index {
                return Ok(Ok(()));
            }
        }
        let _ = self.turn(&[])?;
        match self.sample.control {
            Control::Ready => {}
            Control::Conflict => return Ok(Err(Problem::Conflict)),
            Control::None => return Ok(Err(Problem::NoControl)),
        }
        match self.engine.locate(&self.sample, index) {
            Ok(order) => {
                self.helper.set(&order)?;
                self.locating = Some((index, Instant::now() + LOCATING));
                Ok(Ok(()))
            }
            Err(problem) => Ok(Err(problem)),
        }
    }
}

/// Answers the user and keeps the curves going until the link breaks or the program ends.
fn serve(session: &mut Session, jobs: &Receiver<Job>) -> Result<Option<Job>, Problem> {
    session.resume()?;
    let mut next = Instant::now() + TURN;
    loop {
        match jobs.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(job) => {
                let answer = match job.request {
                    Request::Apply(curve) => session.apply(curve),
                    Request::Release(index) => session.release(index),
                    Request::Locate(index) => session.locate(index),
                    Request::Stop => return Ok(Some(job)),
                };
                session.publish();
                let told = match &answer {
                    Ok(answer) => *answer,
                    Err(problem) => Err(*problem),
                };
                let _ = job.answer.send(told);
                answer?.ok();
            }
            Err(RecvTimeoutError::Timeout) => {
                session.tick()?;
                next = Instant::now() + TURN;
            }
            Err(RecvTimeoutError::Disconnected) => return Ok(None),
        }
    }
}

pub fn run(app: &AppHandle, jobs: &Receiver<Job>) {
    let mut session = match Helper::start() {
        Ok(helper) => Session {
            app,
            helper,
            engine: Engine::default(),
            locating: None,
            sample: Sample::default(),
            skipped: 0,
        },
        Err(problem) => {
            let released = false;
            notice(app, Notice { problem, released });
            ended(app);
            return;
        }
    };
    match serve(&mut session, jobs) {
        Ok(stop) => {
            let answer = session.helper.stop();
            if let Some(job) = stop {
                let _ = job.answer.send(answer);
            }
        }
        Err(problem) => {
            let released = session.busy();
            drop(session);
            notice(app, Notice { problem, released });
            ended(app);
        }
    }
}
