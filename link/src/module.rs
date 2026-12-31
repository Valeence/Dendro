//! The side of the link that runs inside a module.
//!
//! A module calls [`setup`] once, adds the `hub_*` commands to its handler and lets
//! [`close_requested`] decide what closing the window means. Its page uses `shared/lib/hub.ts`,
//! the same as Dendro's.

use std::{
    io::{BufRead, Write},
    sync::{mpsc, Mutex},
    time::Duration,
};

use tauri::{AppHandle, Emitter, Manager, State as Managed, Wry};

use crate::{
    arrive, close, hand_over_focus, leave, place_of, put_back, Arrival, BrightnessChange, State,
    ToHub, ToModule, ARRIVE_EVENT, HUB_ARGUMENT, STATE_EVENT,
};

pub struct Link {
    /// Started by Dendro, as opposed to run on its own during development.
    connected: bool,
    state: Mutex<State>,
    /// Waiting for the answer to [`ToHub::StepAside`].
    aside: Mutex<Option<mpsc::Sender<bool>>>,
}

impl Link {
    fn send(&self, message: &ToHub) {
        if !self.connected {
            return;
        }
        if let Ok(mut line) = serde_json::to_vec(message) {
            line.push(b'\n');
            let mut out = std::io::stdout().lock();
            // Dendro is gone when this fails, and the reader below ends the program.
            let _ = out.write_all(&line).and_then(|()| out.flush());
        }
    }
}

/// Connects to Dendro. `action` receives the entries of the tray menu declared by the module, on
/// a background thread.
pub fn setup(app: &AppHandle<Wry>, action: fn(&AppHandle<Wry>, &str)) {
    let connected = std::env::args().any(|argument| argument == HUB_ARGUMENT);
    app.manage(Link {
        connected,
        state: Mutex::new(State::default()),
        aside: Mutex::new(None),
    });
    if !connected {
        // `hub_ready` shows the window.
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            // An unknown message comes from a newer Dendro and is not for this version.
            let Ok(message) = serde_json::from_str::<ToModule>(&line) else {
                continue;
            };
            match message {
                ToModule::State { state } => {
                    *app.state::<Link>().state.lock().unwrap() = state.clone();
                    let _ = app.emit(STATE_EVENT, state);
                }
                ToModule::Show { place, from } => {
                    arrive(&app, place, Arrival { from, route: None });
                    app.state::<Link>().send(&ToHub::Shown);
                }
                ToModule::Hide => leave(&app),
                ToModule::Action { id } => action(&app, &id),
                ToModule::Aside { visible } => {
                    if let Some(waiting) = app.state::<Link>().aside.lock().unwrap().take() {
                        let _ = waiting.send(visible);
                    }
                }
                ToModule::Quit => break,
            }
        }
        // End of input: Dendro has quit, so nothing could reach this program any more.
        app.exit(0);
    });
}

/// Brings the window forward because the user asked for it, for example from a shortcut.
pub fn come_forward(app: &AppHandle<Wry>) {
    arrive(app, None, Arrival::default());
    app.state::<Link>().send(&ToHub::Shown);
}

/// Shows the window on the module's own initiative, for example after a capture. A fullscreen app
/// stays in front.
pub fn come_back(app: &AppHandle<Wry>) {
    let _ = app.emit_to("main", ARRIVE_EVENT, Arrival::default());
    put_back(app);
    app.state::<Link>().send(&ToHub::Shown);
}

/// The close button hides the window and leaves the module running. On its own, the module quits.
pub fn close_requested(app: &AppHandle<Wry>) {
    let link = app.state::<Link>();
    if !link.connected {
        app.exit(0);
        return;
    }
    close(app);
    link.send(&ToHub::Closed);
}

fn is_visible(app: &AppHandle<Wry>) -> bool {
    app.get_webview_window("main")
        .is_some_and(|window| window.is_visible().unwrap_or(false))
}

#[tauri::command]
pub fn hub_state(link: Managed<'_, Link>) -> State {
    link.state.lock().unwrap().clone()
}

/// Called by the page when it is ready to be shown.
#[tauri::command]
pub fn hub_ready(app: AppHandle<Wry>, link: Managed<'_, Link>) {
    if link.connected {
        link.send(&ToHub::Ready);
    }
    // Already on screen, the page has been loaded again.
    if !link.connected || is_visible(&app) {
        arrive(&app, None, Arrival::default());
    }
}

#[tauri::command]
pub fn hub_busy(link: Managed<'_, Link>, busy: bool) {
    link.send(&ToHub::Busy { busy });
}

#[tauri::command]
pub fn hub_open(app: AppHandle<Wry>, link: Managed<'_, Link>, route: String) {
    let place = app.get_webview_window("main").and_then(|w| place_of(&w));
    hand_over_focus();
    link.send(&ToHub::Open { route, place });
}

/// Hides the windows of Dendro and of the other modules before a capture. Returns whether one of
/// them was visible. A module hides its own window itself.
#[tauri::command]
pub async fn hub_step_aside(app: AppHandle<Wry>) -> bool {
    let link = app.state::<Link>();
    if !link.connected {
        return false;
    }
    let (answer, answered) = mpsc::channel();
    *link.aside.lock().unwrap() = Some(answer);
    link.send(&ToHub::StepAside);
    tauri::async_runtime::spawn_blocking(move || {
        answered
            .recv_timeout(Duration::from_millis(800))
            .unwrap_or(false)
    })
    .await
    .unwrap_or(false)
}

/// Shows again the window hidden by [`hub_step_aside`], when a capture is cancelled.
#[tauri::command]
pub fn hub_step_back(link: Managed<'_, Link>) {
    link.send(&ToHub::StepBack);
}

#[tauri::command]
pub fn hub_brightness(link: Managed<'_, Link>, change: BrightnessChange) {
    link.send(&ToHub::Brightness { change });
}

#[tauri::command]
pub fn hub_language(link: Managed<'_, Link>, language: String) {
    link.send(&ToHub::Language { language });
}

#[tauri::command]
pub fn hub_startup(link: Managed<'_, Link>, on: bool) {
    link.send(&ToHub::Startup { on });
}
