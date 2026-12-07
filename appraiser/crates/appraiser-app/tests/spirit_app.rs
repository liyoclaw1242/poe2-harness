//! The spirit (docs/research/2026-12-04-appraiser-spirit.md) in the app: SP1 (looks and
//! sentences total over the view), SP2 (template lint), SP3 (no new number), SP4 (window
//! definitions), SP6 (size reports and the click-through order), SP7 (Details and focus), SP8
//! (closing with the fake clock), SP10 (safety) and SP11 (settings in the app).

use appraiser_app::bridge;
use appraiser_app::compare::{BuildFacts, BuildState, Compare, CompareState, Group, SavedBuild};
use appraiser_app::i18n;
use appraiser_app::spirit::{
    self, spirit_ops, Facts, Look, ResizeAction, ResizeGuard, SpiritChange, WindowOp,
    RESIZE_QUIET_MS, RESIZE_REPLACE_LIMIT,
};
use appraiser_app::winspec::{spirit_def, window_defs_for, window_defs_with, WindowDef};
use appraiser_app::{AppConfig, AppState, WindowRequest};
use appraiser_core::msg::Msg;
use appraiser_core::pack::{Meta, SCHEMA_VERSION};
use appraiser_net::FakeClock;
use appraiser_shell::fake::FakePlatform;
use appraiser_shell::focus::{FocusEffect, FocusState};
use appraiser_shell::model::{ErrorState, PanelModel, PriceBlock, PriceKind, RateState};
use appraiser_shell::overlay::PanelMode;
use appraiser_shell::platform::{Modifiers, Point, Rect};
use appraiser_shell::settings::{self, Settings};
use appraiser_shell::spirit::Presenter;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

const LANGS: [&str; 2] = ["en", "zh-TW"];
const L: &str = "Test League";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}
fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}
fn tmp(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("spirit-app-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

// ---------------------------------------------------------------- views of every kind

fn model() -> PanelModel {
    PanelModel {
        header: "x".into(),
        realm: "intl".into(),
        name_line: "Doom Loop".into(),
        trade_link: "https://www.pathofexile.com/trade2/search/poe2/x".into(),
        ..PanelModel::default()
    }
}

fn every_error() -> Vec<ErrorState> {
    vec![
        ErrorState::NeedLeague,
        ErrorState::NeedZhData("appraiser data refresh --realm tw".into()),
        ErrorState::NoDataPack("appraiser data build".into()),
        ErrorState::NoDataPackRelease,
        ErrorState::PackSchema {
            found: 3,
            expected: 4,
            release: true,
        },
        ErrorState::PackSchema {
            found: 3,
            expected: 4,
            release: false,
        },
        ErrorState::Unsupported("something".into()),
        ErrorState::Challenge {
            message: "challenge".into(),
            link: "https://www.pathofexile.com/trade2".into(),
        },
        ErrorState::InvalidLimit("x".into()),
        ErrorState::Network("x".into()),
        ErrorState::TooComplex {
            message: "x".into(),
            repeat: false,
            link: "l".into(),
        },
        ErrorState::TooComplex {
            message: "x".into(),
            repeat: true,
            link: "l".into(),
        },
        ErrorState::SiteChanged {
            what: "search".into(),
            skeleton: "{}".into(),
            link: "l".into(),
        },
        ErrorState::UnknownLeague("Nope".into()),
        ErrorState::NeedsEnglishName("x".into()),
    ]
}

fn listings(lines: Vec<Msg>) -> PriceBlock {
    PriceBlock {
        kind: PriceKind::Listings,
        lines,
    }
}

fn currency_median() -> Msg {
    Msg::new("price.currency_median")
        .p("median", "4.5")
        .p("currency", "exalted")
        .p("count", 24)
        .p("lowest", "3")
}

fn build(weapon_set: &str) -> SavedBuild {
    SavedBuild {
        code: String::new(),
        gen: 1,
        state: BuildState::Ready(BuildFacts {
            class_name: "Witch".into(),
            ascendancy: Some("Lich".into()),
            level: Some(80),
            main: Some((2, "Essence Drain".into())),
            groups: vec![Group {
                index: 2,
                skill: "Essence Drain".into(),
                level: Some(20),
                value: 1.0,
                weapon_set: weapon_set.into(),
            }],
            use_second_weapon_set: false,
            pob_version: Some("0.13.0".into()),
        }),
        saved_ms: None,
        choice: None,
        choice_note: false,
    }
}

fn cmp(state: CompareState) -> Compare {
    Compare {
        id: 1,
        text: "t".into(),
        state,
        starting: false,
        submitted: true,
    }
}

fn ring_row(resists: Value) -> Value {
    json!({
        "slot": "Ring 1", "equipped": "Old Ring", "mult": 1.0825,
        "full_dps": {"ratio": 1.05}, "ehp": {"before": 1000, "after": 980},
        "life": {"before": 1000, "after": 880, "delta": -120}, "es": {"delta": 0},
        "resists": resists,
    })
}

fn done(slots: Value, skipped: Value) -> CompareState {
    CompareState::Done(json!({"parsed": true, "slots": slots, "skipped": skipped}))
}

/// One case SP1 names: (name, model, compare, busy).
type Case = (
    String,
    Option<PanelModel>,
    Option<(Compare, SavedBuild)>,
    bool,
);

fn cases() -> Vec<Case> {
    let mut v: Vec<Case> = vec![("no item".into(), None, None, false)];
    for e in every_error() {
        v.push((
            format!("error {e:?}"),
            Some(PanelModel {
                error: Some(e),
                ..model()
            }),
            None,
            false,
        ));
    }
    let with = |name: &str, f: &dyn Fn(&mut PanelModel)| {
        let mut m = model();
        f(&mut m);
        (name.to_string(), Some(m), None, false)
    };
    v.push(with("listings median", &|m| {
        m.prices = vec![listings(vec![
            Msg::new("price.fetched").p("fetched", 10).p("total", 24),
            currency_median(),
        ])]
    }));
    v.push(with("listings few", &|m| {
        m.prices = vec![listings(vec![Msg::new("price.currency_few")
            .p("currency", "divine")
            .p("count", 2)
            .p("lowest", "1.5")])]
    }));
    v.push(with("listings empty", &|m| {
        m.prices = vec![listings(vec![Msg::new("price.fetched")
            .p("fetched", 0)
            .p("total", 0)])]
    }));
    v.push(with("converted beside listings", &|m| {
        m.prices = vec![
            listings(vec![currency_median()]),
            PriceBlock {
                kind: PriceKind::Converted,
                lines: vec![Msg::new("price.converted_median")
                    .p("value", "4.5")
                    .k("unit", "unit.exalted")],
            },
        ]
    }));
    v.push(with("ninja", &|m| {
        m.prices = vec![PriceBlock {
            kind: PriceKind::Ninja,
            lines: vec![Msg::new("price.ninja_item_count")
                .p("price", "12.5")
                .p("primary", "divine")
                .p("count", 40)],
        }]
    }));
    v.push(with("ninja quote", &|m| {
        m.prices = vec![PriceBlock {
            kind: PriceKind::Ninja,
            lines: vec![Msg::new("price.ninja_quote")
                .p("name", "Chaos Orb")
                .p("rate", "0.05")
                .p("primary", "divine")],
        }]
    }));
    v.push(with("ninja none", &|m| {
        m.prices = vec![PriceBlock {
            kind: PriceKind::Ninja,
            lines: vec![Msg::new("price.ninja_none")],
        }]
    }));
    v.push(with("exchange", &|m| {
        m.prices = vec![PriceBlock {
            kind: PriceKind::Exchange,
            lines: vec![
                Msg::new("price.exchange")
                    .p("offers", 30)
                    .p("counted", 25)
                    .p("outliers", 5),
                Msg::new("price.exchange_median").p("median", "0.031"),
            ],
        }]
    }));
    v.push(with("exchange thin", &|m| {
        m.prices = vec![PriceBlock {
            kind: PriceKind::Exchange,
            lines: vec![
                Msg::new("price.exchange")
                    .p("offers", 2)
                    .p("counted", 2)
                    .p("outliers", 0),
                Msg::new("price.exchange_thin"),
            ],
        }]
    }));
    v.push(with("site changed", &|m| {
        m.prices = vec![listings(vec![
            Msg::new("price.site_changed").k("what", "what.fetch")
        ])]
    }));
    v.push(with("press search", &|m| m.press_search = true));
    v.push(with("offer wider", &|m| m.offer_available = true));
    v.push(with("rate waiting", &|m| {
        m.rate = RateState::Waiting {
            deadline_ms: 13_000,
        }
    }));
    v.push(with("rate blocked", &|m| {
        m.rate = RateState::Blocked { until_ms: 300_000 }
    }));
    v.push(with("opened", &|_| {}));
    let mut busy = model();
    busy.press_search = true;
    v.push(("searching".into(), Some(busy), None, true));
    // compare: rows, a resistance tie, no resistance change, a toggle, a skip line, the rest
    let rows = |name: &str, state: CompareState, ws: &str| {
        (
            name.to_string(),
            Some(PanelModel {
                press_search: true,
                ..model()
            }),
            Some((cmp(state), build(ws))),
            false,
        )
    };
    v.push(rows(
        "compare rows",
        done(
            json!([ring_row(json!([
                {"type": "Fire", "before": 75, "after": 69, "max_after": 75, "below_max": true},
                {"type": "Cold", "before": 70, "after": 72}
            ]))]),
            json!([]),
        ),
        "Set 1",
    ));
    v.push(rows(
        "compare resist tie",
        done(
            json!([ring_row(json!([
                {"type": "Lightning", "before": 70, "after": 75},
                {"type": "Cold", "before": 75, "after": 70}
            ]))]),
            json!([]),
        ),
        "Set 2",
    ));
    v.push(rows(
        "compare no resist",
        done(
            json!([ring_row(
                json!([{"type": "Fire", "before": 75, "after": 75}])
            )]),
            json!([]),
        ),
        "Both",
    ));
    v.push(rows(
        "compare toggle",
        done(
            json!([{"slot": "Flask 1", "kind": "toggle", "mult": 1.0, "life": {"delta": 0}, "ehp": {"before": 1, "after": 1}}]),
            json!([]),
        ),
        "Set 1",
    ));
    v.push(rows(
        "compare skip",
        done(
            json!([]),
            json!([{"slot": "Ring 1", "reason": "no valid slot"}]),
        ),
        "Set 1",
    ));
    v.push(rows("compare nothing", done(json!([]), json!([])), "Set 1"));
    v.push(rows(
        "compare calculating",
        CompareState::Calculating,
        "Set 1",
    ));
    v.push(rows("compare failed", CompareState::Failed, "Set 1"));
    v.push(rows("compare zh", CompareState::ZhTw, "Set 1"));
    v.push(rows(
        "compare unparsed",
        CompareState::Done(json!({"parsed": false})),
        "Set 1",
    ));
    let mut newer = build("Set 1");
    newer.state = BuildState::Newer(Some("0.99.0".into()));
    v.push((
        "pob too new".into(),
        Some(model()),
        Some((cmp(CompareState::Build), newer)),
        false,
    ));
    let mut failed = build("Set 1");
    failed.state = BuildState::Failed;
    v.push((
        "build failed".into(),
        Some(model()),
        Some((cmp(CompareState::Build), failed)),
        false,
    ));
    v
}

fn facts<'a>(
    m: Option<&'a PanelModel>,
    c: Option<&'a (Compare, SavedBuild)>,
    busy: bool,
) -> Facts<'a> {
    Facts {
        panel: m,
        compare: c.map(|(c, b)| (c, b)),
        busy,
        now_ms: 1000,
        hotkey: "Ctrl+F2".into(),
    }
}

