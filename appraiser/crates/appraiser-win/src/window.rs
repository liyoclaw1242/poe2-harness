//! Window style of the app's own panel window: never activated, always on top (OV2).

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE, WS_EX_TOPMOST,
};

/// Shows a window of this process without activating it (the spirit, S-A): the game keeps the
/// foreground and keyboard focus when the spirit appears on every return to the game.
pub fn show_no_activate(hwnd: isize) -> Result<(), String> {
    let hwnd = HWND(hwnd as *mut core::ffi::c_void);
    // SAFETY: `hwnd` is a window of this process (from Tauri's window handle); ShowWindow with
    // SW_SHOWNOACTIVATE only shows it, and its return value (the previous visibility) is not an
    // error.
    let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
    Ok(())
}

/// Sets WS_EX_NOACTIVATE and WS_EX_TOPMOST on a window this process created.
pub fn make_panel_window(hwnd: isize) -> Result<(), String> {
    let hwnd = HWND(hwnd as *mut core::ffi::c_void);
    // SAFETY: `hwnd` is a window of this process (from Tauri's window handle); reading and
    // writing its extended style is the documented use of Get/SetWindowLongPtrW.
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0) as isize,
        );
    }
    // SAFETY: as above; SetWindowPos only re-applies the top-most order without moving,
    // resizing or activating the window.
    unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    }
    .map_err(|e| e.to_string())
}

/// Removes WS_EX_NOACTIVATE so the panel can take keyboard focus (FT2, W4-3); the top-most
/// style stays.
pub fn allow_activation(hwnd: isize) -> Result<(), String> {
    let hwnd = HWND(hwnd as *mut core::ffi::c_void);
    // SAFETY: `hwnd` is a window of this process (from Tauri's window handle); reading and
    // writing its extended style is the documented use of Get/SetWindowLongPtrW.
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex & !(WS_EX_NOACTIVATE.0 as isize));
    }
    Ok(())
}
