//! Window style of the app's own panel window: never activated, always on top (OV2).
//!
//! The spirit window (S-A) is driven only through the raw calls below, never through tao's
//! flag setters (`set_ignore_cursor_events`, `set_focusable`, `show`, `hide`): tao keeps its
//! own copy of the window's flags, and any flag change re-applies the whole copy, which hides
//! the window when tao believes it hidden (its VISIBLE flag is never set by a raw show). The
//! binary posts every one of these calls to the main thread, which owns the window.
//!
//! Clicks (2026-12-04 audit): the spirit window is shaped with SetWindowRgn to the spirit's
//! ellipse and the bubble's rounded rectangle. Outside that region nothing is drawn and clicks
//! reach the game, so the window is neither layered nor WS_EX_TRANSPARENT and nothing polls the
//! cursor (a layered window without layer attributes may never be drawn, and a poll lost clicks).

use appraiser_shell::platform::Rect;
use appraiser_shell::spirit::Region;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateEllipticRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, HRGN, RGN_ERROR,
    RGN_OR,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowLongPtrW, GetWindowThreadProcessId, IsHungAppWindow,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, WS_EX_APPWINDOW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
};

fn hwnd_of(hwnd: isize) -> HWND {
    HWND(hwnd as *mut core::ffi::c_void)
}

