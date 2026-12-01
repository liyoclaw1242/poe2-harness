//! Loop round 1 in the panel model: V1–V3 (the central walk), RR2–RR3, LT1–LT4, PC2–PC3, SA1–SA2.

use appraiser_core::item::parse;
use appraiser_core::query::{build_query, Mechanism, ModSelection, QueryOptions, Realm};
use appraiser_data::testpack;
use appraiser_shell::model::*;
use serde_json::Value;
use std::path::Path;

fn fixture(rel: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/items")
            .join(format!("{rel}.txt")),
    )
    .unwrap()
}

fn session_with(rel: &str, opts: QueryOptions) -> Option<PanelSession> {
    let pack = if rel.starts_with("zh/") {
        testpack::mini_pack_zh()
    } else {
        testpack::mini_pack()
    };
    let text = fixture(rel);
    let item = parse(&text, &pack).ok()?;
    let tiers = appraiser_core::tiers::infer_tiers(&item, &pack);
    PanelSession::new(text, item, tiers, opts, "Test League".into()).ok()
}

fn session(rel: &str) -> PanelSession {
    session_with(
        rel,
        QueryOptions {
            pseudo: true,
            ..Default::default()
        },
    )
    .unwrap()
}

const FIXTURES: [&str; 15] = [
    "rare_ring",
    "rare_body_armour",
    "rare_weapon",
    "magic_wand",
    "normal_base",
    "unique_amulet",
    "unique_unidentified",
    "rare_desecrated",
    "jewel",
    "currency_stack",
    "gem",
    "waystone",
    "advanced_rare",
    "advanced_unique",
    "crlf_and_note",
];

const ZH_FIXTURES: [&str; 8] = [
    "zh/rare_ring",
    "zh/rare_body_armour",
    "zh/rare_weapon",
    "zh/magic_wand",
    "zh/unique_amulet",
    "zh/unique_unidentified",
    "zh/currency_stack",
    "zh/advanced_rare",
];

fn leaves(v: &Value, path: &str, out: &mut Vec<(String, Value)>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                leaves(x, &format!("{path}.{k}"), out);
            }
        }
        Value::Array(a) => {
            for (i, x) in a.iter().enumerate() {
                leaves(x, &format!("{path}.{i}"), out);
            }
        }
        _ => out.push((path.trim_start_matches('.').to_string(), v.clone())),
    }
}

/// V2: every request leaf has the view-model field that states it. Returns the first leaf that
/// has none.
fn unstated(m: &PanelModel, body: &Value) -> Option<String> {
    let so = &m.search_options;
    let mut all = Vec::new();
    leaves(body, "", &mut all);
    let f = |v: &Value| v.as_f64();
    for (path, v) in &all {
        let p: Vec<&str> = path.split('.').collect();
        let st = v.as_str();
        let ok = match p.as_slice() {
            // the listing order, not a filter: the result block is lowest-first (hand-off)
            ["sort", "price"] => true,
            ["query", "status", "option"] => st == Some(so.status.as_str()),
            ["query", "name"] => st == so.name.as_deref(),
            ["query", "type"] => st == so.base_type.as_deref(),
            ["query", "filters", "type_filters", "filters", "category", "option"] => {
                st == so.category.as_deref()
            }
            ["query", "filters", "type_filters", "filters", "rarity", "option"] => {
                st == so.rarity.as_deref()
            }
            ["query", "filters", "type_filters", "filters", "ilvl", "min"] => so
                .ilvl
                .as_ref()
                .is_some_and(|i| i.min.map(f64::from) == f(v)),
            ["query", "filters", "misc_filters", "filters", "gem_level", "min"] => {
                so.gem_level == f(v)
            }
            ["query", "filters", "misc_filters", "filters", "corrupted", "option"] => {
                so.corrupted.map(|c| if c { "true" } else { "false" }) == st
            }
            ["query", "filters", "map_filters", "filters", "map_tier", "min"] => {
                so.map_tier.is_some_and(|(a, _)| a == f(v))
            }
            ["query", "filters", "map_filters", "filters", "map_tier", "max"] => {
                so.map_tier.is_some_and(|(_, b)| b == f(v))
            }
            ["query", "filters", "equipment_filters", "filters", prop, k @ ("min" | "max")] => so
                .properties
                .iter()
                .any(|(n, a, b)| n == prop && (if *k == "min" { *a } else { *b }) == f(v)),
            ["query", "filters", "trade_filters", "filters", "price", "option"] => {
                so.item_search && st == Some(so.price_currency.as_str())
            }
            ["query", "stats", g, "type"] => {
                let gi: usize = g.parse().unwrap();
                match st {
                    Some("and") => true,
                    Some("count") => {
                        let ids: Vec<String> = body["query"]["stats"][gi]["filters"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|x| x["id"].as_str().unwrap().to_string())
                            .collect();
                        so.count_groups.iter().any(|(g, _, _)| *g == ids)
                    }
                    _ => false,
                }
            }
            ["query", "stats", g, "value", "min"] => {
                let gi: usize = g.parse().unwrap();
                body["query"]["stats"][gi]["type"] == "count" && f(v) == Some(1.0)
            }
            ["query", "stats", g, "filters", i, rest @ ..] => {
                let gi: usize = g.parse().unwrap();
                let fi: usize = i.parse().unwrap();
                let filter = &body["query"]["stats"][gi]["filters"][fi];
                let id = filter["id"].as_str().unwrap_or("");
                let count = body["query"]["stats"][gi]["type"] == "count";
                if count {
                    so.count_groups.iter().any(|(ids, a, b)| {
                        ids.iter().any(|x| x == id)
                            && match rest {
                                ["id"] => true,
                                ["value", "min"] => *a == f(v),
                                ["value", "max"] => *b == f(v),
                                _ => false,
                            }
                    })
                } else {
                    let row = m
                        .rows
                        .iter()
                        .find(|r| r.checked && r.stat_id.as_deref() == Some(id))
                        .map(|r| (r.min, r.max));
                    let pseudo = m.pseudo.iter().find(|p| p.id == id).map(|p| (p.min, p.max));
                    match (row.or(pseudo), rest) {
                        (Some(_), ["id"]) => true,
                        (Some((a, _)), ["value", "min"]) => a == f(v),
                        (Some((_, b)), ["value", "max"]) => b == f(v),
                        _ => false,
                    }
                }
            }
            _ => false,
        };
        if !ok {
            return Some(format!("{path} = {v}"));
        }
    }
    None
}

