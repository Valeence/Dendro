//! The centre of Dendro. One thread owns everything that changes and handles one message at a
//! time: the pages, the icon near the clock, the modules and the downloads all write to it.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{mpsc, Mutex},
    time::{Duration, Instant, SystemTime},
};

use dendro_link::{
    arrive, behind_fullscreen_app, close, conceal, fullscreen_app_active, hand_over_focus, leave,
    place_of, present, put_back, Arrival, BrightnessChange, Place, State, Tab, ToHub, ToModule,
    PROTOCOL, STATE_EVENT,
};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_updater::Update;

use crate::{
    filter::Filter,
    modules::{Manifest, Program, Report, Shelf},
    settings::Settings,
    store::{Findings, Problem, Published, Source, Step, Store},
    system, tray,
};

/// Pages of Dendro itself. The first one is the home page.
const PAGES: [&str; 3] = ["modules", "updates", "preferences"];

/// The slider sends many changes in a row: settings and menu follow once it has stopped.
const SETTLE: Duration = Duration::from_millis(400);
/// Between two checks for updates, after one that worked and one that did not.
const NEXT_CHECK: Duration = Duration::from_secs(6 * 3600);
const RETRY_CHECK: Duration = Duration::from_secs(10 * 60);
/// The window shows itself even if its page never says it is ready.
const PAGE: Duration = Duration::from_secs(12);
/// A module that worked for this long and then stopped is started again without a word.
const STEADY: Duration = Duration::from_secs(60);

pub enum Message {
    /// Dendro's page is loaded.
    PageReady,
    /// A module or a page was chosen. `here` when Dendro's own page asks, as it shows it already.
    Open {
        route: String,
        place: Option<Place>,
        here: bool,
    },
    /// The icon near the clock was clicked, or Dendro was started a second time.
    Reveal,
    /// Dendro's window was closed.
    Closed,
    Brightness(BrightnessChange),
    ToggleFilter,
    Language(String),
    Startup(bool),
    /// An action of a module, chosen in the menu of the icon.
    Action {
        module: String,
        id: String,
    },
    FromModule {
        id: String,
        run: u64,
        report: Report,
    },

    Check,
    Checked(Findings),
    Install(String),
    Remove(String),
    Restart(String),
    Progress(String, f32),
    Downloaded {
        id: String,
        version: String,
        package: Result<Vec<u8>, Problem>,
    },
    /// The files of a module have changed, or could not.
    Settled(String, Result<(), Problem>),

    Update,
    UpdateProgress(f32),
    UpdateDownloaded(Result<Option<Download>, Problem>),
    UpdateFailed(Problem),

    Quit {
        confirmed: bool,
    },
}

/// A new version of Dendro, ready to be installed.
pub struct Download {
    update: Box<Update>,
    package: Vec<u8>,
}

/// What the rest of the program sees of the hub.
pub struct Desk {
    messages: mpsc::Sender<Message>,
    state: Mutex<State>,
    store: Mutex<Store>,
}

impl Desk {
    pub fn state(&self) -> State {
        self.state.lock().unwrap().clone()
    }

    pub fn store(&self) -> Store {
        self.store.lock().unwrap().clone()
    }
}

pub fn tell(app: &AppHandle<Wry>, message: Message) {
    let _ = app.state::<Desk>().messages.send(message);
}

/// A window that can be on screen.
#[derive(Clone, PartialEq)]
enum Window {
    Dendro,
    Module(String),
}

struct Hub {
    app: AppHandle<Wry>,
    folder: PathBuf,
    settings: Settings,
    startup: bool,
    filter: Filter,
    shelf: Shelf,
    source: Source,

    installed: Vec<Manifest>,
    published: Vec<Published>,
    programs: HashMap<String, Program>,
    /// Modules whose program is closing or whose files are changing: they cannot be started.
    closing: HashSet<String>,
    runs: u64,

