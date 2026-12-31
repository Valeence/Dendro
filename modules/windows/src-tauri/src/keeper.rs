//! Watches the windows on a thread of its own and answers the page.

use std::{
    path::PathBuf,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State as Managed};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::{
    desktop::{self, Window},
    frame::{self, Problem},
    icons,
    rules::{Rule, Rules, DEFAULT},
    sessions::Sessions,
};

pub const SHORTCUT: &str = "Ctrl+Alt+F";

const STATE_EVENT: &str = "windows-state";
const NOTICE_EVENT: &str = "windows-notice";

const TICK: Duration = Duration::from_millis(420);
/// The list is read again every so many ticks.
const LIST: u32 = 3;

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    handle: isize,
    pid: u32,
    exe: String,
    title: String,
    minimized: bool,
    placed: bool,
    /// The rule made for this window.
    rule: Option<String>,
    screen_width: i32,
    screen_height: i32,
}

/// Everything the page shows.
#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    windows: Vec<Entry>,
    rules: Vec<Rule>,
    /// Whether the shortcut works. Another program can have taken it.
    shortcut: bool,
}

/// Something that happened without the page asking for it.
#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
enum Notice {
    RestoredAll,
    Problem {
        problem: Problem,
        /// The program concerned, when there is one.
        exe: String,
        title: String,
    },
}

struct Inner {
    rules: Rules,
    sessions: Sessions,
    /// In the order they are shown, which does not follow the window in front.
    windows: Vec<Window>,
    /// The last window in front that was not Dendro.
    previous: isize,
    shortcut: bool,
}

pub struct Keeper {
    folder: PathBuf,
    inner: Mutex<Inner>,
}

fn text(wide: &[u16]) -> String {
    String::from_utf16_lossy(wide)
}

impl Inner {
    fn refresh(&mut self) {
        let mut found = desktop::windows();
        let mut windows = Vec::with_capacity(found.len());
        for known in &self.windows {
            let same = |w: &Window| (w.handle, w.pid) == (known.handle, known.pid);
            if let Some(index) = found.iter().position(same) {
                windows.push(found.remove(index));
            }
        }
        windows.append(&mut found);
        self.windows = windows;
    }

    fn state(&self) -> State {
        State {
            windows: self
                .windows
                .iter()
                .map(|window| Entry {
                    handle: window.handle,
                    pid: window.pid,
                    exe: text(&window.exe),
                    title: text(&window.title),
                    minimized: window.minimized,
                    placed: self.sessions.has(window),
                    rule: self.sessions.rule_of(window).map(|rule| rule.id.clone()),
                    screen_width: window.screen.width,
                    screen_height: window.screen.height,
                })
                .collect(),
            rules: self.rules.rules.clone(),
            shortcut: self.shortcut,
        }
    }
}

