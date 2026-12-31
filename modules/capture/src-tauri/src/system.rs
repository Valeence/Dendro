//! Questions about the user's desktop: the platform, the foreground window and whether something
//! fills the screen.

use serde::Serialize;
use tauri::AppHandle;

/// The app and window title in the foreground, used to label captures.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ActiveWindowContext {
    app_name: Option<String>,
    window_title: Option<String>,
}

/// Whether a game, a fullscreen video or a presentation is using the screen. The frontend checks
/// this before showing its window after a shortcut capture, since a window appearing over a
/// fullscreen game would take the player out of it.
#[tauri::command]
pub(crate) async fn fullscreen_app_active() -> bool {
    dendro_link::fullscreen_app_active()
}

/// Whether it covers Capture's own window, which is then not in the way of a capture. It can also be
/// on another display.
#[tauri::command]
pub(crate) async fn behind_fullscreen_app(app: AppHandle) -> bool {
    dendro_link::behind_fullscreen_app(&app)
}

/// Whether Capture's own window is in front, and so has to come back there after a capture.
#[tauri::command]
pub(crate) async fn main_window_in_front(app: AppHandle) -> bool {
    dendro_link::in_front(&app)
}

/// The operating system name, such as `windows` or `macos`.
#[tauri::command]
pub(crate) fn platform_label() -> &'static str {
    std::env::consts::OS
}

/// Shows the window in place of the one that was visible: again after a capture, or `forward` when
/// the user asked for it.
#[tauri::command]
pub(crate) fn present_main_window(app: AppHandle, forward: bool) {
    if forward {
        dendro_link::module::come_forward(&app);
    } else {
        dendro_link::module::come_back(&app);
    }
}

/// Title of the foreground window and file name of its program, without the extension.
#[tauri::command]
pub(crate) fn active_window_context() -> ActiveWindowContext {
    #[cfg(target_os = "windows")]
    {
        foreground_window()
    }
    #[cfg(not(target_os = "windows"))]
    {
        ActiveWindowContext::default()
    }
}

#[cfg(target_os = "windows")]
fn foreground_window() -> ActiveWindowContext {
    use std::path::Path;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };

    let window = unsafe { GetForegroundWindow() };
    if window.is_null() {
        return ActiveWindowContext::default();
    }

    // Longer titles are cut.
    let mut title = [0_u16; 261];
    let length = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
    let window_title = label(&title[..length.max(0) as usize]);

    let mut process_id = 0;
    unsafe { GetWindowThreadProcessId(window, &mut process_id) };
    // Refused for programs run by another user, whose captures then have no app name.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
    let mut app_name = None;
    if !process.is_null() {
        let mut path = vec![0_u16; 32_768];
        let mut length = path.len() as u32;
        let found =
            unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) };
        unsafe { CloseHandle(process) };
        if found != 0 {
            app_name = label(&path[..length as usize])
                .as_deref()
                .and_then(|path| Path::new(path).file_stem())
                .map(|name| name.to_string_lossy().into_owned());
        }
    }

    ActiveWindowContext {
        app_name,
        window_title,
    }
}

/// Text read from Windows, or `None` when it is blank.
#[cfg(target_os = "windows")]
fn label(text: &[u16]) -> Option<String> {
    let text = String::from_utf16_lossy(text);
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}
