//! Windows smoke test helpers (docs/research/2026-12-04-appraiser-windows-smoke.md). Used only by
//! `appraiser-tray --smoke` in CI, behind appraiser-app's `smoke` feature, which no release build
//! enables. Nothing here is part of the product: the product never reads the screen outside one
//! capture per manual key press, and this crate is not linked into it.
//!
//! - `decoy`: a full-screen solid-colour window with the game's title, run from a copy of the
//!   binary named like the game's executable, so the real foreground classification is exercised
//!   and pixel checks have one known backdrop colour.
//! - `probe`: what Windows says about the spirit window, read only through calls that send the
//!   window no message (IsWindowVisible, GetWindowLongPtrW, GetWindowRect, GetWindowRgnBox,
//!   DwmGetWindowAttribute, EnumChildWindows, GetForegroundWindow), so the watchdog thread can
//!   read them while the application's main thread is stuck.
//! - `capture`: one BitBlt of the screen around the spirit, from the screen DC.
//! - the faults (`fault_layered`), the foreground lock timeout and AllowSetForegroundWindow.
//! - the decoy's two drawings: the Remnant reward panel, and (switched by a file the smoke run
//!   writes beside the decoy) the holdings "I have" grid, never both at once.
//!
//! On other platforms the crate is empty.

#![cfg(windows)]

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WAIT_TIMEOUT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreateSolidBrush,
    DeleteDC, DeleteObject, EndPaint, FillRect, GetDC, GetDIBits, GetWindowRgnBox, InvalidateRect,
    ReleaseDC, SelectObject, SetBkMode, SetTextColor, TextOutW, UpdateWindow, ANTIALIASED_QUALITY,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DIB_RGB_COLORS, FW_NORMAL, HDC, HFONT, OUT_DEFAULT_PRECIS, PAINTSTRUCT, RGN_ERROR, SRCCOPY,
    TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, CreateWindowExW, DefWindowProcW, DispatchMessageW,
    EnumChildWindows, GetForegroundWindow, GetMessageW, GetSystemMetrics, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, PostQuitMessage, RegisterClassW,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, ShowWindow, SwitchToThisWindow,
    SystemParametersInfoW, TranslateMessage, ASFW_ANY, GWL_EXSTYLE, MSG, SM_CXSCREEN, SM_CYSCREEN,
    SPIF_SENDCHANGE, SPI_GETFOREGROUNDLOCKTIMEOUT, SPI_SETFOREGROUNDLOCKTIMEOUT, SW_MINIMIZE,
    SW_RESTORE, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_PAINT, WM_TIMER, WNDCLASSW, WS_EX_LAYERED,
    WS_POPUP, WS_VISIBLE,
};

/// The decoy's colour as (red, green, blue).
pub const DECOY_RGB: (u8, u8, u8) = (0x20, 0x60, 0xA0);

fn hwnd_of(h: isize) -> HWND {
    HWND(h as *mut core::ffi::c_void)
}

/// A rectangle in screen pixels; `right` and `bottom` exclusive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<RECT> for Bounds {
    fn from(r: RECT) -> Bounds {
        Bounds {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        }
    }
}

/// What Windows says about a window, read without sending it a message.
#[derive(Clone, Debug, Default)]
pub struct Probe {
    pub visible: bool,
    pub ex_style: u32,
    pub rect: Option<Bounds>,
    /// The window region's bounding box in window coordinates (`None`: no region).
    pub region_box: Option<Bounds>,
    /// DWM's extended frame bounds (screen coordinates).
    pub frame_bounds: Option<Bounds>,
    /// The foreground window is this window.
    pub foreground_is_window: bool,
    /// The foreground window's handle.
    pub foreground: isize,
    /// A visible child window exists (the web view's host window).
    pub child_visible: bool,
}

unsafe extern "system" fn any_visible_child(child: HWND, found: LPARAM) -> windows::core::BOOL {
    // SAFETY: `found` is the address of the `bool` that `probe` passes and keeps alive for the
    // enumeration; IsWindowVisible only reads the child's style.
    unsafe {
        if IsWindowVisible(child).as_bool() {
            *(found.0 as *mut bool) = true;
            return false.into();
        }
    }
    true.into()
}

