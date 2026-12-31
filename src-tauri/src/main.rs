//! Dendro dims the screens and installs modules, each of which is a separate program.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod filter;
mod hub;
mod modules;
mod settings;
mod store;
mod system;
mod tray;

use dendro_link::{BrightnessChange, State};
use hub::{tell, Desk, Message};
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// Given by Windows when it starts Dendro, which then stays near the clock.
const HIDDEN: &str = "--hidden";
/// Turns the filter on and off from anywhere.
const SHORTCUT: &str = "Ctrl+Alt+L";

// The pages ask, the thread of `hub.rs` decides, and the result comes back as an event.

#[tauri::command]
fn hub_state(desk: tauri::State<Desk>) -> State {
    desk.state()
}

#[tauri::command]
fn hub_ready(app: AppHandle) {
    tell(&app, Message::PageReady);
}

/// Dendro's own pages have nothing to lose. Its modules use this one.
#[tauri::command]
fn hub_busy() {}

#[tauri::command]
fn hub_open(app: AppHandle, route: String) {
    let (place, here) = (None, true);
    tell(&app, Message::Open { route, place, here });
}

#[tauri::command]
fn hub_brightness(app: AppHandle, change: BrightnessChange) {
    tell(&app, Message::Brightness(change));
}

#[tauri::command]
fn hub_language(app: AppHandle, language: String) {
    tell(&app, Message::Language(language));
}

#[tauri::command]
fn hub_startup(app: AppHandle, on: bool) {
    tell(&app, Message::Startup(on));
}

#[tauri::command]
fn store_state(desk: tauri::State<Desk>) -> store::Store {
    desk.store()
}

#[tauri::command]
fn store_check(app: AppHandle) {
    tell(&app, Message::Check);
}

#[tauri::command]
fn module_install(app: AppHandle, id: String) {
    tell(&app, Message::Install(id));
}

#[tauri::command]
fn module_remove(app: AppHandle, id: String) {
    tell(&app, Message::Remove(id));
}

#[tauri::command]
fn module_restart(app: AppHandle, id: String) {
    tell(&app, Message::Restart(id));
}

#[tauri::command]
fn app_update(app: AppHandle) {
    tell(&app, Message::Update);
}

fn run() -> tauri::Result<()> {
    let hidden = std::env::args().any(|argument| argument == HIDDEN);

    let shortcut = tauri_plugin_global_shortcut::Builder::new()
        .with_handler(|app, _, event| {
            if event.state == ShortcutState::Pressed {
                tell(app, Message::ToggleFilter);
            }
        })
        .build();

    tauri::Builder::default()
        // First, so that a second Dendro closes before it does anything.
        .plugin(tauri_plugin_single_instance::init(|app, arguments, _| {
            let quiet = arguments.iter().any(|argument| argument == HIDDEN);
            if !quiet && app.try_state::<Desk>().is_some() {
                tell(app, Message::Reveal);
            }
        }))
        .plugin(dendro_link::drag::plugin())
        .plugin(shortcut)
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            hub_state,
            hub_ready,
            hub_busy,
            hub_open,
            hub_brightness,
            hub_language,
            hub_startup,
            store_state,
            store_check,
            module_install,
            module_remove,
            module_restart,
            app_update,
        ])
        .setup(move |app| {
            hub::start(app.handle(), hidden)?;
            // Another program may already use it: the panel and the menu do the same thing.
            let _ = app.global_shortcut().register(SHORTCUT);
            Ok(())
        })
        .on_menu_event(tray::on_menu)
        .on_window_event(|window, event| {
            // Everything keeps running near the clock until the user quits from there.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                tell(window.app_handle(), Message::Closed);
            }
        })
        .run(tauri::generate_context!())
}

fn main() {
    dendro_link::set_taskbar_identity();
    if let Err(reason) = dendro_link::attempt(run) {
        system::alert(&if system::language() == "en" {
            format!("Dendro cannot continue.\n\n{reason}")
        } else {
            format!("Dendro ne peut pas continuer.\n\n{reason}")
        });
    }
}
