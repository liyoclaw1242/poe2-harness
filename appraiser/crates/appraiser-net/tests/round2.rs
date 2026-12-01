//! Loop round 2, section (m), in the client: TD1–TD7 (tolerant decoding, the mutation test),
//! SC5 (not an invalid request), LG2 (a typed league's path), LG4 (unknown league).

use appraiser_net::decode::*;
use appraiser_net::limiter::RateLimiter;
use appraiser_net::mock::{MockResponse, MockServer};
use appraiser_net::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

fn http_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/http")
}

fn client(m: &MockServer) -> TradeClient<RateLimiter> {
    let t =
        Box::new(ReqwestTransport::new(Duration::from_secs(5), Duration::from_secs(10)).unwrap());
    TradeClient::new(
        &m.url(),
        t,
        Arc::new(FakeClock::new(1_764_547_200_000)),
        RateLimiter::new(1),
    )
    .unwrap()
}

fn is_site_changed<T: std::fmt::Debug>(r: &Result<T, ApiError>) -> bool {
    matches!(r, Err(ApiError::SiteChanged { .. }))
}

#[test]
fn td1_the_required_fields_table_names_only_the_four_required_reads() {
    let req: Vec<(&str, Vec<&str>)> = REQUIRED_FIELDS
        .iter()
        .map(|(k, v)| (*k, v.to_vec()))
        .collect();
    for (k, v) in &req {
        match *k {
            "search" => assert_eq!(v, &vec!["id"]),
            "fetch" => assert_eq!(v, &vec!["result (a list)"]),
            "leagues" => assert_eq!(v, &vec!["result (a list)", "result[].id"]),
            k if k.starts_with("data ") => assert_eq!(v, &vec!["result (a list of groups)"]),
            _ => assert!(v.is_empty(), "{k}: nothing else is required"),
        }
    }
    assert_eq!(req.len(), 9);
}

#[test]
fn td2_numeric_strings_number_ids_extra_fields_and_bad_entries() {
    let s = decode_search(
        r#"{"id":12345,"result":["a",7,null,{"x":1},"b"],"total":"42","new":{"deep":[1]}}"#,
    )
    .unwrap();
    assert_eq!(s.id, "12345", "an id sent as a number is text");
    assert_eq!(s.result, vec!["a", "7", "b"]);
    assert_eq!(s.total, 42, "a numeric string total");
    assert_eq!(s.skipped, 2, "null and the object are skipped and counted");
    let (l, skipped) = decode_fetch(
        r#"{"result":[
            {"listing":{"price":{"amount":"3.5","currency":"divine"},"indexed":"x"},"extra":1},
            {"listing":{"price":{"amount":{"odd":1},"currency":"exalted"}}},
            "not an object",
            {"listing":{"price":"gone"}},
            null
        ],"future":true}"#,
    )
    .unwrap();
    assert_eq!(l.len(), 3);
    assert_eq!(l[0].amount, Some(3.5), "a numeric string price");
    assert_eq!(l[1].amount, None, "an unreadable price counts as unpriced");
    assert_eq!(l[2].currency, None);
    assert_eq!(
        skipped, 1,
        "the string entry; a null (a delisted item) is skipped quietly"
    );
    let (leagues, skipped) =
        decode_leagues(r#"{"result":[{"id":"A"},{"id":7},{"text":"no id"},3]}"#).unwrap();
    assert_eq!(
        leagues.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(),
        vec!["A", "7"]
    );
    assert_eq!(skipped, 2);
}