// ---------------------------------------------------------------- SP1, SP2, SP3

#[test]
fn sp1_looks_and_sentences_are_total_and_fill_every_slot() {
    let mut seen_keys = std::collections::BTreeSet::new();
    for (name, m, c, busy) in cases() {
        for lang in LANGS {
            let f = facts(m.as_ref(), c.as_ref(), busy);
            let (look, line) = spirit::decide(lang, &f);
            assert_eq!(spirit::spirit_state(lang, &f), look);
            assert_eq!(spirit::spirit_line(lang, &f), line);
            assert!(line.key.starts_with("spirit.line."), "{name}: {}", line.key);
            for l in LANGS {
                assert!(
                    i18n::table(l).contains_key(&line.key),
                    "{name}: {} missing in {l}",
                    line.key
                );
                assert!(
                    i18n::render(l, &line).is_ok(),
                    "{name} {l}: {:?}",
                    i18n::render(l, &line)
                );
            }
            let text = i18n::render(lang, &line).unwrap();
            assert!(
                !text.contains('{') && !text.contains('}'),
                "{name} {lang}: {text}"
            );
            seen_keys.insert(line.key.clone());
            // the spec's looks
            let want = match name.as_str() {
                n if n.starts_with("error") => Look::Attention,
                "rate blocked" | "offer wider" | "listings empty" | "ninja none"
                | "exchange thin" | "site changed" | "compare failed" | "compare unparsed"
                | "pob too new" | "build failed" => Look::Attention,
                "rate waiting" | "searching" | "compare calculating" => Look::Busy,
                _ => Look::Idle,
            };
            assert_eq!(look, want, "{name} {lang}");
        }
    }
    // every spirit sentence key of the tables is reachable from some view
    let table: Vec<&String> = i18n::table("en")
        .keys()
        .filter(|k| k.starts_with("spirit.line."))
        // the reward list's sentences come from the reward list, not the item view; their own
        // totality test is reward_app.rs rp4_every_reward_sentence_is_reachable
        .filter(|k| !k.starts_with("spirit.line.reward."))
        // likewise the holdings list's (holdings_app.rs hp6_holdings_sentences_…)
        .filter(|k| !k.starts_with("spirit.line.holdings."))
        .collect();
    for k in table {
        assert!(seen_keys.contains(k), "{k} is never chosen");
    }
}

#[test]
fn sp1_specific_choices() {
    let all = cases();
    let get = |name: &str, lang: &str| {
        let (_, m, c, busy) = all.iter().find(|x| x.0 == name).unwrap();
        let line = spirit::spirit_line(lang, &facts(m.as_ref(), c.as_ref(), *busy));
        (line.key.clone(), i18n::render(lang, &line).unwrap())
    };
    assert_eq!(
        get("listings median", "en").1,
        "Doom Loop: lowest 3 exalted, median 4.5 exalted, from 24 listings."
    );
    assert_eq!(
        get("listings few", "en").0,
        "spirit.line.price.listings_lowest"
    );
    assert_eq!(get("ninja", "en").1, "Doom Loop: 12.5 divine on poe.ninja.");
    assert_eq!(
        get("ninja quote", "en").1,
        "Doom Loop: 0.05 divine on poe.ninja."
    );
    assert_eq!(
        get("exchange", "en").1,
        "Doom Loop: median 0.031 on the currency exchange, from 25 offers."
    );
    assert_eq!(
        get("no item", "en").1,
        "At your service. Hover an item and press Ctrl+F2 to look up its price."
    );
    assert_eq!(get("rate waiting", "en").0, "spirit.line.busy.wait");
    assert!(
        get("rate waiting", "en").1.contains(" 12 s"),
        "{}",
        get("rate waiting", "en").1
    );
    assert_eq!(
        get("compare calculating", "en").0,
        "spirit.line.busy.engine"
    );
    // the summary: the largest resistance change (Fire −6 over Cold +2), weapon set 1
    let (k, t) = get("compare rows", "en");
    assert_eq!(k, "spirit.line.compare.summary");
    assert!(
        t.contains("weapon set 1") && t.contains("Fire resistance 69%") && t.contains("Life -120"),
        "{t}"
    );
    assert!(t.contains("Essence Drain ×1.08"), "{t}");
    // a tie of 5 between Lightning and Cold goes to Cold
    let t = get("compare resist tie", "en").1;
    assert!(
        t.contains("Cold resistance 70%") && !t.contains("Lightning"),
        "{t}"
    );
    assert!(t.contains("weapon set 2"), "{t}");
    assert_eq!(
        get("compare no resist", "en").0,
        "spirit.line.compare.summary_nores"
    );
    assert_eq!(get("compare toggle", "en").0, "spirit.line.compare.toggle");
    assert_eq!(get("compare skip", "en").0, "spirit.line.compare.skipped");
    assert_eq!(
        get("compare nothing", "en").0,
        "spirit.line.compare.skipped"
    );
    assert_eq!(
        get("pob too new", "zh-TW").1,
        "您的組建來自較新的 Path of Building（PoB 0.99.0），比較已略過。"
    );
    // the error frame carries today's err.* message in the same language
    let (k, t) = get("error Network(\"x\")", "zh-TW");
    assert_eq!(k, "spirit.line.error");
    assert!(t.ends_with(&i18n::key("zh-TW", "err.network")), "{t}");
    // a price outranks the compare; the compare outranks "press Search"
    assert_eq!(get("compare rows", "en").0, "spirit.line.compare.summary");
    assert_eq!(
        get("press search", "en").0,
        "spirit.line.price.press_search"
    );
    assert_eq!(get("searching", "en").0, "spirit.line.busy.search");
}

