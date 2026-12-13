//! The command bridge (UI6, UI7): the only functions the page can call, as plain functions over
//! the application state. The binary's command wrappers only lock the state and forward here.
//! The page is untrusted: actions are one closed set of tags, indices are range-checked, numbers
//! must be finite, and no command takes a URL, path, host, header, or a league outside the
//! stored list (UI7, C4-4).

use crate::{i18n, AppState, WindowRequest};
use appraiser_core::msg::Msg;
use appraiser_core::query::{PRICE_CURRENCIES, RARITY_CHOICES, STATUS_OPTIONS};
use appraiser_shell::focus::FocusState;
use appraiser_shell::log::LogCategory;
use appraiser_shell::model::{
    ErrorState, FilterRow, ItemFilters, PanelAction, PanelModel, PriceKind, RateState,
    SearchOptionsView,
};
use appraiser_shell::overlay::PanelMode;
use appraiser_shell::spirit::Presenter;
use serde::Deserialize;
use serde_json::{json, Value};

/// The five commands, and nothing else.
pub const COMMANDS: [&str; 11] = [
    "get_view",
    "act",
    "paste_parse",
    "get_settings",
    "refresh_leagues",
    "set_settings",
    "get_log",
    "menu_action",
    "localhost",
    "get_strings",
    "set_background",
];

/// Longest log text filter (C4-4).
pub const MAX_FILTER: usize = 200;

/// Largest text `paste_parse` accepts.
pub const MAX_PASTE: usize = 64 * 1024;

/// What the page may ask for.
#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum UiAction {
    Toggle {
        index: usize,
    },
    SetBound {
        index: usize,
        min: Option<f64>,
        max: Option<f64>,
    },
    Search,
    Trade,
    Report,
    Close,
    /// LK2.
    Pin,
    /// FT2: give focus back to the game.
    FocusGame,
    /// LK4: drag by the header; Rust clamps to a visible work area.
    DragTo {
        x: f64,
        y: f64,
    },
    /// B1-3: a league from the stored list of the current realm.
    SetLeague {
        league: String,
    },
    /// B1-3: "Get the league list" from the panel (one request, only when pressed).
    RefreshLeagues,
    /// B2-3: "Download them now": the three data lists of a realm.
    RefreshData {
        realm: String,
    },
    /// The unit converted prices are shown in (owner's addition to 4.2).
    SetDisplayCurrency {
        currency: String,
    },
    /// LT1: the listing type of this check.
    SetStatus {
        status: String,
    },
    /// RR3: the rarity of this check.
    SetRarity {
        rarity: String,
    },
    /// PC2: the buyout currency of this check.
    SetPriceCurrency {
        currency: String,
    },
    /// RR2: the Normal item-level filter.
    SetIlvlFilter {
        on: bool,
    },
    /// SA1.
    SelectAll,
    ClearAll,
    /// CL1: the Trade URL to the clipboard.
    CopyLink,
    /// LT2: one search with another listing type.
    SearchAs {
        status: String,
    },
    /// UC2: search this base type (rare and magic checks).
    SetBase {
        on: bool,
    },
    /// C1: tick an item filter; `name` from a closed set.
    SetFilter {
        name: String,
        on: bool,
    },
    /// C1: the minimum of an item filter, range-checked per filter.
    SetFilterBound {
        name: String,
        min: f64,
    },
    /// C1: `any`, `yes` or `no`.
    SetCorrupted {
        value: String,
    },
    /// XR1/C1: expand one fetched listing, by index only.
    ExpandListing {
        index: usize,
    },
    /// XR1/C1.
    CollapseListing,
    /// B12b U4: choose an offered (or alternative) unique, by index only.
    ChooseUnique {
        index: usize,
    },
    /// Round (s) UP3: the offered release's page, skip it, or later. No URL is taken.
    UpdateOpen,
    UpdateSkip,
    UpdateLater,
    /// The spirit spec (S-A): the collapsed bubble's size in CSS pixels and the page's pixel
    /// ratio, range-checked in Rust.
    SpiritSize {
        w: f64,
        h: f64,
        scale: f64,
    },
    /// The spirit spec (S-C): Details open or closed.
    SpiritDetails {
        open: bool,
    },
}

/// Checks that an object has an allowed tag and only that tag's fields.
fn closed_set(v: &Value, tag: &str, fields: &[(&str, &[&str])]) -> Result<(), String> {
    let obj = v.as_object().ok_or("must be an object")?;
    let name = obj
        .get(tag)
        .and_then(Value::as_str)
        .ok_or("unknown action")?;
    let (_, allowed) = fields
        .iter()
        .find(|(n, _)| *n == name)
        .ok_or("unknown action")?;
    if let Some(k) = obj
        .keys()
        .find(|k| *k != tag && !allowed.contains(&k.as_str()))
    {
        return Err(format!("unexpected field {k}"));
    }
    Ok(())
}

fn fmt(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    if r.fract() == 0.0 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

fn rate_msg(rate: RateState, now_ms: u64) -> Option<Msg> {
    let s = rate.countdown_s(now_ms)?;
    Some(match rate {
        RateState::Waiting { .. } => Msg::new("rate.waiting").p("seconds", s),
        RateState::Blocked { .. } if s > 0 => Msg::new("rate.blocked").p("seconds", s),
        _ => return None,
    })
}

fn price_title(k: PriceKind) -> (&'static str, &'static str) {
    match k {
        PriceKind::Ninja => ("ninja", "price.title.ninja"),
        PriceKind::Listings => ("listings", "price.title.listings"),
        PriceKind::Converted => ("converted", "price.title.converted"),
        PriceKind::Exchange => ("exchange", "price.title.exchange"),
    }
}

/// The message of an error state (F1-4); details that are English sentences go to the log.
pub fn error_msg(e: &ErrorState) -> Msg {
    match e {
        ErrorState::NeedLeague => Msg::new("err.need_league"),
        ErrorState::NeedZhData(cmd) => Msg::new("err.need_zh_data").p("command", cmd),
        ErrorState::NoDataPack(cmd) => Msg::new("err.no_data_pack").p("command", cmd),
        ErrorState::NoDataPackRelease => Msg::new("err.no_data_pack_release"),
        ErrorState::PackSchema {
            found,
            expected,
            release: true,
        } => Msg::new("err.pack_schema_release")
            .p("found", found)
            .p("expected", expected),
        ErrorState::PackSchema {
            found,
            expected,
            release: false,
        } => Msg::new("err.pack_schema")
            .p("found", found)
            .p("expected", expected)
            .p("command", appraiser_data::DATAGEN_COMMAND),
        ErrorState::Unsupported(t) => {
            if t.starts_with("the item text is empty") || t.starts_with("no 'Rarity:' line") {
                Msg::new("err.not_an_item")
            } else if t.starts_with("English item text on the TW realm") {
                Msg::new("err.english_on_tw")
            } else if t.contains("TW stat list is missing") {
                Msg::new("err.need_zh_data").p("command", "appraiser data refresh --realm tw")
            } else {
                Msg::new("err.unsupported")
            }
        }
        ErrorState::Challenge { link, .. } => Msg::new("err.challenge").p("link", link),
        ErrorState::InvalidLimit(_) => Msg::new("err.invalid_limit"),
        ErrorState::Network(_) => Msg::new("err.network"),
        ErrorState::SiteChanged { what, .. } => {
            Msg::new("err.site_changed").k("what", what_key(what))
        }
        ErrorState::UnknownLeague(l) => Msg::new("err.unknown_league").p("league", l),
        ErrorState::NeedsEnglishName(_) => Msg::new("err.needs_english_name"),
        ErrorState::TooComplex { repeat: false, .. } => Msg::new("err.too_complex"),
        ErrorState::TooComplex { repeat: true, .. } => Msg::new("err.too_complex_repeat"),
    }
}

/// Renders one message in a language (falling back to English).
fn t(lang: &str, m: &Msg) -> String {
    i18n::text(lang, m).0
}

/// XR2: the label of a modifier kind (the TW site's words in zh-TW).
fn kind_key(kind: &str) -> &'static str {
    match kind {
        "implicit" => "xr.kind.implicit",
        "rune" => "xr.kind.rune",
        "enchant" => "xr.kind.enchant",
        "fractured" => "xr.kind.fractured",
        "desecrated" => "xr.kind.desecrated",
        "crafted" => "xr.kind.crafted",
        _ => "xr.kind.explicit",
    }
}