/// Reads the window's state (see the crate documentation for the calls).
pub fn probe(hwnd: isize) -> Probe {
    let h = hwnd_of(hwnd);
    let mut p = Probe::default();
    // SAFETY: every call below only reads the window's state; none sends it a message. The
    // out-parameters are locals that outlive the calls.
    unsafe {
        p.visible = IsWindowVisible(h).as_bool();
        p.ex_style = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let mut r = RECT::default();
        if GetWindowRect(h, &mut r).is_ok() {
            p.rect = Some(r.into());
        }
        let mut b = RECT::default();
        if GetWindowRgnBox(h, &mut b) != RGN_ERROR {
            p.region_box = Some(b.into());
        }
        let mut f = RECT::default();
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut f as *mut RECT as *mut core::ffi::c_void,
            std::mem::size_of::<RECT>() as u32,
        )
        .is_ok()
        {
            p.frame_bounds = Some(f.into());
        }
        let fg = GetForegroundWindow();
        p.foreground = fg.0 as isize;
        p.foreground_is_window = fg == h;
        let mut found = false;
        let _ = EnumChildWindows(
            Some(h),
            Some(any_visible_child),
            LPARAM(&mut found as *mut bool as isize),
        );
        p.child_visible = found;
    }
    p
}

/// The screen's pixels in `b`, row by row from the top, each `0x00RRGGBB`; `None` when the
/// capture failed.
pub fn capture(b: Bounds) -> Option<Vec<u32>> {
    let (w, h) = (b.right - b.left, b.bottom - b.top);
    if w <= 0 || h <= 0 {
        return None;
    }
    // SAFETY: GDI calls on the screen DC and on a memory DC and bitmap created here, all released
    // on every path; GetDIBits writes `w * h` 32-bit pixels into `px`, which has that length.
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(mem, bmp.into());
        let ok = BitBlt(
            mem,
            0,
            0,
            w,
            h,
            Some(screen),
            b.left,
            b.top,
            SRCCOPY | CAPTUREBLT,
        )
        .is_ok();
        let mut px = vec![0u32; (w * h) as usize];
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let lines = if ok {
            GetDIBits(
                mem,
                bmp,
                0,
                h as u32,
                Some(px.as_mut_ptr() as *mut core::ffi::c_void),
                &mut info,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };
        let _ = SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        let _ = ReleaseDC(None, screen);
        (lines == h).then(|| px.into_iter().map(|p| p & 0x00FF_FFFF).collect())
    }
}

/// Lets any process take the foreground at once and lets the decoy, started by this process,
/// bring itself to the front. Returns the previous foreground lock timeout, for
/// `restore_foreground_lock` when the run ends.
pub fn allow_foreground() -> Option<u32> {
    let mut old: u32 = 0;
    // SAFETY: SPI_GETFOREGROUNDLOCKTIMEOUT writes one u32 into `old`, which outlives the call;
    // the other calls take value parameters. Failures are ignored (the smoke run then records an
    // injected foreground instead).
    unsafe {
        let got = SystemParametersInfoW(
            SPI_GETFOREGROUNDLOCKTIMEOUT,
            0,
            Some(&mut old as *mut u32 as *mut core::ffi::c_void),
            Default::default(),
        )
        .is_ok();
        let _ = SystemParametersInfoW(SPI_SETFOREGROUNDLOCKTIMEOUT, 0, None, SPIF_SENDCHANGE);
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        got.then_some(old)
    }
}

/// Puts the foreground lock timeout back (`allow_foreground`'s answer).
pub fn restore_foreground_lock(old: u32) {
    // SAFETY: the timeout is passed by value in the pointer parameter, as the API documents.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_SETFOREGROUNDLOCKTIMEOUT,
            0,
            Some(old as usize as *mut core::ffi::c_void),
            SPIF_SENDCHANGE,
        );
    }
}

