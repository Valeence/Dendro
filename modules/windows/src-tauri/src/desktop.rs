//! Reads the windows of the desktop. Nothing here changes them, and nothing is sent to them: some
//! belong to games.

use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, ERROR_INSUFFICIENT_BUFFER, LPARAM},
    Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
    System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GetAncestor, GetClassNameW, GetDesktopWindow, GetForegroundWindow,
        GetShellWindow, GetWindow, GetWindowLongW, GetWindowTextW, IsWindowVisible, GA_ROOT,
        GWL_EXSTYLE, GWL_STYLE, GW_OWNER, WS_CHILD, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    },
};

use crate::{
    frame::{geometry, identity, Geometry},
    placement::{full, Rect},
};

/// Programs of Windows that must never be moved.
const EXCLUDED: &[&str] = &[
    "dwm.exe",
    "csrss.exe",
    "winlogon.exe",
    "wininit.exe",
    "services.exe",
    "svchost.exe",
    "sihost.exe",
    "ShellExperienceHost.exe",
    "ShellHost.exe",
    "StartMenuExperienceHost.exe",
    "LockApp.exe",
    "LogonUI.exe",
    "CredentialUIBroker.exe",
    "consent.exe",
    "SearchHost.exe",
    "SearchApp.exe",
    "SearchUI.exe",
    "TextInputHost.exe",
    "SystemSettingsBroker.exe",
    "ScreenClippingHost.exe",
    "SecurityHealthSystray.exe",
    "SecHealthUI.exe",
    "Taskmgr.exe",
];

const EXCLUDED_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "NotifyIconOverflowWindow",
    "Windows.UI.Core.CoreWindow",
    "MultitaskingViewFrame",
    "TaskListThumbnailWnd",
    "XamlExplorerHostIslandWindow",
    "#32768",
    "#32769",
    "#32770",
    "tooltips_class32",
    "SysShadow",
    "IME",
    "MSCTFIME UI",
];

/// Programs of no interest in the list. A rule can still name them.
const HELPERS: &[&str] = &[
    "backgroundTaskHost.exe",
    "ctfmon.exe",
    "dllhost.exe",
    "GameBar.exe",
    "GameBarFTServer.exe",
    "GameBarPresenceWriter.exe",
    "RuntimeBroker.exe",
    "SystemSettings.exe",
    "taskhostw.exe",
    "WerFault.exe",
    "WerFaultSecure.exe",
    "Widgets.exe",
    "WidgetService.exe",
];

fn same(name: &[u16], ascii: &str) -> bool {
    name.len() == ascii.len() && starts_with(name, ascii)
}

fn starts_with(name: &[u16], ascii: &str) -> bool {
    name.len() >= ascii.len()
        && name
            .iter()
            .zip(ascii.bytes())
            .all(|(&c, b)| c <= 127 && (c as u8).eq_ignore_ascii_case(&b))
}

fn cloaked(handle: isize) -> bool {
    let mut hidden = 0_u32;
    unsafe {
        DwmGetWindowAttribute(
            handle as _,
            DWMWA_CLOAKED as u32,
            (&raw mut hidden).cast(),
            size_of::<u32>() as u32,
        ) == 0
            && hidden != 0
    }
}

/// The path of the program of a process. Its memory is never read.
pub fn executable_path(pid: u32) -> Option<Vec<u16>> {
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if process.is_null() {
        return None;
    }
    let mut path = Vec::new();
    // A path is rarely long.
    for size in [1024_u32, 32768] {
        path.resize(size as usize, 0_u16);
        let mut length = size;
        let read =
            unsafe { QueryFullProcessImageNameW(process, 0, path.as_mut_ptr(), &mut length) } != 0;
        let short = !read && unsafe { GetLastError() } == ERROR_INSUFFICIENT_BUFFER;
        path.truncate(if read { length as usize } else { 0 });
        if !short {
            break;
        }
    }
    unsafe { CloseHandle(process) };
    (!path.is_empty()).then_some(path)
}

#[derive(Clone, Debug)]
pub struct Window {
    pub handle: isize,
    pub pid: u32,
    pub thread: u32,
    pub bounds: Rect,
    pub screen: Rect,
    pub minimized: bool,
    pub maximized: bool,
    pub borderless: bool,
    /// The program, such as `chrome.exe`.
    pub exe: Vec<u16>,
    pub title: Vec<u16>,
}

impl Window {
    pub fn full(&self) -> bool {
        full(
            self.bounds,
            self.screen,
            self.minimized,
            self.maximized,
            self.borderless,
        )
    }

    /// Whether the list shows it. A minimised window can have no size and no title, and some games
    /// never have a title.
    pub fn listed(&self) -> bool {
        !HELPERS.iter().any(|name| same(&self.exe, name))
            && (self.minimized
                || !self.title.is_empty()
                || (self.bounds.width > 1
                    && self.bounds.height > 1
                    && !same(&self.exe, "ApplicationFrameHost.exe")))
    }
}

fn trimmed(mut text: &[u16]) -> &[u16] {
    let space = |c: &u16| char::from_u32(u32::from(*c)).is_some_and(char::is_whitespace);
    while text.first().is_some_and(space) {
        text = &text[1..];
    }
    while text.last().is_some_and(space) {
        text = &text[..text.len() - 1];
    }
    text
}