impl Keeper {
    pub fn new(folder: PathBuf) -> Self {
        let rules = Rules::load(&folder, frame::main_screen());
        let mut sessions = Sessions::default();
        sessions.follow(&rules.rules);
        Self {
            folder,
            inner: Mutex::new(Inner {
                rules,
                sessions,
                windows: Vec::new(),
                previous: 0,
                shortcut: false,
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // What it holds stays usable after a panic, and the windows still have to be put back.
        self.inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn keep(&self, inner: &mut Inner, rules: Rules) -> Result<(), Problem> {
        rules.save(&self.folder).map_err(|_| Problem::Rules)?;
        inner.sessions.follow(&rules.rules);
        inner.rules = rules;
        Ok(())
    }

    pub fn restore_all(&self) -> Result<(), Problem> {
        self.lock().sessions.restore_all(None)
    }
}

/// Starts the watch and takes the shortcut.
pub fn start(app: &AppHandle) {
    let shortcut = app
        .global_shortcut()
        .on_shortcut(SHORTCUT, |app, _, event| {
            if event.state == ShortcutState::Pressed {
                let app = app.clone();
                std::thread::spawn(move || toggle_front(&app));
            }
        })
        .is_ok();
    app.state::<Keeper>().lock().shortcut = shortcut;

    let app = app.clone();
    std::thread::spawn(move || {
        let keeper = app.state::<Keeper>();
        let mut sent = None;
        let mut tick = 0;
        loop {
            std::thread::sleep(TICK);
            tick = (tick + 1) % LIST;
            let front = desktop::front();
            let result = {
                let mut inner = keeper.lock();
                if let Some(window) = &front {
                    inner.previous = window.handle;
                }
                inner.sessions.tick(front.as_ref(), Instant::now())
            };
            if let Err(problem) = result {
                tell(&app, problem, front.as_ref());
            }
            let visible = app
                .get_webview_window("main")
                .is_some_and(|window| window.is_visible().unwrap_or(false));
            if visible && tick == 0 {
                let state = {
                    let mut inner = keeper.lock();
                    inner.refresh();
                    inner.state()
                };
                if sent.as_ref() != Some(&state) {
                    let _ = app.emit_to("main", STATE_EVENT, &state);
                    sent = Some(state);
                }
            }
        }
    });
}

fn tell(app: &AppHandle, problem: Problem, window: Option<&Window>) {
    let notice = Notice::Problem {
        problem,
        exe: window.map(|w| text(&w.exe)).unwrap_or_default(),
        title: window.map(|w| text(&w.title)).unwrap_or_default(),
    };
    let _ = app.emit_to("main", NOTICE_EVENT, notice);
}

/// Places the window in front with its rule or the default one, or puts it back.
pub fn toggle_front(app: &AppHandle) {
    let keeper = app.state::<Keeper>();
    let mut inner = keeper.lock();
    let window = desktop::front().or_else(|| desktop::inspect(inner.previous));
    let result = match &window {
        None => Err(Problem::NoWindow),
        Some(window) if inner.sessions.has(window) => inner.sessions.restore(window.handle),
        Some(window) => {
            let rule = inner
                .sessions
                .rule_of(window)
                .or_else(|| inner.rules.get(DEFAULT))
                .cloned();
            rule.ok_or(Problem::Rules)
                .and_then(|rule| inner.sessions.place(window, &rule))
        }
    };
    drop(inner);
    if let Err(problem) = result {
        tell(app, problem, window.as_ref());
    }
}

/// The entries of the tray menu, declared in `module.json`.
pub fn tray_action(app: &AppHandle, id: &str) {
    match id {
        "place" => toggle_front(app),
        "restore" => match app.state::<Keeper>().restore_all() {
            Ok(()) => {
                let _ = app.emit_to("main", NOTICE_EVENT, Notice::RestoredAll);
            }
            Err(problem) => tell(app, problem, None),
        },
        _ => {}
    }
}

/// The window the page speaks of, if it is still the same one.
fn find(handle: isize, pid: u32) -> Result<Window, Problem> {
    desktop::inspect(handle)
        .filter(|window| window.pid == pid)
        .ok_or(Problem::Gone)
}

// `async` runs these off the main thread, which a window slow to answer would block.

#[tauri::command(async)]
pub fn windows_state(keeper: Managed<'_, Keeper>) -> State {
    let mut inner = keeper.lock();
    inner.refresh();
    inner.state()
}

#[tauri::command(async)]
pub fn windows_icon(handle: isize, pid: u32) -> Option<String> {
    icons::icon(handle, pid)
}

/// Keeps the rule, then places the window with it.
#[tauri::command(async)]
pub fn windows_place(
    keeper: Managed<'_, Keeper>,
    handle: isize,
    pid: u32,
    rule: Rule,
) -> Result<State, Problem> {
    let mut inner = keeper.lock();
    let window = find(handle, pid)?;
    let rules = inner.rules.with(rule.clone()).ok_or(Problem::Size)?;
    keeper.keep(&mut inner, rules)?;
    inner.sessions.place(&window, &rule)?;
    Ok(inner.state())
}

#[tauri::command(async)]
pub fn windows_restore(keeper: Managed<'_, Keeper>, handle: isize) -> Result<State, Problem> {
    let mut inner = keeper.lock();
    inner.sessions.restore(handle)?;
    Ok(inner.state())
}

#[tauri::command(async)]
pub fn windows_restore_all(keeper: Managed<'_, Keeper>) -> Result<State, Problem> {
    let mut inner = keeper.lock();
    inner.sessions.restore_all(None)?;
    Ok(inner.state())
}

#[tauri::command(async)]
pub fn windows_save(keeper: Managed<'_, Keeper>, rule: Rule) -> Result<State, Problem> {
    let mut inner = keeper.lock();
    let rules = inner.rules.with(rule).ok_or(Problem::Size)?;
    keeper.keep(&mut inner, rules)?;
    Ok(inner.state())
}

/// Forgets a rule and puts back the windows it had placed.
#[tauri::command(async)]
pub fn windows_forget(keeper: Managed<'_, Keeper>, id: String) -> Result<State, Problem> {
    let mut inner = keeper.lock();
    inner.sessions.restore_all(Some(&id))?;
    let rules = inner.rules.without(&id);
    keeper.keep(&mut inner, rules)?;
    Ok(inner.state())
}

/// Lets the user choose a program. Only its name is kept.
#[tauri::command]
pub async fn windows_browse(window: tauri::WebviewWindow) -> Option<String> {
    let file = rfd::AsyncFileDialog::new()
        .set_parent(&window)
        .add_filter("*.exe", &["exe"])
        .pick_file()
        .await?;
    Some(file.file_name())
}
