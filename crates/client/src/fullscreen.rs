//! Fullscreen (Settings > Video > Fullscreen), and Fullscreen windowed (a
//! normal, movable window as big as the screen's work area; owner,
//! 2026-11-29).
//!
//! On Windows the game fills the screen with a borderless window that is
//! one pixel taller than the monitor (owner, 2026-11-29: NVIDIA's recorder
//! captured only a black screen). A borderless window exactly the size of
//! the monitor is taken over by the graphics driver as "exclusive"
//! fullscreen, which screen recorders can't see; one extra pixel (off the
//! bottom of the screen, never seen) keeps it an ordinary window that
//! recorders, overlays and Alt+Tab handle normally. Elsewhere the windowing
//! library's own fullscreen is used.
//!
//! Window sizes (Settings > Video > Resolution) are screen pixels: on
//! Windows the game tells the system it handles display scaling itself
//! ("DPI aware"), so a 1920x1080 window is 1920x1080 real pixels even with
//! Windows' 125% or 150% scaling, instead of a smaller picture blown up and
//! blurred by Windows.

#[cfg(windows)]
mod imp {
    use std::cell::Cell;
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    use windows_sys::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumThreadWindows, GetClientRect, GetWindowLongPtrW, GetWindowRect, IsWindowVisible,
        IsZoomed, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_STYLE, HWND_TOP,
        SWP_FRAMECHANGED, SW_RESTORE, WS_POPUP, WS_VISIBLE,
    };

    /// Before the window exists: window sizes and the mouse in real screen
    /// pixels (see the top of this file).
    pub fn dpi_aware() -> bool {
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) != 0 }
    }

    /// A normal window whose inside (the picture) is `r` pixels, centred
    /// in the screen's work area; shrunk to the largest preset that fits
    /// there if it is too big. Returns the size given.
    pub fn resize(r: crate::options::Resolution) -> crate::options::Resolution {
        let Some(hwnd) = window() else {
            macroquad::miniquad::window::set_window_size(r.0, r.1);
            return r;
        };
        unsafe {
            let mut info: MONITORINFO = std::mem::zeroed();
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            if GetMonitorInfoW(monitor, &mut info) == 0 {
                macroquad::miniquad::window::set_window_size(r.0, r.1);
                return r;
            }
            let work = info.rcWork;
            // A maximised window is restored first, so it stays a normal
            // window after the resize.
            if IsZoomed(hwnd) != 0 {
                ShowWindow(hwnd, SW_RESTORE);
            }
            // The frame and title bar around the window's inside, measured
            // (right for any monitor's display scaling).
            let mut outer: RECT = std::mem::zeroed();
            let mut inner: RECT = std::mem::zeroed();
            GetWindowRect(hwnd, &mut outer);
            GetClientRect(hwnd, &mut inner);
            let frame = RECT {
                left: 0,
                top: 0,
                right: (outer.right - outer.left) - (inner.right - inner.left),
                bottom: (outer.bottom - outer.top) - (inner.bottom - inner.top),
            };
            let (fw, fh) = (frame.right - frame.left, frame.bottom - frame.top);
            let (ww, wh) = (work.right - work.left, work.bottom - work.top);
            let fit = r.fit_within((ww - fw).max(0) as u32, (wh - fh).max(0) as u32);
            let (w, h) = (fit.0 as i32 + fw, fit.1 as i32 + fh);
            SetWindowPos(
                hwnd,
                HWND_TOP,
                work.left + (ww - w).max(0) / 2,
                work.top + (wh - h).max(0) / 2,
                w,
                h,
                SWP_FRAMECHANGED,
            );
            fit
        }
    }

    thread_local! {
        /// The window's style and place before going fullscreen.
        static SAVED: Cell<Option<(isize, RECT)>> = const { Cell::new(None) };
        /// The window's place before "Fullscreen windowed".
        static SAVED_FILL: Cell<Option<RECT>> = const { Cell::new(None) };
    }

    /// Fullscreen windowed: the window (frame and title bar included)
    /// fills the monitor's work area (the screen above the taskbar) and
    /// stays an ordinary window that can be moved. Off: back to where it
    /// was.
    pub fn fill(on: bool) {
        let Some(hwnd) = window() else { return };
        unsafe {
            if on {
                if SAVED_FILL.with(|s| s.get()).is_none() {
                    let mut rect: RECT = std::mem::zeroed();
                    GetWindowRect(hwnd, &mut rect);
                    SAVED_FILL.with(|s| s.set(Some(rect)));
                }
                let mut info: MONITORINFO = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                if GetMonitorInfoW(monitor, &mut info) == 0 {
                    return;
                }
                let w = info.rcWork;
                SetWindowPos(
                    hwnd,
                    HWND_TOP,
                    w.left,
                    w.top,
                    w.right - w.left,
                    w.bottom - w.top,
                    SWP_FRAMECHANGED,
                );
            } else if let Some(r) = SAVED_FILL.with(|s| s.take()) {
                SetWindowPos(
                    hwnd,
                    HWND_TOP,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_FRAMECHANGED,
                );
            }
        }
    }

    unsafe extern "system" fn first_visible(hwnd: HWND, found: LPARAM) -> BOOL {
        if IsWindowVisible(hwnd) != 0 {
            *(found as *mut HWND) = hwnd;
            return 0; // stop
        }
        1
    }

    /// The game's window (it belongs to this thread).
    fn window() -> Option<HWND> {
        let mut found: HWND = std::ptr::null_mut();
        unsafe {
            EnumThreadWindows(
                GetCurrentThreadId(),
                Some(first_visible),
                &mut found as *mut HWND as LPARAM,
            );
        }
        (!found.is_null()).then_some(found)
    }

    pub fn set(on: bool) {
        let Some(hwnd) = window() else {
            macroquad::window::set_fullscreen(on);
            return;
        };
        unsafe {
            if on {
                if SAVED.with(|s| s.get()).is_none() {
                    let mut rect: RECT = std::mem::zeroed();
                    GetWindowRect(hwnd, &mut rect);
                    let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
                    SAVED.with(|s| s.set(Some((style, rect))));
                }
                let mut info: MONITORINFO = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                if GetMonitorInfoW(monitor, &mut info) == 0 {
                    macroquad::window::set_fullscreen(true);
                    return;
                }
                let m = info.rcMonitor;
                SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_POPUP | WS_VISIBLE) as isize);
                SetWindowPos(
                    hwnd,
                    HWND_TOP,
                    m.left,
                    m.top,
                    m.right - m.left,
                    m.bottom - m.top + 1,
                    SWP_FRAMECHANGED,
                );
            } else if let Some((style, r)) = SAVED.with(|s| s.take()) {
                SetWindowLongPtrW(hwnd, GWL_STYLE, style);
                SetWindowPos(
                    hwnd,
                    HWND_TOP,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_FRAMECHANGED,
                );
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn dpi_aware() -> bool {
        false
    }

    pub fn resize(r: crate::options::Resolution) -> crate::options::Resolution {
        macroquad::miniquad::window::set_window_size(r.0, r.1);
        r
    }

    pub fn set(on: bool) {
        macroquad::window::set_fullscreen(on);
    }

    /// Fullscreen windowed is a Windows feature for now; elsewhere the
    /// window manager's own maximise does the same job.
    pub fn fill(_on: bool) {}
}

/// Switch fullscreen on or off.
pub fn set(on: bool) {
    imp::set(on);
}

/// Switch "Fullscreen windowed" on or off.
pub fn fill(on: bool) {
    imp::fill(on);
}

/// Window sizes in real screen pixels (Windows display scaling); call
/// before the window is made. Whether it took.
pub fn dpi_aware() -> bool {
    imp::dpi_aware()
}

/// Make the window's inside `r` pixels (smaller if the screen is too
/// small). Returns the size used.
pub fn resize(r: crate::options::Resolution) -> crate::options::Resolution {
    imp::resize(r)
}
