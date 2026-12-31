//! Moves one window, takes its borders off, and puts everything back.

use std::mem::size_of;

use serde::Serialize;
use windows_sys::Win32::{
    Foundation::{GetLastError, SetLastError, HWND, POINT, RECT},
    Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HMONITOR, MONITORINFO,
        MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY,
    },
    UI::{
        HiDpi::{
            SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT,
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        },
        WindowsAndMessaging::{
            GetClassNameW, GetWindowLongW, GetWindowPlacement, GetWindowRect,
            GetWindowThreadProcessId, IsHungAppWindow, IsIconic, IsZoomed, SetWindowLongW,
            SetWindowPlacement, SetWindowPos, GWL_STYLE, SHOW_WINDOW_CMD, SWP_ASYNCWINDOWPOS,
            SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSENDCHANGING, SWP_NOSIZE,
            SWP_NOZORDER, SW_SHOWMAXIMIZED, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, WINDOWPLACEMENT,
            WPF_RESTORETOMAXIMIZED, WS_CAPTION, WS_THICKFRAME,
        },
    },
};

use crate::placement::{matches, target, Align, Rect};

const FRAME: u32 = WS_CAPTION | WS_THICKFRAME;
/// Counter-Strike 2 leaves its mode when the order of the windows or the focus changes.
const MOVE: u32 = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSENDCHANGING | SWP_ASYNCWINDOWPOS;

/// Why a window was not placed or put back. The page has the sentences.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    /// The window has changed or is gone.
    Gone,
    Minimized,
    Hung,
    Size,
    /// Windows refused to take the borders off.
    Borders,
    /// Windows refused to move the window.
    Refused,
    /// Windows refused to put the window back.
    Stuck,
    /// Counter-Strike 2 has to be in « Fullscreen Windowed » first.
    GameMode,
    /// The window took another size by itself.
    Resized,
    /// No window was in front.
    NoWindow,
    /// The rules could not be written, or one of them makes no sense.
    Rules,
}

fn hwnd(handle: isize) -> HWND {
    handle as HWND
}

/// Coordinates are physical pixels while it is alive, whatever the scale of the screen.
pub struct PhysicalPixels(DPI_AWARENESS_CONTEXT);

impl PhysicalPixels {
    pub fn enter() -> Self {
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for PhysicalPixels {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

fn pixels(r: RECT) -> Option<Rect> {
    Some(Rect {
        x: r.left,
        y: r.top,
        width: r.right.checked_sub(r.left)?,
        height: r.bottom.checked_sub(r.top)?,
    })
}

fn monitor_bounds(monitor: HMONITOR) -> Option<Rect> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if monitor.is_null() || unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return None;
    }
    pixels(info.rcMonitor)
}

fn screen_of(handle: isize) -> Option<Rect> {
    monitor_bounds(unsafe { MonitorFromWindow(hwnd(handle), MONITOR_DEFAULTTONEAREST) })
}

/// The main screen.
pub fn main_screen() -> Rect {
    let _pixels = PhysicalPixels::enter();
    let origin = POINT { x: 0, y: 0 };
    monitor_bounds(unsafe { MonitorFromPoint(origin, MONITOR_DEFAULTTOPRIMARY) })
        .unwrap_or_default()
}

/// Whether this screen is still there, at the same place and with the same size.
fn connected(screen: Rect) -> bool {
    let corner = POINT {
        x: screen.x,
        y: screen.y,
    };
    monitor_bounds(unsafe { MonitorFromPoint(corner, MONITOR_DEFAULTTONULL) }) == Some(screen)
}

fn bounds(handle: isize) -> Option<Rect> {
    let mut r = RECT::default();
    if unsafe { GetWindowRect(hwnd(handle), &mut r) } == 0 {
        return None;
    }
    pixels(r)
}

#[derive(Clone, Copy)]
pub struct Geometry {
    pub bounds: Rect,
    pub screen: Rect,
    pub minimized: bool,
    pub maximized: bool,
    pub borderless: bool,
}

pub fn geometry(handle: isize) -> Option<Geometry> {
    let _pixels = PhysicalPixels::enter();
    let bounds = bounds(handle)?;
    let screen = screen_of(handle)?;
    let minimized = unsafe { IsIconic(hwnd(handle)) } != 0;
    if !minimized && (bounds.width <= 0 || bounds.height <= 0) {
        return None;
    }
    Some(Geometry {
        bounds,
        screen,
        minimized,
        maximized: unsafe { IsZoomed(hwnd(handle)) } != 0,
        borderless: style(handle)? & FRAME == 0,
    })
}

/// The process and the thread that own a window.
pub fn identity(handle: isize) -> (u32, u32) {
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(hwnd(handle), &mut pid) };
    (pid, thread)
}

