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

/// Nothing for so many milliseconds; `wake`: or until the window is touched.
pub fn rest(ms: u32, wake: bool) {
    #[cfg(windows)]
    if wake {
        #[link(name = "user32")]
        extern "system" {
            fn MsgWaitForMultipleObjectsEx(
                count: u32,
                handles: *const *mut std::ffi::c_void,
                ms: u32,
                wake: u32,
                flags: u32,
            ) -> u32;
        }
        // (Any input or message, also one that waits already; but never without
        // a pause.)
        std::thread::sleep(std::time::Duration::from_millis(30));
        unsafe { MsgWaitForMultipleObjectsEx(0, std::ptr::null(), ms, 0x04FF, 0x0004) };
        return;
    }
    // (Elsewhere we can't wait for the window: so it is looked at more often.)
    let ms = if wake { ms.min(100) } else { ms };
    std::thread::sleep(std::time::Duration::from_millis(ms.into()));
}