/// The `shadow` fault: DWM's frame extended one pixel into the window, which gives a borderless
/// window the system shadow (what a toolkit's "shadow" option does), without the toolkit.
pub fn fault_shadow(hwnd: isize) {
    let m = MARGINS {
        cxLeftWidth: 1,
        cxRightWidth: 1,
        cyTopHeight: 1,
        cyBottomHeight: 1,
    };
    // SAFETY: `m` outlives the call; the call only changes how DWM frames this process's window.
    let _ = unsafe { DwmExtendFrameIntoClientArea(hwnd_of(hwnd), &m) };
}

/// The `layered` fault: WS_EX_LAYERED without layer attributes (the 0.3.0 class of bug).
pub fn fault_layered(hwnd: isize) {
    let h = hwnd_of(hwnd);
    // SAFETY: `h` is a window of this process; its extended style is read and written.
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
    }
}

/// The decoy's handle, for the smoke run to give the foreground back to it.
pub fn foreground() -> isize {
    // SAFETY: no preconditions.
    unsafe { GetForegroundWindow() }.0 as isize
}

/// Brings a window to the front (the decoy, before a step that needs the game in front).
pub fn bring_to_front(hwnd: isize) -> bool {
    // SAFETY: SetForegroundWindow only asks the system to bring the window to the front.
    unsafe { SetForegroundWindow(hwnd_of(hwnd)) }.as_bool()
}

static PARENT_PID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The reward panel the decoy draws (the Remnant pricing spec, RP7): its lines, and where (left
/// edge, first top, row step, font height). Our own text in a system font; no game art.
type Panel = (Vec<String>, (i32, i32, i32, i32));
static PANEL: std::sync::OnceLock<Panel> = std::sync::OnceLock::new();

/// Sets the panel before `run_decoy`.
pub fn set_panel(lines: Vec<String>, at: (i32, i32, i32, i32)) {
    let _ = PANEL.set((lines, at));
}

/// The holdings grid the decoy draws in its second state (the holdings spec, HP8): our own text
/// in a system font over plain squares; no game art.
#[derive(Clone, Debug)]
pub struct HoldingsGrid {
    /// Each cell's top-left corner, quantity, name lines, and where its quantity is drawn below
    /// the corner.
    pub cells: Vec<(i32, i32, String, Vec<String>, i32)>,
    /// The section header and where it is drawn.
    pub header: (String, i32, i32),
    pub square: i32,
    /// The quantity's font height and average width, and how far right of the cell's left it is
    /// drawn.
    pub digit_px: i32,
    pub digit_w: i32,
    pub digit_dx: i32,
    /// A gold patch (its rectangle in the cell and colour as red, green, blue) and a white tier
    /// mark, as on the game's icons: neither is a quantity.
    pub gold: (i32, i32, i32, i32),
    pub gold_rgb: (u8, u8, u8),
    pub tier: (i32, i32, i32, i32),
    pub name_px: i32,
    pub name_dx: i32,
    pub name_dy: i32,
    pub wrap_step: i32,
    /// The file beside the decoy that switches it to the grid, and the one it writes once the
    /// grid is painted.
    pub show_file: &'static str,
    pub shown_file: &'static str,
}

static HOLDINGS: std::sync::OnceLock<HoldingsGrid> = std::sync::OnceLock::new();
static SHOW_HOLDINGS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Sets the holdings grid before `run_decoy` (drawn once the smoke run asks for it).
pub fn set_holdings(g: HoldingsGrid) {
    let _ = HOLDINGS.set(g);
}

/// A font of `size` pixels, Segoe UI (the caller deletes it).
fn font_of(size: i32) -> HFONT {
    font_sized(size, 0)
}

/// A font of `size` pixels and average character `width` (0: the font's own), Segoe UI.
fn font_sized(size: i32, width: i32) -> HFONT {
    // SAFETY: CreateFontW only creates a font object from these values.
    unsafe {
        CreateFontW(
            size,
            width,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            ANTIALIASED_QUALITY,
            0,
            w!("Segoe UI"),
        )
    }
}

fn text_out(dc: HDC, x: i32, y: i32, s: &str) {
    let wide: Vec<u16> = s.encode_utf16().collect();
    // SAFETY: TextOutW reads the UTF-16 slice it is given.
    let _ = unsafe { TextOutW(dc, x, y, &wide) };
}

/// Draws the holdings grid: dark squares, the quantities in white over their top-left corners,
/// the names beside them, the header above.
fn paint_holdings(h: HWND) {
    let Some(g) = HOLDINGS.get() else {
        return;
    };
    // SAFETY: BeginPaint/EndPaint pair on this window in its WM_PAINT; the brush and both fonts
    // are created, selected, deselected and deleted here.
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let square = CreateSolidBrush(COLORREF(0x0030_3030));
        let (r, gr, b) = g.gold_rgb;
        let gold = CreateSolidBrush(COLORREF(
            u32::from(r) | u32::from(gr) << 8 | u32::from(b) << 16,
        ));
        let white = CreateSolidBrush(COLORREF(0x00FF_FFFF));
        for (x, y, _, _, _) in &g.cells {
            let at = |d: (i32, i32, i32, i32)| RECT {
                left: x + d.0,
                top: y + d.1,
                right: x + d.2,
                bottom: y + d.3,
            };
            let _ = FillRect(dc, &at((0, 0, g.square, g.square)), square);
            let _ = FillRect(dc, &at(g.gold), gold);
            let _ = FillRect(dc, &at(g.tier), white);
        }
        let _ = SetBkMode(dc, TRANSPARENT);
        let _ = SetTextColor(dc, COLORREF(0x00FF_FFFF));
        let names = font_of(g.name_px);
        let old = SelectObject(dc, names.into());
        text_out(dc, g.header.1, g.header.2, &g.header.0);
        for (x, y, _, lines, _) in &g.cells {
            for (k, l) in lines.iter().enumerate() {
                text_out(dc, x + g.name_dx, y + g.name_dy + g.wrap_step * k as i32, l);
            }
        }
        let digits = font_sized(g.digit_px, g.digit_w);
        let _ = SelectObject(dc, digits.into());
        for (x, y, q, _, dy) in &g.cells {
            text_out(dc, x + g.digit_dx, y + dy, q);
        }
        let _ = SelectObject(dc, old);
        let _ = DeleteObject(names.into());
        let _ = DeleteObject(digits.into());
        let _ = DeleteObject(square.into());
        let _ = DeleteObject(gold.into());
        let _ = DeleteObject(white.into());
        let _ = EndPaint(h, &ps);
    }
}