    store: Store,
    /// What was last sent to the pages.
    sent: (State, Store),

    /// The window on screen, or nothing when all are hidden. Only one is visible at a time.
    window: Option<Window>,
    /// The module or page last shown, which the icon opens again.
    route: String,
    /// The module whose window has been asked for and is not on screen yet.
    awaited: Option<String>,
    /// The window hidden during a capture.
    aside: Option<Window>,

    page_deadline: Option<Instant>,
    settle: Option<Instant>,
    next_check: Option<Instant>,
}

/// Starts the hub. `hidden` leaves the window closed, as when Dendro starts with Windows.
pub fn start(app: &AppHandle<Wry>, hidden: bool) -> Result<(), String> {
    let folder = app
        .path()
        .app_local_data_dir()
        .map_err(|error| error.to_string())?;
    let mut settings = Settings::load(&folder);
    if settings.language.is_empty() {
        settings.language = system::language().into();
    }
    let shelf = Shelf::new(folder.join("modules"));
    shelf.tidy();

    let (messages, inbox) = mpsc::channel();
    let mut hub = Hub {
        startup: system::starts_with_windows(),
        filter: Filter::start(),
        source: Source::new(app)?,
        installed: shelf.installed(),
        published: Vec::new(),
        programs: HashMap::new(),
        closing: HashSet::new(),
        runs: 0,
        store: Store::new(app.package_info().version.to_string()),
        sent: (State::default(), Store::new(String::new())),
        window: None,
        // After an update, Dendro opens on the page that started it.
        route: PAGES[usize::from(settings.updated)].into(),
        awaited: None,
        aside: None,
        page_deadline: (!hidden || settings.updated).then(|| Instant::now() + PAGE),
        settle: None,
        next_check: Some(Instant::now()),
        app: app.clone(),
        folder,
        settings,
        shelf,
    };
    hub.settings.updated = false;
    hub.store.list(&hub.published, &hub.installed);
    hub.sent = (hub.state(), hub.store.clone());
    app.manage(Desk {
        messages,
        state: Mutex::new(hub.sent.0.clone()),
        store: Mutex::new(hub.sent.1.clone()),
    });
    tray::create(app, &hub.menu()).map_err(|error| error.to_string())?;
    hub.apply_filter();
    std::thread::spawn(move || hub.run(&inbox));
    Ok(())
}