/// XR2–XR4: the expanded listing's detail as the page sees it (site text as text; headings and
/// labels from the tables; XR3's mark derived from stat ids, which are never sent to the page).
fn detail_json(
    m: &PanelModel,
    index: usize,
    d: Option<&appraiser_core::detail::ListingDetail>,
    lang: &str,
) -> Value {
    let Some(d) = d else {
        return json!({ "index": index, "no_detail": i18n::key(lang, "xr.no_detail") });
    };
    let ticked: Vec<&str> = m
        .rows
        .iter()
        .filter(|r| r.checked)
        .filter_map(|r| r.stat_id.as_deref())
        .collect();
    let tail = |s: &str| {
        s.split_once('.')
            .map_or(s.to_string(), |(_, t)| t.to_string())
    };
    let in_search = |stat: &Option<String>| {
        stat.as_deref()
            .is_some_and(|s| ticked.iter().any(|t| *t == s || tail(t) == tail(s)))
    };
    let mut head: Vec<String> = Vec::new();
    match (&d.name, &d.base_type) {
        (Some(n), Some(b)) => head.push(format!("{n}, {b}")),
        (Some(n), None) | (None, Some(n)) => head.push(n.clone()),
        _ => {}
    }
    if let Some(r) = &d.rarity {
        let key = match r.as_str() {
            "Normal" => Some("rarity.normal"),
            "Magic" => Some("rarity.magic"),
            "Rare" => Some("rarity.rare"),
            "Unique" => Some("rarity.unique"),
            _ => None,
        };
        head.push(key.map_or(r.clone(), |k| i18n::key(lang, k)));
    }
    if let Some(l) = d.item_level {
        head.push(t(lang, &Msg::new("xr.item_level").p("level", l)));
    }
    if d.corrupted {
        head.push(i18n::key(lang, "xr.corrupted"));
    }
    if !d.identified {
        head.push(i18n::key(lang, "xr.unidentified"));
    }
    if d.mirrored {
        head.push(i18n::key(lang, "xr.mirrored"));
    }
    if let Some(s) = d.sockets {
        head.push(t(lang, &Msg::new("xr.sockets").p("count", s)));
    }
    let properties: Vec<String> = d
        .properties
        .iter()
        .map(|p| {
            if p.value.is_empty() {
                p.name.clone()
            } else {
                t(
                    lang,
                    &Msg::new("xr.property_line")
                        .p("name", &p.name)
                        .p("value", &p.value),
                )
            }
        })
        .collect();
    let mut groups: Vec<Value> = Vec::new();
    for (kind, _) in appraiser_core::detail::MOD_KINDS {
        let lines: Vec<Value> = d
            .mods
            .iter()
            .filter(|x| x.kind == kind)
            .map(|x| {
                json!({
                    "text": x.text,
                    "tier": x.tier,
                    "needs": x.level.map(|l| t(lang, &Msg::new("xr.needs_level").p("level", l))),
                    "mark": in_search(&x.stat).then(|| i18n::key(lang, "xr.in_search")),
                })
            })
            .collect();
        if !lines.is_empty() {
            groups.push(json!({ "heading": i18n::key(lang, kind_key(kind)), "lines": lines }));
        }
    }
    json!({
        "index": index,
        "head": head,
        "properties_heading": (!properties.is_empty()).then(|| i18n::key(lang, "xr.properties")),
        "properties": properties,
        "groups": groups,
        "age": m.expanded_age.as_ref().map(|a| t(lang, a)),
        "cut": d.cut.then(|| i18n::key(lang, "xr.cut")),
    })
}

/// C1: whether the open check offers an item-filter row of this name.
fn has_filter_row(m: &PanelModel, name: &str) -> bool {
    let Some(f) = &m.search_options.filters else {
        return false;
    };
    match name {
        "ilvl" => f.ilvl.is_some(),
        "quality" => f.quality.is_some(),
        "sockets" => f.sockets.is_some(),
        "map_tier" => f.map_tier.is_some(),
        "uses_remaining" => f.uses.is_some(),
        n => {
            appraiser_shell::model::filter_names().contains(&n)
                && f.props
                    .iter()
                    .chain(&f.map_props)
                    .chain(&f.unrevealed)
                    .any(|r| r.name == n)
        }
    }
}

/// PF1, IL1, CQ1–CQ3: the label of an item filter (the TW site's words in zh-TW, T5).
fn filter_key(name: &str) -> &'static str {
    match name {
        "dps" => "filter.dps",
        "pdps" => "filter.pdps",
        "edps" => "filter.edps",
        "aps" => "filter.aps",
        "crit" => "filter.crit",
        "ar" => "filter.ar",
        "ev" => "filter.ev",
        "es" => "filter.es",
        "block" => "filter.block",
        "spirit" => "filter.spirit",
        "ilvl" => "filter.ilvl",
        "quality" => "filter.quality",
        "map_tier" => "filter.map_tier",
        "map_packsize" => "filter.map_packsize",
        "map_magic_monsters" => "filter.map_magic_monsters",
        "map_iir" => "filter.map_iir",
        "map_rare_monsters" => "filter.map_rare_monsters",
        "map_revives" => "filter.map_revives",
        "map_bonus" => "filter.map_bonus",
        "map_gold" => "filter.map_gold",
        "map_experience" => "filter.map_experience",
        "uses_remaining" => "filter.uses_remaining",
        _ => "filter.sockets",
    }
}

