//! Loop round 4 (section (o)) in the app: C1 (index-only tags), XR1/XR4 (one row, no request,
//! only the expanded detail in the view), KD3 (the canary through the production path), IX.

#[path = "f1/mod.rs"]
mod f1_views;
#[path = "r3/mod.rs"]
mod r3_views;
#[path = "r4/mod.rs"]
mod r4_views;

use appraiser_app::bridge;
use f1_views::*;
use r4_views::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[test]
fn c1_expand_and_collapse_take_an_index_only() {
    assert_eq!(bridge::COMMANDS.len(), 11);
    let m = market(fetch_fixture(), false);
    let a = searched("r4-c1", "en", &m);
    for ok in [
        json!({"action": "expand_listing", "index": 0}),
        json!({"action": "expand_listing", "index": 3}),
        json!({"action": "collapse_listing"}),
    ] {
        assert!(bridge::parse_action(&a, ok.clone()).is_ok(), "{ok}");
    }
    for bad in [
        json!({"action": "expand_listing", "index": 4}),
        json!({"action": "expand_listing", "index": -1}),
        json!({"action": "expand_listing", "index": "1"}),
        json!({"action": "expand_listing"}),
        json!({"action": "expand_listing", "index": 0, "text": "x"}),
        json!({"action": "collapse_listing", "index": 0}),
    ] {
        assert!(bridge::parse_action(&a, bad.clone()).is_err(), "{bad}");
    }
}

#[test]
fn xr1_xr4_one_row_at_a_time_no_request_and_only_the_expanded_detail() {
    let m = market(fetch_fixture(), false);
    let mut a = searched("r4-xr1", "en", &m);
    let sent = m.requests().len();
    bridge::act(&mut a, json!({"action": "expand_listing", "index": 1})).unwrap();
    let v = bridge::get_view(&a);
    assert_eq!(v["detail"]["index"], 1, "{v}");
    assert!(
        !v.to_string().contains("Glinting"),
        "the affix name is not kept"
    );
    assert!(
        !v.to_string().contains("Synthetic Loop 1"),
        "XR4: only the expanded listing's detail"
    );
    bridge::act(&mut a, json!({"action": "expand_listing", "index": 0})).unwrap();
    assert_eq!(
        bridge::get_view(&a)["detail"]["index"],
        0,
        "one row at a time"
    );
    bridge::act(&mut a, json!({"action": "collapse_listing"})).unwrap();
    assert!(bridge::get_view(&a)["detail"].is_null());
    assert_eq!(
        m.requests().len(),
        sent,
        "no request for expanding or collapsing"
    );
    // a new search, and a new item, collapse it
    bridge::act(&mut a, json!({"action": "expand_listing", "index": 0})).unwrap();
    bridge::act(&mut a, json!({"action": "set_status", "status": "online"})).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    assert!(
        bridge::get_view(&a)["detail"].is_null(),
        "a new search collapses"
    );
    bridge::act(&mut a, json!({"action": "expand_listing", "index": 0})).unwrap();
    a.open_text(RARE).unwrap();
    assert!(
        bridge::get_view(&a)["detail"].is_null(),
        "a new item drops the detail"
    );
    assert!(
        bridge::parse_action(&a, json!({"action": "expand_listing", "index": 0})).is_err(),
        "nothing to expand"
    );
}

fn files_under(d: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            files_under(&p, out);
        } else {
            out.push(p);
        }
    }
}

#[test]
fn kd3_no_canary_reaches_the_view_report_log_or_disk() {
    for lang in LANGS {
        let (mut a, views) = canary_views(lang);
        let mut seen = String::new();
        for v in &views {
            seen.push_str(&v.to_string());
        }
        assert!(
            views.iter().filter(|v| v["detail"].is_object()).count() >= 3,
            "listings expanded"
        );
        bridge::act(&mut a, json!({"action": "report"})).unwrap();
        seen.push_str(&a.opened_urls().join("\n"));
        seen.push_str(&a.log_lines(None, "").join("\n"));
        let root = Path::new(env!("CARGO_TARGET_TMPDIR"));
        for d in [
            format!("f1-r4-canary-{lang}-{lang}-cache"),
            format!("f1-r4-canary-{lang}-{lang}-settings"),
        ] {
            let mut fs = Vec::new();
            files_under(&root.join(d), &mut fs);
            for f in fs {
                seen.push_str(&String::from_utf8_lossy(
                    &std::fs::read(&f).unwrap_or_default(),
                ));
            }
        }
        assert!(
            !seen.contains("CANARY"),
            "{lang}: a canary reached the view, Report, the log or disk"
        );
    }
}