fn belongs_to(handle: isize, owner: (u32, u32)) -> bool {
    handle != 0 && owner.0 > 4 && owner.1 != 0 && identity(handle) == owner
}

fn class_name(handle: isize) -> Option<[u16; 256]> {
    let mut name = [0; 256];
    let length = unsafe { GetClassNameW(hwnd(handle), name.as_mut_ptr(), name.len() as i32) };
    (length > 0).then_some(name)
}

// Zero is a valid style, so only the error tells a failure.
fn style(handle: isize) -> Option<u32> {
    unsafe {
        SetLastError(0);
        let value = GetWindowLongW(hwnd(handle), GWL_STYLE) as u32;
        (value != 0 || GetLastError() == 0).then_some(value)
    }
}

fn set_style(handle: isize, value: u32) -> bool {
    unsafe {
        SetLastError(0);
        SetWindowLongW(hwnd(handle), GWL_STYLE, value as i32) != 0 || GetLastError() == 0
    }
}

/// The next style of a window, and the parts of its frame that are now off.
fn next_style(style: u32, removed: u32, borderless: bool) -> (u32, u32) {
    if borderless {
        (style & !FRAME, removed | (style & FRAME))
    } else {
        (style | removed, 0)
    }
}

fn show(handle: isize, mut placement: WINDOWPLACEMENT, command: SHOW_WINDOW_CMD) -> bool {
    placement.showCmd = command as u32;
    unsafe { SetWindowPlacement(hwnd(handle), &placement) != 0 }
}

fn place(handle: isize, r: Rect, frame: bool) -> bool {
    let flags = MOVE | if frame { SWP_FRAMECHANGED } else { 0 };
    let after = std::ptr::null_mut();
    unsafe { SetWindowPos(hwnd(handle), after, r.x, r.y, r.width, r.height, flags) != 0 }
}

fn refresh_frame(handle: isize) -> bool {
    let flags = MOVE | SWP_FRAMECHANGED | SWP_NOSIZE | SWP_NOMOVE;
    let after = std::ptr::null_mut();
    unsafe { SetWindowPos(hwnd(handle), after, 0, 0, 0, 0, flags) != 0 }
}

/// A window that has been moved, with everything needed to put it back.
#[derive(Clone)]
pub struct Placed {
    pub handle: isize,
    owner: (u32, u32),
    class: [u16; 256],
    /// The parts of the frame that were taken off.
    removed: u32,
    desired: Rect,
    screen: Rect,
    before: Rect,
    initial: WINDOWPLACEMENT,
    maximized: bool,
}

/// What to do to a window.
#[derive(Clone, Copy, Default)]
pub struct Shape {
    pub width: i32,
    pub height: i32,
    pub align: Align,
    pub borderless: bool,
}

impl Placed {
    pub fn pid(&self) -> u32 {
        self.owner.0
    }

    pub fn bare(&self) -> bool {
        self.removed != 0
    }

    /// Windows gives the handle of a closed window to another one.
    pub fn same_window(&self) -> bool {
        belongs_to(self.handle, self.owner) && class_name(self.handle) == Some(self.class)
    }

