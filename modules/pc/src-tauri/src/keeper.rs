//! Holds what is known of the PC, and tells the page each time it changes.

use std::{
    path::PathBuf,
    sync::{mpsc, Mutex, MutexGuard},
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State as Managed};

use crate::{
    basic::Basic,
    curves::{Curve, OUTPUTS},
    helper,
    problem::Problem,
    readings::{complete, Reading},
    sample::{Control, Sample},
    session::{self, Job, Request},
    settings::{former, Places, Saved, Settings},
};

const STATE: &str = "pc-state";
const NOTICE: &str = "pc-notice";

/// The part that reads the sensors with administrator rights.
#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Missing,
    Off,
    Starting,
    On,
}

#[derive(Clone, Serialize)]
struct FanView {
    index: usize,
    /// Given by the user, or by LibreHardwareMonitor on a motherboard that is not known.
    name: String,
    rpm: Option<f32>,
    duty: Option<f32>,
    /// Only where the fans can be set.
    curve: Option<Curve>,
    on: bool,
    locating: bool,
}

#[derive(Clone, Serialize)]
pub struct State {
    readings: Vec<Reading>,
    fans: Vec<FanView>,
    control: Control,
    helper: Status,
    pawnio: bool,
    /// Whether a curve can follow the graphics card.
    graphics: bool,
    /// Whether curves are waiting for the sensors to be read.
    waiting: bool,
    places: Places,
}

/// Something that happened by itself.
#[derive(Clone, Copy, Serialize)]
pub struct Notice {
    pub problem: Problem,
    /// Whether curves were running, which the motherboard now replaces.
    pub released: bool,
}

/// What the session tells after each reading.
#[derive(Clone, Default)]
pub struct Live {
    pub sample: Sample,
    pub on: [bool; OUTPUTS],
    pub locating: Option<usize>,
}

struct Inner {
    settings: Settings,
    basic: Vec<Reading>,
    live: Option<Live>,
    helper: Status,
    session: Option<mpsc::Sender<Job>>,
}

pub struct Keeper {
    folder: PathBuf,
    inner: Mutex<Inner>,
}

impl Inner {
    fn state(&self) -> State {
        let live = self.live.clone().unwrap_or_default();
        let set = live.sample.control != Control::None;
        let fans = live.sample.fans.iter().map(|fan| {
            let saved = self.settings.get(fan.index).filter(|_| set);
            FanView {
                index: fan.index,
                name: saved.map_or(&fan.name, |saved| &saved.name).clone(),
                rpm: fan.rpm,
                duty: fan.duty,
                curve: set.then(|| saved.map_or_else(|| Curve::usual(fan), |saved| saved.curve)),
                on: live.on.get(fan.index).is_some_and(|&on| on),
                locating: live.locating == Some(fan.index),
            }
        });
        State {
            readings: complete(self.basic.clone(), &live.sample),
            fans: fans.collect(),
            control: live.sample.control,
            helper: self.helper,
            pawnio: helper::pawnio(),
            graphics: live.sample.graphics().is_some(),
            waiting: self.live.is_none() && !self.settings.on().is_empty(),
            places: self.settings.places(),
        }
    }
}