/// The round-3 item filters as the page sees them: one collapsible block (C2).
fn filters_json(f: &ItemFilters, lang: &str) -> Value {
    let row = |r: &FilterRow, step: f64, lo: f64, hi: f64| {
        json!({
            "name": r.name,
            "label": i18n::key(lang, filter_key(&r.name)),
            "value": fmt(r.value),
            "on": r.on,
            "min": r.min,
            "step": step,
            "lo": lo,
            "hi": hi,
        })
    };
    let props: Vec<Value> = f
        .props
        .iter()
        .map(|r| row(r, if r.value.fract() == 0.0 { 1.0 } else { 0.01 }, 0.0, 1e9))
        .collect();
    let ticked = f
        .props
        .iter()
        .chain(&f.map_props)
        .chain(f.unrevealed.iter().filter(|r| !r.disabled))
        .filter(|r| r.on)
        .count()
        + [&f.ilvl, &f.quality, &f.sockets, &f.map_tier, &f.uses]
            .iter()
            .filter(|r| r.as_ref().is_some_and(|r| r.on && !r.disabled))
            .count()
        + usize::from(f.corrupted.is_some());
    // WP2: a waystone property row shows the line as copied beside the filter's own name
    let map_props: Vec<Value> = f
        .map_props
        .iter()
        .map(|r| {
            let mut v = row(r, if r.value.fract() == 0.0 { 1.0 } else { 0.01 }, 0.0, 1e6);
            v["copied"] = json!(r.copied);
            v
        })
        .collect();
    // UD2/UD3: "1 unrevealed desecrated prefix", disabled with the DR3 wording
    let unrevealed: Vec<Value> = f
        .unrevealed
        .iter()
        .map(|r| {
            let mut v = row(r, 1.0, 1.0, 6.0);
            let n = r.value as u32;
            let key = match (r.name.as_str(), n) {
                ("unrevealed_prefix", 1) => "filter.unrevealed_prefix_one",
                ("unrevealed_prefix", _) => "filter.unrevealed_prefix_many",
                (_, 1) => "filter.unrevealed_suffix_one",
                _ => "filter.unrevealed_suffix_many",
            };
            v["label"] = json!(t(lang, &Msg::new(key).p("count", n)));
            if r.disabled {
                v["disabled"] = json!(i18n::key(lang, "filter.not_on_realm"));
            }
            v
        })
        .collect();
    let uses = f.uses.as_ref().map(|r| {
        let mut v = row(r, 1.0, 0.0, 100.0);
        if r.disabled {
            v["disabled"] = json!(i18n::key(lang, "filter.not_on_realm"));
        }
        v
    });
    let summary = if ticked == 0 {
        i18n::key(lang, "filters.summary_none")
    } else {
        t(lang, &Msg::new("filters.summary").p("count", ticked))
    };
    let ilvl = f.ilvl.as_ref().map(|r| {
        let mut v = row(r, 1.0, 1.0, 100.0);
        // IL3: what the minimum did
        let level = r.value as u32;
        let min = r.min as u32;
        let text = match f.ilvl_cap {
            Some(c) if c < level && min == c => Msg::new("il.capped")
                .p("min", min)
                .p("level", level)
                .p("cap", c),
            _ => Msg::new("il.own").p("min", min).p("level", level),
        };
        v["explain"] = json!(t(lang, &text));
        v
    });
    let sockets = f.sockets.as_ref().map(|r| {
        let mut v = row(r, 1.0, 0.0, 10.0);
        if f.item_corrupted {
            // CQ4: a hint only; the row stays off
            v["hint"] = json!(i18n::key(lang, "cq.sockets_hint"));
        }
        v
    });
    let value = match f.corrupted {
        None => "any",
        Some(true) => "yes",
        Some(false) => "no",
    };
    json!({
        "summary": summary,
        "open": ticked > 0,
        "heading": i18n::key(lang, "pf.heading"),
        "props": props,
        "ilvl": ilvl,
        "quality": f.quality.as_ref().map(|r| row(r, 1.0, 0.0, 100.0)),
        "sockets": sockets,
        "map_tier": f.map_tier.as_ref().map(|r| row(r, 1.0, 1.0, 16.0)),
        "map_props": map_props,
        "uses": uses,
        "unrevealed": unrevealed,
        // WP3: lines the table does not know, shown as copied and never searched
        "unbound": (!f.unbound.is_empty()).then(|| json!({
            "heading": i18n::key(lang, "wp.unbound"),
            "lines": f.unbound,
        })),
        "corrupted": {
            "label": i18n::key(lang, "filter.corrupted"),
            "value": value,
            "options": [
                { "value": "any", "label": i18n::key(lang, "opt.corrupted.any") },
                { "value": "yes", "label": i18n::key(lang, "opt.corrupted.yes") },
                { "value": "no", "label": i18n::key(lang, "opt.corrupted.no") },
            ],
        },
    })
}

/// SC1: what was being read, as a label.
fn what_key(what: &str) -> &'static str {
    match what {
        "search" => "what.search",
        "fetch" => "what.fetch",
        "exchange" => "what.exchange",
        "leagues" => "what.leagues",
        w if w.starts_with("data") => "what.data",
        _ => "what.ninja",
    }
}

/// LT1: the label of a listing type (the TW site's words in zh-TW, Z4).
pub fn status_key(s: &str) -> &'static str {
    match s {
        "securable" => "opt.status.securable",
        "available" => "opt.status.available",
        "onlineleague" => "opt.status.onlineleague",
        "online" => "opt.status.online",
        _ => "opt.status.any",
    }
}

/// RR3/RR5: the label of a rarity option sent (the site's ids).
pub fn search_rarity_key(r: &str) -> &'static str {
    match r {
        "normal" => "opt.rarity.normal",
        "magic" => "opt.rarity.magic",
        "rare" => "opt.rarity.rare",
        "unique" => "opt.rarity.unique",
        _ => "opt.rarity.nonunique",
    }
}

/// PC2: the label of a buyout-currency choice.
fn price_currency_key(c: &str) -> &'static str {
    match c {
        "exalted_divine" => "opt.price_currency.exalted_divine",
        "exalted" => "opt.price_currency.exalted",
        "divine" => "opt.price_currency.divine",
        "chaos" => "opt.price_currency.chaos",
        _ => "opt.price_currency.any",
    }
}