/// The test-held list of S-D.
const EN_FORBIDDEN: [&str; 14] = [
    "worth",
    "deal",
    "cheap",
    "expensive",
    "should",
    "recommend",
    "good",
    "bad",
    "junk",
    "upgrade",
    "i think",
    "i feel",
    "i believe",
    "maybe",
];
const ZH_FORBIDDEN: [&str; 15] = [
    "划算",
    "值得",
    "便宜",
    "太貴",
    "建議",
    "推薦",
    "很好",
    "不錯",
    "爛",
    "垃圾",
    "升級",
    "我覺得",
    "我想",
    "我認為",
    "也許",
];

fn whole_word(text: &str, word: &str) -> bool {
    let t = text.to_lowercase();
    let mut from = 0;
    while let Some(i) = t[from..].find(word) {
        let s = from + i;
        let e = s + word.len();
        let before = t[..s]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let after = t[e..].chars().next().is_none_or(|c| !c.is_alphanumeric());
        if before && after {
            return true;
        }
        from = e;
    }
    false
}

#[test]
fn sp2_no_verdict_or_thinking_words_and_zh_is_translated() {
    assert!(whole_word("That is Good.", "good") && !whole_word("goods", "good"));
    let en = i18n::table("en");
    let zh = i18n::table("zh-TW");
    let keys: Vec<&String> = en.keys().filter(|k| k.starts_with("spirit.")).collect();
    assert!(keys.len() >= 25, "{}", keys.len());
    for k in keys {
        let e = &en[k];
        let z = zh.get(k).unwrap_or_else(|| panic!("{k} missing in zh-TW"));
        for w in EN_FORBIDDEN {
            assert!(!whole_word(e, w), "{k}: '{w}' in {e}");
        }
        for w in ZH_FORBIDDEN {
            assert!(!z.contains(w), "{k}: '{w}' in {z}");
        }
        // every zh-TW value carries CJK text
        let cjk = z.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
        assert!(cjk, "{k}: untranslated {z}");
    }
}

/// Number tokens of a text, with thousands separators removed.
fn numbers(s: &str) -> Vec<String> {
    let s = s.replace(',', "");
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() || (c == '.' && !cur.is_empty()) {
            cur.push(c);
        } else if !cur.is_empty() {
            out.push(cur.trim_end_matches('.').to_string());
            cur.clear();
        }
    }
    if !cur.is_empty() {
        out.push(cur.trim_end_matches('.').to_string());
    }
    out
}

/// The rendered panel text a sentence is drawn from: the price block it names, the rate line,
/// the error, the compare's first row with its header, the skip lines.
fn source_texts(key: &str, panel: &Value, m: &PanelModel) -> Vec<String> {
    let strs = |v: &Value| -> Vec<String> {
        v.as_array()
            .into_iter()
            .flatten()
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect()
    };
    let block = |kind: &str| -> Vec<String> {
        panel["prices"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|b| b["kind"] == kind)
            .flat_map(|b| strs(&b["lines"]))
            .collect()
    };
    let one = |v: &Value| v.as_str().map(|s| vec![s.to_string()]).unwrap_or_default();
    match key {
        k if k.starts_with("spirit.line.price.listings") => block("listings"),
        "spirit.line.price.exchange" => block("exchange"),
        "spirit.line.price.single" => block("ninja"),
        "spirit.line.busy.wait" | "spirit.line.blocked" => one(&panel["rate"]),
        "spirit.line.error" => one(&panel["error"]),
        k if k.starts_with("spirit.line.compare.") => {
            let c = &panel["compare"];
            let mut v = one(&c["header"]);
            if let Some(r) = c["rows"].as_array().and_then(|r| r.first()) {
                v.extend(one(&r["slot"]));
                v.extend(strs(&r["lines"]));
            }
            v.extend(strs(&c["skipped"]));
            v.extend(one(&c["line"]));
            v
        }
        // the rest carry the item's name, or a compare or build line, and nothing else
        _ => {
            let mut v = vec![m.name_line.clone()];
            v.extend(one(&panel["compare"]["line"]));
            v.extend(one(&panel["compare"]["build"]));
            v
        }
    }
}

#[test]
fn sp3_every_number_said_is_a_number_of_the_panel_line_it_comes_from() {
    let mut checked = 0;
    for (name, m, c, busy) in cases() {
        let Some(m) = m.as_ref() else { continue };
        for lang in LANGS {
            let line = spirit::spirit_line(lang, &facts(Some(m), c.as_ref(), busy));
            let said = i18n::render(lang, &line).unwrap();
            let mut panel = bridge::view_json(Some(m), &[], 1000, lang);
            if let Some((c, b)) = c.as_ref() {
                panel["compare"] = appraiser_app::compare::view_json(lang, c, b);
            }
            let source: Vec<String> = source_texts(&line.key, &panel, m)
                .iter()
                .flat_map(|t| numbers(t))
                .collect();
            for n in numbers(&said) {
                assert!(
                    source.contains(&n),
                    "{name} {lang}: {n} in \"{said}\" is not in its panel line {source:?}"
                );
                checked += 1;
            }
        }
    }
    assert!(checked >= 30, "{checked} numbers checked");
}

// ---------------------------------------------------------------- SP4

fn frozen(mode: PanelMode) -> Vec<WindowDef> {
    let ordinary = |label, url, title, width, height| WindowDef {
        label,
        url,
        title,
        width,
        height,
        decorations: true,
        always_on_top: false,
        skip_taskbar: false,
        visible: false,
        focused: false,
        focusable: true,
        lazy: true,
        transparent: false,
        resizable: true,
    };
    let panel = match mode {
        PanelMode::Overlay => WindowDef {
            label: "panel",
            url: "panel.html",
            title: "appraiser",
            width: 420.0,
            height: 560.0,
            decorations: false,
            always_on_top: true,
            skip_taskbar: true,
            visible: false,
            focused: false,
            focusable: false,
            lazy: false,
            transparent: false,
            resizable: true,
        },
        PanelMode::Window => WindowDef {
            lazy: false,
            ..ordinary("panel", "panel.html", "appraiser", 440.0, 600.0)
        },
    };
    vec![
        panel,
        ordinary(
            "paste",
            "paste.html",
            "appraiser: paste an item",
            520.0,
            460.0,
        ),
        ordinary(
            "settings",
            "settings.html",
            "appraiser: settings",
            640.0,
            720.0,
        ),
        ordinary("log", "log.html", "appraiser: log", 720.0, 560.0),
        WindowDef {
            label: "menu",
            url: "menu.html",
            title: "appraiser: menu",
            width: 280.0,
            height: 300.0,
            decorations: false,
            always_on_top: true,
            skip_taskbar: true,
            visible: false,
            focused: false,
            focusable: true,
            lazy: false,
            transparent: false,
            resizable: true,
        },
    ]
}

