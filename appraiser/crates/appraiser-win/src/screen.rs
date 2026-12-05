//! The Remnant pricing spec (review edits 5 and 7): the only screen capture of the product.
//! One BitBlt of the screen DC over the foreground game window's client rectangle, into
//! memory, once per press of the reward key; never saved, never sent. Called only by the app's
//! reward scan.

use appraiser_core::reward::Image;
use appraiser_shell::platform::Point;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    GetDC, GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT,
    DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow};

/// The foreground window's client area (the game: the reward key is registered only while it
/// is in front), as BGRA pixels, and its top-left corner on the screen.
pub fn capture_game_client() -> Result<(Image, Point), String> {
    // SAFETY: GetForegroundWindow has no preconditions; GetClientRect and ClientToScreen read
    // the geometry of that window into locals.
    let (left, top, w, h) = unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return Err("no foreground window".into());
        }
        let mut rc = RECT::default();
        GetClientRect(hwnd, &mut rc).map_err(|e| e.to_string())?;
        let mut origin = POINT { x: 0, y: 0 };
        if !ClientToScreen(hwnd, &mut origin).as_bool() {
            return Err("the window's position could not be read".into());
        }
        (origin.x, origin.y, rc.right - rc.left, rc.bottom - rc.top)
    };
    if w <= 0 || h <= 0 {
        return Err("the game window has no client area".into());
    }
    // SAFETY: GDI calls on the screen DC and on a memory DC and bitmap created here, all
    // released on every path; GetDIBits writes `w * h` 32-bit pixels into `px`, which has that
    // length.
    let px = unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return Err("no screen device context".into());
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
            left,
            top,
            SRCCOPY | CAPTUREBLT,
        )
        .is_ok();
        let mut px = vec![0u8; (w * h * 4) as usize];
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
        if lines != h {
            return Err("the screen could not be copied".into());
        }
        px
    };
    let mut px = px;
    for p in px.chunks_exact_mut(4) {
        p[3] = 255;
    }
    Ok((
        Image {
            width: w as u32,
            height: h as u32,
            bgra: px,
        },
        Point { x: left, y: top },
    ))
}