/// V1: the Search options block as the page sees it: the controls with their options, and one
/// rendered line for every other part of the request.
fn search_json(so: &SearchOptionsView, class_text: Option<&str>, lang: &str) -> Value {
    let opt = |value: &str, key: &str| json!({ "value": value, "label": i18n::key(lang, key) });
    let mut lines: Vec<String> = Vec::new();
    let mut v = json!({ "title": i18n::key(lang, "search.title"), "item_search": so.item_search });
    if so.item_search {
        v["status"] = json!({
            "label": i18n::key(lang, "search.status"),
            "value": so.status,
            "options": STATUS_OPTIONS.iter().map(|s| opt(s, status_key(s))).collect::<Vec<_>>(),
        });
        v["price_currency"] = json!({
            "label": i18n::key(lang, "search.price_currency"),
            "value": so.price_currency,
            "options": PRICE_CURRENCIES
                .iter()
                .map(|c| opt(c, price_currency_key(c)))
                .collect::<Vec<_>>(),
        });
    } else {
        // LT4, fix 1: an exchange check shows, as plain lines, the listing status of the item
        // search Search would send, and the exchange request with its own status
        lines.push(t(
            lang,
            &Msg::new("search.status_line").k("status", status_key(&so.status)),
        ));
        if let Some(e) = &so.exchange {
            lines.push(t(
                lang,
                &Msg::new("search.exchange")
                    .p("want", &e.want)
                    .p("have", &e.have)
                    .k("status", status_key(&e.status)),
            ));
        }
    }
    match (&so.rarity_choice, &so.rarity) {
        (Some(choice), _) => {
            // RR3: "as copied" names the copied item's rarity, not the current choice
            let copied = Msg::new("opt.rarity.as_copied").k(
                "rarity",
                search_rarity_key(so.copied_rarity.as_deref().unwrap_or("")),
            );
            let options: Vec<Value> = RARITY_CHOICES
                .iter()
                .map(|r| match *r {
                    "as-copied" => json!({ "value": r, "label": t(lang, &copied) }),
                    _ => opt(r, search_rarity_key(r)),
                })
                .collect();
            v["rarity"] = json!({
                "label": i18n::key(lang, "search.rarity"),
                "value": choice,
                "options": options,
            });
        }
        (None, Some(r)) => lines.push(t(
            lang,
            &Msg::new("search.rarity_line").k("rarity", search_rarity_key(r)),
        )),
        (None, None) => {}
    }
    if let Some(c) = &so.category {
        lines.push(t(
            lang,
            &Msg::new("search.category").p("category", class_text.unwrap_or(c)),
        ));
    } else if let Some(u) = &so.unknown_class {
        // UC1: no category is sent, and the panel says why
        lines.push(t(lang, &Msg::new("search.category_unknown").p("class", u)));
    }
    if let Some(f) = &so.filters {
        v["filters"] = filters_json(f, lang);
    }
    // B12a A5: matched in the trade site's list (the name as copied; no id)
    if so.zh_matched {
        lines.push(i18n::key(lang, "search.zh_matched"));
    }
    // B12b U3–U5: the tool's conclusion, visible and reversible
    if let Some(u) = &so.zh_unique {
        let text = match (u.state.as_str(), &u.english) {
            // 0.4.1 Z4, R5: named from the table; "N of M" only when a modifier agrees
            ("named", Some((name, _))) if u.of == 0 || u.agree == 0 => {
                t(lang, &Msg::new("zh.named").p("en", name))
            }
            ("named", Some((name, _))) => format!(
                "{} {}",
                t(lang, &Msg::new("zh.named").p("en", name)),
                t(
                    lang,
                    &Msg::new("search.zh_evidence")
                        .p("agree", u.agree)
                        .p("own", u.own),
                ),
            ),
            ("identified" | "chosen", Some((name, _))) => format!(
                "{} {}",
                t(
                    lang,
                    &Msg::new("search.zh_identified")
                        .p("name", name)
                        .p("agree", u.agree)
                        .p("of", u.of),
                ),
                // U3: the evidence in the interface language
                t(
                    lang,
                    &Msg::new("search.zh_evidence")
                        .p("agree", u.agree)
                        .p("own", u.own),
                ),
            ),
            ("offered", _) => i18n::key(lang, "search.zh_choose"),
            _ => i18n::key(lang, "search.zh_none"),
        };
        let mut choices: Vec<Value> = u
            .candidates
            .iter()
            .enumerate()
            .map(|(i, c)| {
                // 0.4.1 R5: the named unique with no modifier agreeing shows no "N of M"
                let text =
                    if u.named.as_deref() == Some(c.name.as_str()) && (c.of == 0 || c.agree == 0) {
                        c.name.clone()
                    } else {
                        t(
                            lang,
                            &Msg::new("search.zh_candidate")
                                .p("name", &c.name)
                                .p("agree", c.agree)
                                .p("of", c.of),
                        )
                    };
                json!({ "index": i, "text": text })
            })
            .collect();
        // U5: always offered, in every state
        choices.push(json!({
            "index": u.candidates.len(),
            "text": i18n::key(lang, "search.zh_by_mods"),
            "by_mods": true,
        }));
        v["zh_unique"] = json!({ "text": text, "state": u.state, "choices": choices });
    }
    if let Some(on) = so.base {
        // UC2: the base-type tick for rare and magic checks
        v["base"] = json!({ "text": i18n::key(lang, "search.base_toggle"), "on": on });
    } else if so.base_disabled {
        // C2: disabled with its reason instead of failing after a click
        v["base"] = json!({
            "text": i18n::key(lang, "search.base_toggle"),
            "on": false,
            "disabled": i18n::key(lang, "search.base_disabled_zh"),
        });
    }
    if let Some(n) = &so.name {
        lines.push(t(lang, &Msg::new("search.name").p("name", n)));
    }
    if let Some(b) = &so.base_type {
        lines.push(t(lang, &Msg::new("search.base_type").p("base", b)));
    }
    if let Some(i) = &so.ilvl {
        let text = match (i.min, i.item_level) {
            (Some(m), _) => t(lang, &Msg::new("search.ilvl").p("level", m)),
            (None, l) => t(
                lang,
                &Msg::new("search.ilvl_off")
                    .p("level", l.map(|x| x.to_string()).unwrap_or_default()),
            ),
        };
        v["ilvl"] = json!({ "text": text, "on": i.min.is_some(), "toggle": i.toggle });
    }
    if let Some(g) = so.gem_level {
        lines.push(t(lang, &Msg::new("search.gem_level").p("level", fmt(g))));
    }
    // round 5: with the tier row present, the row states the tier; the line would repeat it
    let tier_row = so.filters.as_ref().is_some_and(|f| f.map_tier.is_some());
    if let Some((a, b)) = so.map_tier.filter(|_| !tier_row) {
        let range = match (a, b) {
            (Some(a), Some(b)) if a == b => fmt(a),
            (a, b) => format!(
                "{}–{}",
                a.map(fmt).unwrap_or_default(),
                b.map(fmt).unwrap_or_default()
            ),
        };
        lines.push(t(lang, &Msg::new("search.map_tier").p("range", range)));
    }
    // round 3: with the item-filter rows present, they state corruption and properties (named
    // through filter_key); the plain lines would repeat them with raw API ids
    let rows = so.filters.is_some();
    match so.corrupted.filter(|_| !rows) {
        Some(true) => lines.push(i18n::key(lang, "search.corrupted_yes")),
        Some(false) => lines.push(i18n::key(lang, "search.corrupted_no")),
        None => {}
    }
    for (name, min, max) in so.properties.iter().filter(|_| !rows) {
        let range = match (min, max) {
            (Some(a), Some(b)) => format!("{}–{}", fmt(*a), fmt(*b)),
            (Some(a), None) => format!("≥ {}", fmt(*a)),
            (None, Some(b)) => format!("≤ {}", fmt(*b)),
            (None, None) => String::new(),
        };
        lines.push(t(
            lang,
            &Msg::new("search.property")
                .p("name", name)
                .p("range", range),
        ));
    }
    for (ids, min, max) in &so.count_groups {
        let range = match (min, max) {
            (Some(a), Some(b)) => format!("min {} max {}", fmt(*a), fmt(*b)),
            (Some(a), None) => format!("min {}", fmt(*a)),
            (None, Some(b)) => format!("max {}", fmt(*b)),
            (None, None) => String::new(),
        };
        lines.push(t(
            lang,
            &Msg::new("search.count_group")
                .p("ids", ids.join(", "))
                .p("range", range),
        ));
    }
    v["lines"] = json!(lines);
    v
}

fn rarity_key(r: Option<&str>) -> &'static str {
    match r {
        Some("Normal") => "rarity.normal",
        Some("Magic") => "rarity.magic",
        Some("Rare") => "rarity.rare",
        Some("Unique") => "rarity.unique",
        Some("Gem") => "rarity.gem",
        Some("Currency") => "rarity.currency",
        _ => "rarity.item",
    }
}

/// The view-model as the page sees it, in a language: every message rendered here (F1).
pub fn view_json(m: Option<&PanelModel>, notes: &[Msg], now_ms: u64, lang: &str) -> Value {
    let Some(m) = m else {
        let notes: Vec<String> = notes.iter().map(|n| t(lang, n)).collect();
        return json!({ "open": false, "notes": notes, "rows": [], "pseudo": [], "prices": [] });
    };
    panel_json(m, now_ms, lang)
}

