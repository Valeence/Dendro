//! What Dendro and its modules say to each other.
//!
//! A module is a separate program with its own window, the same size and with the same bar as
//! Dendro's. Dendro starts it with `--hub` and talks to it through its standard input and output,
//! one JSON object per line. Only one of the windows is visible at a time: when the user changes
//! tab, the next window appears exactly where the previous one was, so it feels like one app.
//!
//! A module sends [`ToHub::Shown`] once its window is on screen. Dendro then hides every other
//! window, which avoids showing the desktop between two pages. The page is told about both, so it
//! can play its entrance as if it had just been opened in the same window ([`arrive`], [`leave`]).

pub mod module;

use std::{
    panic::{catch_unwind, AssertUnwindSafe},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, Runtime, WebviewWindow};

/// Raised when a module built for an older Dendro can no longer work with this one.
pub const PROTOCOL: u32 = 1;

/// Argument given to a module started by Dendro. Without it, the module runs on its own.
pub const HUB_ARGUMENT: &str = "--hub";

/// Taskbar identity shared by every window, so they are grouped under a single button.
pub const APP_ID: &str = "com.dendrostudios.dendro";

/// Name of the event that carries a new [`State`] to a page.
pub const STATE_EVENT: &str = "hub-state";

/// Name of the event that carries an [`Arrival`] to a page about to be shown.
pub const ARRIVE_EVENT: &str = "hub-arrive";

/// Name of the event sent to a page about to be replaced by another window.
pub const LEAVE_EVENT: &str = "hub-leave";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tab {
    pub id: String,
    pub fr: String,
    pub en: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Brightness {
    /// Chosen level, from 10 to 100. 100 leaves the screen as it is.
    pub level: u8,
    /// Whether the filter is applied.
    pub on: bool,
    /// Whether the filter comes back when Dendro starts.
    pub resume: bool,
}

impl Default for Brightness {
    fn default() -> Self {
        Self {
            level: 60,
            on: false,
            resume: false,
        }
    }
}

/// Fields left out keep their value.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BrightnessChange {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume: Option<bool>,
}

/// Everything the common bar displays. Dendro owns it and sends it again after each change.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    /// `fr` or `en`.
    pub language: String,
    /// Whether Dendro starts with Windows.
    pub startup: bool,
    /// Whether an update is waiting, for Dendro or for a module.
    pub update: bool,
    pub brightness: Brightness,
    /// Installed modules, in display order.
    pub tabs: Vec<Tab>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            language: "fr".into(),
            startup: false,
            update: false,
            brightness: Brightness::default(),
            tabs: Vec::new(),
        }
    }
}

/// Outer position of a window, in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub x: i32,
    pub y: i32,
}

/// Tells a page how it is being shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Arrival {
    /// Tab or page shown until now, or nothing when no window was visible.
    pub from: Option<String>,
    /// Page to open. Only used by Dendro, which has several.
    pub route: Option<String>,
}

/// From Dendro to a module.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ToModule {
    State {
        state: State,
    },
    /// Show the window, at `place` when there is one. `from` is the tab or page shown until now.
    /// The module answers [`ToHub::Shown`].
    Show {
        place: Option<Place>,
        from: Option<String>,
    },
    Hide,
    /// An entry of the tray menu, declared in the module's `module.json`.
    Action {
        id: String,
    },
    /// Answers [`ToHub::StepAside`]. `visible` tells whether a window had to be hidden.
    Aside {
        visible: bool,
    },
    Quit,
}

/// From a module to Dendro.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ToHub {
    /// The page is loaded and can be shown.
    Ready,
    /// The window is on screen, either as asked or because the module brought it forward.
    Shown,
    /// The user closed the window. Everything keeps running in the notification area.
    Closed,
    /// The screen is about to be captured: hide the windows of Dendro and of the other modules.
    /// Dendro answers [`ToModule::Aside`] once they are hidden.
    StepAside,
    /// The capture was cancelled: show again the window hidden by [`ToHub::StepAside`], if any.
    StepBack,
    /// Work in progress that quitting or updating would lose.
    Busy {
        busy: bool,
    },
    /// Another tab or page was chosen in the bar. `route` is a module id, `modules`, `updates`
    /// or `preferences`.
    Open {
        route: String,
        place: Option<Place>,
    },
    Brightness {
        change: BrightnessChange,
    },
    Language {
        language: String,
    },
    Startup {
        on: bool,
    },
}