#[test]
fn ix_an_inexact_result_is_noted() {
    let m = market(fetch_fixture(), true);
    let a = searched("r4-ix", "en", &m);
    let v: Value = bridge::get_view(&a);
    assert!(
        v["notes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n.as_str().unwrap().contains("inexact")),
        "{v}"
    );
    let m = market(fetch_fixture(), false);
    let a = searched("r4-ix2", "en", &m);
    assert!(!bridge::get_view(&a)["notes"]
        .to_string()
        .contains("inexact"));
}

#[test]
fn ix_the_note_survives_a_cache_hit() {
    let m = market(fetch_fixture(), true);
    let mut a = searched("r4-ixc", "en", &m);
    let sent = m.requests().len();
    // the same check again within the cache window: no request, and still the note
    a.open_text(RARE).unwrap();
    bridge::act(&mut a, json!({"action": "toggle", "index": 2})).unwrap();
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    settle(&mut a);
    assert_eq!(m.requests().len(), sent, "served from the cache");
    assert!(bridge::get_view(&a)["notes"]
        .to_string()
        .contains("inexact"));
}

#[test]
fn t2_flows_build() {
    for lang in LANGS {
        assert_eq!(shown(lang).len(), 4);
    }
}

#[test]
fn t6_zh_detail_labels_are_the_tw_sites_own() {
    // CI checks the tables against the recorded labels; with APPRAISER_TW_DATA pointing at the TW
    // `data/` responses (pathofexile.tw_stats.json, pathofexile.tw_filters.json) each entry is read.
    let zh = r3_views::table("zh-TW");
    let checks: &[(&str, &str, &[&str], &str)] = &[
        (
            "隨機屬性",
            "pathofexile.tw_stats.json",
            &["result", "1", "label"],
            "xr.kind.explicit",
        ),
        (
            "固性屬性",
            "pathofexile.tw_stats.json",
            &["result", "2", "label"],
            "xr.kind.implicit",
        ),
        (
            "破裂",
            "pathofexile.tw_stats.json",
            &["result", "3", "label"],
            "xr.kind.fractured",
        ),
        (
            "已工藝",
            "pathofexile.tw_stats.json",
            &["result", "4", "label"],
            "xr.kind.crafted",
        ),
        (
            "附魔",
            "pathofexile.tw_stats.json",
            &["result", "5", "label"],
            "xr.kind.enchant",
        ),
        (
            "增幅",
            "pathofexile.tw_stats.json",
            &["result", "6", "label"],
            "xr.kind.rune",
        ),
        (
            "褻瀆",
            "pathofexile.tw_stats.json",
            &["result", "7", "label"],
            "xr.kind.desecrated",
        ),
        (
            "物品等級",
            "pathofexile.tw_filters.json",
            &["result", "1", "filters", "2", "text"],
            "xr.item_level",
        ),
        (
            "已汙染",
            "pathofexile.tw_filters.json",
            &["result", "5", "filters", "6", "text"],
            "xr.corrupted",
        ),
        (
            "已複製",
            "pathofexile.tw_filters.json",
            &["result", "5", "filters", "14", "text"],
            "xr.mirrored",
        ),
    ];
    for (term, _, _, key) in checks {
        assert!(zh[*key].contains(term), "{key}: {} lacks {term}", zh[*key]);
    }
    let Some(dir) = std::env::var_os("APPRAISER_TW_DATA") else {
        println!("T6: APPRAISER_TW_DATA not set; table labels checked, cached entries not read");
        return;
    };
    for (term, file, path, _) in checks {
        let v: Value =
            serde_json::from_str(&std::fs::read_to_string(Path::new(&dir).join(file)).unwrap())
                .unwrap();
        let mut cur = &v;
        for p in *path {
            cur = match p.parse::<usize>() {
                Ok(i) => &cur[i],
                Err(_) => &cur[*p],
            };
        }
        assert_eq!(cur.as_str(), Some(*term), "{file} {}", path.join("."));
        println!("T6: {term} = {file} {}", path.join("."));
    }
}