#[test]
fn sp4_the_spirit_takes_the_panels_place_only_where_it_presents() {
    let s = window_defs_with(PanelMode::Overlay, Presenter::Spirit);
    let labels: Vec<&str> = s.iter().map(|d| d.label).collect();
    assert_eq!(
        labels,
        ["spirit", "paste", "settings", "log", "menu"],
        "no panel"
    );
    let sp = &s[0];
    assert_eq!(sp, &spirit_def());
    assert!(sp.transparent && !sp.decorations && sp.always_on_top && sp.skip_taskbar);
    assert!(!sp.focused && !sp.focusable && !sp.visible && !sp.lazy);
    assert_eq!(sp.url, "spirit.html");
    assert!(crate_dir().join("ui").join(sp.url).is_file());
    for mode in [PanelMode::Overlay, PanelMode::Window] {
        assert_eq!(window_defs_for(mode), frozen(mode), "{mode:?} unchanged");
        assert_eq!(window_defs_with(mode, Presenter::Panel), frozen(mode));
        assert!(window_defs_for(mode).iter().all(|d| !d.transparent));
    }
    // the binary builds from this choice and makes the window transparent off macOS only
    let main = read(&crate_dir().join("src/main.rs"));
    assert!(main.contains("window_defs_with(mode, presenter)"));
    assert!(main
        .contains("#[cfg(not(target_os = \"macos\"))]\n    let b = b.transparent(d.transparent);"));
    let conf = read(&crate_dir().join("tauri.conf.json"));
    assert!(!conf.contains("macOSPrivateApi"), "no private API");
    let manifest = read(&crate_dir().join("Cargo.toml"));
    assert!(
        !manifest.contains("macos-private-api"),
        "no new Tauri feature"
    );
}

// ---------------------------------------------------------------- the app with a fake clock

fn data_dir() -> PathBuf {
    static D: OnceLock<PathBuf> = OnceLock::new();
    D.get_or_init(|| {
        let d = tmp("pack");
        appraiser_data::write_pack_full(
            &d,
            &appraiser_data::testpack::stats(),
            &appraiser_data::testpack::mods(),
            &appraiser_data::testpack::bases(),
            &[],
            &Meta {
                schema_version: SCHEMA_VERSION,
                pob_commit: "0".repeat(40),
                generated_at: "x".into(),
            },
        )
        .unwrap();
        d
    })
    .clone()
}

fn app_with(
    name: &str,
    platform: FakePlatform,
    edit: impl Fn(&mut Settings),
) -> (AppState, FakeClock) {
    let settings_dir = tmp(&format!("{name}-settings"));
    let mut s = Settings {
        ui_language: "en".into(),
        ..Settings::default()
    };
    s.leagues.insert("intl".into(), L.into());
    edit(&mut s);
    settings::save(&settings_dir, &s).unwrap();
    let clock = FakeClock::new(1_000_000);
    let a = AppState::new(
        AppConfig {
            settings_dir,
            cache_dir: Some(tmp(&format!("{name}-cache"))),
            data_dir: Some(data_dir()),
            transport: Arc::new(|| Err("no network in this test".into())),
            clock: Arc::new(clock.clone()),
            trade_base: None,
            ninja_base: None,
            release: Default::default(),
            engine: None,
        },
        Box::new(platform),
    );
    (a, clock)
}

fn spirit_platform() -> FakePlatform {
    let mut p = FakePlatform::with_game(appraiser_app::SELF_TEST_ITEM);
    p.spirit = true;
    p
}

fn tick_for(a: &mut AppState, clock: &FakeClock, ms: u64) {
    let mut t = 0;
    while t < ms {
        clock.advance(50);
        t += 50;
        a.tick();
    }
}

#[test]
fn sp5_the_app_shows_the_spirit_with_the_game_and_places_it() {
    let (mut a, clock) = app_with("visible", spirit_platform(), |_| {});
    assert_eq!(a.presenter(), Presenter::Spirit);
    let f = a.spirit_frame().unwrap();
    assert!(!f.visible, "hidden before the first foreground check");
    tick_for(&mut a, &clock, 300);
    let f = a.spirit_frame().unwrap();
    assert!(f.visible, "PoE2 is in front");
    // shaped to the spirit alone: no bubble part, the spirit's box is the whole window
    assert_eq!(f.region.bubble, None);
    assert_eq!((f.region.spirit.left, f.region.spirit.top), (0, 0), "{f:?}");
    assert_eq!(f.region.spirit.width(), f.rect.width());
    let work = Rect::new(0, 0, 1920, 1080);
    assert_eq!(f.rect.right, work.right - 16, "right edge, middle");
    // a capture opens the bubble at the spirit, growing left
    a.hotkey_pressed();
    let open = a.spirit_frame().unwrap();
    assert!(open.rect.width() > f.rect.width());
    assert_eq!(open.rect.right, f.rect.right);
    let v = bridge::get_view(&a);
    assert_eq!(v["spirit"]["open"], true);
    assert_eq!(v["spirit"]["anchor"], "rm");
    assert_eq!(v["spirit"]["motion"], "calm");
    assert!(
        v["spirit"]["line"]
            .as_str()
            .unwrap()
            .contains("Self Test Loop"),
        "{v}"
    );
    // the panel presenter has no spirit at all
    let (b, _) = app_with(
        "panel",
        FakePlatform::with_game(appraiser_app::SELF_TEST_ITEM),
        |_| {},
    );
    assert_eq!(b.presenter(), Presenter::Panel);
    assert!(b.spirit_frame().is_none());
    assert!(bridge::get_view(&b).get("spirit").is_none());
    // window mode keeps the panel even on a spirit-capable platform
    let (w, _) = app_with("window", spirit_platform(), |s| {
        s.panel_mode = "window".into()
    });
    assert_eq!(w.presenter(), Presenter::Panel);
}

#[test]
fn sp6_size_reports_through_act_and_the_click_through_order() {
    let (mut a, _clock) = app_with("size", spirit_platform(), |_| {});
    a.hotkey_pressed();
    let before = a.spirit_frame().unwrap().rect;
    for bad in [
        json!({"action": "spirit_size", "w": 420, "h": 5000, "scale": 1}),
        json!({"action": "spirit_size", "w": 420, "h": 100, "scale": 0}),
        json!({"action": "spirit_size", "w": 420, "h": 100}),
        json!({"action": "spirit_size", "w": "420", "h": 100, "scale": 1}),
        json!({"action": "spirit_size", "w": 420, "h": 100, "scale": 1, "url": "x"}),
    ] {
        assert!(bridge::act(&mut a, bad.clone()).is_err(), "{bad}");
    }
    assert_eq!(a.spirit_frame().unwrap().rect, before, "nothing changed");
    bridge::act(
        &mut a,
        json!({"action": "spirit_size", "w": 420, "h": 100, "scale": 1}),
    )
    .unwrap();
    let after = a.spirit_frame().unwrap().rect;
    assert_eq!(
        after.height(),
        150,
        "the spirit is taller than a 100 px bubble"
    );
    bridge::act(
        &mut a,
        json!({"action": "spirit_size", "w": 420, "h": 300, "scale": 1}),
    )
    .unwrap();
    assert_eq!(a.spirit_frame().unwrap().rect.height(), 300);
    // the panel presenter refuses it
    let (mut b, _) = app_with(
        "size-panel",
        FakePlatform::with_game(appraiser_app::SELF_TEST_ITEM),
        |_| {},
    );
    b.hotkey_pressed();
    assert!(bridge::act(
        &mut b,
        json!({"action": "spirit_size", "w": 420, "h": 100, "scale": 1})
    )
    .is_err());
    // the window's shape (2026-12-04 audit): spirit and bubble, relative to the window, inside
    // it, apart by the gap; the shape is one op
    let f = a.spirit_frame().unwrap();
    let b = f.region.bubble.expect("a bubble part while open");
    let sp = f.region.spirit;
    for part in [sp, b] {
        assert!(part.left >= 0 && part.top >= 0, "{f:?}");
        assert!(
            part.right <= f.rect.width() && part.bottom <= f.rect.height(),
            "{f:?}"
        );
    }
    assert_eq!(
        b.right + 8,
        sp.left,
        "the bubble left of the spirit, 8 px apart"
    );
    assert_eq!(f.region.radius, 12);
    let place = SpiritChange::Place {
        rect: Some(f.rect),
        region: f.region,
    };
    assert_eq!(
        spirit_ops(place),
        [WindowOp::Place {
            rect: Some(f.rect),
            region: f.region
        }],
        "the place and the shape in one op"
    );
}

