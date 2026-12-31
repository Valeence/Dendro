//! Dims the screens with a black window over each of them, which lets every click through.

/// Opacity of the black for a level of brightness.
fn opacity(level: u8) -> u8 {
    ((u32::from(100 - level.min(100)) * 255 + 50) / 100) as u8
}

#[cfg(windows)]
pub use windows::Filter;

#[cfg(windows)]
mod windows {
    use std::{
        mem::zeroed,
        ptr::{null, null_mut},
        sync::mpsc,
    };

    use windows_sys::{
        core::BOOL,
        w,
        Win32::{
            Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
            Graphics::Gdi::{EnumDisplayMonitors, GetStockObject, BLACK_BRUSH, HDC, HMONITOR},
            System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
            UI::{
                Accessibility::{SetWinEventHook, HWINEVENTHOOK},
                HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
                WindowsAndMessaging::*,
            },
        },
    };

    use super::opacity;

    const CLASS: *const u16 = w!("Dendro.Filter");
    /// Without it, a window as large as the screen passes for a game or a video, and Windows
    /// holds back notifications.
    const NOT_FULLSCREEN: *const u16 = w!("NonRudeHWND");

    // Messages to the thread of the filter.
    const LEVEL: u32 = WM_APP;
    const SCREENS_CHANGED: u32 = WM_APP + 1;
    const RAISE: u32 = WM_APP + 2;

    /// Time between two steps of a fade, in milliseconds.
    const STEP: u32 = 15;
    /// Windows announces a change of screens several times while it settles.
    const SETTLE: u32 = 300;

    pub struct Filter {
        thread: u32,
    }

    impl Filter {
        pub fn start() -> Self {
            let (ready, thread) = mpsc::channel();
            std::thread::spawn(move || unsafe { run(&ready) });
            Self {
                thread: thread.recv().unwrap_or(0),
            }
        }

        /// 100 leaves the screens as they are.
        pub fn set(&self, level: u8) {
            unsafe {
                PostThreadMessageW(self.thread, LEVEL, usize::from(opacity(level)), 0);
            }
        }
    }

    #[derive(Default)]
    struct Dimmer {
        windows: Vec<HWND>,
        shown: u8,
        wanted: u8,
    }

