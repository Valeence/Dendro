//! Components shows what is inside the PC and updates its drivers. It is a module of Dendro, which
//! starts it with `--hub`; run without it, it is an ordinary program. For each operation on a
//! driver, it also starts itself once more as administrator (see `elevated`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Everything it does is specific to Windows. Elsewhere, only the tests of the rules run.
#![cfg_attr(not(windows), allow(dead_code))]

mod bios;
#[cfg(windows)]
mod devices;
#[cfg(windows)]
mod elevated;
#[cfg(windows)]
mod firmware;
mod games;
mod hardware;
mod journal;
#[cfg(windows)]
mod keeper;
#[cfg(windows)]
mod launch;
mod makers;
#[cfg(windows)]
mod parts;
#[cfg(windows)]
mod places;
mod policy;
mod realtek;
mod smbios;
mod sources;
#[cfg(windows)]
mod system;
mod transaction;
#[cfg(windows)]
mod web;
#[cfg(windows)]
mod wua;

#[cfg(windows)]
fn run() -> tauri::Result<()> {
    use dendro_link::{drag, module, HUB_ARGUMENT};
    use tauri::{Manager, WindowEvent};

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
            keeper::components_state,
            keeper::components_hardware,
            keeper::components_search,
            keeper::components_install,
            keeper::components_return,
            keeper::components_open_backup,
            keeper::components_support,
            keeper::components_page,
            firmware::components_bios_search,
            firmware::components_bios_places,
            firmware::components_bios_prepare,
            firmware::components_bios_restart,
        ])
        .setup(|app| {
            let folder = app.path().app_data_dir()?;
            app.manage(keeper::Keeper::new(folder));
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
        .run(|_, _| {});
    Ok(())
}

#[cfg(windows)]
fn main() {
    let mut arguments = std::env::args_os()
        .skip(1)
        .map(|argument| argument.into_string().unwrap_or_default());
    if arguments.next().as_deref() == Some(transaction::ELEVATED_ARGUMENT) {
        // No window and no page as administrator.
        let arguments: Vec<String> = arguments.collect();
        std::process::exit(elevated::run(&arguments) as i32);
    }
    dendro_link::set_taskbar_identity();
    if let Err(reason) = dendro_link::attempt(run) {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Dendro")
            .set_description(format!(
                "Composants ne peut pas continuer.\nComponents cannot continue.\n\n{reason}"
            ))
            .show();
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only.");
}
