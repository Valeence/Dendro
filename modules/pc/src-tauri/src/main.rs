//! My PC shows the temperatures and the speeds of the PC, and sets its fans. It is a module of
//! Dendro, which starts it with `--hub`; run without it, it is an ordinary program.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Everything it does is specific to Windows. Elsewhere, only the tests of the curves and of the readings run.
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod basic;
mod curves;
#[cfg(windows)]
mod drives;
#[cfg(windows)]
mod gpus;
#[cfg(windows)]
mod helper;
#[cfg(windows)]
mod keeper;
mod problem;
mod readings;
mod sample;
#[cfg(windows)]
mod session;
mod settings;
#[cfg(windows)]
mod words;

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
            keeper::pc_state,
            keeper::pc_connect,
            keeper::pc_apply,
            keeper::pc_release,
            keeper::pc_locate,
            keeper::pc_rename,
            keeper::pc_place,
            keeper::pc_pawnio,
        ])
        .setup(|app| {
            let folder = app.path().app_data_dir()?;
            app.manage(keeper::Keeper::new(folder));
            let app = app.handle();
            keeper::watch(app);
            // It adds nothing to the tray menu.
            module::setup(app, |_, _| {});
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
            if let RunEvent::Exit = event {
                app.state::<keeper::Keeper>().stop();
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
                "Mon PC ne peut pas continuer.\nMy PC cannot continue.\n\n{reason}"
            ))
            .show();
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only.");
}