    unsafe fn run(ready: &mpsc::Sender<u32>) {
        // Screens are measured in real pixels, whatever their scale.
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut message: MSG = zeroed();
        // Creates the queue of the thread, so nothing sent from now on is lost.
        PeekMessageW(&mut message, null_mut(), WM_USER, WM_USER, PM_NOREMOVE);
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_window),
            hInstance: GetModuleHandleW(null()),
            hbrBackground: GetStockObject(BLACK_BRUSH),
            lpszClassName: CLASS,
            ..zeroed()
        });
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            null_mut(),
            Some(on_foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        let _ = ready.send(GetCurrentThreadId());

        let mut dimmer = Dimmer::default();
        let mut fade = 0;
        let mut settle = 0;
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            if !message.hwnd.is_null() {
                DispatchMessageW(&message);
                continue;
            }
            match message.message {
                LEVEL => {
                    dimmer.wanted = message.wParam as u8;
                    if dimmer.wanted > 0 && dimmer.windows.is_empty() {
                        dimmer.cover_screens();
                    }
                    if fade == 0 {
                        fade = SetTimer(null_mut(), 0, STEP, None);
                    }
                }
                SCREENS_CHANGED if !dimmer.windows.is_empty() => {
                    if settle != 0 {
                        KillTimer(null_mut(), settle);
                    }
                    settle = SetTimer(null_mut(), 0, SETTLE, None);
                }
                RAISE => dimmer.raise(),
                WM_TIMER if message.wParam == fade => {
                    if !dimmer.step() {
                        KillTimer(null_mut(), fade);
                        fade = 0;
                    }
                }
                WM_TIMER if message.wParam == settle => {
                    KillTimer(null_mut(), settle);
                    settle = 0;
                    if !dimmer.windows.is_empty() {
                        dimmer.cover_screens();
                    }
                }
                _ => {}
            }
        }
    }

    impl Dimmer {
        /// Puts one window on each screen, reusing those that are already there.
        unsafe fn cover_screens(&mut self) {
            let mut screens: Vec<RECT> = Vec::new();
            EnumDisplayMonitors(
                null_mut(),
                null(),
                Some(on_screen),
                &raw mut screens as LPARAM,
            );
            for window in self
                .windows
                .split_off(screens.len().min(self.windows.len()))
            {
                DestroyWindow(window);
            }
            for (index, screen) in screens.iter().enumerate() {
                let (width, height) = (screen.right - screen.left, screen.bottom - screen.top);
                if let Some(window) = self.windows.get(index) {
                    SetWindowPos(
                        *window,
                        HWND_TOPMOST,
                        screen.left,
                        screen.top,
                        width,
                        height,
                        SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                    );
                    continue;
                }
                let window = CreateWindowExW(
                    WS_EX_TOPMOST
                        | WS_EX_TRANSPARENT
                        | WS_EX_TOOLWINDOW
                        | WS_EX_LAYERED
                        | WS_EX_NOACTIVATE,
                    CLASS,
                    null(),
                    WS_POPUP,
                    screen.left,
                    screen.top,
                    width,
                    height,
                    null_mut(),
                    null_mut(),
                    GetModuleHandleW(null()),
                    null(),
                );
                if window.is_null() {
                    continue;
                }
                SetPropW(window, NOT_FULLSCREEN, 1 as _);
                // Captures show the screen as it is. Windows 10 before 2004 does not know this one.
                SetWindowDisplayAffinity(window, WDA_EXCLUDEFROMCAPTURE);
                SetLayeredWindowAttributes(window, 0, self.shown, LWA_ALPHA);
                ShowWindow(window, SW_SHOWNOACTIVATE);
                self.windows.push(window);
            }
        }

        /// Moves a little closer to the level asked for. Returns whether there is more to do.
        unsafe fn step(&mut self) -> bool {
            let gap = i32::from(self.wanted) - i32::from(self.shown);
            let step = if animations() {
                gap / 4 + gap.signum()
            } else {
                gap
            };
            self.shown = (i32::from(self.shown) + step) as u8;
            if gap.abs() <= step.abs() {
                self.shown = self.wanted;
            }
            for window in &self.windows {
                SetLayeredWindowAttributes(*window, 0, self.shown, LWA_ALPHA);
            }
            if self.shown == 0 && self.wanted == 0 {
                for window in self.windows.drain(..) {
                    DestroyWindow(window);
                }
            }
            self.shown != self.wanted
        }

        /// The taskbar and some games come above the filter when they are used.
        unsafe fn raise(&self) {
            for window in &self.windows {
                SetWindowPos(
                    *window,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
        }
    }

    /// Whether the user has left the animations of Windows on.
    unsafe fn animations() -> bool {
        let mut on: BOOL = 1;
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0);
        on != 0
    }

    unsafe extern "system" fn on_screen(
        _screen: HMONITOR,
        _context: HDC,
        area: *mut RECT,
        screens: LPARAM,
    ) -> BOOL {
        (*(screens as *mut Vec<RECT>)).push(*area);
        1
    }

    unsafe extern "system" fn on_foreground(
        _hook: HWINEVENTHOOK,
        _event: u32,
        _window: HWND,
        _object: i32,
        _child: i32,
        _thread: u32,
        _time: u32,
    ) {
        PostThreadMessageW(GetCurrentThreadId(), RAISE, 0, 0);
    }

    unsafe extern "system" fn on_window(
        window: HWND,
        message: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match message {
            WM_NCHITTEST => return HTTRANSPARENT as LRESULT,
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
            WM_DISPLAYCHANGE => {
                PostThreadMessageW(GetCurrentThreadId(), SCREENS_CHANGED, 0, 0);
            }
            WM_NCDESTROY => {
                RemovePropW(window, NOT_FULLSCREEN);
            }
            _ => {}
        }
        DefWindowProcW(window, message, wparam, lparam)
    }
}

/// Dims nothing, for development on other systems.
#[cfg(not(windows))]
pub struct Filter;

#[cfg(not(windows))]
impl Filter {
    pub fn start() -> Self {
        Self
    }

    pub fn set(&self, level: u8) {
        let _ = opacity(level);
    }
}

#[cfg(test)]
mod tests {
    use super::opacity;

    #[test]
    fn a_level_leaves_its_share_of_light() {
        let levels = [(100, 0), (99, 3), (80, 51), (60, 102), (40, 153), (10, 230)];
        for (level, expected) in levels {
            assert_eq!(opacity(level), expected);
        }
    }
}
