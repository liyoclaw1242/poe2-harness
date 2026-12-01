//! The network kill switch: set for every cargo-driven run by appraiser/.cargo/config.toml, and
//! the real transport refuses the real sites under it without opening a socket.
use appraiser_net::transport::{
    is_loopback_url, network_disabled, HttpRequest, Method, ReqwestTransport, Transport,
    TransportError, NO_NETWORK_ENV,
};

fn get(url: &str) -> HttpRequest {
    HttpRequest {
        method: Method::Get,
        url: url.into(),
        headers: vec![],
        body: None,
    }
}

#[test]
fn the_kill_switch_is_on_in_tests() {
    assert_eq!(
        std::env::var(NO_NETWORK_ENV).as_deref(),
        Ok("1"),
        "set by .cargo/config.toml"
    );
    assert!(network_disabled());
}

#[test]
fn the_real_transport_refuses_the_real_sites_at_once() {
    let t = ReqwestTransport::with_defaults().unwrap();
    for url in [
        "https://www.pathofexile.com/api/trade2/leagues",
        "https://pathofexile.tw/api/trade2/leagues",
        "https://poe.ninja/poe2/api/economy/exchange/current/overview?league=Standard&type=Currency",
        "http://127.0.0.1.example.com/",
        "not a url",
    ] {
        let start = std::time::Instant::now();
        match t.send(&get(url)) {
            Err(TransportError::NetworkDisabled(u)) => assert_eq!(u, url),
            other => panic!("{url}: {other:?}"),
        }
        assert!(start.elapsed().as_millis() < 100, "{url}: refused before any connection");
    }
}

#[test]
fn loopback_is_told_apart() {
    for u in [
        "http://127.0.0.1:9/x",
        "http://localhost:80/",
        "http://[::1]:5/",
    ] {
        assert!(is_loopback_url(u), "{u}");
    }
    for u in [
        "https://www.pathofexile.com/",
        "https://poe.ninja/",
        "http://10.0.0.1/",
        "x",
    ] {
        assert!(!is_loopback_url(u), "{u}");
    }
}

#[test]
fn net1_the_cargo_config_forces_the_switch() {
    let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.cargo/config.toml");
    let s = std::fs::read_to_string(&p).unwrap();
    let line = s
        .lines()
        .find(|l| l.trim_start().starts_with("APPRAISER_NO_NETWORK"))
        .expect("the variable is set in .cargo/config.toml");
    assert!(s.contains("[env]"), "{s}");
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    assert_eq!(
        compact, r#"APPRAISER_NO_NETWORK={value="1",force=true}"#,
        "forced, so a shell value cannot override it"
    );
}