fn panel_json(m: &PanelModel, now_ms: u64, lang: &str) -> Value {
    let rows: Vec<Value> = m
        .rows
        .iter()
        .map(|r| {
            let integer = r.value.is_none_or(|v| v.fract() == 0.0);
            json!({
                "index": r.index,
                "checked": r.checked,
                "text": r.text,
                "stat_id": r.stat_id,
                "value": r.value,
                "min": r.min,
                "max": r.max,
                "step": if integer { 1.0 } else { 0.01 },
                "tier_label": r.tier_label.as_ref().map(|x| t(lang, x)),
                "tier_title": r.tier_title,
            })
        })
        .collect();
    let pseudo: Vec<Value> = m
        .pseudo
        .iter()
        .map(|p| {
            let msg = match (p.min, p.max) {
                (Some(a), Some(b)) => Msg::new("pseudo.min_max").p("min", fmt(a)).p("max", fmt(b)),
                (Some(a), None) => Msg::new("pseudo.min").p("min", fmt(a)),
                (None, Some(b)) => Msg::new("pseudo.max").p("max", fmt(b)),
                (None, None) => Msg::new("pseudo.sum"),
            }
            .p("id", &p.id)
            .p("sum", fmt(p.sum));
            json!({ "id": p.id, "text": t(lang, &msg) })
        })
        .collect();
    let prices: Vec<Value> = m
        .prices
        .iter()
        .map(|b| {
            let (kind, title) = price_title(b.kind);
            let lines: Vec<String> = b.lines.iter().map(|l| t(lang, l)).collect();
            json!({ "kind": kind, "title": i18n::key(lang, title), "lines": lines })
        })
        .collect();
    let rarity = Msg::new(rarity_key(m.rarity.as_deref()));
    let header = match &m.class_text {
        Some(c) => Msg::new("header.class").p("class", c),
        None => Msg::new("header.plain"),
    }
    .p("rarity", t(lang, &rarity))
    .p("name", &m.name_line);
    let mut notes: Vec<String> = m.notes.iter().map(|n| t(lang, n)).collect();
    if m.link_copied {
        notes.push(i18n::key(lang, "note.link_copied"));
    }
    json!({
        "open": true,
        // CL1: "Link copied." for the spirit's collapsed bubble too (its notes are in Details)
        "link_copied": m.link_copied,
        "header": t(lang, &header),
        "language": m.language,
        "realm": m.realm,
        "basic": m.basic,
        "error": m.error.as_ref().map(|e| t(lang, &error_msg(e))),
        "rate": rate_msg(m.rate, now_ms).map(|r| t(lang, &r)),
        "pseudo": pseudo,
        "rows": rows,
        "absorbed": m.absorbed,
        "unmatched": m.unmatched,
        "prices": prices,
        "notes": notes,
        "trade_link": m.trade_link,
        "search_id": m.search_id,
        "search": search_json(&m.search_options, m.class_text.as_deref(), lang),
        "result_status": m
            .result_status
            .as_deref()
            .map(|s| t(lang, &Msg::new("price.searched_as").k("status", status_key(s)))),
        "offer_available": m.offer_available,
        // B12a: Search is not offered, and why
        "search_disabled": m.search_disabled.then(|| i18n::key(lang, "search.needs_english_name")),
        // B13 S1: the item waits for Search
        "press_search": m.press_search.then(|| i18n::key(lang, "panel.press_search")),
        // C2: "Open the trade site" for what still needs an English name
        "open_site": matches!(&m.error, Some(ErrorState::NeedsEnglishName(_)))
            && !m.trade_link.is_empty(),
        // XR1: which listings-block line is which listing; XR4: only the expanded detail
        "listing_rows": m.listing_rows.iter().map(|(line, index)| json!({
            "line": line,
            "index": index,
            "expanded": m.expanded.as_ref().is_some_and(|(i, _)| i == index),
        })).collect::<Vec<_>>(),
        "detail": m.expanded.as_ref().map(|(i, d)| detail_json(m, *i, d.as_ref(), lang)),
        "lock_hint": (!m.listing_rows.is_empty()).then(|| i18n::key(lang, "xr.lock_hint")),
        // UL1, UL2, TD3, SC5
        "lines_line": m.lines.map(|(u, n)| t(lang, &Msg::new("ul.understood").p("understood", u).p("total", n))),
        "patch_day": m.patch_day.as_ref().map(|(ages, realm)| json!({
            "text": i18n::key(lang, "ul.patch_day"),
            "ages": ages.iter().map(|a| t(lang, a)).collect::<Vec<_>>(),
            "realm": realm,
        })),
        "unreadable": m.unreadable.map(|(s, n)| t(lang, &Msg::new("td.unreadable").p("skipped", s).p("all", n))),
        "newer_version": m.newer_version.then(|| t(
            lang,
            &Msg::new("sc.newer_version").p("url", appraiser_shell::opener::RELEASES_URL),
        )),
    })
}

/// B8: the chooser's options: the empty choice, the stored list, and the configured league
/// when it is not in that list, marked.
pub fn league_options(stored: &[String], configured: Option<&String>) -> Value {
    let mut v = vec![json!({"value": "", "unstored": false})];
    v.extend(
        stored
            .iter()
            .map(|l| json!({"value": l, "unstored": false})),
    );
    if let Some(c) = configured.filter(|c| !c.is_empty() && !stored.contains(c)) {
        v.push(json!({"value": c, "unstored": true}));
    }
    Value::Array(v)
}

pub fn get_view(app: &AppState) -> Value {
    let now = app.now_ms();
    let lang = app.language();
    let mut v = view_json(app.panel(), app.notes(), now, lang);
    let s = app.settings();
    v["language"] = json!(lang);
    v["item_language"] = json!(app.panel().and_then(|m| m.language.clone()));
    v["locked"] = json!(app.panel_locked());
    v["display_currency"] = json!(app.display_currency());
    v["message"] = json!(app.message().map(|m| t(lang, m)));
    // round (s) UP3: a newer release, with or without an item
    v["update"] = app.update_view();
    // item compare: only with a saved build (CP9: otherwise no `compare` key at all)
    if let Some(c) = app.compare_view() {
        v["compare"] = c;
    }
    // B1-2, B1-3: the league step, with the stored list for the chooser
    if app.panel().and_then(|m| m.error.as_ref()) == Some(&ErrorState::NeedLeague) {
        v["need_league"] = json!({ "leagues": app.stored_leagues(&app.settings().realm) });
        v["trade_link"] = json!("");
    }
    // B2-2: the Traditional Chinese lists are missing
    if matches!(
        app.panel().and_then(|m| m.error.as_ref()),
        Some(ErrorState::NeedZhData(_))
    ) {
        v["need_zh_data"] = json!(true);
    }
    v["focused"] = json!(app.focus_state() == FocusState::Panel);
    // the spirit spec (S-B, S-C): only where the spirit presents
    if let Some(sp) = app.spirit_view() {
        v["spirit"] = sp;
    }
    v["mode"] = json!(match app.panel_mode() {
        PanelMode::Overlay => "overlay",
        PanelMode::Window => "window",
    });
    // RA2: validated values only; the page applies them through setProperty
    v["appearance"] = json!({
        "theme": s.theme,
        "accent": s.accent,
        "font_size": s.font_size,
        "panel_width": s.panel_width,
        "background_brightness": s.background_brightness,
        "panel_opacity": s.panel_opacity,
        "background": app.background(),
    });
    let realm = s.realm.clone();
    let rate = app
        .panel()
        .and_then(|m| rate_msg(m.rate, now))
        .unwrap_or_else(|| Msg::new("rate.idle"));
    let stored = app.stored_leagues(&realm);
    v["menu"] = json!({
        "open": app.menu_is_open(),
        "realm": realm,
        "league": s.leagues.get(&realm).cloned().unwrap_or_default(),
        "leagues": stored,
        "league_options": league_options(&stored, s.leagues.get(&realm)),
        "rate_state": t(lang, &rate),
        "rate": t(lang, &app.cached_divine_rate().unwrap_or_else(|| Msg::new("menu.divine_rate_none"))),
        "ui_language": s.ui_language,
        // UL3, UL4
        "data_line": app.data_line(),
        "update_lists": i18n::key(lang, "menu.update_lists"),
    });
    v
}