/// On the decoy's timer: when the smoke run has written the switch file, the grid replaces the
/// panel (a full repaint over the class brush) and the answer file says so.
fn switch_to_holdings(h: HWND) {
    let Some(g) = HOLDINGS.get() else {
        return;
    };
    if SHOW_HOLDINGS.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(|p| p.to_path_buf()))
    else {
        return;
    };
    let asked = std::fs::read_to_string(dir.join(g.show_file)).unwrap_or_default();
    if asked.trim() != "holdings" {
        return;
    }
    SHOW_HOLDINGS.store(true, std::sync::atomic::Ordering::Relaxed);
    // SAFETY: invalidates and synchronously repaints this thread's own window.
    unsafe {
        let _ = InvalidateRect(Some(h), None, true);
        let _ = UpdateWindow(h);
    }
    let _ = std::fs::write(dir.join(g.shown_file), "holdings");
}

/// Draws the panel's lines in white on the decoy's colour.
fn paint_panel(h: HWND) {
    if SHOW_HOLDINGS.load(std::sync::atomic::Ordering::Relaxed) {
        paint_holdings(h);
        return;
    }
    let Some((lines, (left, top, step, size))) = PANEL.get() else {
        return;
    };
    // SAFETY: BeginPaint/EndPaint pair on this window in its WM_PAINT; the font is created,
    // selected, deselected and deleted here; TextOutW reads each line's UTF-16 slice.
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let font = font_of(*size);
        let old = SelectObject(dc, font.into());
        let _ = SetBkMode(dc, TRANSPARENT);
        let _ = SetTextColor(dc, COLORREF(0x00FF_FFFF));
        for (i, l) in lines.iter().enumerate() {
            let wide: Vec<u16> = l.encode_utf16().collect();
            let _ = TextOutW(dc, *left, top + step * i as i32, &wide);
        }
        let _ = SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        let _ = EndPaint(h, &ps);
    }
}