#[test]
fn sp7_details_and_focus_target_the_presenting_window() {
    let (mut a, _clock) = app_with("details", spirit_platform(), |_| {});
    assert_eq!(a.presenting_label(), "spirit");
    assert!(
        bridge::act(&mut a, json!({"action": "spirit_details", "open": true})).is_err(),
        "no bubble"
    );
    a.hotkey_pressed();
    let collapsed = a.spirit_frame().unwrap().rect;
    let v = bridge::act(&mut a, json!({"action": "spirit_details", "open": true})).unwrap();
    assert_eq!(v["spirit"]["expanded"], true);
    let expanded = a.spirit_frame().unwrap().rect;
    assert_eq!(expanded.height(), 560, "the panel's height rule");
    assert_eq!(
        expanded.right, collapsed.right,
        "grows left from the spirit"
    );
    // the panel's actions work on the bubble
    let v = bridge::act(
        &mut a,
        json!({"action": "set_display_currency", "currency": "chaos"}),
    )
    .unwrap();
    assert_eq!(v["open"], true);
    assert_eq!(v["display_currency"], "chaos");
    // dragging is not in this round
    assert!(bridge::act(&mut a, json!({"action": "drag_to", "x": 1, "y": 2})).is_err());
    // the focus toggle asks to focus the presenting window
    a.focus_toggle();
    assert!(a
        .take_window_requests()
        .contains(&WindowRequest::FocusPanel));
    let main = read(&crate_dir().join("src/main.rs"));
    assert!(main.contains("app.get_webview_window(presenting)"));
    assert!(
        main.matches("app.get_webview_window(presenting)").count() >= 2,
        "focus and restore"
    );
    let (b, _) = app_with("details-panel", FakePlatform::default(), |_| {});
    assert_eq!(b.presenting_label(), "panel");
}

#[test]
fn sp8_closing_linger_close_escape_replaced_and_locked() {
    // linger: Ctrl up, cursor outside (the fake cursor sits at 400,300), 6 s
    let (mut a, clock) = app_with("linger", spirit_platform(), |_| {});
    tick_for(&mut a, &clock, 300);
    a.hotkey_pressed();
    assert!(a.panel_open());
    tick_for(&mut a, &clock, 5_900);
    assert!(a.panel_open(), "not yet");
    tick_for(&mut a, &clock, 400);
    assert!(!a.panel_open(), "closed after 6 s");
    assert!(a.spirit_frame().unwrap().visible, "the spirit stays");
    // linger 0 keeps it
    let (mut a, clock) = app_with("linger0", spirit_platform(), |s| s.spirit_linger_s = 0);
    tick_for(&mut a, &clock, 300);
    a.hotkey_pressed();
    tick_for(&mut a, &clock, 120_000);
    assert!(a.panel_open(), "stays until closed");
    // Close
    bridge::act(&mut a, json!({"action": "close"})).unwrap();
    assert!(!a.panel_open());
    // Ctrl held keeps it; the cursor-distance rule of the panel is not applied
    let mut held = spirit_platform();
    held.held = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    let (mut a, clock) = app_with("held", held, |_| {});
    tick_for(&mut a, &clock, 300);
    a.hotkey_pressed();
    tick_for(&mut a, &clock, 30_000);
    assert!(a.panel_open(), "Ctrl held");
    // Esc
    a.escape();
    assert!(!a.panel_open());
    // locked (Ctrl+F3) and Pin: no linger
    let (mut a, clock) = app_with("locked", spirit_platform(), |_| {});
    tick_for(&mut a, &clock, 300);
    a.hotkey_slot_pressed(appraiser_shell::hotkeys::HotkeySlot::Locked);
    assert!(a.panel_locked());
    tick_for(&mut a, &clock, 30_000);
    assert!(a.panel_open(), "locked");
    let (mut a, clock) = app_with("pin", spirit_platform(), |_| {});
    tick_for(&mut a, &clock, 300);
    a.hotkey_pressed();
    bridge::act(&mut a, json!({"action": "pin"})).unwrap();
    tick_for(&mut a, &clock, 30_000);
    assert!(a.panel_open(), "pinned");
    // Replaced: a new item collapses Details again
    bridge::act(&mut a, json!({"action": "spirit_details", "open": true})).unwrap();
    a.open_item(appraiser_app::SELF_TEST_ITEM).unwrap();
    assert_eq!(bridge::get_view(&a)["spirit"]["expanded"], false);
    assert!(a.panel_open());
}

#[test]
fn sp9_the_view_pauses_after_twenty_idle_seconds() {
    let (mut a, clock) = app_with("pause", spirit_platform(), |s| {
        s.spirit_motion = "off".into()
    });
    tick_for(&mut a, &clock, 300);
    assert_eq!(bridge::get_view(&a)["spirit"]["paused"], false);
    assert_eq!(bridge::get_view(&a)["spirit"]["motion"], "off");
    tick_for(&mut a, &clock, 20_000);
    assert_eq!(bridge::get_view(&a)["spirit"]["paused"], true);
    // a capture wakes it, whatever its look
    a.hotkey_pressed();
    assert_eq!(bridge::get_view(&a)["spirit"]["paused"], false);
    tick_for(&mut a, &clock, 100);
    assert_eq!(bridge::get_view(&a)["spirit"]["paused"], false);
    tick_for(&mut a, &clock, 20_000);
    assert_eq!(
        bridge::get_view(&a)["spirit"]["paused"],
        true,
        "and rests again"
    );
}

#[test]
fn finding1_a_pasted_item_outside_the_game_shows_the_spirit_and_its_bubble() {
    let mut p = FakePlatform::default();
    p.spirit = true;
    p.own_in_front = true;
    p.monitors = vec![Rect::new(0, 0, 1920, 1080)];
    let (mut a, clock) = app_with("paste", p, |_| {});
    let v = bridge::paste_parse(&mut a, appraiser_app::SELF_TEST_ITEM.to_string()).unwrap();
    assert_eq!(v["spirit"]["open"], true);
    assert!(a.spirit_frame().unwrap().visible, "the bubble is on show");
    tick_for(&mut a, &clock, 1000);
    assert!(
        a.spirit_frame().unwrap().visible,
        "the paste window is an own window"
    );
}

#[test]
fn finding3_busy_only_with_the_open_items_own_requests() {
    let (mut a, clock) = app_with("busy", spirit_platform(), |_| {});
    tick_for(&mut a, &clock, 300);
    a.hotkey_pressed();
    let before = bridge::get_view(&a)["spirit"].clone();
    assert_eq!(before["look"], "idle");
    // an update check in flight (a Releases job, not polled yet) does not make the item busy
    a.check_updates_now();
    assert!(!a.idle(), "a job is pending");
    let v = bridge::get_view(&a)["spirit"].clone();
    assert_eq!(v["look"], "idle", "{v}");
    assert_eq!(v["line"], before["line"], "the item's own sentence stays");
    // the item's own search is
    bridge::act(&mut a, json!({"action": "search"})).unwrap();
    let v = bridge::get_view(&a)["spirit"].clone();
    assert_eq!(v["look"], "busy", "{v}");
}

#[test]
fn finding10_the_bubble_opens_on_the_monitor_of_the_last_captures_cursor() {
    let mut p = spirit_platform();
    p.monitors = vec![Rect::new(0, 0, 1920, 1080), Rect::new(1920, 0, 2560, 1440)];
    p.cursor = appraiser_shell::platform::Point { x: 2500, y: 300 };
    let (mut a, clock) = app_with("monitor", p, |_| {});
    tick_for(&mut a, &clock, 300);
    let before = a.spirit_frame().unwrap().rect;
    assert!(
        before.right <= 1920,
        "before any capture: the primary monitor {before:?}"
    );
    a.hotkey_pressed();
    let after = a.spirit_frame().unwrap().rect;
    assert!(
        after.left >= 1920 && after.right == 1920 + 2560 - 16,
        "{after:?}"
    );
    bridge::act(&mut a, json!({"action": "close"})).unwrap();
    let closed = a.spirit_frame().unwrap().rect;
    assert!(
        closed.left >= 1920,
        "the spirit stays on that monitor: {closed:?}"
    );
}

// ---------------------------------------------------------------- SP10, SP11

