//! The settings page on localhost (LH): a small HTTP/1.1 server on `std::net`, started only
//! when the user asks. It binds 127.0.0.1 on a port the system chooses, serves a fixed table of
//! embedded files and `GET`/`POST` of the settings under a random token path, and nothing else.
//!
//! Order of checks for every request: size and time limits (LH7), `Host` (LH3, 400), token
//! (LH2, 404), method (LH4, 405), `Origin` (LH4, 403), path table (LH6, 404), then for `POST`
//! the content type (415), length (413) and JSON (400). No CORS header is ever sent.

use crate::platform::Clock;
use serde_json::Value;
use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Content-Security-Policy of every response (LH5).
pub const LOCAL_CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";
/// Request line and headers (LH7).
pub const MAX_HEAD: usize = 8 * 1024;
/// A `POST` body (LH4).
pub const MAX_BODY: usize = 16 * 1024;
pub const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// Total time for one request, from accept to the end of its body (N1).
pub const REQUEST_DEADLINE: Duration = Duration::from_secs(10);
pub const MAX_CONNECTIONS: usize = 8;
/// The server stops after this long without a valid request (LH9).
pub const IDLE_STOP_MS: u64 = 10 * 60 * 1000;
/// The settings API path under the token.
pub const API_PATH: &str = "api/settings";
/// F1-3: the interface strings for the page.
pub const STRINGS_PATH: &str = "api/strings";

/// What the page may read and change: the settings, through `apply_patch` (LH8).
pub trait SettingsApi: Send + Sync + 'static {
    fn get(&self) -> Value;
    /// The new settings view, or the field errors.
    fn post(&self, patch: Value) -> Result<Value, Value>;
    /// F1-3: the active language and its table (a fixed `GET` path).
    fn strings(&self) -> Value {
        Value::Null
    }
}