fn option_variants() -> Vec<(String, QueryOptions)> {
    let base = QueryOptions {
        pseudo: true,
        ..Default::default()
    };
    let mut v = vec![("defaults".to_string(), base.clone())];
    for s in appraiser_core::query::STATUS_OPTIONS {
        v.push((
            format!("status {s}"),
            QueryOptions {
                status: s.into(),
                ..base.clone()
            },
        ));
    }
    for r in appraiser_core::query::RARITY_CHOICES {
        v.push((
            format!("rarity {r}"),
            QueryOptions {
                rarity: r.into(),
                ..base.clone()
            },
        ));
    }
    for c in appraiser_core::query::PRICE_CURRENCIES {
        v.push((
            format!("currency {c}"),
            QueryOptions {
                price_currency: c.into(),
                ..base.clone()
            },
        ));
    }
    v.push((
        "ilvl off".into(),
        QueryOptions {
            normal_ilvl: false,
            ..base.clone()
        },
    ));
    v.push((
        "no pseudo".into(),
        QueryOptions {
            pseudo: false,
            ..base.clone()
        },
    ));
    v.push((
        "mods all, mechanism any, ilvl, corrupted, props".into(),
        QueryOptions {
            mods: ModSelection::All,
            mechanisms: vec![(None, Mechanism::Any)],
            ilvl_min: Some(70),
            corrupted: Some(false),
            props: vec!["pdps".into(), "aps".into(), "ar".into()],
            ..base.clone()
        },
    ));
    v
}

#[test]
fn v2_every_request_leaf_has_a_visible_view_field() {
    let mut checked = 0;
    for (label, opts) in option_variants() {
        for rel in FIXTURES {
            let Some(s) = session_with(rel, opts.clone()) else {
                continue;
            };
            if let Some(leaf) = unstated(s.model(), s.body_json()) {
                panic!("{rel} ({label}): request leaf {leaf} has no view field");
            }
            checked += 1;
        }
        for rel in ZH_FIXTURES {
            let o = QueryOptions {
                realm: Realm::Tw,
                ..opts.clone()
            };
            let Some(s) = session_with(rel, o) else {
                continue;
            };
            if let Some(leaf) = unstated(s.model(), s.body_json()) {
                panic!("{rel} on tw ({label}): request leaf {leaf} has no view field");
            }
            checked += 1;
        }
    }
    assert!(checked > 300, "{checked} sessions walked");
    // and after each panel action
    let actions = [
        PanelAction::SelectAll,
        PanelAction::ClearAll,
        PanelAction::Toggle(1),
        PanelAction::SetBound {
            index: 1,
            min: Some(3.0),
            max: Some(9.0),
        },
        PanelAction::SetStatus("available".into()),
        PanelAction::SetRarity("rare".into()),
        PanelAction::SetPriceCurrency("divine".into()),
        PanelAction::SetIlvlFilter(false),
    ];
    for rel in FIXTURES {
        let mut s = session(rel);
        for a in &actions {
            s.apply(a);
            if let Some(leaf) = unstated(s.model(), s.body_json()) {
                panic!("{rel} after {a:?}: request leaf {leaf} has no view field");
            }
        }
    }
}

