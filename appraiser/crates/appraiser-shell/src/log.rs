//! The app's log (LG): a ring of the last 2,000 lines and `tray.log`, rotated at 1 MB with one
//! previous file kept, lines older than 7 days dropped at start. Callers pass only timings,
//! state changes, request lines, error texts and setting names; never item or clipboard text,
//! search bodies, account names or the localhost token (LG2).

use std::collections::VecDeque;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const MAX_RING: usize = 2000;
pub const ROTATE_BYTES: u64 = 1_000_000;
pub const MAX_AGE_MS: u64 = 7 * 86_400_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogCategory {
    Error,
    Price,
    Hotkey,
    Net,
    Settings,
}

impl LogCategory {
    pub const ALL: [LogCategory; 5] = [
        LogCategory::Error,
        LogCategory::Price,
        LogCategory::Hotkey,
        LogCategory::Net,
        LogCategory::Settings,
    ];
    pub fn name(self) -> &'static str {
        match self {
            LogCategory::Error => "error",
            LogCategory::Price => "price",
            LogCategory::Hotkey => "hotkey",
            LogCategory::Net => "net",
            LogCategory::Settings => "settings",
        }
    }
    pub fn parse(s: &str) -> Option<LogCategory> {
        LogCategory::ALL.into_iter().find(|c| c.name() == s)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogLevel {
    Errors,
    Normal,
    Verbose,
}

impl LogLevel {
    pub fn parse(s: &str) -> LogLevel {
        match s {
            "errors" => LogLevel::Errors,
            "verbose" => LogLevel::Verbose,
            _ => LogLevel::Normal,
        }
    }
}

/// `YYYY-MM-DDTHH:MM:SS.mmmZ` (UTC).
pub fn format_time(ms: u64) -> String {
    let secs = ms / 1000;
    let (days, rem) = (secs / 86_400, secs % 86_400);
    // civil from days (Howard Hinnant's algorithm)
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60,
        ms % 1000
    )
}

/// Milliseconds since the epoch of a line written by `format_time`.
fn parse_time(line: &str) -> Option<u64> {
    let t = line.split('\t').next()?;
    if t.len() < 19 {
        return None;
    }
    let n = |a: usize, b: usize| t.get(a..b)?.parse::<i64>().ok();
    let (y, m, d) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    let (hh, mm, ss) = (n(11, 13)?, n(14, 16)?, n(17, 19)?);
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 86_400 + hh * 3600 + mm * 60 + ss) * 1000) as u64)
}

pub struct Log {
    path: Option<PathBuf>,
    level: LogLevel,
    ring: VecDeque<(LogCategory, String)>,
}

impl Log {
    /// A log with no file (tests, self-test).
    pub fn memory(level: LogLevel) -> Log {
        Log {
            path: None,
            level,
            ring: VecDeque::new(),
        }
    }

    /// Opens the log file, dropping lines older than 7 days.
    pub fn open(path: &Path, level: LogLevel, now_ms: u64) -> Log {
        if let Ok(text) = std::fs::read_to_string(path) {
            let kept: String = text
                .lines()
                .filter(|l| parse_time(l).is_some_and(|t| now_ms.saturating_sub(t) <= MAX_AGE_MS))
                .map(|l| format!("{l}\n"))
                .collect();
            if kept.len() != text.len() {
                let _ = std::fs::write(path, kept);
            }
        }
        Log {
            path: Some(path.to_path_buf()),
            level,
            ring: VecDeque::new(),
        }
    }

    pub fn set_level(&mut self, level: LogLevel) {
        self.level = level;
    }

    fn write(&mut self, now_ms: u64, cat: LogCategory, text: &str) {
        let text: String = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .collect();
        let line = format!("{}\t{}\t{text}", format_time(now_ms), cat.name());
        if self.ring.len() == MAX_RING {
            self.ring.pop_front();
        }
        self.ring.push_back((cat, line.clone()));
        if let Some(p) = &self.path {
            if std::fs::metadata(p).is_ok_and(|m| m.len() + line.len() as u64 + 1 > ROTATE_BYTES) {
                let _ = std::fs::rename(p, p.with_extension("log.1"));
            }
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(p)
            {
                let _ = writeln!(f, "{line}");
            }
        }
    }

    /// A line at the normal level (errors always pass).
    pub fn log(&mut self, now_ms: u64, cat: LogCategory, text: &str) {
        if self.level == LogLevel::Errors && cat != LogCategory::Error {
            return;
        }
        self.write(now_ms, cat, text);
    }

    /// A line written only at the verbose level (the per-request header line).
    pub fn verbose(&mut self, now_ms: u64, cat: LogCategory, text: &str) {
        if self.level == LogLevel::Verbose {
            self.write(now_ms, cat, text);
        }
    }

    /// Ring lines, by category and a text filter (LG3).
    pub fn lines(&self, cat: Option<LogCategory>, text: &str) -> Vec<String> {
        let needle = text.to_lowercase();
        self.ring
            .iter()
            .filter(|(c, l)| {
                cat.is_none_or(|x| x == *c)
                    && (needle.is_empty() || l.to_lowercase().contains(&needle))
            })
            .map(|(_, l)| l.clone())
            .collect()
    }
}