/// Groups the windows of Dendro and its modules under one taskbar button. Call it before creating
/// any window.
pub fn set_taskbar_identity() {
    #[cfg(windows)]
    {
        let id: Vec<u16> = APP_ID.encode_utf16().chain([0]).collect();
        unsafe {
            windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
        }
    }
}

/// Runs a program to its end, or returns why it could not go on. Tauri panics when it cannot create
/// the window, for example when WebView2 is missing, and nothing at all would appear.
pub fn attempt(run: impl FnOnce() -> tauri::Result<()>) -> Result<(), String> {
    match catch_unwind(AssertUnwindSafe(run)) {
        Ok(result) => result.map_err(|error| error.to_string()),
        Err(panic) => Err(panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|text| text.to_string()))
            .unwrap_or_default()),
    }
}

/// Lets the next window take the focus. Windows only grants it to the program in the foreground,
/// so the one leaving has to pass it on.
pub fn hand_over_focus() {
    #[cfg(windows)]
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(u32::MAX);
    }
}

pub fn place_of<R: Runtime>(window: &WebviewWindow<R>) -> Option<Place> {
    // A minimized window reports a position far outside the screens.
    if window.is_minimized().unwrap_or(false) || !window.is_visible().unwrap_or(false) {
        return None;
    }
    let position = window.outer_position().ok()?;
    Some(Place {
        x: position.x,
        y: position.y,
    })
}

/// Shows the main window in place of the one that was visible.
pub fn arrive<R: Runtime>(app: &AppHandle<R>, place: Option<Place>, arrival: Arrival) {
    let _ = app.emit_to("main", ARRIVE_EVENT, arrival);
    present(app, place);
}

/// Hides the main window once another one has taken its place.
pub fn leave<R: Runtime>(app: &AppHandle<R>) {
    let _ = app.emit_to("main", LEAVE_EVENT, ());
    // The page clears itself behind the other window, so its next entrance starts from there.
    std::thread::sleep(Duration::from_millis(60));
    conceal(app);
}

/// Shows, restores and focuses the main window.
pub fn present<R: Runtime>(app: &AppHandle<R>, place: Option<Place>) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if let Some(Place { x, y }) = place {
        let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
    }
    // Show and restore before adding the taskbar button back, so the button always belongs to a
    // window that can be activated.
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_skip_taskbar(false);
    let _ = window.set_focus();
    // After a monitor change the window can end up outside every display.
    if !on_a_monitor(&window) {
        let _ = window.center();
    }
}

/// Hides the main window and its taskbar button.
pub fn conceal<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        // The window is hidden before its taskbar button is removed. In the reverse order, an
        // interruption between the two calls can leave a button that does nothing.
        let _ = window.hide();
        let _ = window.set_skip_taskbar(true);
    }
}

/// Whether any part of the window overlaps a connected monitor. Returns `true` when the geometry
/// cannot be read.
fn on_a_monitor<R: Runtime>(window: &WebviewWindow<R>) -> bool {
    let (Ok(position), Ok(size), Ok(monitors)) = (
        window.outer_position(),
        window.outer_size(),
        window.available_monitors(),
    ) else {
        return true;
    };
    monitors.iter().any(|monitor| {
        let origin = monitor.position();
        let bounds = monitor.size();
        position.x < origin.x + bounds.width as i32
            && position.x + size.width as i32 > origin.x
            && position.y < origin.y + bounds.height as i32
            && position.y + size.height as i32 > origin.y
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_keep_their_written_form() {
        let show = ToModule::Show {
            place: Some(Place { x: -10, y: 4 }),
            from: Some("modules".into()),
        };
        assert_eq!(
            serde_json::to_string(&show).unwrap(),
            r#"{"type":"show","place":{"x":-10,"y":4},"from":"modules"}"#
        );
        let change: ToHub =
            serde_json::from_str(r#"{"type":"brightness","change":{"level":40}}"#).unwrap();
        assert_eq!(
            change,
            ToHub::Brightness {
                change: BrightnessChange {
                    level: Some(40),
                    ..Default::default()
                }
            }
        );
        assert_eq!(
            serde_json::to_string(&ToHub::Shown).unwrap(),
            r#"{"type":"shown"}"#
        );
    }
}