/// Largest base64 text `set_background` takes (2 MB of bytes).
pub const MAX_BACKGROUND_B64: usize = (2 * 1024 * 1024usize).div_ceil(3) * 4;

/// The settings window's background (owner's addition to 4.2): a closed set, `set` with the
/// file's bytes as base64 or `remove`; no path, no name. Bad input writes nothing.
pub fn set_background(app: &mut AppState, action: Value) -> Result<Value, String> {
    closed_set(
        &action,
        "action",
        &[("set", &["data_b64"]), ("remove", &[])],
    )?;
    let lang = app.language();
    let refuse = |k: &str| i18n::key(lang, k);
    match action["action"].as_str().unwrap_or("") {
        "set" => {
            let b64 = action["data_b64"]
                .as_str()
                .ok_or_else(|| refuse("err.background_data"))?;
            if b64.len() > MAX_BACKGROUND_B64 + 4 {
                return Err(refuse("err.background_too_large"));
            }
            let bytes = appraiser_shell::background::decode_base64(b64)
                .ok_or_else(|| refuse("err.background_data"))?;
            app.set_background(Some(&bytes)).map_err(|m| t(lang, &m))?;
        }
        _ => app.set_background(None).map_err(|m| t(lang, &m))?,
    }
    Ok(get_settings(app))
}

/// F1-3: the active language and its table.
pub fn get_strings(app: &AppState) -> Value {
    let lang = app.language();
    json!({ "language": lang, "strings": i18n::table(lang) })
}

/// Parses and checks one action from the page.
pub fn parse_action(app: &AppState, action: Value) -> Result<UiAction, String> {
    closed_set(
        &action,
        "action",
        &[
            ("toggle", &["index"]),
            ("set_bound", &["index", "min", "max"]),
            ("search", &[]),
            ("trade", &[]),
            ("report", &[]),
            ("close", &[]),
            ("pin", &[]),
            ("focus_game", &[]),
            ("drag_to", &["x", "y"]),
            ("set_league", &["league"]),
            ("refresh_leagues", &[]),
            ("refresh_data", &["realm"]),
            ("set_display_currency", &["currency"]),
            ("set_status", &["status"]),
            ("set_rarity", &["rarity"]),
            ("set_price_currency", &["currency"]),
            ("set_ilvl_filter", &["on"]),
            ("select_all", &[]),
            ("clear_all", &[]),
            ("copy_link", &[]),
            ("search_as", &["status"]),
            ("set_base", &["on"]),
            ("set_filter", &["name", "on"]),
            ("set_filter_bound", &["name", "min"]),
            ("set_corrupted", &["value"]),
            ("expand_listing", &["index"]),
            ("collapse_listing", &[]),
            ("choose_unique", &["index"]),
            ("update_open", &[]),
            ("update_skip", &[]),
            ("update_later", &[]),
            ("spirit_size", &["w", "h", "scale"]),
            ("spirit_details", &["open"]),
        ],
    )?;
    let a: UiAction = serde_json::from_value(action).map_err(|e| format!("bad action: {e}"))?;
    let has_row = |i: usize| {
        app.panel()
            .is_some_and(|m| m.rows.iter().any(|r| r.index == i))
    };
    let bad = |x: f64| !x.is_finite() || x.abs() > 1e9;
    match &a {
        UiAction::Toggle { index } | UiAction::SetBound { index, .. } if !has_row(*index) => {
            return Err(format!("no modifier {index}"));
        }
        UiAction::SetBound { min, max, .. } if min.is_some_and(bad) || max.is_some_and(bad) => {
            return Err("bounds must be finite numbers".into());
        }
        UiAction::DragTo { x, y } if bad(*x) || bad(*y) || x.abs() > 1e6 || y.abs() > 1e6 => {
            return Err("a position must be finite".into());
        }
        UiAction::SetStatus { status } | UiAction::SearchAs { status }
            if !STATUS_OPTIONS.contains(&status.as_str()) =>
        {
            return Err(format!("unknown listing type {status}"));
        }
        UiAction::SetRarity { rarity } if !RARITY_CHOICES.contains(&rarity.as_str()) => {
            return Err(format!("unknown rarity {rarity}"));
        }
        UiAction::SetPriceCurrency { currency }
            if !PRICE_CURRENCIES.contains(&currency.as_str()) =>
        {
            return Err(format!("unknown buyout currency {currency}"));
        }
        UiAction::SetStatus { .. }
        | UiAction::SetPriceCurrency { .. }
        | UiAction::SearchAs { .. }
            if app.panel().is_some_and(|m| !m.search_options.item_search) =>
        {
            // LT4, PC3: no listing-type or currency control on an exchange check
            return Err("not offered for a bulk-exchange check".into());
        }
        UiAction::SetRarity { .. }
            if app
                .panel()
                .is_some_and(|m| m.search_options.rarity_choice.is_none()) =>
        {
            return Err("no rarity choice for this item".into());
        }
        UiAction::SetIlvlFilter { .. }
            if !app
                .panel()
                .is_some_and(|m| m.search_options.ilvl.as_ref().is_some_and(|i| i.toggle)) =>
        {
            return Err("no item-level choice for this item".into());
        }
        // C1/T6: a closed set of names, each a row the item has, and range-checked minimums
        UiAction::SetFilter { name, .. } | UiAction::SetFilterBound { name, .. }
            if !app.panel().is_some_and(|m| has_filter_row(m, name)) =>
        {
            return Err(format!("no item filter {name} for this item"));
        }
        // UD3: a disabled row takes nothing
        UiAction::SetFilter { name, .. } | UiAction::SetFilterBound { name, .. }
            if app.panel().is_some_and(|m| {
                m.search_options.filters.as_ref().is_some_and(|f| {
                    f.unrevealed
                        .iter()
                        .chain(&f.uses)
                        .any(|r| &r.name == name && r.disabled)
                })
            }) =>
        {
            return Err(format!("{name} is not searchable on this realm"));
        }
        UiAction::SetFilterBound { name, min } if !appraiser_shell::model::bound_ok(name, *min) => {
            return Err(format!("{name}: minimum out of range"));
        }
        // U4/U5: an index of a candidate on show, or the one past them ("none of these")
        UiAction::ChooseUnique { index }
            if !app.panel().is_some_and(|m| {
                m.search_options
                    .zh_unique
                    .as_ref()
                    .is_some_and(|u| *index <= u.candidates.len())
            }) =>
        {
            return Err(format!("no unique candidate {index}"));
        }
        // B12a: no item search that names no item
        UiAction::Search | UiAction::SearchAs { .. }
            if app.panel().is_some_and(|m| m.search_disabled) =>
        {
            return Err("this item cannot be searched without its English name".into());
        }
        // C1: an index of a listing row on show, nothing else
        UiAction::ExpandListing { index }
            if !app
                .panel()
                .is_some_and(|m| m.listing_rows.iter().any(|(_, l)| l == index)) =>
        {
            return Err(format!("no listing {index}"));
        }
        UiAction::SetCorrupted { value }
            if !["any", "yes", "no"].contains(&value.as_str())
                || app
                    .panel()
                    .is_none_or(|m| m.search_options.filters.is_none()) =>
        {
            return Err("corrupted takes any, yes or no on an equipment check".into());
        }
        _ => {}
    }
    Ok(a)
}

