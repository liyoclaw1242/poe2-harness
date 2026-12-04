//! Window style of the app's own panel window: never activated, always on top (OV2).
//!
//! The spirit window (S-A) is driven only through the raw calls below, never through tao's
//! flag setters (`set_ignore_cursor_events`, `set_focusable`, `show`, `hide`): tao keeps its
//! own copy of the window's flags, and any flag change re-applies the whole copy, which hides
//! the window when tao believes it hidden (its VISIBLE flag is never set by a raw show). One
//! mechanism for the spirit's visibility, click-through and focus keeps the two from fighting.

use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST, LWA_ALPHA, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT,
};

fn hwnd_of(hwnd: isize) -> HWND {
    HWND(hwnd as *mut core::ffi::c_void)
}

/// Reads, changes and writes a window's extended style.
fn update_ex_style(hwnd: HWND, add: u32, remove: u32) {
    // SAFETY: `hwnd` is a window of this process (from Tauri's window handle); reading and
    // writing its extended style is the documented use of Get/SetWindowLongPtrW.
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, (ex | add as isize) & !(remove as isize));
    }
}

/// Prepares the spirit window once, after it is built (S-A): layered (fully opaque as a layer,
/// so the page's own transparency shows), click-through, never activated, top-most.
pub fn spirit_init(hwnd: isize) -> Result<(), String> {
    let h = hwnd_of(hwnd);
    update_ex_style(
        h,
        WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0,
        0,
    );
    // SAFETY: as above; a layered window is drawn only once its layer attributes are set, and
    // alpha 255 with LWA_ALPHA draws it as it is.
    unsafe { SetLayeredWindowAttributes(h, COLORREF(0), 255, LWA_ALPHA) }
        .map_err(|e| e.to_string())?;
    // SAFETY: as above; only the top-most order, without moving, resizing or activating.
    unsafe {
        SetWindowPos(
            h,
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

/// Clicks pass through the spirit window (`on`) or reach it (S-A). The window stays layered.
pub fn spirit_click_through(hwnd: isize, on: bool) {
    let h = hwnd_of(hwnd);
    if on {
        update_ex_style(h, WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0, 0);
    } else {
        update_ex_style(h, WS_EX_LAYERED.0, WS_EX_TRANSPARENT.0);
    }
}

/// Hides a window of this process (the spirit, S-A).
pub fn hide_window(hwnd: isize) {
    // SAFETY: `hwnd` is a window of this process; the return value is the previous visibility,
    // not an error.
    let _ = unsafe { ShowWindow(hwnd_of(hwnd), SW_HIDE) };
}

/// Gives the spirit keyboard focus (Ctrl+F1, FT2): clicks reach it, activation is allowed, and
/// the system is asked to bring it to the front. Undone by `make_panel_window` and
/// `spirit_click_through`.
pub fn spirit_focus(hwnd: isize) -> Result<(), String> {
    let h = hwnd_of(hwnd);
    update_ex_style(h, 0, WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0);
    // SAFETY: as above; SetForegroundWindow only asks the system to bring it to the front.
    let ok = unsafe { SetForegroundWindow(h) }.as_bool();
    if ok {
        Ok(())
    } else {
        Err("the system refused to bring the spirit to the front".into())
    }
}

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
