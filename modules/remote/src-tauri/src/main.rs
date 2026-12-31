//! Reaches the user's own Mac through SSH. It is a module of Dendro, which starts it with `--hub`;
//! run without it, it is an ordinary program.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// The page is only served on Windows. Elsewhere, only the tests run.
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(test)]
mod fake;
mod files;
mod identity;
#[cfg(windows)]
mod live;
mod monitor;
mod names;
mod packets;
mod power;
#[cfg(windows)]
mod remote;
mod road;
mod screen;
#[cfg(windows)]
mod secrets;
mod session;
mod store;
mod terminal;
mod tunnel;
mod wake;
mod wireguard;

/// The error is a word that the page turns into a sentence.
pub type Result<T, E = &'static str> = std::result::Result<T, E>;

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
            remote::remote_state,
            remote::remote_invite,
            remote::remote_look,
            remote::remote_add,
            remote::remote_connect,
            remote::remote_wake,
            remote::remote_disconnect,
            remote::remote_forget,
            remote::remote_metrics,
            remote::remote_power,
            remote::remote_list,
            remote::remote_make_folder,
            remote::remote_rename,
            remote::remote_delete,
            remote::remote_offer,
            remote::remote_send,
            remote::remote_receive,
            remote::remote_transfer_stop,
            remote::remote_outside_pick,
            remote::remote_outside_keep,
            remote::remote_outside_forget,
            live::remote_terminal_open,
            live::remote_terminal_read,
            live::remote_terminal_write,
            live::remote_terminal_resize,
            live::remote_terminal_scroll,
            live::remote_screen_start,
            live::remote_screen_next,
            live::remote_screen_input,
            live::remote_screen_stop,
            live::remote_screen_help,
        ])
        .setup(|app| {
            let folder = app.path().app_data_dir()?;
            app.manage(remote::Remote::new(folder));
            // It adds nothing to the tray menu.
            module::setup(app.handle(), |_, _| {});
            Ok(())
        })
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                module::close_requested(window.app_handle());
            }
            WindowEvent::DragDrop(event) => remote::dragged(window.app_handle(), event),
            _ => {}
        })
        .build(tauri::generate_context!())?
        .run(|app, event| {
            if let RunEvent::Exit = event {
                tauri::async_runtime::block_on(app.state::<remote::Remote>().end());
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
                "Accès distant ne peut pas continuer.\nRemote access cannot continue.\n\n{reason}"
            ))
            .show();
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows only.");
}