#[test]
fn v2_the_walk_fails_on_an_unstated_leaf() {
    // the walk itself: a hidden constraint in the request is caught
    let s = session("rare_ring");
    assert_eq!(unstated(s.model(), s.body_json()), None);
    for (path, value) in [
        (
            "misc_filters",
            serde_json::json!({ "filters": { "quality": { "min": 20 } } }),
        ),
        (
            "map_filters",
            serde_json::json!({ "filters": { "map_tier": { "mid": 3 } } }),
        ),
        (
            "trade_filters",
            serde_json::json!({ "filters": { "price": { "option": "chaos" } } }),
        ),
    ] {
        let mut hidden = s.body_json().clone();
        hidden["query"]["filters"][path] = value;
        let leaf = unstated(s.model(), &hidden).expect("the hidden leaf is caught");
        assert!(leaf.contains(path), "{leaf}");
    }
    let mut status = s.body_json().clone();
    status["query"]["status"]["option"] = "online".into();
    assert!(unstated(s.model(), &status).unwrap().contains("status"));
}

#[test]
fn rr3_as_copied_stays_the_copied_rarity_after_a_choice() {
    let mut s = session("magic_wand");
    s.apply(&PanelAction::SetRarity("rare".into()));
    let so = &s.model().search_options;
    assert_eq!(so.rarity.as_deref(), Some("rare"));
    assert_eq!(so.copied_rarity.as_deref(), Some("magic"));
    assert_eq!(
        session("normal_base")
            .model()
            .search_options
            .copied_rarity
            .as_deref(),
        Some("normal")
    );
    assert_eq!(
        session("rare_ring")
            .model()
            .search_options
            .copied_rarity
            .as_deref(),
        Some("nonunique")
    );
}

#[test]
fn lt3_result_status_is_the_type_of_the_result_shown() {
    let mut s = session("rare_ring");
    s.apply(&PanelAction::Search);
    s.set_result_total(3);
    assert_eq!(s.model().result_status.as_deref(), Some("securable"));
    // another type is pressed, the search fails (no result arrives), a row is toggled
    s.apply(&PanelAction::SetStatus("online".into()));
    s.apply(&PanelAction::Search);
    s.apply(&PanelAction::Toggle(1));
    assert_eq!(s.model().result_status.as_deref(), Some("securable"));
    // the same after a failed wider search
    s.apply(&PanelAction::SearchAs("available".into()));
    s.apply(&PanelAction::Toggle(1));
    assert_eq!(s.model().result_status.as_deref(), Some("securable"));
    s.set_result_total(1);
    assert_eq!(s.model().result_status.as_deref(), Some("available"));
}

#[test]
fn cl1_the_copied_note_clears_on_a_selection_change() {
    let mut s = session("rare_ring");
    s.set_link_copied();
    assert!(s.model().link_copied);
    s.apply(&PanelAction::Toggle(1));
    assert!(!s.model().link_copied);
    s.set_link_copied();
    assert!(s.model().link_copied, "shown again on each copy");
}

#[test]
fn v1_the_search_options_block_states_the_current_check() {
    let m = session("magic_wand").model().clone();
    let so = &m.search_options;
    assert_eq!(so.status, "securable");
    assert!(so.item_search);
    assert_eq!(so.rarity_choice.as_deref(), Some("as-copied"));
    assert_eq!(so.rarity.as_deref(), Some("magic"));
    assert_eq!(so.category.as_deref(), Some("weapon.wand"));
    assert_eq!(so.price_currency, "any");
    // (n) IL1, deliberate update: every equipment check now has an item-level row, off for a
    // magic item
    assert_eq!(
        so.ilvl,
        Some(IlvlView {
            min: None,
            item_level: Some(24),
            toggle: true
        })
    );
    let n = session("normal_base").model().search_options.clone();
    assert_eq!(n.base_type.as_deref(), Some("Iron Greaves"));
    assert_eq!(
        n.ilvl,
        Some(IlvlView {
            min: Some(15),
            item_level: Some(15),
            toggle: true
        })
    );
    // a unique: no rarity control
    let u = session("unique_amulet").model().search_options.clone();
    assert_eq!(u.rarity_choice, None);
    assert!(u.name.is_some());
    let w = session("waystone").model().search_options.clone();
    assert!(w.map_tier.is_some());
    let g = session("gem").model().search_options.clone();
    assert!(g.gem_level.is_some());
}

