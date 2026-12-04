//! The Windows implementation of the shell's platform traits (WN). Translation only: plans,
//! positions and decisions come from `appraiser-shell`. Everything here is `cfg(windows)`.
//!
//! APIs used (WN2), and no others from the same families: RegisterHotKey / UnregisterHotKey
//! with a message loop on its own thread (GetMessageW, PostThreadMessageW, GetCurrentThreadId),
//! SendInput, GetAsyncKeyState, GetForegroundWindow, InternalGetWindowText (other
//! processes' windows only; never one of ours), GetWindowThreadProcessId,
//! OpenProcess with PROCESS_QUERY_LIMITED_INFORMATION only, QueryFullProcessImageNameW,
//! GetClipboardSequenceNumber, OpenClipboard, GetClipboardData / SetClipboardData for
//! CF_UNICODETEXT, EmptyClipboard, CloseClipboard (with GlobalAlloc / GlobalLock for the text),
//! GetCursorPos, MonitorFromPoint, GetMonitorInfoW, ShellExecuteW ("open"), and
//! GetWindowLongPtrW / SetWindowLongPtrW / SetWindowPos / ShowWindow (SW_SHOWNOACTIVATE and
//! SW_HIDE, the spirit) / SetForegroundWindow (the game, and the spirit on Ctrl+F1, with
//! AttachThreadInput to the foreground window's thread for that call only) on the app's own
//! windows.

#![cfg(windows)]

pub mod geom;
pub mod keys;
pub mod platform;
pub mod text;
pub mod window;

pub use platform::WinPlatform;
