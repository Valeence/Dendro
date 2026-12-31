//! Devices sets the mouse and the headset without the software of their maker. It is a module of
//! Dendro, which starts it with `--hub`; run without it, it is an ordinary program.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Talking to the devices is specific to Windows. Elsewhere, only the tests of the rest run.
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod audio;
mod bus;
#[cfg(windows)]
mod desk;
mod files;
mod guard;
mod headset;
#[cfg(windows)]
mod hid;
#[cfg(windows)]
mod iocenter;
mod levels;
mod mouse;
mod problem;
mod profiles;

#[cfg(windows)]
fn run() -> tauri::Result<()> {
    use dendro_link::{drag, module, HUB_ARGUMENT};
    use tauri::{Manager, RunEvent, WindowEvent};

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
        .invoke_handler(tauri::generate_handler![
            module::hub_state,
            module::hub_ready,
            module::hub_busy,
            module::hub_open,
            module::hub_step_aside,
            module::hub_step_back,
            module::hub_brightness,
            module::hub_language,
            module::hub_startup,
            desk::devices_setup,
            desk::devices_read,
            desk::devices_memory,
            desk::devices_mouse,
            desk::devices_activate,
            desk::devices_program,
            desk::devices_headset,
            desk::devices_levels,
            desk::devices_keyboard,
            desk::devices_save,
            desk::devices_remove,
            desk::devices_export,
            desk::devices_import,
        ])
        .setup(|app| {
            let folder = app.path().app_data_dir()?;
            app.manage(desk::Desk::new(folder));
            // Nothing in the tray menu.
            module::setup(app.handle(), |_, _| {});
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                module::close_requested(window.app_handle());
            }
        })
        .build(tauri::generate_context!())?
        .run(|app, event| {
            // The memory of the mouse must not be left half written.
            if let RunEvent::Exit = event {
                app.state::<desk::Desk>().finish();
            }
        });
    Ok(())
}

#[cfg(windows)]
fn main() {
    dendro_link::set_taskbar_identity();
    if let Err(reason) = dendro_link::attempt(run) {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Dendro")
            .set_description(format!(
                "Périphériques ne peut pas continuer.\nDevices cannot continue.\n\n{reason}"
            ))
            .show();
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only.");
}