#[test]
fn sp10_the_spirit_window_has_the_panels_commands_and_nothing_else() {
    let cap: Value =
        serde_json::from_str(&read(&crate_dir().join("capabilities/spirit.json"))).unwrap();
    assert_eq!(cap["windows"], json!(["spirit"]));
    assert_eq!(
        cap["permissions"],
        json!([
            "allow-get-view",
            "allow-act",
            "allow-get-strings",
            "core:event:allow-listen",
            "core:event:allow-unlisten"
        ])
    );
    let conf: Value = serde_json::from_str(&read(&crate_dir().join("tauri.conf.json"))).unwrap();
    let caps = conf["app"]["security"]["capabilities"].as_array().unwrap();
    assert!(caps.iter().any(|c| c == "spirit"));
    assert_eq!(
        conf["app"]["security"]["csp"],
        "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'none'; connect-src ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'; form-action 'none'; frame-src 'none'",
        "CSP unchanged"
    );
    // no new command, no image file, text through text nodes only
    assert_eq!(bridge::COMMANDS.len(), 11);
    let ui = crate_dir().join("ui");
    for e in std::fs::read_dir(&ui).unwrap() {
        let p = e.unwrap().path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
        assert!(
            ["html", "js", "css"].contains(&ext),
            "{} is not a page file",
            p.display()
        );
    }
    for f in ["spirit.js", "spirit_render.js"] {
        let t = read(&ui.join(f));
        for bad in [
            "innerHTML",
            "outerHTML",
            "insertAdjacentHTML",
            ".style.",
            "setAttribute(\"style\"",
        ] {
            assert!(!t.contains(bad), "{bad} in {f}");
        }
    }
    let html = read(&ui.join("spirit.html"));
    assert!(!html.contains(" style=") && !html.contains("<style") && !html.contains("<img"));
}

#[test]
fn sp11_settings_reach_the_spirit_at_once() {
    let (mut a, clock) = app_with("settings", spirit_platform(), |_| {});
    tick_for(&mut a, &clock, 300);
    let rm = a.spirit_frame().unwrap().rect;
    bridge::set_settings(&mut a, json!({"spirit_anchor": "tl", "spirit_linger_s": 0})).unwrap();
    tick_for(&mut a, &clock, 100);
    let tl = a.spirit_frame().unwrap().rect;
    assert_eq!(
        (tl.left, tl.top),
        (16, 16),
        "moved at once: {rm:?} → {tl:?}"
    );
    assert_eq!(a.spirit().linger_ms, 0);
    assert!(bridge::set_settings(&mut a, json!({"spirit_anchor": "middle"})).is_err());
    let s = bridge::get_settings(&a);
    assert_eq!(s["values"]["spirit_anchor"], "tl");
    assert_eq!(s["values"]["spirit_motion"], "calm");
    assert_eq!(s["values"]["spirit_linger_s"], 0);
}

/// Windows fix 1 (0.3.0 draft: the spirit vanished on the first hover and Ctrl+F2 showed
/// nothing): every change to the spirit window is a raw Win32 op, and the binary never calls a
/// tao flag setter, whose re-applied flags hide a window shown by a raw call.
#[test]
fn winfix1_spirit_window_changes_are_raw_win32_only() {
    assert_eq!(spirit_ops(SpiritChange::Show), [WindowOp::ShowNoActivate]);
    assert_eq!(spirit_ops(SpiritChange::Hide), [WindowOp::Hide]);
    assert_eq!(spirit_ops(SpiritChange::Focus), [WindowOp::Focus]);
    assert_eq!(spirit_ops(SpiritChange::Unfocus), [WindowOp::NoActivate]);
    let main = read(&crate_dir().join("src/main.rs"));
    let code: String = main
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    // (`appraiser_win::window::show_spirit` is the raw SetWindowPos show, not a tao call)
    const TAO: [&str; 5] = [
        "set_ignore_cursor_events",
        "set_focusable",
        "set_focus",
        ".show()",
        ".hide()",
    ];
    let between = |from: &str, to: &str| -> String {
        let t = code
            .split(from)
            .nth(1)
            .unwrap_or_else(|| panic!("no {from}"));
        t.split(to).next().unwrap().to_string()
    };
    // every place that touches the spirit window: the timer's spirit block, the focus
    // requests' spirit branches, and the Windows executor
    let spirit_parts = [
        between(
            "if let Some(f) = frame {",
            "let Some(panel) = app.get_webview_window(\"panel\")",
        ),
        between(
            "WindowRequest::FocusPanel =>",
            "if mode == PanelMode::Overlay",
        ),
        between(
            "WindowRequest::RestoreNoActivate =>",
            "if mode == PanelMode::Overlay",
        ),
        between(
            "#[cfg(windows)]\nfn apply_spirit_ops",
            "#[cfg(not(windows))]",
        ),
    ];
    for part in &spirit_parts {
        for setter in TAO {
            assert!(
                !part.contains(setter),
                "a tao setter on the spirit: {setter}\n{part}"
            );
        }
    }
    assert!(spirit_parts[1].contains("SpiritChange::Focus"));
    assert!(spirit_parts[2].contains("SpiritChange::Unfocus"));
    for raw in [
        "show_spirit(h)",
        "hide_window(h)",
        "place_spirit(h, rect.as_ref(), region)",
        "make_panel_window(h)",
        "spirit_focus(h)",
    ] {
        assert!(spirit_parts[3].contains(raw), "the executor lacks {raw}");
    }
    // posted to the main thread, never waited for by the timer (audit)
    assert!(spirit_parts[3].contains("w.run_on_main_thread(move ||"));
    // the shape, not click-through: the spirit is never made layered or transparent
    let win = read(&crate_dir().join("../appraiser-win/src/window.rs"));
    // the shape first without a redraw, then the move and size redraw once (review of b7b2702)
    let place = win.split("pub fn place_spirit").nth(1).unwrap();
    let rgn = place
        .find("SetWindowRgn(h, Some(rgn), rect.is_none())")
        .expect("rgn");
    let pos = place.find("SWP_NOZORDER | SWP_NOACTIVATE").expect("move");
    assert!(rgn < pos, "the shape before the move");
    assert!(
        place.contains("CreateEllipticRgn(s.left, s.top, s.right, s.bottom)"),
        "right and bottom are exclusive already: no +1"
    );
    assert!(!win.contains("SetLayeredWindowAttributes"));
    let init = win.split("pub fn spirit_init").nth(1).unwrap();
    let init = init.split("\n}").next().unwrap();
    assert!(
        init.contains("WS_EX_APPWINDOW.0 | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0"),
        "layered and transparent are removed, never added: {init}"
    );
    // Ctrl+F1 attaches input to the foreground thread for the call and detaches after it
    let focus = win.split("pub fn spirit_focus").nth(1).unwrap();
    assert!(focus.contains("AttachThreadInput(me, fg_thread, true)"));
    assert!(focus.contains("AttachThreadInput(me, fg_thread, false)"));
}

/// Windows fix 2: the spirit is a fixed-size window (no minimum track size to fight), and every
/// sizable window is wider than the system's minimum for one.
#[test]
fn winfix2_spirit_is_not_resizable_and_sizable_windows_are_wide_enough() {
    let spirit = appraiser_app::winspec::spirit_def();
    assert!(!spirit.resizable);
    for mode in [PanelMode::Overlay, PanelMode::Window] {
        for p in [Presenter::Spirit, Presenter::Panel] {
            for d in appraiser_app::winspec::window_defs_with(mode, p) {
                assert!(
                    !d.resizable || d.width >= 137.0,
                    "{} is sizable and narrower than 137 px",
                    d.label
                );
            }
        }
    }
    let main = read(&crate_dir().join("src/main.rs"));
    assert!(main.contains(".resizable(d.resizable)"));
    assert!(main.contains("b.min_inner_size(1.0, 1.0)"));
}

/// Windows fix 3: a size the system refuses is fought at most `RESIZE_REPLACE_LIMIT` times,
/// then left alone (logged once). Our own resizes in between do not reset the count, so a cycle
/// of "ours, refused, placed again" still stops; two seconds without a mismatch start it again.
#[test]
fn winfix3_the_resize_loop_stops_after_the_limit() {
    assert_eq!(RESIZE_REPLACE_LIMIT, 3);
    assert_eq!(RESIZE_QUIET_MS, 2000);
    let placed = Some((120, 160));
    let mut g = ResizeGuard::new();
    // before any placement: nothing
    assert_eq!(g.decide(None, (136, 160), 0), ResizeAction::Ignore);
    // ours, within the tolerance
    assert_eq!(g.decide(placed, (121, 159), 0), ResizeAction::Ours);
    // the system keeps it at 136 px, our own placement lands between every refusal
    let mut actions = Vec::new();
    for i in 0..8u64 {
        let t = i * 50;
        assert_eq!(g.decide(placed, (120, 160), t), ResizeAction::Ours);
        actions.push(g.decide(placed, (136, 160), t + 10));
    }
    assert_eq!(
        actions,
        [
            ResizeAction::Replace,
            ResizeAction::Replace,
            ResizeAction::Replace,
            ResizeAction::GiveUp,
            ResizeAction::Ignore,
            ResizeAction::Ignore,
            ResizeAction::Ignore,
            ResizeAction::Ignore,
        ],
        "ours in between does not reset the count"
    );
    // two quiet seconds: a new refusal is fought again
    assert_eq!(
        g.decide(placed, (136, 160), 360 + RESIZE_QUIET_MS),
        ResizeAction::Replace
    );
    // a scale change starts the count again too
    g.reset();
    assert_eq!(g.count(), 0);
    let main = read(&crate_dir().join("src/main.rs"));
    assert!(main.contains("guard.decide(placed, (s.width, s.height), now)"));
}

