//! What the page shows about drivers, and the long operations, each on a thread of its own.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State as Managed};

use crate::hardware::Hardware;
use crate::journal::{records, Journal, Kind, Record};
use crate::policy::{Device, Reason, Scan};
use crate::transaction::{Progress, Report, Request, Status, Step, Task};
use crate::wua::{Failure, Session};
use crate::{devices, launch, makers, parts, system};

const EVENT: &str = "components-state";

#[derive(Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Phase {
    #[default]
    Idle,
    Searching,
    Installing,
    Returning,
}

#[derive(Clone, Serialize)]
struct Offered {
    /// Empty when it cannot be installed from here.
    key: String,
    title: String,
    device: String,
    /// The same number for two offers means the same device, which takes only one of them.
    place: Option<usize>,
    maker: String,
    from: String,
    to: String,
    optional: bool,
    reason: Option<Reason>,
}

/// What the last search found.
#[derive(Clone, Serialize)]
struct Found {
    offers: Vec<Offered>,
    /// Devices without a driver, for which nothing can be installed from here.
    missing: Vec<String>,
    partial: bool,
    restart: bool,
}

/// A driver that did not come with Windows.
#[derive(Clone, Serialize)]
struct Installed {
    key: String,
    name: String,
    provider: String,
    version: String,
    date: String,
}

/// How the last operation ended.
#[derive(Clone, Serialize)]
struct Outcome {
    kind: Kind,
    status: Status,
    done: usize,
    of: usize,
    restart: bool,
}

#[derive(Clone, Default, Serialize)]
pub struct State {
    phase: Phase,
    progress: Option<Progress>,
    found: Option<Found>,
    failure: Option<Failure>,
    installed: Vec<Installed>,
    history: Vec<Record>,
    outcome: Option<Outcome>,
}

/// Why the page did not get what it asked for.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    /// Another operation is going on.
    Busy,
    /// What was chosen is no longer there.
    Changed,
    Open,
    /// No answer from ASUS.
    Offline,
    /// The answer of ASUS says nothing about this board.
    Catalogue,
    /// The latest version is no longer the one that was shown.
    Outdated,
    /// The file is not the one ASUS describes.
    Damaged,
    /// The drive is no longer there.
    Gone,
    Space,
    /// Another file has the same name.
    Exists,
    Copy,
    Game,
    /// The user said no to Windows.
    Declined,
    Restart,
}

struct Inner {
    state: State,
    /// The devices and offers the page is looking at.
    scan: Scan,
    journal: Journal,
}

pub struct Keeper(Mutex<Inner>);

fn found(scan: &Scan) -> Found {
    let covered = |index| {
        scan.offers
            .iter()
            .any(|offer| offer.allowed() && offer.device == Some(index))
    };
    Found {
        offers: scan
            .offers
            .iter()
            .map(|candidate| {
                let device = candidate.device.map(|index| &scan.devices[index]);
                let text = |read: fn(&Device) -> &String| device.map(read).cloned();
                Offered {
                    key: candidate.key.clone(),
                    title: candidate.offer.title.clone(),
                    device: text(|device| &device.name).unwrap_or_default(),
                    place: candidate.device,
                    maker: candidate.offer.maker.clone(),
                    from: text(|device| &device.version).unwrap_or_default(),
                    to: candidate.offer.version().unwrap_or_default().to_owned(),
                    optional: candidate.offer.optional,
                    reason: candidate.reason,
                }
            })
            .collect(),
        missing: scan
            .devices
            .iter()
            .enumerate()
            .filter(|(index, device)| device.has_no_driver() && !covered(*index))
            .map(|(_, device)| device.name.clone())
            .collect(),
        partial: scan.partial,
        restart: scan.restart,
    }
}

fn installed(devices: &[Device]) -> Vec<Installed> {
    devices
        .iter()
        .filter(|device| device.can_go_back())
        .map(|device| Installed {
            key: device.fingerprint(),
            name: device.name.clone(),
            provider: device.provider.clone(),
            version: device.version.clone(),
            date: device.date.clone(),
        })
        .collect()
}