/// A window that can be placed, or `None` for everything else on the desktop.
pub fn inspect(handle: isize) -> Option<Window> {
    let (pid, thread) = identity(handle);
    if handle == 0 || pid <= 4 || thread == 0 {
        return None;
    }
    // The tests only use hidden windows of their own.
    let own = pid == std::process::id();
    if own != cfg!(test) {
        return None;
    }
    let raw = handle as _;
    unsafe {
        if (IsWindowVisible(raw) != 0) == cfg!(test)
            || raw == GetDesktopWindow()
            || raw == GetShellWindow()
            || GetAncestor(raw, GA_ROOT) != raw
            || !GetWindow(raw, GW_OWNER).is_null()
            || GetWindowLongW(raw, GWL_STYLE) as u32 & WS_CHILD != 0
            || GetWindowLongW(raw, GWL_EXSTYLE) as u32 & (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) != 0
            || (!cfg!(test) && cloaked(handle))
        {
            return None;
        }
    }
    let mut class = [0; 256];
    let length = unsafe { GetClassNameW(raw, class.as_mut_ptr(), class.len() as i32) };
    let class = class
        .get(..length as usize)
        .filter(|name| !name.is_empty())?;
    if EXCLUDED_CLASSES.iter().any(|name| same(class, name)) {
        return None;
    }
    let Geometry {
        bounds,
        screen,
        minimized,
        maximized,
        borderless,
    } = geometry(handle)?;
    let path = executable_path(pid)?;
    let exe = path.rsplit(|&c| c == u16::from(b'\\')).next()?.to_vec();
    if exe.is_empty()
        || EXCLUDED.iter().any(|name| same(&exe, name))
        // The windows of Dendro and of its modules keep their size.
        || (starts_with(&exe, "dendro") && !cfg!(test))
        || (same(&exe, "explorer.exe")
            && !same(class, "CabinetWClass")
            && !same(class, "ExploreWClass"))
    {
        return None;
    }
    let mut title = [0; 1024];
    // Windows keeps the titles of the other programs itself, so a hung one cannot block this.
    let length = unsafe { GetWindowTextW(raw, title.as_mut_ptr(), title.len() as i32) };
    let title = trimmed(&title[..length.max(0) as usize]).to_vec();
    (identity(handle) == (pid, thread)).then_some(Window {
        handle,
        pid,
        thread,
        bounds,
        screen,
        minimized,
        maximized,
        borderless,
        exe,
        title,
    })
}

/// The window in front, when it can be placed.
pub fn front() -> Option<Window> {
    inspect(unsafe { GetForegroundWindow() } as isize)
}

/// The windows worth showing, from front to back.
pub fn windows() -> Vec<Window> {
    unsafe extern "system" fn collect(
        handle: windows_sys::Win32::Foundation::HWND,
        found: LPARAM,
    ) -> i32 {
        if let Some(window) = inspect(handle as isize).filter(Window::listed) {
            (*(found as *mut Vec<Window>)).push(window);
        }
        1
    }
    let mut found: Vec<Window> = Vec::new();
    unsafe { EnumWindows(Some(collect), (&raw mut found) as LPARAM) };
    found
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A window that does not exist.
    pub fn sample(exe: &str, title: &str) -> Window {
        Window {
            handle: 1,
            pid: 101,
            thread: 1,
            bounds: Rect {
                x: 0,
                y: 0,
                width: 1280,
                height: 720,
            },
            screen: Rect {
                x: 0,
                y: 0,
                width: 5120,
                height: 1440,
            },
            minimized: false,
            maximized: false,
            borderless: false,
            exe: exe.encode_utf16().collect(),
            title: title.encode_utf16().collect(),
        }
    }

    #[test]
    fn games_without_a_title_are_listed_but_not_the_helpers_of_windows() {
        let mut game = sample("cs2.exe", "");
        assert!(game.listed());
        game.bounds = Rect::default();
        assert!(!game.listed());
        game.minimized = true;
        assert!(game.listed());
        assert!(sample("ApplicationFrameHost.exe", "Calculatrice").listed());
        assert!(!sample("ApplicationFrameHost.exe", "").listed());
        assert!(!sample("WIDGETS.EXE", "Widgets").listed());
    }

    #[test]
    fn titles_lose_the_spaces_around_them() {
        let title: Vec<u16> = "\u{a0} 🎞 Épisode 1  ".encode_utf16().collect();
        assert_eq!(String::from_utf16_lossy(trimmed(&title)), "🎞 Épisode 1");
        assert!(trimmed(&[32, 32]).is_empty());
    }

    #[test]
    fn a_window_of_this_program_can_be_read() {
        let hidden = crate::frame::tests::HiddenWindow::new();
        let window = inspect(hidden.0).unwrap();
        assert_eq!(window.pid, std::process::id());
        assert!(!window.borderless && !window.full());
        let own = String::from_utf16_lossy(&window.exe).to_lowercase();
        assert!(own.ends_with(".exe"), "{own}");
        assert!(inspect(0).is_none());
    }
}
