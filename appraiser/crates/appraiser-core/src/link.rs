//! Browser links to the trade site (gates K1–K3).

/// The international trade site.
pub const TRADE_SITE: &str = "https://www.pathofexile.com";

/// Percent-encodes everything except the unreserved characters `A-Z a-z 0-9 - . _ ~`.
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Decodes `%XX` sequences. `None` on malformed input or invalid UTF-8.
pub fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The TW trade site (bare host, RL1).
pub const TW_SITE: &str = "https://pathofexile.tw";

/// Trade site of a realm.
pub fn site_for(realm: crate::query::Realm) -> &'static str {
    match realm {
        crate::query::Realm::Intl => TRADE_SITE,
        crate::query::Realm::Tw => TW_SITE,
    }
}

/// K1 on the realm's host.
pub fn query_link_realm(realm: crate::query::Realm, league: &str, compact_body: &str) -> String {
    format!(
        "{}/trade2/search/poe2/{}?q={}",
        site_for(realm),
        percent_encode(league),
        percent_encode(compact_body)
    )
}

/// K2 on the realm's host.
pub fn search_link_realm(realm: crate::query::Realm, league: &str, search_id: &str) -> String {
    format!(
        "{}/trade2/search/poe2/{}/{}",
        site_for(realm),
        percent_encode(league),
        percent_encode(search_id)
    )
}

/// BX4: `…/trade2/exchange/poe2/<league>?q=<encoded {"exchange":{…}}>`.
pub fn exchange_link(realm: crate::query::Realm, league: &str, exchange_q: &str) -> String {
    format!(
        "{}/trade2/exchange/poe2/{}?q={}",
        site_for(realm),
        percent_encode(league),
        percent_encode(exchange_q)
    )
}

/// `…/trade2/search/poe2/<league>?q=<compact request JSON>`.
pub fn query_link(league: &str, compact_body: &str) -> String {
    format!(
        "{TRADE_SITE}/trade2/search/poe2/{}?q={}",
        percent_encode(league),
        percent_encode(compact_body)
    )
}

/// `…/trade2/search/poe2/<league>/<search id>`.
pub fn search_link(league: &str, search_id: &str) -> String {
    format!(
        "{TRADE_SITE}/trade2/search/poe2/{}/{}",
        percent_encode(league),
        percent_encode(search_id)
    )
}