/// One served file: path under the token (`""` for the page itself), content type, bytes.
pub type ServedFile = (String, &'static str, Vec<u8>);

struct Ctx {
    port: u16,
    token: String,
    files: Vec<ServedFile>,
    api: Arc<dyn SettingsApi>,
    clock: Arc<dyn Clock>,
    last_valid: AtomicU64,
    active: AtomicUsize,
}

pub struct LocalServer {
    addr: SocketAddr,
    token: String,
    running: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

fn new_token() -> std::io::Result<String> {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// Equal length and every byte compared, whatever the first difference (LH2).
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn respond(s: &mut TcpStream, status: u16, ctype: Option<&str>, body: &[u8]) {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Content",
        431 => "Request Header Fields Too Large",
        _ => "Error",
    };
    let mut head = format!("HTTP/1.1 {status} {reason}\r\n");
    if let Some(t) = ctype {
        head.push_str(&format!("Content-Type: {t}\r\n"));
    }
    head.push_str(&format!(
        "Content-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: {LOCAL_CSP}\r\nConnection: close\r\n\r\n",
        body.len()
    ));
    let _ = s.write_all(head.as_bytes());
    let _ = s.write_all(body);
    let _ = s.flush();
}

/// Sets the read timeout to what is left of the request's deadline; `false` once it passed.
fn within_deadline(s: &TcpStream, deadline: Instant) -> bool {
    let left = deadline.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return false;
    }
    s.set_read_timeout(Some(left.min(READ_TIMEOUT))).is_ok()
}

/// Reads the request line and headers; `Err(true)` when they are too large.
fn read_head(s: &mut TcpStream, deadline: Instant) -> Result<(Vec<u8>, Vec<u8>), bool> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        if !within_deadline(s, deadline) {
            return Err(false);
        }
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = buf.split_off(i + 4);
            buf.truncate(i);
            return Ok((buf, rest));
        }
        if buf.len() > MAX_HEAD {
            return Err(true);
        }
        match s.read(&mut chunk) {
            Ok(0) | Err(_) => return Err(false),
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

fn handle(mut s: TcpStream, ctx: &Ctx) {
    let deadline = Instant::now() + REQUEST_DEADLINE;
    let _ = s.set_read_timeout(Some(READ_TIMEOUT));
    let _ = s.set_write_timeout(Some(READ_TIMEOUT));
    let (head, mut body) = match read_head(&mut s, deadline) {
        Ok(x) => x,
        Err(true) => return respond(&mut s, 431, None, b""),
        Err(false) => return,
    };
    let Ok(head) = String::from_utf8(head) else {
        return respond(&mut s, 400, None, b"");
    };
    let mut lines = head.split("\r\n");
    let mut parts = lines.next().unwrap_or("").split(' ');
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    let all = |name: &str| -> Vec<&str> {
        headers
            .iter()
            .filter(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
            .collect()
    };
    // LH3: the DNS-rebinding guard
    let origin_text = format!("http://127.0.0.1:{}", ctx.port);
    let host_ok = matches!(all("host").as_slice(), [h] if *h == &origin_text[7..]);
    if !host_ok {
        return respond(&mut s, 400, None, b"");
    }
    // LH2, LH6: the token is the first segment; the rest is looked up in a fixed table
    let Some(path) = target.strip_prefix('/') else {
        return respond(&mut s, 404, None, b"");
    };
    let path = path.split('?').next().unwrap_or("");
    let (first, rest) = path.split_once('/').unwrap_or((path, "\u{0}"));
    if !constant_time_eq(first.as_bytes(), ctx.token.as_bytes()) || rest == "\u{0}" {
        return respond(&mut s, 404, None, b"");
    }
    if method != "GET" && method != "POST" {
        return respond(&mut s, 405, None, b"");
    }
    let origins = all("origin");
    match origins.as_slice() {
        [] if method == "GET" => {}
        [o] if *o == origin_text => {}
        _ => return respond(&mut s, 403, None, b""),
    }
    let ok = |s: &mut TcpStream, ctype: &str, body: &[u8]| {
        ctx.last_valid.store(ctx.clock.now_ms(), Ordering::SeqCst);
        respond(s, 200, Some(ctype), body)
    };
    const JSON: &str = "application/json";
    if rest == STRINGS_PATH {
        if method != "GET" {
            return respond(&mut s, 405, None, b"");
        }
        return ok(&mut s, JSON, ctx.api.strings().to_string().as_bytes());
    }
    if rest == API_PATH {
        if method == "GET" {
            return ok(&mut s, JSON, ctx.api.get().to_string().as_bytes());
        }
        if !matches!(all("content-type").as_slice(), [t] if *t == JSON) {
            return respond(&mut s, 415, None, b"");
        }
        let len: usize = match all("content-length").as_slice() {
            [l] => match l.parse() {
                Ok(n) => n,
                Err(_) => return respond(&mut s, 400, None, b""),
            },
            _ => return respond(&mut s, 400, None, b""),
        };
        if len > MAX_BODY {
            return respond(&mut s, 413, None, b"");
        }
        let mut chunk = [0u8; 1024];
        while body.len() < len {
            if !within_deadline(&s, deadline) {
                return;
            }
            match s.read(&mut chunk) {
                Ok(0) | Err(_) => return,
                Ok(n) => body.extend_from_slice(&chunk[..n]),
            }
        }
        body.truncate(len);
        let Ok(patch) = serde_json::from_slice::<Value>(&body) else {
            return respond(&mut s, 400, None, b"");
        };
        return match ctx.api.post(patch) {
            Ok(v) => ok(&mut s, JSON, v.to_string().as_bytes()),
            Err(e) => {
                ctx.last_valid.store(ctx.clock.now_ms(), Ordering::SeqCst);
                respond(&mut s, 422, Some(JSON), e.to_string().as_bytes())
            }
        };
    }
    match ctx.files.iter().find(|(p, _, _)| p == rest) {
        Some((_, ctype, bytes)) if method == "GET" => ok(&mut s, ctype, bytes),
        Some(_) => respond(&mut s, 405, None, b""),
        None => respond(&mut s, 404, None, b""),
    }
}

impl LocalServer {
    /// Binds 127.0.0.1 on a system-chosen port with a new token and starts serving.
    pub fn start(
        api: Arc<dyn SettingsApi>,
        clock: Arc<dyn Clock>,
        files: Vec<ServedFile>,
    ) -> std::io::Result<LocalServer> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let addr = listener.local_addr()?;
        let token = new_token()?;
        let ctx = Arc::new(Ctx {
            port: addr.port(),
            token: token.clone(),
            files,
            api,
            last_valid: AtomicU64::new(clock.now_ms()),
            clock,
            active: AtomicUsize::new(0),
        });
        let running = Arc::new(AtomicBool::new(true));
        let stop = Arc::new(AtomicBool::new(false));
        let (r2, s2) = (running.clone(), stop.clone());
        let thread = std::thread::spawn(move || {
            while !s2.load(Ordering::SeqCst) {
                let idle = ctx
                    .clock
                    .now_ms()
                    .saturating_sub(ctx.last_valid.load(Ordering::SeqCst));
                if idle > IDLE_STOP_MS {
                    break;
                }
                match listener.accept() {
                    Ok((stream, _)) => {
                        if ctx.active.load(Ordering::SeqCst) >= MAX_CONNECTIONS {
                            drop(stream);
                            continue;
                        }
                        let _ = stream.set_nonblocking(false);
                        ctx.active.fetch_add(1, Ordering::SeqCst);
                        let c = ctx.clone();
                        std::thread::spawn(move || {
                            handle(stream, &c);
                            c.active.fetch_sub(1, Ordering::SeqCst);
                        });
                    }
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10))
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(10)),
                }
            }
            drop(listener);
            r2.store(false, Ordering::SeqCst);
        });
        Ok(LocalServer {
            addr,
            token,
            running,
            stop,
            thread: Mutex::new(Some(thread)),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// The port and token, for the opener's allow-list (LH10); the only public way to the
    /// token (N2). The page's URL is built by `opener::local_page_url` from what is registered.
    pub fn page(&self) -> (u16, String) {
        (self.addr.port(), self.token.clone())
    }

    /// Tests only (N2).
    #[cfg(any(test, feature = "test-support"))]
    pub fn token_for_test(&self) -> String {
        self.token.clone()
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    /// Stops serving and closes the port (LH9).
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = t.join();
        }
    }
}

impl Drop for LocalServer {
    fn drop(&mut self) {
        self.stop();
    }
}