#[test]
fn v3_identical_builds_are_byte_identical_and_one_control_moves_only_its_leaves() {
    for rel in FIXTURES {
        let a = session(rel).body();
        let b = session(rel).body();
        assert_eq!(a, b, "{rel}");
    }
    let leafset = |s: &PanelSession| {
        let mut v = Vec::new();
        leaves(s.body_json(), "", &mut v);
        v
    };
    let diff = |a: &[(String, Value)], b: &[(String, Value)]| -> Vec<String> {
        let mut d: Vec<String> = a
            .iter()
            .filter(|x| !b.contains(x))
            .chain(b.iter().filter(|x| !a.contains(x)))
            .map(|(p, _)| p.clone())
            .collect();
        d.sort();
        d.dedup();
        d
    };
    let cases: Vec<(&str, PanelAction, &str)> = vec![
        (
            "magic_wand",
            PanelAction::SetStatus("available".into()),
            "query.status.option",
        ),
        (
            "magic_wand",
            PanelAction::SetRarity("rare".into()),
            "query.filters.type_filters.filters.rarity.option",
        ),
        (
            "magic_wand",
            PanelAction::SetPriceCurrency("chaos".into()),
            "query.filters.trade_filters.filters.price.option",
        ),
        (
            "normal_base",
            PanelAction::SetIlvlFilter(false),
            "query.filters.type_filters.filters.ilvl.min",
        ),
    ];
    for (rel, action, only) in cases {
        let mut s = session(rel);
        let before = leafset(&s);
        s.apply(&action);
        let after = leafset(&s);
        assert_eq!(
            diff(&before, &after),
            vec![only.to_string()],
            "{rel} {action:?}"
        );
    }
}

#[test]
fn rr3_the_rarity_choice_is_per_check_and_never_remembered() {
    let mut s = session("magic_wand");
    assert_eq!(
        s.apply(&PanelAction::SetRarity("nonunique".into())),
        PanelEffect::Nothing
    );
    assert_eq!(
        s.model().search_options.rarity.as_deref(),
        Some("nonunique")
    );
    assert_eq!(
        s.model().search_options.rarity_choice.as_deref(),
        Some("nonunique")
    );
    // a later item starts from what it is
    let next = session("magic_wand");
    assert_eq!(next.model().search_options.rarity.as_deref(), Some("magic"));
    // invalid values change nothing
    let before = s.body();
    s.apply(&PanelAction::SetRarity("white".into()));
    s.apply(&PanelAction::SetStatus("everyone".into()));
    s.apply(&PanelAction::SetPriceCurrency("mirror".into()));
    assert_eq!(s.body(), before);
}

