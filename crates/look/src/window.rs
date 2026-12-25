//! The window itself.

/// Before the window exists: window sizes and the mouse in real screen
/// pixels, whatever Windows' display scaling, instead of a smaller picture
/// blown up and blurred.
#[cfg(windows)]
pub fn dpi_aware() -> bool {
    use windows_sys::Win32::UI::HiDpi::{
        SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) != 0 }
}

#[cfg(not(windows))]
pub fn dpi_aware() -> bool {
    true
}