    /// Whether the window is where it was put.
    pub fn settled(&self) -> bool {
        if !self.same_window() || unsafe { IsIconic(hwnd(self.handle)) } != 0 {
            return false;
        }
        let _pixels = PhysicalPixels::enter();
        bounds(self.handle).is_some_and(|r| matches(r, self.desired))
    }

    /// Places a window for the first time.
    pub fn first(handle: isize, owner: (u32, u32), shape: Shape) -> Result<Self, Problem> {
        let _pixels = PhysicalPixels::enter();
        if !belongs_to(handle, owner) {
            return Err(Problem::Gone);
        }
        let mut initial = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        let class = class_name(handle).ok_or(Problem::Gone)?;
        let before = bounds(handle).ok_or(Problem::Gone)?;
        let screen = screen_of(handle).ok_or(Problem::Gone)?;
        if unsafe { GetWindowPlacement(hwnd(handle), &mut initial) } == 0 {
            return Err(Problem::Refused);
        }
        let mut placed = Self {
            handle,
            owner,
            class,
            removed: 0,
            desired: before,
            screen,
            before,
            initial,
            maximized: unsafe { IsZoomed(hwnd(handle)) } != 0,
        };
        placed.again(shape)?;
        Ok(placed)
    }

    /// Changes the place of the window. Putting it back still leads to where it was at first.
    pub fn again(&mut self, shape: Shape) -> Result<(), Problem> {
        let _pixels = PhysicalPixels::enter();
        let handle = self.handle;
        if !self.same_window() {
            return Err(Problem::Gone);
        }
        if unsafe { IsIconic(hwnd(handle)) } != 0 {
            return Err(Problem::Minimized);
        }
        if unsafe { IsHungAppWindow(hwnd(handle)) } != 0 {
            return Err(Problem::Hung);
        }
        let screen = screen_of(handle).ok_or(Problem::Gone)?;
        let desired =
            target(screen, shape.width, shape.height, shape.align).ok_or(Problem::Size)?;
        let maximized = unsafe { IsZoomed(hwnd(handle)) } != 0;
        let mut previous = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if maximized
            && (unsafe { GetWindowPlacement(hwnd(handle), &mut previous) } == 0
                || !show(handle, previous, SW_SHOWNOACTIVATE))
        {
            return Err(Problem::Refused);
        }

        let result = (|| {
            let current = style(handle).ok_or(Problem::Borders)?;
            let (next, removed) = next_style(current, self.removed, shape.borderless);
            let changed = next != current;
            if changed && !set_style(handle, next) {
                return Err(Problem::Borders);
            }
            if !place(handle, desired, changed) {
                if changed && set_style(handle, current) {
                    refresh_frame(handle);
                }
                return Err(Problem::Refused);
            }
            Ok(removed)
        })();
        if result.is_err() && maximized {
            show(handle, previous, SW_SHOWMAXIMIZED);
        }
        self.removed = result?;
        self.desired = desired;
        Ok(())
    }