#[test]
fn lt1_lt3_listing_type_per_check_and_the_result_names_it() {
    let mut s = session("rare_ring");
    s.apply(&PanelAction::SetStatus("online".into()));
    assert_eq!(s.model().search_options.status, "online");
    assert!(s.body().contains(r#""status":{"option":"online"}"#));
    match s.apply(&PanelAction::Search) {
        PanelEffect::Search { body, .. } => assert!(body.contains("\"online\"")),
        e => panic!("{e:?}"),
    }
    assert_eq!(s.searched_status(), Some("online"));
    s.set_result_total(3);
    assert_eq!(s.model().result_status.as_deref(), Some("online"));
    assert!(!s.model().offer_available);
}

#[test]
fn lt2_an_empty_instant_buyout_result_offers_one_wider_search() {
    let mut s = session("rare_ring");
    assert!(matches!(
        s.apply(&PanelAction::Search),
        PanelEffect::Search { .. }
    ));
    s.set_result_total(0);
    assert!(s.model().offer_available);
    assert_eq!(s.model().result_status.as_deref(), Some("securable"));
    match s.apply(&PanelAction::SearchAs("available".into())) {
        PanelEffect::Search { body, .. } => {
            assert!(body.contains(r#""status":{"option":"available"}"#))
        }
        e => panic!("{e:?}"),
    }
    assert!(
        !s.model().offer_available,
        "the offer is used up by the press"
    );
    assert_eq!(s.model().search_options.status, "available");
    // an empty result under another type offers nothing
    s.set_result_total(0);
    assert!(!s.model().offer_available);
}

#[test]
fn lt4_pc3_no_listing_type_or_currency_control_on_an_exchange_check() {
    let mut s = session_with(
        "currency_stack",
        QueryOptions {
            price_currency: "divine".into(),
            ..Default::default()
        },
    )
    .unwrap();
    s.set_exchange(Some(ExchangeView {
        want: "exalted".into(),
        have: "divine".into(),
        status: "any".into(),
    }));
    assert_eq!(
        s.model()
            .search_options
            .exchange
            .as_ref()
            .map(|e| e.want.as_str()),
        Some("exalted")
    );
    let so = &s.model().search_options;
    assert!(!so.item_search);
    assert!(
        s.body_json()["query"]["filters"]
            .get("trade_filters")
            .is_none(),
        "the currency filter does not apply to an exchange check, so it is not sent"
    );
    let before = s.body();
    s.apply(&PanelAction::SetPriceCurrency("chaos".into()));
    s.apply(&PanelAction::SetStatus("online".into()));
    assert_eq!(s.body(), before);
}

#[test]
fn pc2_the_currency_shown_is_the_one_sent() {
    let mut s = session_with(
        "rare_ring",
        QueryOptions {
            price_currency: "exalted_divine".into(),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(s.model().search_options.price_currency, "exalted_divine");
    s.apply(&PanelAction::SetPriceCurrency("any".into()));
    assert_eq!(s.model().search_options.price_currency, "any");
    assert!(s.body_json()["query"]["filters"]
        .get("trade_filters")
        .is_none());
}

#[test]
fn sa1_sa2_select_all_and_clear_all_equal_the_cli_bodies() {
    let pack = testpack::mini_pack();
    for rel in FIXTURES {
        let Some(mut s) = session_with(
            rel,
            QueryOptions {
                pseudo: true,
                ..Default::default()
            },
        ) else {
            continue;
        };
        let item = parse(&fixture(rel), &pack).unwrap();
        let cli = |mods: ModSelection| {
            build_query(
                &item,
                &QueryOptions {
                    pseudo: true,
                    mods,
                    ..Default::default()
                },
            )
            .unwrap()
            .body
        };
        assert_eq!(s.apply(&PanelAction::SelectAll), PanelEffect::Nothing);
        assert_eq!(s.body_json(), &cli(ModSelection::All), "{rel}: all");
        assert!(s
            .model()
            .rows
            .iter()
            .all(|r| r.checked == r.stat_id.is_some() || !r.checked));
        assert_eq!(s.apply(&PanelAction::ClearAll), PanelEffect::Nothing);
        assert_eq!(s.body_json(), &cli(ModSelection::None), "{rel}: none");
        assert!(s.model().rows.iter().all(|r| !r.checked));
        // a toggle after "none" adds exactly that modifier (one that "all" ticked)
        s.apply(&PanelAction::SelectAll);
        let ticked = s.model().rows.iter().find(|r| r.checked).map(|r| r.index);
        s.apply(&PanelAction::ClearAll);
        if let Some(i) = ticked {
            s.apply(&PanelAction::Toggle(i));
            let on: Vec<usize> = s
                .model()
                .rows
                .iter()
                .filter(|r| r.checked)
                .map(|r| r.index)
                .collect();
            assert_eq!(on, vec![i], "{rel}");
        }
    }
}

#[test]
fn qc3_the_too_complex_state_keeps_the_filters() {
    let mut s = session("rare_ring");
    let before = s.body();
    s.set_error(Some(ErrorState::TooComplex {
        message: "Query is too complex".into(),
        repeat: false,
        link: s.model().trade_link.clone(),
    }));
    assert_eq!(s.body(), before, "nothing is unticked for the user");
    assert!(s.model().rows.iter().any(|r| r.checked));
    assert!(!s.model().trade_link.is_empty());
}

#[test]
fn pc1_a_bad_hand_edited_value_falls_back_with_a_note() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("round1-settings-fallback");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("settings.json"),
        r#"{"price_currency":"mirror","status":"everyone","tolerance":12}"#,
    )
    .unwrap();
    let l = appraiser_shell::settings::load(&dir);
    assert_eq!(l.settings.price_currency, "any");
    assert_eq!(l.settings.status, "securable");
    assert_eq!(l.settings.tolerance, 12, "the rest is kept");
    let keys: Vec<&str> = l.messages.iter().map(|m| m.key.as_str()).collect();
    assert_eq!(
        keys.iter()
            .filter(|k| **k == "warn.setting_fallback")
            .count(),
        2,
        "{keys:?}"
    );
}