pub fn act(app: &mut AppState, action: Value) -> Result<Value, String> {
    let a = parse_action(app, action)?;
    // round (s) UP3: the update strip shows with or without an item
    match a {
        UiAction::UpdateOpen => return update_choice(app, "open"),
        UiAction::UpdateSkip => return update_choice(app, "skip"),
        UiAction::UpdateLater => return update_choice(app, "later"),
        // the spirit's size and pixel ratio arrive with or without an item (S-A)
        UiAction::SpiritSize { w, h, scale } => {
            app.spirit_size(w, h, scale)?;
            return Ok(get_view(app));
        }
        _ => {}
    }
    if app.panel().is_none() {
        return Err("no panel is open".into());
    }
    match a {
        UiAction::Toggle { index } => app.act(PanelAction::Toggle(index)),
        UiAction::SetBound { index, min, max } => {
            app.act(PanelAction::SetBound { index, min, max })
        }
        UiAction::Search => app.act(PanelAction::Search),
        UiAction::Trade => app.act(PanelAction::Trade),
        UiAction::Report => app.act(PanelAction::Report),
        UiAction::Close => app.act(PanelAction::Close),
        UiAction::Pin => app.pin(),
        UiAction::FocusGame => app.focus_game(),
        // the spirit stays at its anchor in this round (owner decision D4)
        UiAction::DragTo { .. } if app.presenter() == Presenter::Spirit => {
            return Err("the spirit is not dragged; choose its position in the settings".into());
        }
        UiAction::DragTo { x, y } => {
            app.drag_to(x, y);
        }
        UiAction::SpiritDetails { open } => app.spirit_details(open)?,
        UiAction::SpiritSize { .. } => {}
        UiAction::SetLeague { league } => app.choose_league(&league)?,
        UiAction::RefreshLeagues => app.refresh_leagues(),
        UiAction::RefreshData { realm } => app.refresh_data(&realm)?,
        UiAction::SetDisplayCurrency { currency } => app.set_display_currency(&currency)?,
        UiAction::SetStatus { status } => app.act(PanelAction::SetStatus(status)),
        UiAction::SetRarity { rarity } => app.act(PanelAction::SetRarity(rarity)),
        UiAction::SetPriceCurrency { currency } => app.act(PanelAction::SetPriceCurrency(currency)),
        UiAction::SetIlvlFilter { on } => app.act(PanelAction::SetIlvlFilter(on)),
        UiAction::SelectAll => app.act(PanelAction::SelectAll),
        UiAction::ClearAll => app.act(PanelAction::ClearAll),
        UiAction::CopyLink => app.copy_link()?,
        UiAction::SearchAs { status } => app.act(PanelAction::SearchAs(status)),
        UiAction::SetBase { on } => app.act(PanelAction::SetBase(on)),
        UiAction::SetFilter { name, on } => app.act(PanelAction::SetFilter { name, on }),
        UiAction::SetFilterBound { name, min } => {
            app.act(PanelAction::SetFilterBound { name, min })
        }
        UiAction::ExpandListing { index } => app.expand_listing(Some(index))?,
        UiAction::CollapseListing => app.expand_listing(None)?,
        UiAction::ChooseUnique { index } => app.act(PanelAction::ChooseUnique(index)),
        UiAction::UpdateOpen | UiAction::UpdateSkip | UiAction::UpdateLater => {}
        UiAction::SetCorrupted { value } => {
            app.act(PanelAction::SetCorrupted(match value.as_str() {
                "yes" => Some(true),
                "no" => Some(false),
                _ => None,
            }))
        }
    }
    Ok(get_view(app))
}

fn update_choice(app: &mut AppState, choice: &str) -> Result<Value, String> {
    app.update_choice(choice)?;
    Ok(get_view(app))
}

/// The paste window's first step: item text opens the panel at once; a build code is handed to
/// the engine worker and waited for without the state (edit 1).
pub enum PasteStep {
    Done(Result<Value, String>),
    /// The build's generation, and where the engine's answer comes.
    Wait(u64, std::sync::mpsc::Receiver<crate::compare::LoadOutcome>),
}

/// Classifies the pasted text (edit 2, in Rust only) and does what needs no engine answer.
pub fn paste_begin(app: &mut AppState, text: String) -> PasteStep {
    use appraiser_engine::buildcode::{classify, code_shaped, Pasted};
    let lang = app.language();
    let refuse = |m: Msg| PasteStep::Done(Err(t(lang, &m)));
    if text.len() > MAX_PASTE {
        // a build code past the limit says so in its own words
        if code_shaped(&text) {
            return refuse(Msg::new("build.too_large").p("kb", MAX_PASTE / 1024));
        }
        return PasteStep::Done(Err(format!(
            "the text is longer than {} KB",
            MAX_PASTE / 1024
        )));
    }
    match classify(&text) {
        Pasted::NotCode => PasteStep::Done(
            app.open_item(&text)
                .map_err(|e| e.text())
                .map(|_| get_view(app)),
        ),
        Pasted::Url => refuse(Msg::new("build.url")),
        Pasted::Poe1 => refuse(Msg::new("build.poe1")),
        Pasted::Unreadable => refuse(Msg::new("build.not_read")),
        Pasted::TooLarge => refuse(Msg::new("build.too_large").p("kb", MAX_PASTE / 1024)),
        Pasted::Build(code) => match app.submit_build(code) {
            Ok((gen, rx)) => PasteStep::Wait(gen, rx),
            Err(m) => refuse(m),
        },
    }
}

/// The paste window's last step: the engine's answer for generation `gen` (or none within
/// `PASTE_WAIT`) to `{build: {line, facts}}` or the message.
pub fn paste_finish(
    app: &mut AppState,
    gen: u64,
    answer: Option<crate::compare::LoadOutcome>,
) -> Result<Value, String> {
    use crate::compare::LoadOutcome;
    // the worker sends its event before the reply: the build is adopted here
    app.poll_engine();
    let lang = app.language();
    match answer {
        Some(LoadOutcome::Loaded(_)) if app.build_gen() == Some(gen) => {
            Ok(json!({ "build": app.build_view() }))
        }
        // loaded, but `build.txt` could not be written: not saved, not adopted
        Some(LoadOutcome::Loaded(_)) => Err(t(lang, &Msg::new("build.not_saved"))),
        Some(LoadOutcome::Unreadable) | Some(LoadOutcome::Refused { newer: false, .. }) => {
            Err(t(lang, &Msg::new("build.not_read")))
        }
        // phase 3a, edit 1: made with a newer Path of Building; not saved
        Some(LoadOutcome::Refused { newer: true, pob }) => {
            Err(t(lang, &crate::compare::newer_msg(pob.as_deref())))
        }
        Some(LoadOutcome::Failed { .. }) => Err(t(lang, &Msg::new("build.load_failed"))),
        // the wait ran out just as the timer thread adopted and wrote the build: it is saved
        None if app.build_gen() == Some(gen) => Ok(json!({ "build": app.build_view() })),
        None => {
            // the window says "not saved", so a late answer must not save it (review item 1)
            app.abandon_build(gen);
            Err(t(lang, &Msg::new("build.load_failed")))
        }
    }
}

