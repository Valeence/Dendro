//! What the page can ask of the terminal and of the screen, which both go on until it says so.

use std::sync::Arc;

use tauri::{ipc, State as Managed};
use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

use crate::{
    packets::{Input, Picture, Quality},
    remote::Remote,
    screen::Cast,
    secrets,
    session::locked,
    terminal::{Frame, Shell},
    Result,
};

/// How to install the companion on the Mac.
const HELP: &str = "https://github.com/Valeence/Dendro/tree/main/modules/remote/macos";

fn shell(remote: &Remote) -> Result<Arc<Shell>> {
    locked(&remote.session()?.shell).clone().ok_or("terminal")
}

/// Finds the terminal of this connection as it was left, or opens one.
#[tauri::command]
pub async fn remote_terminal_open(
    remote: Managed<'_, Remote>,
    columns: u16,
    rows: u16,
) -> Result<()> {
    let session = remote.session()?;
    let open = locked(&session.shell)
        .clone()
        .filter(|shell| shell.is_open());
    match open {
        Some(shell) => shell.resize(columns, rows).await,
        None => Shell::open(&session, columns, rows).await.map(drop),
    }
}

/// Answers when there is something new since `seen`, and `None` once the terminal is closed.
#[tauri::command]
pub async fn remote_terminal_read(remote: Managed<'_, Remote>, seen: u64) -> Result<Option<Frame>> {
    Ok(shell(&remote)?.read(seen).await)
}

#[tauri::command]
pub async fn remote_terminal_write(remote: Managed<'_, Remote>, text: String) -> Result<()> {
    shell(&remote)?.write(text).await
}

#[tauri::command]
pub async fn remote_terminal_resize(
    remote: Managed<'_, Remote>,
    columns: u16,
    rows: u16,
) -> Result<()> {
    shell(&remote)?.resize(columns, rows).await
}

#[tauri::command(async)]
pub fn remote_terminal_scroll(remote: Managed<'_, Remote>, lines: i32) -> Result<()> {
    shell(&remote)?.scroll(lines);
    Ok(())
}

#[tauri::command]
pub async fn remote_screen_start(
    remote: Managed<'_, Remote>,
    ticket: u32,
    quality: Quality,
    control: bool,
    display: u32,
) -> Result<Picture> {
    let session = remote.session()?;
    let key = secrets::key(remote.folder())?;
    Cast::start(&session, &key, ticket, quality, control, display).await
}

/// The next image, as bytes: the page would take too long to read it as text.
#[tauri::command]
pub async fn remote_screen_next(remote: Managed<'_, Remote>, ticket: u32) -> Result<ipc::Response> {
    let cast = Cast::of(&*remote.session()?, ticket)?;
    cast.next().await.map(ipc::Response::new)
}

#[tauri::command]
pub async fn remote_screen_input(
    remote: Managed<'_, Remote>,
    ticket: u32,
    inputs: Vec<Input>,
) -> Result<()> {
    let cast = Cast::of(&*remote.session()?, ticket)?;
    cast.input(&inputs).await
}

#[tauri::command]
pub async fn remote_screen_stop(remote: Managed<'_, Remote>, ticket: u32) -> Result<()> {
    if let Ok(cast) = Cast::of(&*remote.session()?, ticket) {
        cast.end().await;
    }
    Ok(())
}

/// Opens the instructions in the browser.
#[tauri::command(async)]
pub fn remote_screen_help() {
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (verb, link) = (wide("open"), wide(HELP));
    unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            link.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}