/// Turns on per-monitor DPI awareness for the process, before any monitor is read (the spirit's
/// first work area). Called once at the top of `main`; tao's own later call then fails harmlessly
/// because the awareness is already set.
pub fn dpi_aware() {
    // SAFETY: no preconditions; it fails (ignored) when the awareness was already set.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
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

/// Re-applies the top-most order without moving, resizing or activating the window.
fn topmost(h: HWND) -> Result<(), String> {
    // SAFETY: `h` is a window of this process; SetWindowPos only changes its z-order here.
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

/// Prepares the spirit window once, after it is built (S-A): never activated, top-most, a tool
/// window (no taskbar button and not in Alt+Tab, which tao's app-window style would give it on
/// every raw show), and neither layered nor click-through (its shape lets clicks through).
pub fn spirit_init(hwnd: isize) -> Result<(), String> {
    let h = hwnd_of(hwnd);
    update_ex_style(
        h,
        WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0,
        WS_EX_APPWINDOW.0 | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0,
    );
    topmost(h)
}

/// Shows the spirit on top of other top-most windows without activating it: the game keeps the
/// foreground and keyboard focus when the spirit appears on every return to the game.
pub fn show_spirit(hwnd: isize) -> Result<(), String> {
    // SAFETY: `hwnd` is a window of this process; SWP_SHOWWINDOW shows it, SWP_NOACTIVATE keeps
    // the foreground where it is, and HWND_TOPMOST raises it above other top-most windows.
    unsafe {
        SetWindowPos(
            hwnd_of(hwnd),
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE,
        )
    }
    .map_err(|e| e.to_string())
}

/// Shapes the spirit window (S-A) and, with `rect`, moves and sizes it, in that order and in one
/// call: the region (the spirit's ellipse, plus the bubble's rounded rectangle when one is open,
/// in window pixels; `right` and `bottom` exclusive) is set without a redraw, then the move and
/// size redraw once, so no frame shows the new place with the old shape. Without `rect` the
/// region is set with a redraw. On success the system owns the region.
pub fn place_spirit(hwnd: isize, rect: Option<&Rect>, r: &Region) -> Result<(), String> {
    let h = hwnd_of(hwnd);
    let s = r.spirit;
    // SAFETY: plain GDI region calls on regions created here; each region is either handed to
    // the system by SetWindowRgn (which then owns it) or deleted on every other path.
    unsafe {
        let rgn: HRGN = CreateEllipticRgn(s.left, s.top, s.right, s.bottom);
        if rgn.is_invalid() {
            return Err("the spirit's region could not be created".into());
        }
        if let Some(b) = r.bubble {
            let d = 2 * r.radius;
            let bubble = CreateRoundRectRgn(b.left, b.top, b.right, b.bottom, d, d);
            if bubble.is_invalid() {
                let _ = DeleteObject(rgn.into());
                return Err("the bubble's region could not be created".into());
            }
            let kind = CombineRgn(Some(rgn), Some(rgn), Some(bubble), RGN_OR);
            let _ = DeleteObject(bubble.into());
            if kind == RGN_ERROR {
                let _ = DeleteObject(rgn.into());
                return Err("the window's regions could not be combined".into());
            }
        }
        if SetWindowRgn(h, Some(rgn), rect.is_none()) == 0 {
            let _ = DeleteObject(rgn.into());
            return Err("the window's shape was not set".into());
        }
    }
    let Some(p) = rect else {
        return Ok(());
    };
    // SAFETY: `h` is a window of this process; moved and sized in physical pixels without
    // changing its z-order or activating it.
    unsafe {
        SetWindowPos(
            h,
            None,
            p.left,
            p.top,
            p.width(),
            p.height(),
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
    .map_err(|e| e.to_string())
}

/// Sets WS_EX_NOACTIVATE and WS_EX_TOPMOST on a window this process created (the panel, and the
/// spirit after its focus is given back).
pub fn make_panel_window(hwnd: isize) -> Result<(), String> {
    let h = hwnd_of(hwnd);
    update_ex_style(h, WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0, 0);
    topmost(h)
}

/// Removes WS_EX_NOACTIVATE so the panel can take keyboard focus (FT2).
pub fn allow_activation(hwnd: isize) -> Result<(), String> {
    update_ex_style(hwnd_of(hwnd), 0, WS_EX_NOACTIVATE.0);
    Ok(())
}

/// Hides a window of this process (the spirit, S-A).
pub fn hide_window(hwnd: isize) {
    // SAFETY: `hwnd` is a window of this process; the return value is the previous visibility,
    // not an error.
    let _ = unsafe { ShowWindow(hwnd_of(hwnd), SW_HIDE) };
}

/// Gives the spirit keyboard focus (Ctrl+F1, FT2): activation is allowed and it is brought to the
/// front. A plain SetForegroundWindow from a thread that is not the foreground one is usually
/// refused, so this thread's input is attached to the foreground window's thread for the call
/// and detached after it; never to a window that has stopped responding (the attach could then
/// wait on it). A refusal is returned; the caller resets the focus state. Undone by
/// `make_panel_window`.
pub fn spirit_focus(hwnd: isize) -> Result<(), String> {
    let h = hwnd_of(hwnd);
    update_ex_style(h, 0, WS_EX_NOACTIVATE.0);
    // SAFETY: no preconditions; may return a null window.
    let fg = unsafe { GetForegroundWindow() };
    // SAFETY: no preconditions.
    let me = unsafe { GetCurrentThreadId() };
    // SAFETY: IsHungAppWindow only reads the window's state; `fg` is not used when null.
    let hung = !fg.0.is_null() && unsafe { IsHungAppWindow(fg) }.as_bool();
    let fg_thread = if fg.0.is_null() || hung {
        0
    } else {
        // SAFETY: `fg` came from GetForegroundWindow; no process id is asked for.
        unsafe { GetWindowThreadProcessId(fg, None) }
    };
    let attach = fg_thread != 0 && fg_thread != me;
    // SAFETY: attaches this thread's input to the foreground thread's, detached below on every
    // path; SetForegroundWindow only asks the system to bring `h` to the front.
    let ok = unsafe {
        if attach {
            let _ = AttachThreadInput(me, fg_thread, true);
        }
        let ok = SetForegroundWindow(h).as_bool();
        if attach {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
        ok
    };
    if ok {
        Ok(())
    } else {
        Err("the system refused to bring the spirit to the front".into())
    }
}