unsafe extern "system" fn decoy_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            let pid = PARENT_PID.load(std::sync::atomic::Ordering::Relaxed);
            // SAFETY: OpenProcess with SYNCHRONIZE only, waited on for 0 ms, and the handle closed
            // right after.
            let gone = unsafe {
                match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
                    Ok(p) => {
                        let r = WaitForSingleObject(p, 0);
                        let _ = windows::Win32::Foundation::CloseHandle(p);
                        r != WAIT_TIMEOUT
                    }
                    Err(_) => true,
                }
            };
            if gone {
                // SAFETY: ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
            } else {
                switch_to_holdings(h);
            }
            LRESULT(0)
        }
        WM_PAINT => {
            paint_panel(h);
            LRESULT(0)
        }
        WM_CLOSE | WM_DESTROY => {
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: the default handling of every other message of this window.
        _ => unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
}

/// Brings the decoy to the front on a runner, where a new process is often refused the
/// foreground: a plain request, then with this thread's input attached to the foreground
/// window's thread, then a minimize and restore, then SwitchToThisWindow. Returns which one
/// worked (or "refused").
fn take_foreground(h: HWND) -> String {
    // SAFETY: plain window-manager calls on this process's own window; the input attach is
    // undone right after the request on every path.
    unsafe {
        let front = || GetForegroundWindow() == h;
        let _ = SetForegroundWindow(h);
        if front() {
            return "plain".into();
        }
        let fg = GetForegroundWindow();
        let me = GetCurrentThreadId();
        let other = if fg.0.is_null() {
            0
        } else {
            GetWindowThreadProcessId(fg, None)
        };
        if other != 0 && other != me {
            let _ = AttachThreadInput(me, other, true);
            let _ = BringWindowToTop(h);
            let _ = SetForegroundWindow(h);
            let _ = AttachThreadInput(me, other, false);
            if front() {
                return "attached".into();
            }
        }
        let _ = ShowWindow(h, SW_MINIMIZE);
        let _ = ShowWindow(h, SW_RESTORE);
        let _ = SetForegroundWindow(h);
        if front() {
            return "restored".into();
        }
        SwitchToThisWindow(h, true);
        if front() {
            return "switched".into();
        }
        format!("refused (foreground {:?})", fg.0)
    }
}

/// Runs the decoy: a full-screen window of one colour titled `title`, in front, until the parent
/// process `parent_pid` ends or the window is closed. Returns the exit code.
pub fn run_decoy(title: &str, parent_pid: u32) -> i32 {
    PARENT_PID.store(parent_pid, std::sync::atomic::Ordering::Relaxed);
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let (r, g, b) = DECOY_RGB;
    // SAFETY: a window class and one window of this process, created and run on this thread;
    // `wide` outlives CreateWindowExW; the message loop ends with PostQuitMessage.
    unsafe {
        let Ok(module) = GetModuleHandleW(None) else {
            return 3;
        };
        let brush = CreateSolidBrush(COLORREF(
            u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16,
        ));
        let class = WNDCLASSW {
            lpfnWndProc: Some(decoy_proc),
            hInstance: module.into(),
            hbrBackground: brush,
            lpszClassName: w!("appraiser-smoke-decoy"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return 3;
        }
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let Ok(h) = CreateWindowExW(
            Default::default(),
            w!("appraiser-smoke-decoy"),
            windows::core::PCWSTR(wide.as_ptr()),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            sw,
            sh,
            None,
            None,
            Some(module.into()),
            None,
        ) else {
            return 3;
        };
        let _ = ShowWindow(h, SW_SHOW);
        let how = take_foreground(h);
        // its handle and how it took the front, for the smoke run (beside this copy of the
        // binary): first line the handle, second line how
        if let Some(dir) = std::env::current_exe()
            .ok()
            .and_then(|e| e.parent().map(|p| p.to_path_buf()))
        {
            let _ = std::fs::write(dir.join("decoy.txt"), format!("{}\n{how}", h.0 as isize));
        }
        let _ = SetTimer(Some(h), 1, 500, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            let _ = DispatchMessageW(&msg);
        }
    }
    0
}
