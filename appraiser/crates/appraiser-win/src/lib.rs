//! The Windows implementation of the shell's platform traits (WN). Translation only: plans,
//! positions and decisions come from `appraiser-shell`. Everything here is `cfg(windows)`.
//!
//! APIs used (WN2), and no others from the same families: RegisterHotKey / UnregisterHotKey
//! with a message loop on its own thread (GetMessageW, PeekMessageW with PM_NOREMOVE to create
//! its queue, PostThreadMessageW, GetCurrentThreadId, DispatchMessageW for its own window),
//! CreateWindowExW for one message-only STATIC window on that thread (the clipboard's owner),
//! SendInput, GetAsyncKeyState, GetForegroundWindow, InternalGetWindowText (other processes'
//! windows only; never one of ours), GetWindowThreadProcessId, OpenProcess with
//! PROCESS_QUERY_LIMITED_INFORMATION only, QueryFullProcessImageNameW,
//! GetClipboardSequenceNumber, OpenClipboard, GetClipboardData / SetClipboardData for
//! CF_UNICODETEXT, EmptyClipboard, CloseClipboard (with GlobalAlloc / GlobalLock for the text),
//! GetCursorPos, MonitorFromPoint, GetMonitorInfoW, ShellExecuteW ("open"),
//! SetProcessDpiAwarenessContext (per-monitor v2, once at start), and on the app's own windows:
//! GetWindowLongPtrW / SetWindowLongPtrW / SetWindowPos / ShowWindow (SW_HIDE, the spirit) /
//! SetWindowRgn with CreateEllipticRgn, CreateRoundRectRgn, CombineRgn and DeleteObject (the
//! spirit's shape) / SetForegroundWindow (the game, and the spirit on Ctrl+F1, with
//! AttachThreadInput to the foreground window's thread for that call only, skipped when
//! IsHungAppWindow says that window is not responding).
//!
//! The Remnant pricing spec (review edit 7), only in `screen.rs` and `ocr.rs`, once per press of
//! the reward key: GetClientRect / ClientToScreen of the foreground (game) window, GetDC of the
//! screen, CreateCompatibleDC / CreateCompatibleBitmap / SelectObject / one block copy / GetDIBits /
//! DeleteObject / DeleteDC / ReleaseDC (one copy of the game's client area into memory), and the
//! WinRT text recognition: Language, OcrEngine (IsLanguageSupported, TryCreateFromLanguage,
//! MaxImageDimension, RecognizeAsync), SoftwareBitmap::CreateCopyFromBuffer, DataWriter, with
//! CoInitializeEx (multithreaded) on the scan's own thread.

#![cfg(windows)]

pub mod geom;
pub mod keys;
pub mod ocr;
pub mod platform;
pub mod screen;
pub mod text;
pub mod window;

pub use platform::WinPlatform;
