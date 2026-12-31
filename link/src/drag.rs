//! Keeps the windows movable after a quick click on their bar.
//!
//! The page asks for the move as soon as the button is pressed. tao, which creates the windows, then
//! ignores every other request until Windows reports the end of the move. When the button is
//! released before the move starts, there is no end to report, and the window can no longer be moved
//! until the program restarts (<https://github.com/tauri-apps/tao/issues/1470>). This reports it in
//! every case. It can be removed once tao does the same.

use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

/// Watches every window of the program, from its creation.
pub fn plugin<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("drag")
        .on_window_ready(|_window| {
            #[cfg(windows)]
            if let Ok(handle) = _window.hwnd() {
                use windows_sys::Win32::UI::Shell::SetWindowSubclass;
                // Tauri calls this on the main thread, the only one allowed to do it.
                unsafe { SetWindowSubclass(handle.0 as _, Some(end_every_move), 1, 0) };
            }
        })
        .build()
}

#[cfg(windows)]
unsafe extern "system" fn end_every_move(
    window: windows_sys::Win32::Foundation::HWND,
    message: u32,
    wparam: usize,
    lparam: isize,
    _id: usize,
    _data: usize,
) -> isize {
    use windows_sys::Win32::UI::{
        Shell::DefSubclassProc,
        WindowsAndMessaging::{WM_EXITSIZEMOVE, WM_NCLBUTTONDOWN},
    };
    // The whole move takes place in this call, so it is over afterwards.
    let result = unsafe { DefSubclassProc(window, message, wparam, lparam) };
    if message == WM_NCLBUTTONDOWN {
        unsafe { DefSubclassProc(window, WM_EXITSIZEMOVE, 0, 0) };
    }
    result
}