/// Windows fix 4, app level (owner's 0.3.0 log): no foreground window keeps the spirit, a
/// one-check blip of another program does not hide it, two checks do; the hide line names the
/// program's image file name and never its window title.
#[test]
fn winfix4_the_app_hides_only_after_two_checks_and_logs_the_image_name() {
    use appraiser_shell::platform::ForegroundWindow;
    let game = ForegroundWindow {
        title: "Path of Exile 2".into(),
        process_image: "PathOfExileSteam.exe".into(),
    };
    let other = ForegroundWindow {
        title: "my private notes - Notepad".into(),
        process_image: "notepad.exe".into(),
    };
    let shared = Arc::new(std::sync::Mutex::new(Some(game.clone())));
    let mut p = spirit_platform();
    p.foreground_shared = Some(shared.clone());
    let (mut a, clock) = app_with("blips", p, |_| {});
    tick_for(&mut a, &clock, 300);
    assert!(a.spirit_frame().unwrap().visible, "the game is in front");
    // no foreground window for a second: nothing changes
    *shared.lock().unwrap() = None;
    tick_for(&mut a, &clock, 1000);
    assert!(
        a.spirit_frame().unwrap().visible,
        "an unknown foreground keeps it"
    );
    // one check with another program, then the game again: a blip
    *shared.lock().unwrap() = Some(other.clone());
    tick_for(&mut a, &clock, 250);
    assert!(a.spirit_frame().unwrap().visible, "one check is a blip");
    *shared.lock().unwrap() = Some(game.clone());
    tick_for(&mut a, &clock, 250);
    assert!(a.spirit_frame().unwrap().visible);
    // two checks in a row with another program: hidden, and the line names the image only
    *shared.lock().unwrap() = Some(other);
    tick_for(&mut a, &clock, 600);
    assert!(!a.spirit_frame().unwrap().visible, "two checks hide it");
    let lines = a.log_lines(None, "spirit hidden");
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(
        lines[0].contains("spirit hidden: notepad.exe in front"),
        "{lines:?}"
    );
    let all = a.log_lines(None, "").join("\n");
    assert!(!all.contains("private notes"), "no window title in the log");
}

// ---- the 2026-12-04 audits (lifecycle, interaction, display, regressions) ----

fn focused_spirit(name: &str) -> (AppState, FakeClock, Arc<std::sync::Mutex<bool>>) {
    let own = Arc::new(std::sync::Mutex::new(false));
    let mut p = spirit_platform();
    p.own_shared = Some(own.clone());
    let (mut a, clock) = app_with(name, p, |_| {});
    // ticks every 50 ms from the start: a foreground check runs at 50 ms and at 300 ms
    tick_for(&mut a, &clock, 300);
    a.hotkey_pressed();
    a.focus_toggle();
    assert_eq!(a.focus_state(), FocusState::Panel);
    a.take_window_requests();
    (a, clock, own)
}

/// Review of b7b2702: right after Ctrl+F1 the game is still in front until the posted focus call
/// runs; a foreground check exactly then (250 ms after the last) does not reset the state. The
/// wait ends with the call's answer, or after `FOCUS_PENDING_MS` without one.
#[test]
fn review_no_reset_while_the_focus_call_is_on_its_way() {
    let (mut a, clock, _own) = focused_spirit("focus-pending");
    clock.advance(250);
    a.tick();
    assert_eq!(
        a.focus_state(),
        FocusState::Panel,
        "the check at the boundary waits"
    );
    assert!(a.take_window_requests().is_empty());
    // no answer at all: the wait ends after FOCUS_PENDING_MS and the state follows the game
    tick_for(&mut a, &clock, appraiser_app::FOCUS_PENDING_MS + 300);
    assert_eq!(a.focus_state(), FocusState::Game);
    assert_eq!(a.take_window_requests(), [WindowRequest::RestoreNoActivate]);
}

/// Interaction audit 1: after Ctrl+F1 the player clicks back into the game; the next foreground
/// check resets the focus state and restores the no-activate style, without moving any window.
/// While the spirit itself (an own window) is in front, nothing changes.
#[test]
fn audit_focus_resets_when_another_window_comes_to_the_front() {
    let (mut a, clock, own) = focused_spirit("focus-reset");
    // the first check after the toggle sees the game (the focus call has not run yet)
    tick_for(&mut a, &clock, 250);
    assert_eq!(
        a.focus_state(),
        FocusState::Panel,
        "waiting for the focus call"
    );
    // the main thread answers: the spirit is in front
    a.spirit_focus_done();
    *own.lock().unwrap() = true;
    tick_for(&mut a, &clock, 500);
    assert_eq!(a.focus_state(), FocusState::Panel, "the spirit is in front");
    assert!(a.take_window_requests().is_empty());
    *own.lock().unwrap() = false;
    tick_for(&mut a, &clock, 300);
    assert_eq!(a.focus_state(), FocusState::Game);
    assert_eq!(a.take_window_requests(), [WindowRequest::RestoreNoActivate]);
    assert_eq!(a.log_lines(None, "spirit keyboard focus ended").len(), 1);
    assert!(a.panel_open(), "the bubble stays open");
    // the linger rule runs again: Ctrl up, cursor away, 6 s
    tick_for(&mut a, &clock, 6_500);
    assert!(!a.panel_open(), "and the bubble closes by the linger rule");
}

/// Lifecycle audit: a refused SetForegroundWindow resets the focus state; a lost focus is checked
/// against the foreground (the web content taking focus inside the spirit keeps it), and not
/// while the focus call is still on its way.
#[test]
fn audit_focus_failure_and_blur_reset_the_state() {
    let (mut a, _clock, _own) = focused_spirit("focus-failed");
    a.spirit_focus_failed();
    assert_eq!(a.focus_state(), FocusState::Game);
    assert_eq!(a.take_window_requests(), [WindowRequest::RestoreNoActivate]);
    let (mut b, _clock, own) = focused_spirit("focus-blur");
    b.spirit_blurred();
    assert_eq!(
        b.focus_state(),
        FocusState::Panel,
        "the focus call is on its way"
    );
    b.spirit_focus_done();
    *own.lock().unwrap() = true;
    b.spirit_blurred();
    assert_eq!(b.focus_state(), FocusState::Panel, "still an own window");
    *own.lock().unwrap() = false;
    b.spirit_blurred();
    assert_eq!(b.focus_state(), FocusState::Game);
}

/// Review of b7b2702: the window's rectangle and its shape come from the same layout. A locked
/// bubble on one monitor, then an item opened with the cursor on another: the rectangle applied
/// is on the new monitor, where the shape was measured.
#[test]
fn review_the_rectangle_and_the_shape_come_from_one_layout() {
    let cursor = Arc::new(std::sync::Mutex::new(Point { x: 400, y: 300 }));
    let mut p = spirit_platform();
    p.monitors = vec![Rect::new(0, 0, 1920, 1080), Rect::new(1920, 0, 2560, 1440)];
    p.cursor_shared = Some(cursor.clone());
    let (mut a, clock) = app_with("two-monitors", p, |_| {});
    tick_for(&mut a, &clock, 300);
    a.hotkey_slot_pressed(appraiser_shell::platform::HotkeySlot::Locked);
    assert!(a.panel_locked());
    assert!(a.spirit_frame().unwrap().rect.right <= 1920);
    *cursor.lock().unwrap() = Point { x: 2500, y: 600 };
    let zh = "物品種類: 技能寶石\n稀有度: 寶石\n火球\n--------\n等級: 5\n--------\n物品等級: 1\n";
    a.open_item(zh).unwrap();
    let f = a.spirit_frame().unwrap();
    assert!(f.rect.left >= 1920, "on the second monitor: {f:?}");
    let b = f.region.bubble.expect("open");
    assert!(
        b.right <= f.rect.width() && f.region.spirit.right <= f.rect.width(),
        "{f:?}"
    );
}

