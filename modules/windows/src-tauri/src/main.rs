//! Windows gives each app the size and the place chosen for it. It is a module of Dendro, which
//! starts it with `--hub`; run without it, it is an ordinary program.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Everything it does is specific to Windows. Elsewhere, only the tests of the rules run.
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod desktop;
#[cfg(windows)]
mod frame;
#[cfg(windows)]
mod icons;
#[cfg(windows)]
mod keeper;
#[cfg(windows)]
mod matching;
mod placement;
mod rules;
#[cfg(windows)]
mod sessions;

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
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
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
            keeper::windows_state,
            keeper::windows_icon,
            keeper::windows_place,
            keeper::windows_restore,
            keeper::windows_restore_all,
            keeper::windows_save,
            keeper::windows_forget,
            keeper::windows_browse,
        ])
        .setup(|app| {
            let folder = app.path().app_data_dir()?;
            app.manage(keeper::Keeper::new(folder));
            let app = app.handle();
            keeper::start(app);
            module::setup(app, keeper::tray_action);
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
            // Without Dendro, nothing could put the windows back any more.
            if let RunEvent::Exit = event {
                let _ = app.state::<keeper::Keeper>().restore_all();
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
                "Fenêtres ne peut pas continuer.\nWindows cannot continue.\n\n{reason}"
            ))
            .show();
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only.");
}