#[test]
fn td4_a_missing_required_field_is_site_changed_with_a_key_skeleton() {
    let r = decode_search(r#"{"result":["a"],"total":1}"#);
    match &r {
        Err(ApiError::SiteChanged {
            what,
            field,
            skeleton,
        }) => {
            assert_eq!(what, "search");
            assert_eq!(field, "id");
            assert!(
                skeleton.contains("result") && skeleton.contains("total"),
                "{skeleton}"
            );
            assert!(!skeleton.contains("\"a\""), "names only: {skeleton}");
        }
        other => panic!("{other:?}"),
    }
    assert!(is_site_changed(&decode_fetch(r#"{"items":[]}"#)));
    assert!(
        is_site_changed(&decode_fetch(r#"{"result":{"a":1}}"#)),
        "result must be a list"
    );
    assert!(is_site_changed(&decode_leagues(r#"{"leagues":[]}"#)));
    // the data lists: production's reader (UL5 rejects what it cannot count)
    assert!(appraiser_data::refresh::usable_count("stats", r#"{"groups":[]}"#).is_err());
    assert!(is_site_changed(&decode_search("not json at all")));
    // optional-only responses never fail on shape
    assert!(decode_exchange(r#"{"surprise":1}"#).is_ok());
    assert!(decode_ninja_items(r#"{"surprise":1}"#).is_ok());
    assert!(decode_ninja_exchange(r#"{"surprise":1}"#).is_ok());
}

#[test]
fn td2_review_nits_missing_result_with_a_total_and_an_empty_id() {
    match decode_search(r#"{"id":"Q","total":5}"#) {
        Err(ApiError::SiteChanged { field, .. }) => assert_eq!(field, "result"),
        other => panic!("{other:?}"),
    }
    assert!(
        decode_search(r#"{"id":"Q","total":0}"#).is_ok(),
        "no result and nothing found is fine"
    );
    match decode_search(r#"{"id":"","result":[],"total":0}"#) {
        Err(ApiError::SiteChanged { field, .. }) => assert_eq!(field, "id"),
        other => panic!("{other:?}"),
    }
    let (l, skipped) = decode_fetch(r#"{"result":[null,null,{"listing":{}}]}"#).unwrap();
    assert_eq!(
        (l.len(), skipped),
        (1, 0),
        "nulls are delisted items, not unreadable ones"
    );
}

#[test]
fn td7_data_entries_without_id_or_text_are_skipped_and_new_kinds_accepted() {
    let body = json!({"result": [
        {"id": "brand_new_group", "label": "New", "entries": [
            {"id": "explicit.stat_1", "text": "+# to Strength", "type": "brand_new_type", "option": {"options": [1]}},
            {"text": "no id"},
            {"id": "explicit.stat_2"},
            "junk"
        ]},
        {"id": "explicit", "entries": [{"id": "explicit.stat_3", "text": "+# to Life", "type": "explicit"}]}
    ]})
    .to_string();
    assert_eq!(
        appraiser_data::refresh::usable_count("stats", &body).unwrap(),
        2
    );
}

#[test]
fn td5_a_200_error_body_follows_the_4xx_rules_without_counting_invalid() {
    let m = MockServer::start(|_, n| {
        if n == 0 {
            MockResponse::json(
                200,
                r#"{"error":{"code":1,"message":"Query is too complex"}}"#,
            )
        } else {
            MockResponse::json(200, r#"{"error":{"code":2,"message":"Something else"}}"#)
        }
    });
    let mut c = client(&m);
    assert!(matches!(
        c.search("Standard", r#"{"a":1}"#),
        Err(ApiError::TooComplex { repeat: false, .. })
    ));
    assert!(matches!(
        c.search("Standard", r#"{"a":2}"#),
        Err(ApiError::BadRequest { status: 200, .. })
    ));
    assert!(
        c.invalid_times().is_empty(),
        "a 200 is not an invalid request"
    );
}

#[test]
fn sc5_site_changed_is_not_an_invalid_request() {
    let m = MockServer::start(|_, _| MockResponse::json(200, r#"{"unexpected":true}"#));
    let mut c = client(&m);
    for i in 0..4 {
        assert!(is_site_changed(
            &c.search("Standard", &format!(r#"{{"a":{i}}}"#))
        ));
    }
    assert!(c.invalid_times().is_empty());
    assert_eq!(m.requests().len(), 4, "no stop, no retry");
}

#[test]
fn lg2_a_typed_league_is_percent_encoded_in_the_path() {
    let m =
        MockServer::start(|_, _| MockResponse::json(200, r#"{"id":"Q","result":[],"total":0}"#));
    let mut c = client(&m);
    c.search("Dawn of the Hunt 標準", "{}").unwrap();
    let path = &m.requests()[0].path;
    assert_eq!(
        path,
        "/api/trade2/search/poe2/Dawn%20of%20the%20Hunt%20%E6%A8%99%E6%BA%96"
    );
}

#[test]
fn lg4_unknown_league_is_its_own_state_and_not_retried() {
    let m = MockServer::start(|_, _| {
        MockResponse::json(
            400,
            r#"{"error":{"code":2,"message":"Unknown league (synthetic)"}}"#,
        )
    });
    let mut c = client(&m);
    match c.search("Nope League", "{}") {
        Err(ApiError::UnknownLeague(l)) => assert_eq!(l, "Nope League"),
        other => panic!("{other:?}"),
    }
    assert_eq!(m.requests().len(), 1);
}

// ---------------------------------------------------------------- TD6

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

/// Every (container path) of a value: objects and arrays, the root included.
fn containers(v: &Value, path: Vec<String>, out: &mut Vec<Vec<String>>) {
    match v {
        Value::Object(m) => {
            out.push(path.clone());
            for (k, x) in m {
                let mut p = path.clone();
                p.push(k.clone());
                containers(x, p, out);
            }
        }
        Value::Array(a) => {
            out.push(path.clone());
            for (i, x) in a.iter().enumerate() {
                let mut p = path.clone();
                p.push(i.to_string());
                containers(x, p, out);
            }
        }
        _ => {}
    }
}

fn at<'a>(v: &'a mut Value, path: &[String]) -> &'a mut Value {
    let mut cur = v;
    for k in path {
        cur = match cur {
            Value::Object(m) => m.get_mut(k).unwrap(),
            Value::Array(a) => &mut a[k.parse::<usize>().unwrap()],
            _ => unreachable!(),
        };
    }
    cur
}

fn mutate(v: &mut Value, rng: &mut Rng) {
    let mut cs = Vec::new();
    containers(v, Vec::new(), &mut cs);
    if cs.is_empty() {
        // an earlier mutation replaced the whole body with a scalar
        *v = json!({"unknown": [v.clone()]});
        return;
    }
    let path = cs[rng.below(cs.len())].clone();
    let c = at(v, &path);
    let replacement = |rng: &mut Rng| match rng.below(5) {
        0 => Value::Null,
        1 => json!("12.5"),
        2 => json!(7),
        3 => json!([1, "x", null]),
        _ => json!({"unknown": {"deeper": [true]}}),
    };
    match c {
        Value::Object(m) if !m.is_empty() => {
            let keys: Vec<String> = m.keys().cloned().collect();
            let k = keys[rng.below(keys.len())].clone();
            match rng.below(4) {
                0 => {
                    m.remove(&k);
                }
                1 => {
                    m.insert(k, replacement(rng));
                }
                2 => {
                    let x = m.remove(&k).unwrap();
                    m.insert(format!("{k}_renamed"), x);
                }
                _ => {
                    m.insert(format!("unknown_{}", rng.next() % 1000), replacement(rng));
                }
            }
        }
        Value::Array(a) if !a.is_empty() => {
            let i = rng.below(a.len());
            match rng.below(3) {
                0 => {
                    a.remove(i);
                }
                1 => a[i] = replacement(rng),
                _ => a.push(replacement(rng)),
            }
        }
        other => *other = replacement(rng),
    }
}

type Decoder = fn(&str) -> Result<(), ApiError>;

/// UL5's outcome for a data list, as the mutation test counts it.
fn data_list(kind: &str, body: &str) -> Result<(), ApiError> {
    appraiser_data::refresh::usable_count(kind, body)
        .map(|_| ())
        .map_err(|e| ApiError::SiteChanged {
            what: format!("data {kind} (rejected by UL5)"),
            field: e,
            skeleton: String::new(),
        })
}

fn decoder_for(name: &str) -> Option<(&'static str, Decoder)> {
    let d: (&str, Decoder) = match name {
        n if n.starts_with("search_") => ("search", |b| decode_search(b).map(|_| ())),
        n if n.starts_with("fetch_") => ("fetch", |b| decode_fetch(b).map(|_| ())),
        n if n.starts_with("exchange_") => ("exchange", |b| decode_exchange(b).map(|_| ())),
        "leagues.json" => ("leagues", |b| decode_leagues(b).map(|_| ())),
        // production's reader of the data lists; an Err is UL5's rejection
        "data_stats.json" => ("data stats", |b| data_list("stats", b)),
        "data_items.json" => ("data items", |b| data_list("items", b)),
        "data_static.json" => ("data static", |b| data_list("static", b)),
        n if n.starts_with("ninja/items_") || n == "ninja/empty_lines.json" => {
            ("ninja items", |b| decode_ninja_items(b).map(|_| ()))
        }
        n if n.starts_with("ninja/exchange_") => {
            ("ninja exchange", |b| decode_ninja_exchange(b).map(|_| ()))
        }
        _ => return None,
    };
    Some(d)
}

#[test]
fn td6_two_thousand_mutations_per_fixture_never_panic() {
    let mut files: Vec<String> = Vec::new();
    for e in std::fs::read_dir(http_dir()).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            for f in std::fs::read_dir(&p).unwrap() {
                files.push(format!(
                    "ninja/{}",
                    f.unwrap().file_name().to_string_lossy()
                ));
            }
        } else {
            files.push(p.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    files.sort();
    let mut covered = 0;
    let mut report = Vec::new();
    for name in &files {
        let Some((what, decode)) = decoder_for(name) else {
            // error_400.json and challenge.html are not 200 bodies of a read
            assert!(
                name == "error_400.json" || name.ends_with(".html"),
                "no decoder for {name}"
            );
            continue;
        };
        covered += 1;
        let base: Value =
            serde_json::from_str(&std::fs::read_to_string(http_dir().join(name)).unwrap()).unwrap();
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ name.len() as u64);
        let (mut ok, mut changed) = (0, 0);
        for i in 0..2000 {
            let mut v = base.clone();
            for _ in 0..=rng.below(3) {
                mutate(&mut v, &mut rng);
            }
            let body = v.to_string();
            let r = std::panic::catch_unwind(|| decode(&body))
                .unwrap_or_else(|_| panic!("{name}: mutation {i} panicked: {body}"));
            match r {
                Ok(()) => ok += 1,
                Err(ApiError::SiteChanged { .. }) => changed += 1,
                Err(e) => panic!("{name} ({what}): mutation {i} gave {e:?}: {body}"),
            }
        }
        report.push(format!("{name}: {ok} ok, {changed} site changed"));
    }
    println!("TD6 counts:\n{}", report.join("\n"));
    assert!(covered >= 14, "{covered} fixtures");
}

#[test]
fn td2_poe_ninja_numbers_sent_as_numeric_strings_are_read() {
    let items = decode_ninja_items(
        r#"{"lines":[{"name":"Test Band","baseType":"Sapphire Ring","primaryValue":"12.5","listingCount":"7","sparkLine":{"totalChange":"-3.5"}}]}"#,
    )
    .unwrap();
    assert_eq!(items.len(), 1, "the line is not dropped");
    assert_eq!(items[0].price, 12.5);
    assert_eq!(items[0].count, Some(7));
    let ov = decode_ninja_exchange(
        r#"{"core":{"rates":{"exalted":"400"},"primary":"divine"},"lines":[{"id":"exalted","primaryValue":"0.0025","volumePrimaryValue":"60","maxVolumeRate":"400","sparkline":{"totalChange":"2.5","data":["0.1",0.2]}}]}"#,
    )
    .unwrap();
    assert_eq!(ov.rates.get("exalted"), Some(&400.0));
    assert_eq!(ov.lines.len(), 1, "the line is not dropped");
    assert_eq!(ov.lines[0].value, 0.0025);
    assert_eq!(ov.lines[0].volume, Some(60.0));
}

#[test]
fn td2_exchange_offers_with_numeric_strings_are_read() {
    let (_, offers) = decode_exchange(
        r#"{"id":"X","result":{"a1b2":{"listing":{"offers":[{"exchange":{"currency":"divine","amount":"1"},"item":{"currency":"exalted","amount":"390.5","stock":"1200"}}]}}}}"#,
    )
    .unwrap();
    assert_eq!(offers.len(), 1, "the offer is not dropped");
    assert_eq!(
        (offers[0].pay_amount, offers[0].get_amount, offers[0].stock),
        (1.0, 390.5, Some(1200.0))
    );
}