/// Interaction audit 7: Ctrl+F1 focuses a placeholder bubble like any other (not the menu), and
/// its Close gives focus back with the no-activate style restored.
#[test]
fn audit_a_placeholder_bubble_takes_focus_and_closes_normally() {
    let (mut a, clock) = app_with("placeholder", spirit_platform(), |_| {});
    tick_for(&mut a, &clock, 300);
    let zh = "物品種類: 技能寶石\n稀有度: 寶石\n火球\n--------\n等級: 5\n--------\n物品等級: 1\n";
    a.open_item(zh).unwrap();
    assert!(a.panel_open());
    assert_eq!(a.focus_toggle(), FocusEffect::FocusPanel, "not the menu");
    a.take_window_requests();
    bridge::act(&mut a, json!({"action": "close"})).unwrap();
    assert!(!a.panel_open());
    assert_eq!(a.focus_state(), FocusState::Game);
    assert_eq!(a.take_window_requests(), [WindowRequest::RestoreNoActivate]);
}

/// Interaction audit 10: every close path collapses the bubble's state.
#[test]
fn audit_every_close_path_collapses_the_bubble() {
    let (mut a, clock) = app_with("closed", spirit_platform(), |_| {});
    tick_for(&mut a, &clock, 300);
    a.hotkey_pressed();
    bridge::act(&mut a, json!({"action": "spirit_details", "open": true})).unwrap();
    assert!(a.spirit().expanded);
    bridge::act(&mut a, json!({"action": "close"})).unwrap();
    assert!(!a.spirit().expanded, "Close");
    tick_for(&mut a, &clock, 300);
    a.open_item(appraiser_app::SELF_TEST_ITEM).unwrap();
    bridge::act(&mut a, json!({"action": "spirit_details", "open": true})).unwrap();
    a.focus_toggle();
    a.escape();
    assert!(!a.panel_open() && !a.spirit().expanded, "Esc");
}

/// Interaction audit 9: the linger rule pauses while another of the app's windows (settings) is
/// in front, and runs again once the game is.
#[test]
fn audit_linger_pauses_while_an_app_window_is_in_front() {
    let own = Arc::new(std::sync::Mutex::new(false));
    let mut p = spirit_platform();
    p.own_shared = Some(own.clone());
    let (mut a, clock) = app_with("linger-own", p, |_| {});
    tick_for(&mut a, &clock, 300);
    a.hotkey_pressed();
    *own.lock().unwrap() = true;
    tick_for(&mut a, &clock, 10_000);
    assert!(a.panel_open(), "settings in front: the bubble stays");
    *own.lock().unwrap() = false;
    tick_for(&mut a, &clock, 6_500);
    assert!(!a.panel_open(), "the game in front: it lingers out");
}

/// Regression audit 3: the foreground is read once per 250 ms check, for the hotkeys, the focus
/// toggle and the spirit together.
#[test]
fn audit_the_foreground_is_read_once_per_check() {
    let p = spirit_platform();
    let reads = p.foreground_reads.clone();
    let (mut a, clock) = app_with("reads", p, |_| {});
    let before = reads.load(std::sync::atomic::Ordering::Relaxed);
    tick_for(&mut a, &clock, 1000);
    let n = reads.load(std::sync::atomic::Ordering::Relaxed) - before;
    assert_eq!(n, 4, "four checks in a second, one read each");
}

/// Display audit 3, 5 and regression audit 2: a new bubble carries a new `open_seq`, the view says
/// "Link copied." for the collapsed bubble, the window's own scale applies before the page reports
/// it, and the settings view says whether the spirit's rows apply.
#[test]
fn audit_view_fields_for_the_page() {
    let (mut a, clock) = app_with("view-fields", spirit_platform(), |_| {});
    tick_for(&mut a, &clock, 300);
    a.hotkey_pressed();
    let v = bridge::get_view(&a);
    let first = v["spirit"]["open_seq"].as_u64().unwrap();
    assert_eq!(v["link_copied"], false);
    a.open_item(appraiser_app::SELF_TEST_ITEM).unwrap();
    let v = bridge::get_view(&a);
    assert_eq!(v["spirit"]["open_seq"].as_u64().unwrap(), first + 1);
    assert_eq!(a.settings_view()["spirit_capable"], true);
    let (b, _) = app_with(
        "view-fields-panel",
        FakePlatform::with_game(appraiser_app::SELF_TEST_ITEM),
        |_| {},
    );
    assert_eq!(b.settings_view()["spirit_capable"], false);
    // the window's scale factor as built: 150 % gives a 180 px wide spirit at once
    let (mut c, _) = app_with("scale", spirit_platform(), |_| {});
    c.set_spirit_scale(1.5);
    assert_eq!(c.spirit_frame().unwrap().rect.width(), 180);
    c.set_spirit_scale(f64::NAN);
    c.set_spirit_scale(99.0);
    assert_eq!(c.spirit().scale, 1.5, "out-of-range scales are ignored");
}

/// Interaction audit 5: without a real cursor (the development platform) a pasted item's overlay
/// panel opens locked, so the cursor check does not close it before it is seen.
#[test]
fn audit_a_paste_without_a_real_cursor_opens_locked() {
    let mut p = FakePlatform::with_game(appraiser_app::SELF_TEST_ITEM);
    p.no_real_cursor = true;
    p.cursor = Point { x: 0, y: 0 };
    let (mut a, clock) = app_with("dev-paste", p, |_| {});
    a.open_item(appraiser_app::SELF_TEST_ITEM).unwrap();
    assert!(a.panel_open() && a.panel_locked());
    tick_for(&mut a, &clock, 500);
    assert!(a.panel_open(), "still open");
    // with a real cursor the overlay panel is transient as before
    let (mut b, _) = app_with(
        "real-paste",
        FakePlatform::with_game(appraiser_app::SELF_TEST_ITEM),
        |_| {},
    );
    b.open_item(appraiser_app::SELF_TEST_ITEM).unwrap();
    assert!(b.panel_open() && !b.panel_locked());
}

/// Lifecycle and regression audits, Windows-only code (not compiled here, so read): no system
/// shadow on the transparent spirit; DPI awareness before the start-up reading; a lost focus is
/// noted; the hotkey thread creates its queue before handing out its id and matches replies to
/// requests; the clipboard opens with an owner window; the spirit is a tool window.
#[test]
fn audit_windows_lifecycle_details() {
    let main = read(&crate_dir().join("src/main.rs"));
    assert!(main.contains(".shadow(!d.transparent)"));
    let dpi = main
        .find("appraiser_win::window::dpi_aware()")
        .expect("dpi");
    let start = main.find("appraiser_app::startup(").expect("startup");
    assert!(
        dpi < start,
        "DPI awareness before the first monitor reading"
    );
    assert!(main.contains(
        "WindowEvent::Focused(false) => {\n            SPIRIT_BLURRED.store(true, Relaxed);"
    ));
    let win = read(&crate_dir().join("../appraiser-win/src/platform.rs"));
    let peek = win
        .find("PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE)")
        .expect("peek");
    let id = win.find("let _ = id_tx.send(").expect("id");
    assert!(peek < id, "the queue exists before the id is handed out");
    assert!(win.contains("Ok((n, r)) if n == request => return r,"));
    assert!(win.contains("OpenClipboard(owner)"));
    assert!(win.contains("Some(HWND_MESSAGE)"));
    let w = read(&crate_dir().join("../appraiser-win/src/window.rs"));
    assert!(w.contains("WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0 | WS_EX_TOOLWINDOW.0"));
    assert!(w.contains("SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE"));
    assert!(w.contains("IsHungAppWindow(fg)"));
    let cargo = read(&crate_dir().join("../appraiser-win/Cargo.toml"));
    assert!(cargo.contains("\"Win32_UI_HiDpi\""));
}
