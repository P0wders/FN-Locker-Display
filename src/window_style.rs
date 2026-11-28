//! Rounded corners for the borderless windows (Windows 11).
//!
//! Windows 11's compositor (DWM) can round any top-level window: one window
//! attribute gives native, anti-aliased corners that are squared again
//! automatically when the window is maximized or snapped. On Windows 10 and
//! other systems these calls do nothing and the corners stay square.

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;

    type Hwnd = isize;

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: Hwnd, attr: u32, value: *const c_void, size: u32) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, title: *const u16) -> Hwnd;
    }

    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWA_BORDER_COLOR: u32 = 34;
    const DWMWCP_ROUND: u32 = 2;

    pub fn apply(hwnd: Hwnd) {
        if hwnd == 0 {
            return;
        }
        // The 1 px outline DWM draws around rounded windows, matched to the
        // app's own borders (COLORREF is 0x00BBGGRR).
        let [r, g, b] = [39u32, 40, 42];
        let border = r | (g << 8) | (b << 16);
        unsafe {
            DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&DWMWCP_ROUND as *const u32).cast(), 4);
            DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, (&border as *const u32).cast(), 4);
        }
    }

    pub fn find(title: &str) -> Hwnd {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) }
    }
}

/// Round the corners of the window behind `handle` (the main window).
pub fn round_corners(handle: &impl raw_window_handle::HasWindowHandle) {
    #[cfg(windows)]
    if let Ok(h) = handle.window_handle() {
        if let raw_window_handle::RawWindowHandle::Win32(w) = h.as_raw() {
            imp::apply(w.hwnd.get());
        }
    }
    #[cfg(not(windows))]
    let _ = handle;
}

/// Round the corners of one of our windows found by its exact title (eframe
/// doesn't expose the handle of secondary windows). Returns false while the
/// window doesn't exist yet, so the caller can try again next frame.
pub fn round_corners_by_title(title: &str) -> bool {
    #[cfg(windows)]
    {
        let hwnd = imp::find(title);
        imp::apply(hwnd);
        hwnd != 0
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        true
    }
}