impl Hub {
    fn run(mut self, inbox: &mpsc::Receiver<Message>) {
        for manifest in self.installed.clone() {
            self.start_module(&manifest.id);
        }
        self.settle = Some(Instant::now());
        loop {
            let message = match self.next_deadline() {
                Some(at) => {
                    let left = at.saturating_duration_since(Instant::now());
                    match inbox.recv_timeout(left) {
                        Ok(message) => Some(message),
                        Err(mpsc::RecvTimeoutError::Timeout) => None,
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                }
                None => match inbox.recv() {
                    Ok(message) => Some(message),
                    Err(_) => return,
                },
            };
            if let Some(message) = message {
                self.handle(message);
            }
            self.meet_deadlines();
            self.publish();
        }
    }

    fn handle(&mut self, message: Message) {
        match message {
            Message::PageReady => {
                let expected = self.page_deadline.take().is_some();
                if self.window == Some(Window::Dendro) {
                    // Shown before its page was there, or loaded again.
                    let route = Some(self.route.clone());
                    arrive(&self.app, None, Arrival { from: None, route });
                } else if expected {
                    self.reveal();
                }
            }
            Message::Open { route, place, here } => self.open(route, place, here),
            Message::Reveal => self.reveal(),
            Message::Closed => {
                close(&self.app);
                self.window = None;
                self.awaited = None;
            }
            Message::Brightness(change) => self.change_brightness(change),
            Message::ToggleFilter => {
                let visible = self.settings.brightness.on && self.settings.brightness.level < 100;
                self.change_brightness(BrightnessChange {
                    on: Some(!visible),
                    ..Default::default()
                });
            }
            Message::Language(language) => {
                if language == "fr" || language == "en" {
                    self.settings.language = language;
                }
            }
            Message::Startup(on) => {
                system::start_with_windows(on);
                self.startup = system::starts_with_windows();
            }
            Message::Action { module, id } => {
                if !self.programs.contains_key(&module) {
                    self.start_module(&module);
                }
                if let Some(program) = self.programs.get_mut(&module) {
                    hand_over_focus();
                    program.act(ToModule::Action { id });
                }
            }
            Message::FromModule { id, run, report } => {
                // A program that has been replaced or stopped on purpose no longer counts.
                if self.programs.get(&id).is_some_and(|own| own.run == run) {
                    match report {
                        Report::Said(message) => self.listen(id, message),
                        Report::Ended => self.ended(&id),
                    }
                }
            }

            Message::Check => self.check(),
            Message::Checked(findings) => self.checked(findings),
            Message::Install(id) => self.install(&id),
            Message::Remove(id) => self.remove(&id),
            Message::Restart(id) => self.restart(&id),
            Message::Progress(id, share) => {
                if let Some(entry) = self.store.entry(&id) {
                    entry.progress = share;
                }
            }
            Message::Downloaded {
                id,
                version,
                package,
            } => self.downloaded(&id, version, package),
            Message::Settled(id, result) => self.settled(&id, result),

            Message::Update => self.update(),
            Message::UpdateProgress(share) => {
                if self.store.updating.is_some() {
                    self.store.updating = Some(share);
                }
            }
            Message::UpdateDownloaded(result) => self.update_downloaded(result),
            Message::UpdateFailed(problem) => {
                self.settings.updated = false;
                self.fail_update(problem);
                // The updater has already hidden the window and removed the icon near the clock.
                self.settle = Some(Instant::now());
                if self.window == Some(Window::Dendro) {
                    present(&self.app, None);
                }
                for manifest in self.installed.clone() {
                    self.start_module(&manifest.id);
                }
            }

            Message::Quit { confirmed } => self.quit(confirmed),
        }
    }

    fn next_deadline(&self) -> Option<Instant> {
        let programs = self.programs.values().map(|program| program.deadline);
        [self.page_deadline, self.settle, self.next_check]
            .into_iter()
            .chain(programs)
            .flatten()
            .min()
    }

    fn meet_deadlines(&mut self) {
        let now = Instant::now();
        let passed = |deadline: Option<Instant>| deadline.is_some_and(|at| at <= now);
        if passed(self.page_deadline) {
            self.page_deadline = None;
            self.reveal();
        }
        if passed(self.settle) {
            self.settle = None;
            // Nothing useful can be done if the disk refuses: the next change tries again.
            let _ = self.settings.save(&self.folder);
            tray::refresh(&self.app, self.menu());
        }
        if passed(self.next_check) {
            self.check();
        }
        let silent: Vec<String> = self
            .programs
            .iter()
            .filter(|(_, program)| passed(program.deadline))
            .map(|(id, _)| id.clone())
            .collect();
        for id in silent {
            if let Some(program) = self.programs.get_mut(&id) {
                program.deadline = None;
            }
            // Not ended here: a slow computer may still get there, and `Ready` clears this.
            self.stopped(&id);
        }
    }

    // What the pages show

    fn state(&self) -> State {
        State {
            language: self.settings.language.clone(),
            startup: self.startup,
            update: self.store.has_update(),
            brightness: self.settings.brightness.clone(),
            tabs: self
                .installed
                .iter()
                .map(|module| Tab {
                    id: module.id.clone(),
                    fr: module.fr.title.clone(),
                    en: module.en.title.clone(),
                })
                .collect(),
        }
    }

    fn menu(&self) -> tray::Menu {
        tray::Menu {
            language: self.settings.language.clone(),
            brightness: self.settings.brightness.clone(),
            update: self.store.has_update(),
            modules: self.installed.clone(),
        }
    }

    fn publish(&mut self) {
        let state = self.state();
        if state != self.sent.0 {
            *self.app.state::<Desk>().state.lock().unwrap() = state.clone();
            let _ = self.app.emit(STATE_EVENT, state.clone());
            for program in self.programs.values() {
                program.send(ToModule::State {
                    state: state.clone(),
                });
            }
            self.sent.0 = state;
            self.settle = Some(Instant::now() + SETTLE);
        }
        if self.store != self.sent.1 {
            *self.app.state::<Desk>().store.lock().unwrap() = self.store.clone();
            let _ = self.app.emit("store", self.store.clone());
            self.sent.1 = self.store.clone();
        }
    }

    fn change_brightness(&mut self, change: BrightnessChange) {
        let brightness = &mut self.settings.brightness;
        if let Some(level) = change.level {
            brightness.level = level.clamp(10, 100);
        } else if change.on == Some(true) && brightness.level == 100 {
            // Turned on at full brightness, the filter would seem not to work.
            brightness.level = dendro_link::Brightness::default().level;
        }
        if let Some(on) = change.on {
            brightness.on = on;
        }
        if let Some(resume) = change.resume {
            brightness.resume = resume;
        }
        self.apply_filter();
        // Even without a change: the menu ticks and clears its own entries when they are chosen.
        self.settle = Some(Instant::now() + SETTLE);
    }

    fn apply_filter(&self) {
        let brightness = &self.settings.brightness;
        self.filter
            .set(if brightness.on { brightness.level } else { 100 });
    }

    // Windows

    fn dendro_place(&self) -> Option<Place> {
        self.app
            .get_webview_window("main")
            .and_then(|window| place_of(&window))
    }

    fn open(&mut self, route: String, place: Option<Place>, here: bool) {
        let is_module = self.installed.iter().any(|module| module.id == route);
        let known = is_module || PAGES.contains(&route.as_str());
        let route = if known { route } else { PAGES[0].into() };
        let from = self.window.is_some().then(|| self.route.clone());
        let place = place.or_else(|| self.dendro_place());
        self.route.clone_from(&route);
        self.aside = None;
        self.awaited = is_module.then(|| route.clone());

        if is_module {
            if !self.programs.contains_key(&route) && !self.has_failed(&route) {
                self.start_module(&route);
            }
            if let Some(program) = self.programs.get_mut(&route) {
                if program.ready {
                    // The other windows go once this one is on screen.
                    hand_over_focus();
                    program.show(place, from);
                    return;
                }
            }
        }
        if !(here && known && self.window == Some(Window::Dendro)) {
            let route = Some(route);
            arrive(&self.app, place, Arrival { from, route });
        }
        self.settle_on(Window::Dendro);
    }

    /// Hides every window but the one that has just appeared.
    fn settle_on(&mut self, window: Window) {
        let previous = self.window.replace(window.clone());
        if previous.as_ref() == Some(&window) {
            return;
        }
        if window != Window::Dendro {
            leave(&self.app);
        }
        for (id, program) in &self.programs {
            if window != Window::Module(id.clone()) {
                program.send(ToModule::Hide);
            }
        }
    }

    /// Brings back what was on screen.
    fn reveal(&mut self) {
        match self.window.clone() {
            Some(Window::Dendro) => present(&self.app, None),
            _ => self.open(self.route.clone(), None, false),
        }
    }

    // Modules

    /// A module that has just failed waits for the user to ask for it again.
    fn has_failed(&mut self, id: &str) -> bool {
        self.store
            .entry(id)
            .is_some_and(|entry| entry.problem == Some(Problem::Stopped))
    }

    fn start_module(&mut self, id: &str) {
        // `updated` is set while the installer of a new Dendro is about to start.
        if self.closing.contains(id) || self.settings.updated {
            return;
        }
        let Some(manifest) = self.installed.iter().find(|module| module.id == id) else {
            return;
        };
        let app = self.app.clone();
        self.runs += 1;
        let (run, module) = (self.runs, id.to_owned());
        let program = if manifest.protocol == PROTOCOL {
            Program::start(&self.shelf.of(id), manifest, run, move |report| {
                let id = module.clone();
                tell(&app, Message::FromModule { id, run, report });
            })
            .ok()
        } else {
            // Made for another version of Dendro: its update is on the page.
            None
        };
        if let Some(program) = program {
            program.send(ToModule::State {
                state: self.state(),
            });
            self.programs.insert(id.into(), program);
        } else {
            self.stopped(id);
        }
    }

    fn listen(&mut self, id: String, message: ToHub) {
        let Some(program) = self.programs.get_mut(&id) else {
            return;
        };
        match message {
            ToHub::Ready => {
                program.is_ready();
                self.answers(&id);
                // Dendro was showing that the module was starting.
                if self.awaited.as_ref() == Some(&id) {
                    self.open(id, None, false);
                }
            }
            ToHub::Shown => {
                let asked = program.is_shown();
                if asked && self.awaited.as_ref() != Some(&id) {
                    // Something else was chosen in the meantime, unless it was asked for twice.
                    if self.window != Some(Window::Module(id)) {
                        program.send(ToModule::Hide);
                    }
                    return;
                }
                self.awaited = None;
                self.aside = None;
                self.answers(&id);
                self.route.clone_from(&id);
                self.settle_on(Window::Module(id));
            }
            ToHub::Closed => {
                if self.window == Some(Window::Module(id)) {
                    self.window = None;
                }
            }
            ToHub::StepAside => {
                let stays = match &self.window {
                    // Minimized or behind a game, it is not in the way, and bringing it back would
                    // change that.
                    Some(Window::Dendro) => {
                        self.dendro_place().is_none() || behind_fullscreen_app(&self.app)
                    }
                    // Only that module knows where its window is.
                    Some(Window::Module(other)) => *other == id || fullscreen_app_active(),
                    None => true,
                };
                let hidden = self.window.take_if(|_| !stays);
                match &hidden {
                    Some(Window::Dendro) => {
                        conceal(&self.app);
                        // Windows are hidden by the main thread: wait until it has done so.
                        let (done, wait) = mpsc::channel();
                        let _ = self.app.run_on_main_thread(move || {
                            let _ = done.send(());
                        });
                        let _ = wait.recv_timeout(Duration::from_millis(400));
                    }
                    Some(Window::Module(other)) => {
                        if let Some(program) = self.programs.get(other) {
                            program.send(ToModule::Hide);
                            std::thread::sleep(Duration::from_millis(200));
                        }
                    }
                    None => {}
                }
                if let Some(program) = self.programs.get(&id) {
                    program.send(ToModule::Aside {
                        visible: hidden.is_some(),
                    });
                }
                self.aside = hidden;
            }
            ToHub::StepBack => match self.aside.take() {
                Some(Window::Dendro) if self.window.is_none() => {
                    put_back(&self.app);
                    self.window = Some(Window::Dendro);
                }
                Some(Window::Module(other)) if self.window.is_none() => {
                    self.open(other, None, false);
                }
                _ => {}
            },
            ToHub::Busy { busy } => {
                program.busy = busy;
                // What was refused can now be done.
                let over = |problem: &mut Problem| !busy && *problem == Problem::Busy;
                self.store.problem.take_if(over);
                if let Some(entry) = self.store.entry(&id) {
                    entry.problem.take_if(over);
                }
            }
            ToHub::Open { route, place } => self.open(route, place, false),
            ToHub::Brightness { change } => self.change_brightness(change),
            ToHub::Language { language } => self.handle(Message::Language(language)),
            ToHub::Startup { on } => self.handle(Message::Startup(on)),
        }
    }

    /// A module thought to have stopped was only slow.
    fn answers(&mut self, id: &str) {
        if let Some(entry) = self.store.entry(id) {
            entry
                .problem
                .take_if(|problem| *problem == Problem::Stopped);
        }
    }

    /// The program of a module closed without being asked.
    fn ended(&mut self, id: &str) {
        let steady = self
            .programs
            .remove(id)
            .is_some_and(|program| program.ready && program.started.elapsed() > STEADY);
        if self.window == Some(Window::Module(id.into())) {
            self.window = None;
            self.awaited = Some(id.into());
        } else if steady && self.awaited.as_deref() != Some(id) {
            // Its shortcuts keep working, and nothing was on screen.
            self.start_module(id);
            return;
        }
        self.stopped(id);
    }

    /// Notes that a module does not answer, and says so if the user is waiting for it.
    fn stopped(&mut self, id: &str) {
        if let Some(entry) = self.store.entry(id) {
            entry.problem = Some(Problem::Stopped);
        }
        if self.awaited.as_deref() == Some(id) && self.window != Some(Window::Dendro) {
            let arrival = Arrival {
                from: self.window.is_some().then(|| self.route.clone()),
                route: Some(id.into()),
            };
            self.route = id.into();
            arrive(&self.app, None, arrival);
            self.settle_on(Window::Dendro);
        }
    }

    /// Takes a program out so that it can be stopped, until [`Message::Settled`]. Its window gives
    /// way to Dendro's.
    fn retire(&mut self, id: &str) -> Option<Program> {
        self.closing.insert(id.into());
        let program = self.programs.remove(id)?;
        if self.window == Some(Window::Module(id.into())) {
            let arrival = Arrival {
                from: Some(id.into()),
                route: Some(id.into()),
            };
            arrive(&self.app, None, arrival);
            self.window = Some(Window::Dendro);
            self.awaited = Some(id.into());
        }
        Some(program)
    }

    fn restart(&mut self, id: &str) {
        let Some(entry) = self.store.entry(id) else {
            return;
        };
        if entry.step.is_some() || self.closing.contains(id) {
            return;
        }
        entry.problem = None;
        let (app, id) = (self.app.clone(), id.to_owned());
        let program = self.retire(&id);
        std::thread::spawn(move || {
            if let Some(program) = program {
                program.stop();
            }
            tell(&app, Message::Settled(id, Ok(())));
        });
    }

    /// Whether a module can be replaced or removed now. The reason is shown when it cannot.
    fn is_free(&mut self, id: &str) -> bool {
        let busy = self.programs.get(id).is_some_and(|program| program.busy);
        let Some(entry) = self.store.entry(id) else {
            return false;
        };
        entry.problem = busy.then_some(Problem::Busy);
        !busy
    }

    fn install(&mut self, id: &str) {
        let Some(module) = self.published.iter().find(|new| new.manifest.id == id) else {
            return;
        };
        let module = module.clone();
        let started = self
            .store
            .entry(id)
            .is_none_or(|entry| entry.step.is_some());
        if started || !self.is_free(id) {
            return;
        }
        let Some(entry) = self.store.entry(id) else {
            return;
        };
        if module.manifest.protocol != PROTOCOL {
            entry.problem = Some(Problem::Newer);
            return;
        }
        entry.step = Some(Step::Download);
        entry.progress = 0.0;
        let (app, source, id) = (self.app.clone(), self.source.clone(), id.to_owned());
        tauri::async_runtime::spawn(async move {
            let progress = steps(|share| tell(&app, Message::Progress(id.clone(), share)));
            let result = source.download(&module, progress).await;
            let message = Message::Downloaded {
                id: id.clone(),
                version: module.manifest.version.clone(),
                package: result,
            };
            tell(&app, message);
        });
    }

    fn downloaded(&mut self, id: &str, version: String, result: Result<Vec<u8>, Problem>) {
        let package = match result {
            Ok(package) if self.is_free(id) => package,
            Ok(_) => return self.fail(id, Problem::Busy),
            Err(problem) => return self.fail(id, problem),
        };
        if let Some(entry) = self.store.entry(id) {
            entry.step = Some(Step::Install);
        }
        let program = self.retire(id);
        let (app, shelf, id) = (self.app.clone(), self.shelf.clone(), id.to_owned());
        std::thread::spawn(move || {
            let unpacked = shelf.unpack(&package, &id, &version);
            if let Some(program) = program {
                program.stop();
            }
            let result = unpacked.and_then(|()| shelf.swap(&id));
            tell(&app, Message::Settled(id, result));
        });
    }

    fn remove(&mut self, id: &str) {
        let started = self
            .store
            .entry(id)
            .is_none_or(|entry| entry.step.is_some());
        if started || !self.is_free(id) {
            return;
        }
        if let Some(entry) = self.store.entry(id) {
            entry.step = Some(Step::Remove);
        }
        let program = self.retire(id);
        let (app, shelf, id) = (self.app.clone(), self.shelf.clone(), id.to_owned());
        std::thread::spawn(move || {
            if let Some(program) = program {
                program.stop();
            }
            let result = shelf.remove(&id);
            tell(&app, Message::Settled(id, result));
        });
    }

    fn fail(&mut self, id: &str, problem: Problem) {
        if let Some(entry) = self.store.entry(id) {
            entry.step = None;
            entry.problem = Some(problem);
        }
    }

    /// The program of a module is stopped and its files are in their final state.
    fn settled(&mut self, id: &str, result: Result<(), Problem>) {
        self.closing.remove(id);
        self.installed = self.shelf.installed();
        self.store.list(&self.published, &self.installed);
        if let Some(entry) = self.store.entry(id) {
            entry.step = None;
            if let Err(problem) = result {
                entry.problem = Some(problem);
            }
        }
        // Also after a failure, since the previous version is still there.
        self.start_module(id);
        if self.awaited.as_deref() == Some(id) && !self.programs.contains_key(id) {
            self.awaited = None;
        }
    }

    // Updates

    fn check(&mut self) {
        self.next_check = None;
        if self.store.checking {
            return;
        }
        self.store.checking = true;
        let (app, source) = (self.app.clone(), self.source.clone());
        tauri::async_runtime::spawn(async move {
            let findings = source.check(&app).await;
            tell(&app, Message::Checked(findings));
        });
    }

    fn checked(&mut self, findings: Findings) {
        self.store.checking = false;
        self.store.problem = None;
        match findings.latest {
            Ok(latest) => self.store.latest = latest,
            Err(problem) => self.store.problem = Some(problem),
        }
        match findings.modules {
            Ok(modules) => {
                self.published = modules;
                self.store.list(&self.published, &self.installed);
            }
            Err(problem) => self.store.problem = Some(problem),
        }
        for entry in &mut self.store.modules {
            // Without its program, the page of the module needs the problem to offer to start it.
            if entry.installed.is_none() || self.programs.contains_key(&entry.id) {
                entry
                    .problem
                    .take_if(|problem| *problem != Problem::Stopped);
            }
        }
        let next = if self.store.problem.is_none() {
            let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
            self.store.checked = now.ok().map(|time| time.as_millis() as u64);
            NEXT_CHECK
        } else {
            RETRY_CHECK
        };
        self.next_check = Some(Instant::now() + next);
    }

    fn is_busy(&self) -> Option<&Manifest> {
        self.installed
            .iter()
            .find(|module| self.programs.get(&module.id).is_some_and(|own| own.busy))
    }

    fn update(&mut self) {
        if self.store.updating.is_some() || self.store.latest.is_none() {
            return;
        }
        if self.is_busy().is_some() {
            self.store.problem = Some(Problem::Busy);
            return;
        }
        self.store.problem = None;
        self.store.updating = Some(0.0);
        let (app, source) = (self.app.clone(), self.source.clone());
        tauri::async_runtime::spawn(async move {
            let download = async {
                let Some(update) = source.update(&app).await? else {
                    return Ok(None);
                };
                let progress = steps(|share| tell(&app, Message::UpdateProgress(share)));
                let mut received = 0;
                let package = update
                    .download(
                        |size, total| {
                            received += size;
                            if let Some(total) = total {
                                progress(received as f32 / total as f32);
                            }
                        },
                        || {},
                    )
                    .await
                    .map_err(|error| match error {
                        tauri_plugin_updater::Error::Reqwest(_)
                        | tauri_plugin_updater::Error::Network(_) => Problem::Offline,
                        _ => Problem::Signature,
                    })?;
                let update = Box::new(update);
                Ok(Some(Download { update, package }))
            };
            let result = download.await;
            tell(&app, Message::UpdateDownloaded(result));
        });
    }

    fn fail_update(&mut self, problem: Problem) {
        self.store.updating = None;
        self.store.problem = Some(problem);
    }

    fn update_downloaded(&mut self, result: Result<Option<Download>, Problem>) {
        let working = self.store.modules.iter().any(|entry| entry.step.is_some());
        let Download { update, package } = match result {
            Ok(Some(_)) if working || self.is_busy().is_some() => {
                return self.fail_update(Problem::Busy);
            }
            Ok(Some(ready)) => ready,
            Ok(None) => {
                self.store.updating = None;
                self.store.latest = None;
                return;
            }
            Err(problem) => return self.fail_update(problem),
        };
        if matches!(self.window, Some(Window::Module(_))) {
            // The module is about to close: say why instead of leaving nothing on screen.
            self.open("updates".into(), None, false);
        }
        self.settings.updated = true;
        let _ = self.settings.save(&self.folder);
        let programs = std::mem::take(&mut self.programs);
        let app = self.app.clone();
        std::thread::spawn(move || {
            stop_all(programs);
            // Starts the installer and ends Dendro, which the installer then opens again.
            if update.install(package).is_err() {
                tell(&app, Message::UpdateFailed(Problem::Files));
            }
        });
    }

    fn quit(&mut self, confirmed: bool) {
        if let (false, Some(module)) = (confirmed, self.is_busy()) {
            let title = &module.text(&self.settings.language).title;
            let question = if self.settings.language == "en" {
                format!("{title} is still working. Quit anyway? What is in progress will be lost.")
            } else {
                format!(
                    "{title} n’a pas terminé. Quitter quand même ? Ce qui est en cours sera perdu."
                )
            };
            let app = self.app.clone();
            std::thread::spawn(move || {
                if system::confirm(&question) {
                    tell(&app, Message::Quit { confirmed: true });
                }
            });
            return;
        }
        conceal(&self.app);
        for program in self.programs.values() {
            program.send(ToModule::Hide);
        }
        let _ = self.settings.save(&self.folder);
        stop_all(std::mem::take(&mut self.programs));
        self.app.exit(0);
    }
}

fn stop_all(programs: HashMap<String, Program>) {
    let stopping: Vec<_> = programs
        .into_values()
        .map(|program| std::thread::spawn(move || program.stop()))
        .collect();
    for thread in stopping {
        let _ = thread.join();
    }
}

/// Reports a share only when it has moved by a hundredth, instead of for every packet.
fn steps(report: impl Fn(f32)) -> impl Fn(f32) {
    let last = std::sync::atomic::AtomicU32::new(0);
    move |share| {
        let step = (share.clamp(0.0, 1.0) * 100.0) as u32;
        if last.swap(step, std::sync::atomic::Ordering::Relaxed) != step {
            report(step as f32 / 100.0);
        }
    }
}