    /// Puts the window back. With `frame_only`, only its borders: it has already taken another
    /// size by itself, as a video player does when it leaves full screen.
    pub fn restore(&mut self, frame_only: bool) -> Result<(), Problem> {
        let _pixels = PhysicalPixels::enter();
        let handle = self.handle;
        if !self.same_window() || (frame_only && self.removed == 0) {
            return Ok(());
        }
        if unsafe { IsHungAppWindow(hwnd(handle)) } != 0 {
            return Err(Problem::Hung);
        }
        let minimized = unsafe { IsIconic(hwnd(handle)) } != 0;
        let current = style(handle).ok_or(Problem::Stuck)?;
        let next = current | self.removed;
        let changed = next != current;
        if changed && !set_style(handle, next) {
            return Err(Problem::Stuck);
        }
        let done = if frame_only {
            refresh_frame(handle)
        } else if minimized || self.maximized || !connected(self.screen) {
            let mut placement = self.initial;
            let command = if minimized {
                if self.maximized {
                    placement.flags |= WPF_RESTORETOMAXIMIZED;
                }
                SW_SHOWMINNOACTIVE
            } else if self.maximized {
                SW_SHOWMAXIMIZED
            } else {
                SW_SHOWNOACTIVATE
            };
            let shown = show(handle, placement, command);
            (!changed || refresh_frame(handle)) && shown
        } else {
            (unsafe { IsZoomed(hwnd(handle)) } == 0
                || show(handle, self.initial, SW_SHOWNOACTIVATE))
                && place(handle, self.before, changed)
        };
        if done {
            Ok(())
        } else {
            Err(Problem::Stuck)
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::{
        w,
        Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, IsWindowVisible, WS_POPUP,
        },
    };

    /// A window of this process that is never shown.
    pub struct HiddenWindow(pub isize);

    impl HiddenWindow {
        pub fn new() -> Self {
            let handle = unsafe {
                CreateWindowExW(
                    0,
                    w!("STATIC"),
                    null(),
                    WS_POPUP | FRAME,
                    20,
                    40,
                    350,
                    240,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null(),
                )
            };
            assert!(!handle.is_null());
            Self(handle as isize)
        }
    }

    impl Drop for HiddenWindow {
        fn drop(&mut self) {
            unsafe { DestroyWindow(hwnd(self.0)) };
        }
    }

    fn shape(width: i32, height: i32, align: Align) -> Shape {
        Shape {
            width,
            height,
            align,
            borderless: true,
        }
    }

    #[test]
    fn a_window_is_placed_then_put_back() {
        let _pixels = PhysicalPixels::enter();
        let window = HiddenWindow::new();
        let handle = window.0;
        let owner = identity(handle);
        assert_eq!(owner.0, std::process::id());
        let start = geometry(handle).unwrap();
        assert!(!start.borderless);

        let gone = Placed::first(handle, (owner.0, 0), shape(400, 280, Align::Left));
        assert_eq!(gone.err(), Some(Problem::Gone));
        let size = Placed::first(handle, owner, shape(-1, 280, Align::Left));
        assert_eq!(size.err(), Some(Problem::Size));
        assert_eq!(bounds(handle), Some(start.bounds));

        let mut placed = Placed::first(handle, owner, shape(400, 280, Align::Left)).unwrap();
        assert!(geometry(handle).unwrap().borderless);
        assert!(placed.settled());
        assert_eq!(bounds(handle), target(start.screen, 400, 280, Align::Left));

        // Another class means that the handle now belongs to another window.
        let mut stale = placed.clone();
        stale.class[0] ^= 1;
        assert!(!stale.same_window());
        assert_eq!(stale.restore(false), Ok(()));
        assert!(placed.settled() && geometry(handle).unwrap().borderless);

        placed.again(shape(500, 300, Align::Right)).unwrap();
        assert_eq!(bounds(handle), target(start.screen, 500, 300, Align::Right));
        assert_eq!(placed.restore(false), Ok(()));
        assert_eq!(bounds(handle), Some(start.bounds));
        assert!(!geometry(handle).unwrap().borderless);

        let mut placed = Placed::first(handle, owner, shape(480, 320, Align::Center)).unwrap();
        assert_eq!(placed.restore(true), Ok(()));
        assert_eq!(
            bounds(handle),
            target(start.screen, 480, 320, Align::Center)
        );
        assert!(!geometry(handle).unwrap().borderless);
        assert_eq!(unsafe { IsWindowVisible(hwnd(handle)) }, 0);
    }

    #[test]
    fn only_the_frame_changes_in_the_style() {
        let (style, removed) = next_style(WS_POPUP | WS_CAPTION, 0, true);
        assert_eq!((style, removed), (WS_POPUP, WS_CAPTION));
        assert_eq!(next_style(style, removed, true), (WS_POPUP, WS_CAPTION));
        assert_eq!(
            next_style(style, removed, false),
            (WS_POPUP | WS_CAPTION, 0)
        );
        assert_eq!(next_style(WS_POPUP, 0, false), (WS_POPUP, 0));
    }
}
