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

/// A message of the system's own, for when we have no window.
pub fn say(title: &str, text: &str) {
    eprintln!("{title}: {text}");
    // (On a test machine nobody presses OK.)
    #[cfg(windows)]
    if std::env::var_os("SSR_NO_PAUSE").is_none() {
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(
                window: *mut std::ffi::c_void,
                text: *const u16,
                title: *const u16,
                kind: u32,
            ) -> i32;
        }
        let wide = |t: &str| t.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let (title, text) = (wide(title), wide(text));
        // (An error sign and [OK].)
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), 0x10) };
    }
}