impl Keeper {
    pub fn new(folder: PathBuf) -> Self {
        let helper = if helper::present() {
            Status::Off
        } else {
            Status::Missing
        };
        let mut settings = Settings::load(&folder);
        if settings.places.is_none() {
            let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
            settings.places = local.and_then(|local| former(&local.join(r"DendroApp\system")));
        }
        Self {
            inner: Mutex::new(Inner {
                settings,
                basic: Vec::new(),
                live: None,
                helper,
                session: None,
            }),
            folder,
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn settings(&self) -> Settings {
        self.lock().settings.clone()
    }

    /// Changes what is known of a fan and writes it down.
    pub fn change(&self, next: impl FnOnce(&Settings) -> Option<Settings>) -> Result<(), Problem> {
        let mut inner = self.lock();
        let next = next(&inner.settings).ok_or(Problem::Curve)?;
        next.save(&self.folder).map_err(|_| Problem::Settings)?;
        inner.settings = next;
        Ok(())
    }

    fn ask(&self, request: Request) -> Result<(), Problem> {
        let (answer, wait) = mpsc::channel();
        let session = self.lock().session.clone().ok_or(Problem::Closed)?;
        session
            .send(Job { request, answer })
            .map_err(|_| Problem::Closed)?;
        wait.recv().map_err(|_| Problem::Closed)?
    }

    /// Gives the fans back before the program ends. The pipe closing does it as well, but this
    /// waits until it is done, within the time Dendro allows.
    pub fn stop(&self) {
        let (answer, wait) = mpsc::channel();
        let mut inner = self.lock();
        let session = inner.session.take().filter(|_| inner.helper == Status::On);
        drop(inner);
        if let Some(session) = session {
            let request = Request::Stop;
            if session.send(Job { request, answer }).is_ok() {
                let _ = wait.recv_timeout(Duration::from_millis(3500));
            }
        }
    }
}

pub fn visible(app: &AppHandle) -> bool {
    app.get_webview_window("main")
        .is_some_and(|window| window.is_visible().unwrap_or(false))
}

fn tell(app: &AppHandle) {
    let state = app.state::<Keeper>().lock().state();
    let _ = app.emit(STATE, state);
}

pub fn notice(app: &AppHandle, notice: Notice) {
    let _ = app.emit(NOTICE, notice);
}

/// Called by the session at each reading.
pub fn publish(app: &AppHandle, live: Live) {
    let keeper = app.state::<Keeper>();
    let mut inner = keeper.lock();
    // The watch below tells the rest every second. Only what the user waits for goes at once.
    let first = inner.helper != Status::On;
    let same = |old: &Live| old.on == live.on && old.locating == live.locating;
    let changed = first || !inner.live.as_ref().is_some_and(same);
    inner.live = Some(live);
    inner.helper = Status::On;
    drop(inner);
    if changed {
        tell(app);
    }
}

/// Called by the session when it is over.
pub fn ended(app: &AppHandle) {
    let keeper = app.state::<Keeper>();
    let mut inner = keeper.lock();
    inner.live = None;
    inner.session = None;
    inner.helper = Status::Off;
    drop(inner);
    tell(app);
}

/// Reads what Windows gives every second, or every ten seconds behind other windows.
pub fn watch(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        let mut basic = Basic::new();
        loop {
            let readings = basic.read();
            app.state::<Keeper>().lock().basic = readings;
            tell(&app);
            for _ in 0..10 {
                std::thread::sleep(Duration::from_secs(1));
                if visible(&app) {
                    break;
                }
            }
        }
    });
}

#[tauri::command]
pub fn pc_state(keeper: Managed<'_, Keeper>) -> State {
    keeper.lock().state()
}

/// Windows asks for the administrator rights right after this.
#[tauri::command]
pub fn pc_connect(app: AppHandle, keeper: Managed<'_, Keeper>) {
    let mut inner = keeper.lock();
    if inner.helper != Status::Off {
        return;
    }
    let (jobs, queue) = mpsc::channel();
    inner.helper = Status::Starting;
    inner.session = Some(jobs);
    drop(inner);
    tell(&app);
    std::thread::spawn(move || session::run(&app, &queue));
}

#[tauri::command]
pub async fn pc_apply(app: AppHandle, curve: Curve) -> Result<(), Problem> {
    app.state::<Keeper>().ask(Request::Apply(curve))
}

#[tauri::command]
pub async fn pc_release(app: AppHandle, index: usize) -> Result<(), Problem> {
    app.state::<Keeper>().ask(Request::Release(index))
}

#[tauri::command]
pub async fn pc_locate(app: AppHandle, index: usize) -> Result<(), Problem> {
    app.state::<Keeper>().ask(Request::Locate(index))
}

#[tauri::command]
pub async fn pc_rename(app: AppHandle, index: usize, name: String) -> Result<(), Problem> {
    let keeper = app.state::<Keeper>();
    let live = keeper.lock().live.clone().ok_or(Problem::NoControl)?;
    let fan = live.sample.fan(index).ok_or(Problem::NoControl)?;
    keeper.change(|settings| {
        let known = settings.get(index).cloned();
        let mut saved = known.unwrap_or_else(|| Saved {
            name: String::new(),
            on: false,
            curve: Curve::usual(fan),
        });
        saved.name = name;
        settings.with(saved)
    })?;
    tell(&app);
    Ok(())
}

/// Says which output runs a fan of the tower.
#[tauri::command]
pub async fn pc_place(app: AppHandle, place: usize, output: Option<usize>) -> Result<(), Problem> {
    app.state::<Keeper>()
        .change(|settings| settings.placed(place, output))?;
    tell(&app);
    Ok(())
}

#[tauri::command]
pub async fn pc_pawnio() {
    helper::open_pawnio();
}