/// `paste_parse` on a state the caller holds (tests, the self-test): waits for a build's load
/// while holding it.
pub fn paste_parse(app: &mut AppState, text: String) -> Result<Value, String> {
    match paste_begin(app, text) {
        PasteStep::Done(r) => r,
        PasteStep::Wait(gen, rx) => {
            let answer = rx.recv_timeout(crate::compare::PASTE_WAIT).ok();
            paste_finish(app, gen, answer)
        }
    }
}

/// `paste_parse` as the app runs it (edit 1): the lock is taken to classify and submit, released
/// while the engine loads the build, and taken again for the answer.
pub fn paste_parse_shared(
    state: &std::sync::Mutex<AppState>,
    text: String,
) -> Result<Value, String> {
    let lock = || state.lock().unwrap_or_else(|e| e.into_inner());
    let step = paste_begin(&mut lock(), text);
    match step {
        PasteStep::Done(r) => r,
        PasteStep::Wait(gen, rx) => {
            let answer = rx.recv_timeout(crate::compare::PASTE_WAIT).ok();
            paste_finish(&mut lock(), gen, answer)
        }
    }
}

/// Current settings, the file's path, the stored leagues, restart notes (UI12, RB).
pub fn get_settings(app: &AppState) -> Value {
    app.settings_view()
}

pub fn refresh_leagues(app: &mut AppState) -> Result<(), String> {
    app.refresh_leagues();
    Ok(())
}

/// A patch for `apply_patch` (C4-1): the new settings view and the fields that wait for a
/// restart, or the field errors.
pub fn set_settings(app: &mut AppState, patch: Value) -> Result<Value, Value> {
    if patch.to_string().len() > crate::hub::MAX_PATCH {
        return Err(json!({"errors": [{"field": "patch", "message": "larger than 16 KB"}]}));
    }
    match app.set_settings(&patch) {
        Ok(restart) => {
            let mut v = app.settings_view();
            v["restart"] = json!(restart);
            Ok(v)
        }
        Err(e) => Err(app.field_errors_json(&e)),
    }
}

/// Log lines by category and text (LG3).
pub fn get_log(app: &AppState, filter: Value) -> Result<Value, String> {
    let obj = filter.as_object().ok_or("must be an object")?;
    if let Some(k) = obj.keys().find(|k| *k != "category" && *k != "text") {
        return Err(format!("unexpected field {k}"));
    }
    let cat = match obj.get("category") {
        None | Some(Value::Null) => None,
        Some(Value::String(c)) => {
            Some(LogCategory::parse(c).ok_or_else(|| format!("unknown category {c}"))?)
        }
        _ => return Err("category must be text".into()),
    };
    let text = match obj.get("text") {
        None | Some(Value::Null) => "",
        Some(Value::String(t)) if t.chars().count() <= MAX_FILTER => t.as_str(),
        Some(Value::String(_)) => return Err("the filter is longer than 200 characters".into()),
        _ => return Err("text must be text".into()),
    };
    Ok(json!({ "lines": app.log_lines(cat, text) }))
}

/// The floating menu's entries (FM, C4-1).
pub fn menu_action(app: &mut AppState, action: Value) -> Result<Value, String> {
    closed_set(
        &action,
        "action",
        &[
            ("open_paste", &[]),
            ("open_settings", &[]),
            ("open_log", &[]),
            ("set_league", &["league"]),
            ("refresh_leagues", &[]),
            ("refresh_data", &["realm"]),
            ("set_ui_language", &["language"]),
            ("close", &[]),
            // round (s) UP3, UP4, PD1 (the settings window's buttons)
            ("check_updates", &[]),
            ("update_open", &[]),
            ("update_skip", &[]),
            ("update_later", &[]),
            ("open_releases", &[]),
            ("open_issues", &[]),
            // item compare (edit 8): the settings window's "Remove build"
            ("remove_build", &[]),
            // item compare phase 3a (edit 5): the settings window's main-skill choice
            ("set_main_group", &["index"]),
        ],
    )?;
    match action["action"].as_str().unwrap_or("") {
        "set_ui_language" => {
            let l = action["language"].as_str().ok_or("language must be text")?;
            if !["auto", "en", "zh-TW"].contains(&l) {
                return Err(format!("unknown language {l}"));
            }
            // F1-2: through apply_patch; takes effect at once
            app.set_settings(&json!({"ui_language": l})).map_err(|e| {
                e.iter()
                    .map(|f| f.message.clone())
                    .collect::<Vec<_>>()
                    .join("; ")
            })?;
        }
        "open_paste" => app.request_window(WindowRequest::Show("paste")),
        "open_settings" => app.request_window(WindowRequest::Show("settings")),
        "open_log" => app.request_window(WindowRequest::Show("log")),
        "refresh_leagues" => app.refresh_leagues(),
        "refresh_data" => {
            let realm = action["realm"].as_str().ok_or("realm must be text")?;
            app.refresh_data(realm)?;
        }
        "close" => app.menu_closed(),
        "check_updates" => {
            app.check_updates_now();
        }
        "update_open" => app.update_choice("open")?,
        "update_skip" => app.update_choice("skip")?,
        "update_later" => app.update_choice("later")?,
        "open_releases" => app.open_project_page("releases")?,
        "open_issues" => app.open_project_page("issues")?,
        "remove_build" => app.remove_build(),
        "set_main_group" => {
            // a JSON whole number only (as `expand_listing`): not 1.0, a string, a bool or null
            let index = action["index"]
                .as_u64()
                .ok_or("index must be a whole number")?;
            app.set_main_group(index)?;
        }
        "set_league" => {
            let league = action["league"].as_str().ok_or("league must be text")?;
            let realm = app.settings().realm.clone();
            // FM4: through apply_patch, so only a stored league is accepted
            app.set_settings(&json!({"leagues": {realm: league}}))
                .map_err(|e| {
                    e.iter()
                        .map(|f| f.message.clone())
                        .collect::<Vec<_>>()
                        .join("; ")
                })?;
        }
        _ => return Err("unknown action".into()),
    }
    Ok(get_view(app))
}

/// The localhost page (C4-1): start (opens the browser itself), stop, status. The token and the
/// URL never come back to the page.
pub fn localhost(app: &mut AppState, action: Value) -> Result<Value, String> {
    closed_set(
        &action,
        "action",
        &[("start", &[]), ("stop", &[]), ("status", &[])],
    )?;
    match action["action"].as_str().unwrap_or("") {
        "start" => {
            app.localhost_start()?;
        }
        "stop" => app.localhost_stop(),
        _ => {}
    }
    Ok(json!({ "running": app.localhost_running() }))
}
