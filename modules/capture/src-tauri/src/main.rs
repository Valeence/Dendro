//! Capture takes pictures and videos of the screen and keeps them in a library. It is a module of
//! Dendro, which starts it with `--hub`; run without it, it is an ordinary program.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod capture;
mod capture_files;
mod clipboard;
mod commands;
mod credentials;
mod discord;
mod google_drive;
mod library;
mod media;
mod recording;
mod system;
mod util;

use dendro_link::{drag, module, HUB_ARGUMENT};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

/// The page starts the capture chosen in the tray menu. `id` comes from `module.json`.
fn tray_action(app: &AppHandle, id: &str) {
    let _ = app.emit_to("main", "tray-capture", id);
}

fn run() -> tauri::Result<()> {
    let mut builder = tauri::Builder::default();
    // Dendro never starts a second one, and must not see the one it starts close by itself because
    // another is open.
    if !std::env::args().any(|argument| argument == HUB_ARGUMENT) {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            // The first one can still be opening.
            if app.try_state::<module::Link>().is_some() {
                module::come_forward(app);
            }
        }));
    }
    builder
        .plugin(drag::plugin())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(commands::handler())
        .setup(|app| {
            let app = app.handle();
            library::allow_library_asset_dirs(app);
            if let Ok(paths) = library::LibraryPaths::of(app) {
                paths.clear_compress_dir();
            }
            recording::clear_old_recordings(app);
            module::setup(app, tray_action);
            Ok(())
        })
        .on_window_event(|window, event| {
            // The recording controls really close.
            if let ("main", WindowEvent::CloseRequested { api, .. }) = (window.label(), event) {
                api.prevent_close();
                module::close_requested(window.app_handle());
            }
        })
        .run(tauri::generate_context!())
}

fn main() {
    dendro_link::set_taskbar_identity();
    if let Err(reason) = dendro_link::attempt(run) {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Dendro")
            .set_description(format!(
                "Capture ne peut pas continuer.\nCapture cannot continue.\n\n{reason}"
            ))
            .show();
    }
}
