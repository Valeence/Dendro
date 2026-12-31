//! What the module asks of its elevated side, in which order it is done, and how the answer comes
//! back. Everything stops as soon as the PC is no longer in the state that was confirmed.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::policy::{is_token, Scan, MAX_SELECTION};

/// Starts this program as its own elevated side.
pub const ELEVATED_ARGUMENT: &str = "--components-elevated";

const INSTALL: &str = "install";
const RETURN: &str = "return";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Task {
    /// Keys of the offers to install.
    Install(Vec<String>),
    /// Fingerprint of the device whose previous driver is put back.
    Return(String),
}

/// The command line can be read and written by any program of the same user, so it only holds
/// opaque values: the elevated side finds the drivers and the devices again on its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub folder: String,
    pub task: Task,
}

impl Request {
    pub fn arguments(&self) -> String {
        let (mode, keys) = match &self.task {
            Task::Install(keys) => (INSTALL, keys.join(" ")),
            Task::Return(key) => (RETURN, key.clone()),
        };
        format!("{ELEVATED_ARGUMENT} {} {mode} {keys}", self.folder)
    }

    /// Reads what follows `ELEVATED_ARGUMENT`.
    pub fn parse(arguments: &[String]) -> Option<Self> {
        let [folder, mode, keys @ ..] = arguments else {
            return None;
        };
        let distinct = keys.iter().collect::<BTreeSet<_>>().len() == keys.len();
        if !is_token(folder, 32) || !distinct || !keys.iter().all(|key| is_token(key, 64)) {
            return None;
        }
        let task = match (mode.as_str(), keys) {
            (INSTALL, [_, ..]) if keys.len() <= MAX_SELECTION => Task::Install(keys.to_vec()),
            (RETURN, [key]) => Task::Return(key.clone()),
            _ => return None,
        };
        Some(Self {
            folder: folder.clone(),
            task,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    #[default]
    Done,
    /// The user said no to Windows.
    Declined,
    Game,
    Changed,
    Backup,
    Download,
    Installation,
    Busy,
    Admin,
    Search,
    /// The elevated side ended without a proper answer.
    Lost,
    Restart,
    NoPrevious,
    Return,
}

impl Status {
    /// Their order is the code they travel under.
    const ALL: [Self; 14] = [
        Self::Done,
        Self::Declined,
        Self::Game,
        Self::Changed,
        Self::Backup,
        Self::Download,
        Self::Installation,
        Self::Busy,
        Self::Admin,
        Self::Search,
        Self::Lost,
        Self::Restart,
        Self::NoPrevious,
        Self::Return,
    ];
}

/// The answer of the elevated side. It travels as its exit code, which no other program of the
/// user can write, unlike a file or a pipe.
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report {
    pub status: Status,
    pub done: usize,
    pub backup: bool,
    pub restart: bool,
    /// Which driver of the selection stopped everything before anything was installed.
    pub culprit: Option<usize>,
}

impl Report {
    pub fn failure(status: Status) -> Self {
        Self {
            status,
            ..Default::default()
        }
    }

    fn stop(mut self, status: Status) -> Self {
        self.status = status;
        self
    }

    fn blame(mut self, position: usize, status: Status) -> Self {
        self.culprit = Some(position);
        self.stop(status)
    }

    /// Whether a driver may no longer be the one from before.
    pub fn may_have_changed(&self) -> bool {
        self.done > 0 || matches!(self.status, Status::Installation | Status::Return)
    }

    pub fn encode(self) -> u32 {
        0x6000_0000
            | self.status as u32
            | ((self.done as u32) << 8)
            | ((self.backup as u32) << 16)
            | ((self.restart as u32) << 17)
            | (self.culprit.map_or(0, |index| index as u32 + 1) << 18)
    }

    /// Anything that cannot be an answer to this task is `Lost`.
    pub fn decode(code: u32, task: &Task) -> Self {
        use Status::*;
        let lost = Self::failure(Lost);
        let Some(&status) = Status::ALL.get((code & 0xFF) as usize) else {
            return lost;
        };
        let report = Self {
            status,
            done: ((code >> 8) & 0xFF) as usize,
            backup: code & 0x1_0000 != 0,
            restart: code & 0x2_0000 != 0,
            culprit: (((code >> 18) & 15) as usize).checked_sub(1),
        };
        if report.encode() != code || (status == Restart && !report.restart) {
            return lost;
        }
        let count = match task {
            Task::Install(keys) => keys.len(),
            Task::Return(_) => 1,
        };
        let culprit_fits = report.culprit.is_none_or(|index| {
            matches!(task, Task::Install(_))
                && index < count
                && report.done == 0
                && !report.restart
                && matches!(status, Download | Changed)
        });
        let count_fits = match task {
            Task::Install(_) => status != Done || report.done == count,
            Task::Return(_) => {
                !matches!(status, Done | Restart) || (report.done == 1 && report.backup)
            }
        };
        if report.done <= count && culprit_fits && count_fits {
            report
        } else {
            lost
        }
    }
}

/// What the elevated side is doing, for display only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Step {
    /// Windows is asking the user for permission.
    Permission,
    Checking,
    Backup,
    Download,
    Install,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub step: Step,
    /// Which driver, from 1, or 0 when the step is about all of them.
    pub at: usize,
    pub of: usize,
}

impl Progress {
    pub fn new(step: Step) -> Self {
        Self { step, at: 0, of: 0 }
    }

    pub fn encode(self) -> String {
        let step = match self.step {
            Step::Permission => "permission",
            Step::Checking => "checking",
            Step::Backup => "backup",
            Step::Download => "download",
            Step::Install => "install",
        };
        format!("{step} {} {}", self.at, self.of)
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut words = text.split(' ');
        let step = match words.next()? {
            "checking" => Step::Checking,
            "backup" => Step::Backup,
            "download" => Step::Download,
            "install" => Step::Install,
            _ => return None,
        };
        let mut number = || words.next()?.parse::<usize>().ok();
        let (at, of) = (number()?, number()?);
        (words.next().is_none() && at <= of && of <= MAX_SELECTION).then_some(Self { step, at, of })
    }
}

/// What the installation needs from Windows, so its order can be tested without it.
pub trait Engine {
    fn tell(&mut self, progress: Progress);
    fn playing(&mut self) -> bool;
    fn ready(&mut self) -> bool;
    /// Whether the offer and its device still are the ones this key stands for.
    fn current(&mut self, index: usize, key: &str) -> bool;
    fn backup(&mut self, packages: &[String]) -> bool;
    fn download(&mut self, index: usize) -> bool;
    /// Whether it worked, and whether Windows has to be restarted.
    fn install(&mut self, index: usize) -> (bool, bool);
}

pub fn install(engine: &mut impl Engine, scan: &Scan, keys: &[String]) -> Report {
    let mut report = Report::default();
    let Some(plan) = scan.plan(keys) else {
        return report.stop(Status::Changed);
    };
    if engine.playing() {
        return report.stop(Status::Game);
    }
    if !engine.ready() {
        return report.stop(Status::Busy);
    }
    let selection: Vec<_> = plan.iter().copied().zip(keys).enumerate().collect();
    let progress = |step, position| Progress {
        step,
        at: position + 1,
        of: keys.len(),
    };

    let mut packages = BTreeSet::new();
    for &(position, (index, key)) in &selection {
        if !engine.current(index, key) {
            return report.blame(position, Status::Changed);
        }
        let device = scan.offers[index].device.map(|index| &scan.devices[index]);
        packages.extend(device.and_then(|device| device.oem()));
    }
    if !packages.is_empty() {
        engine.tell(Progress::new(Step::Backup));
        if !engine.backup(&packages.into_iter().collect::<Vec<_>>()) {
            return report.stop(Status::Backup);
        }
        report.backup = true;
    }

    // Everything is downloaded before the first installation, which may be the network card.
    for &(position, (index, key)) in &selection {
        if engine.playing() {
            return report.stop(Status::Game);
        }
        if !engine.current(index, key) {
            return report.blame(position, Status::Changed);
        }
        engine.tell(progress(Step::Download, position));
        if !engine.download(index) {
            return report.blame(position, Status::Download);
        }
    }

    for &(position, (index, key)) in &selection {
        if !engine.ready() {
            return report.stop(Status::Busy);
        }
        if !engine.current(index, key) {
            return report.stop(Status::Changed);
        }
        if engine.playing() {
            return report.stop(Status::Game);
        }
        engine.tell(progress(Step::Install, position));
        let (installed, restart) = engine.install(index);
        report.restart = restart;
        if !installed {
            return report.stop(Status::Installation);
        }
        report.done += 1;
        if restart {
            return report.stop(Status::Restart);
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::tests::example;

    fn arguments(text: &str) -> Vec<String> {
        text.split(' ').skip(1).map(String::from).collect()
    }

    #[test]
    fn only_bounded_opaque_values_reach_the_elevated_side() {
        let folder = "0123456789abcdef".repeat(2);
        let keys: Vec<String> = (0..MAX_SELECTION).map(|i| format!("{i:064x}")).collect();
        for task in [Task::Install(keys.clone()), Task::Return(keys[0].clone())] {
            let request = Request {
                folder: folder.clone(),
                task,
            };
            assert_eq!(
                Request::parse(&arguments(&request.arguments())),
                Some(request)
            );
        }
        let all = keys.join(" ");
        for wrong in [
            "- ".to_string(),
            format!("- {folder}"),
            format!("- {folder} install"),
            format!("- {folder} return"),
            format!("- {folder} remove {}", keys[0]),
            format!("- {folder} return {} {}", keys[0], keys[1]),
            format!("- {folder} install {} {}", keys[0], keys[0]),
            format!("- {folder} install {all} {:064x}", 99),
            format!("- {folder} install {}", "A".repeat(64)),
            format!(r"- {folder} install C:\driver.inf"),
            format!(r"- ..\{} install {}", &folder[3..], keys[0]),
        ] {
            assert_eq!(Request::parse(&arguments(&wrong)), None, "{wrong}");
        }
    }

    #[derive(Default)]
    struct Fake {
        events: Vec<String>,
        fault: Status,
        checks: usize,
    }

    impl Engine for Fake {
        fn tell(&mut self, progress: Progress) {
            assert_eq!(Progress::parse(&progress.encode()), Some(progress));
        }
        fn playing(&mut self) -> bool {
            self.fault == Status::Game && self.events.len() >= 3
        }
        fn ready(&mut self) -> bool {
            self.fault != Status::Busy
        }
        fn current(&mut self, _index: usize, _key: &str) -> bool {
            self.checks += 1;
            !(self.fault == Status::Changed && self.checks >= 5)
        }
        fn backup(&mut self, packages: &[String]) -> bool {
            assert_eq!(packages, ["oem0.inf", "oem1.inf"]);
            self.events.push("B".into());
            self.fault != Status::Backup
        }
        fn download(&mut self, index: usize) -> bool {
            self.events.push(format!("D{index}"));
            !(self.fault == Status::Download && index == 1)
        }
        fn install(&mut self, index: usize) -> (bool, bool) {
            self.events.push(format!("I{index}"));
            (
                self.fault != Status::Installation,
                self.fault == Status::Restart,
            )
        }
    }

    #[test]
    fn everything_stops_at_the_first_doubt() {
        let scan = example(2);
        let keys: Vec<String> = scan.offers.iter().map(|offer| offer.key.clone()).collect();
        let task = Task::Install(keys.clone());
        for (fault, done, culprit, events) in [
            (Status::Done, 2, None, "B D0 D1 I0 I1"),
            (Status::Busy, 0, None, ""),
            (Status::Game, 0, None, "B D0 D1"),
            (Status::Changed, 0, None, "B D0 D1"),
            (Status::Backup, 0, None, "B"),
            (Status::Download, 0, Some(1), "B D0 D1"),
            (Status::Installation, 0, None, "B D0 D1 I0"),
            (Status::Restart, 1, None, "B D0 D1 I0"),
        ] {
            let mut engine = Fake {
                fault,
                ..Default::default()
            };
            let report = install(&mut engine, &scan, &keys);
            assert_eq!(
                (report.status, report.done, report.culprit),
                (fault, done, culprit)
            );
            assert_eq!(engine.events.join(" "), events);
            assert_eq!(Report::decode(report.encode(), &task), report);
        }
        let unknown = install(&mut Fake::default(), &scan, &["0".repeat(64)]);
        assert_eq!(unknown.status, Status::Changed);
    }

    #[test]
    fn an_impossible_answer_is_lost() {
        let two = Task::Install(vec!["a".into(), "b".into()]);
        let back = Task::Return("a".into());
        let done = |done, backup| Report {
            done,
            backup,
            ..Default::default()
        };
        for (code, task) in [
            (0, &two),
            (1, &two),
            (0xC000_0005, &two),
            (0x6000_00FF, &two),
            (0x7000_0000, &two),
            (done(1, true).encode(), &two),
            (done(3, true).encode(), &two),
            (done(1, false).encode(), &back),
            (Report::failure(Status::Restart).encode(), &two),
            (Report::default().blame(2, Status::Download).encode(), &two),
            (Report::default().blame(0, Status::Changed).encode(), &back),
        ] {
            assert_eq!(Report::decode(code, task).status, Status::Lost, "{code:x}");
        }
        assert_eq!(Report::decode(done(1, true).encode(), &back), done(1, true));
        for (index, status) in Status::ALL.into_iter().enumerate() {
            assert_eq!(status as usize, index);
        }
    }

    #[test]
    fn only_a_real_step_is_shown() {
        assert_eq!(
            Progress::parse("download 2 5"),
            Some(Progress {
                step: Step::Download,
                at: 2,
                of: 5
            })
        );
        for wrong in [
            "",
            "download",
            "download 6 5",
            "install 1 9",
            "format 0 0",
            "backup 0 0 0",
        ] {
            assert_eq!(Progress::parse(wrong), None, "{wrong}");
        }
    }
}