impl Keeper {
    pub fn new(folder: PathBuf) -> Self {
        let journal = Journal::load(&folder);
        Self(Mutex::new(Inner {
            state: State {
                history: journal.records().to_vec(),
                ..Default::default()
            },
            scan: Scan::default(),
            journal,
        }))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn is_idle(&self) -> bool {
        self.lock().state.phase == Phase::Idle
    }

    /// Changes what the page shows, and tells it.
    fn change(&self, app: &AppHandle, change: impl FnOnce(&mut Inner)) {
        let state = {
            let mut inner = self.lock();
            change(&mut inner);
            inner.state.clone()
        };
        let _ = app.emit_to("main", EVENT, state);
    }

    /// Starts an operation, unless one is going on already.
    fn begin(&self, app: &AppHandle, phase: Phase) -> Result<(), Problem> {
        let mut inner = self.lock();
        if inner.state.phase != Phase::Idle {
            return Err(Problem::Busy);
        }
        inner.state.phase = phase;
        inner.state.outcome = None;
        inner.state.failure = None;
        let _ = app.emit_to("main", EVENT, inner.state.clone());
        Ok(())
    }
}

/// The window the questions of Windows belong to.
pub fn owner(app: &AppHandle) -> isize {
    app.get_webview_window("main")
        .and_then(|window| window.hwnd().ok())
        .map_or(0, |handle| handle.0 as isize)
}

/// Runs an operation that asks for administrator rights, then writes down how it ended.
fn operate(app: AppHandle, task: Task) {
    let keeper = app.state::<Keeper>();
    let owner = owner(&app);
    let tell = |progress| keeper.change(&app, |inner| inner.state.progress = Some(progress));
    let (kind, of) = match &task {
        Task::Install(keys) => (Kind::Install, keys.len()),
        Task::Return(_) => (Kind::Return, 1),
    };
    let (request, report) = match system::new_token() {
        Some(folder) => {
            let request = Request { folder, task };
            tell(Progress::new(Step::Permission));
            let report = launch::run(&request, owner, tell);
            (Some(request), report)
        }
        None => (None, Report::failure(Status::Admin)),
    };
    let devices = devices::present();

    keeper.change(&app, |inner| {
        inner.state.phase = Phase::Idle;
        inner.state.progress = None;
        inner.state.outcome = Some(Outcome {
            kind,
            status: report.status,
            done: report.done,
            of,
            restart: report.restart,
        });
        // Nothing was started, so what was chosen can be asked again as it is.
        let untouched = matches!(
            report.status,
            Status::Declined | Status::Game | Status::Admin
        ) && report.done == 0;
        if let Some(request) = request.filter(|_| !untouched) {
            let rows = records(&request, &inner.scan, report, system::now());
            // The operation is over either way. The page still shows what happened.
            let _ = inner.journal.add(rows);
            inner.state.history = inner.journal.records().to_vec();
            inner.state.found = None;
            inner.scan = Scan::default();
        }
        if let Some(devices) = devices {
            inner.state.installed = installed(&devices);
            if inner.state.found.is_none() {
                inner.scan.devices = devices;
            }
        }
    });
}

#[tauri::command]
pub fn components_state(keeper: Managed<Keeper>) -> State {
    keeper.lock().state.clone()
}

/// Reads the PC again. The drivers that can be put back come from the same reading.
#[tauri::command(async)]
pub fn components_hardware(app: AppHandle, keeper: Managed<Keeper>) -> Hardware {
    let devices = devices::present().unwrap_or_default();
    let hardware = parts::read(&devices);
    keeper.change(&app, |inner| {
        if inner.state.phase == Phase::Idle {
            inner.state.installed = installed(&devices);
            // The offers of a search only make sense with the devices they were compared with.
            if inner.state.found.is_none() {
                inner.scan.devices = devices;
            }
        }
    });
    hardware
}

#[tauri::command]
pub fn components_search(app: AppHandle, keeper: Managed<Keeper>) -> Result<(), Problem> {
    keeper.begin(&app, Phase::Searching)?;
    std::thread::spawn(move || {
        let result = Session::open().and_then(|mut session| session.search());
        app.state::<Keeper>().change(&app, |inner| {
            inner.state.phase = Phase::Idle;
            match result {
                Ok(scan) => {
                    inner.state.found = Some(found(&scan));
                    inner.state.installed = installed(&scan.devices);
                    inner.scan = scan;
                }
                Err(failure) => {
                    inner.state.found = None;
                    inner.state.failure = Some(failure);
                }
            }
        });
    });
    Ok(())
}

#[tauri::command]
pub fn components_install(
    app: AppHandle,
    keeper: Managed<Keeper>,
    keys: Vec<String>,
) -> Result<(), Problem> {
    if keeper.lock().scan.plan(&keys).is_none() {
        return Err(Problem::Changed);
    }
    keeper.begin(&app, Phase::Installing)?;
    std::thread::spawn(move || operate(app, Task::Install(keys)));
    Ok(())
}

#[tauri::command]
pub fn components_return(
    app: AppHandle,
    keeper: Managed<Keeper>,
    key: String,
) -> Result<(), Problem> {
    let known = keeper
        .lock()
        .scan
        .devices
        .iter()
        .any(|device| device.can_go_back() && device.fingerprint() == key);
    if !known {
        return Err(Problem::Changed);
    }
    keeper.begin(&app, Phase::Returning)?;
    std::thread::spawn(move || operate(app, Task::Return(key)));
    Ok(())
}

#[tauri::command(async)]
pub fn components_open_backup(keeper: Managed<Keeper>, folder: String) -> Result<(), Problem> {
    let known = keeper.lock().journal.holds_backup(&folder);
    system::backup_folder(&folder)
        .filter(|path| known && system::open_folder(path))
        .map(|_| ())
        .ok_or(Problem::Open)
}

/// Opens the support page of a maker in the browser.
#[tauri::command(async)]
pub fn components_support(maker: String, language: String) -> Result<(), Problem> {
    makers::by_id(&maker)
        .filter(|maker| system::open_page(maker.page(&language)))
        .map(|_| ())
        .ok_or(Problem::Open)
}
