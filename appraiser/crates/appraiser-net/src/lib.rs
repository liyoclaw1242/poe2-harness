//! Network side of the appraiser: a pure rate limiter with an injected clock, an HTTP transport
//! with no cookie store and no redirects, and the anonymous trade2 client.

pub mod client;
pub mod clock;
pub mod decode;
pub mod limiter;
#[cfg(feature = "mock")]
pub mod mock;
pub mod transport;
pub mod update;

pub use client::{ApiError, League, SearchResult, TradeClient, WaitInfo, INTL_BASE, INTL_HOST};
pub use clock::{Clock, FakeClock, SystemClock};
pub use limiter::{Acquire, Gate, RateLimiter, Verdict};
pub use transport::{
    HttpRequest, HttpResponse, Limits, Method, ReqwestTransport, Transport, TransportError,
};

/// The User-Agent sent on every request. This is the only place the string is defined.
pub const USER_AGENT: &str = concat!("poe2-harness-appraiser/", env!("CARGO_PKG_VERSION"));

/// URL type used for base-URL checks.
pub use reqwest::Url;
