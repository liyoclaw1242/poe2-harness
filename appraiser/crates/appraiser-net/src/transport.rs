//! HTTP transport. `reqwest` without its cookie feature, redirects disabled, explicit timeouts.

use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HttpRequest {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

impl HttpResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransportError {
    Timeout,
    Connect(String),
    Other(String),
    /// `APPRAISER_NO_NETWORK=1`: a request off loopback was refused before any socket opened.
    NetworkDisabled(String),
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TransportError::Timeout => write!(f, "the request timed out"),
            TransportError::Connect(m) => write!(f, "could not connect: {m}"),
            TransportError::Other(m) => write!(f, "network error: {m}"),
            TransportError::NetworkDisabled(url) => write!(
                f,
                "the network is switched off ({NO_NETWORK_ENV}=1); refused a request to {url}"
            ),
        }
    }
}

/// Round (s) UP1: a tighter timeout and a body cap for one request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Total time for the request, response body included.
    pub timeout: Duration,
    /// Most body bytes read; a longer body is an error, not a truncated answer.
    pub max_body: usize,
}

/// The error of a body over its cap.
pub fn body_too_large(max: usize) -> TransportError {
    TransportError::Other(format!("the response is larger than {max} bytes"))
}

/// Sends one request. Implementations must not follow redirects or keep cookies.
pub trait Transport {
    fn send(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError>;

    /// The same, within `limits`. The default checks the cap after the answer is read; the real
    /// transport enforces both while reading.
    fn send_limited(
        &self,
        req: &HttpRequest,
        limits: Limits,
    ) -> Result<HttpResponse, TransportError> {
        let r = self.send(req)?;
        if r.body.len() > limits.max_body {
            return Err(body_too_large(limits.max_body));
        }
        Ok(r)
    }
}

impl<T: Transport + ?Sized> Transport for Box<T> {
    fn send(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
        (**self).send(req)
    }
    fn send_limited(
        &self,
        req: &HttpRequest,
        limits: Limits,
    ) -> Result<HttpResponse, TransportError> {
        (**self).send_limited(req, limits)
    }
}

/// Default connect timeout.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// Default total timeout per request.
pub const TOTAL_TIMEOUT: Duration = Duration::from_secs(30);

/// The kill switch: when this variable is `1`, the real transport refuses every request whose
/// host is not loopback. `appraiser/.cargo/config.toml` sets it for every cargo-driven run
/// (tests, `cargo run`, CI); authorised live runs start the built binary directly.
pub const NO_NETWORK_ENV: &str = "APPRAISER_NO_NETWORK";

/// Whether the kill switch is on.
pub fn network_disabled() -> bool {
    std::env::var(NO_NETWORK_ENV).is_ok_and(|v| v == "1")
}

/// Whether a URL's host is loopback (`127.0.0.1`, `localhost`, `::1`); anything unparsable is not.
pub fn is_loopback_url(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else {
        return false;
    };
    match u.host_str() {
        Some(h) if h.eq_ignore_ascii_case("localhost") => true,
        Some(h) => h
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback()),
        None => false,
    }
}

/// The real transport.
pub struct ReqwestTransport {
    client: reqwest::blocking::Client,
}

impl ReqwestTransport {
    pub fn new(connect: Duration, total: Duration) -> Result<ReqwestTransport, TransportError> {
        let client = reqwest::blocking::Client::builder()
            .connect_timeout(connect)
            .timeout(total)
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|e| TransportError::Other(e.to_string()))?;
        Ok(ReqwestTransport { client })
    }

    pub fn with_defaults() -> Result<ReqwestTransport, TransportError> {
        ReqwestTransport::new(CONNECT_TIMEOUT, TOTAL_TIMEOUT)
    }
}

impl ReqwestTransport {
    fn send_with(
        &self,
        req: &HttpRequest,
        limits: Option<Limits>,
    ) -> Result<HttpResponse, TransportError> {
        // the kill switch is checked before anything touches the network
        if network_disabled() && !is_loopback_url(&req.url) {
            return Err(TransportError::NetworkDisabled(req.url.clone()));
        }
        let mut rb = match req.method {
            Method::Get => self.client.get(&req.url),
            Method::Post => self.client.post(&req.url),
        };
        for (k, v) in &req.headers {
            rb = rb.header(k.as_str(), v.as_str());
        }
        if let Some(b) = &req.body {
            rb = rb.body(b.clone());
        }
        if let Some(l) = limits {
            rb = rb.timeout(l.timeout);
        }
        let resp = rb.send().map_err(map_err)?;
        let status = resp.status().as_u16();
        let headers = resp
            .headers()
            .iter()
            .map(|(k, v)| (k.as_str().to_string(), v.to_str().unwrap_or("").to_string()))
            .collect();
        let body = match limits {
            None => resp.text().map_err(map_err)?,
            Some(l) => {
                use std::io::Read;
                // UP1: read at most one byte past the cap, so a longer body is refused while
                // it streams, never held whole
                let mut bytes = Vec::new();
                resp.take(l.max_body as u64 + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| {
                        if e.kind() == std::io::ErrorKind::TimedOut {
                            TransportError::Timeout
                        } else {
                            TransportError::Other(e.to_string())
                        }
                    })?;
                if bytes.len() > l.max_body {
                    return Err(body_too_large(l.max_body));
                }
                String::from_utf8_lossy(&bytes).into_owned()
            }
        };
        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }
}

impl Transport for ReqwestTransport {
    fn send(&self, req: &HttpRequest) -> Result<HttpResponse, TransportError> {
        self.send_with(req, None)
    }
    fn send_limited(
        &self,
        req: &HttpRequest,
        limits: Limits,
    ) -> Result<HttpResponse, TransportError> {
        self.send_with(req, Some(limits))
    }
}

fn map_err(e: reqwest::Error) -> TransportError {
    if e.is_timeout() {
        TransportError::Timeout
    } else if e.is_connect() {
        TransportError::Connect(e.to_string())
    } else {
        TransportError::Other(e.to_string())
    }
}
