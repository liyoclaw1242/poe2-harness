//! The panel view-model (PM): plain data built from the core's results, and the actions that
//! change it. Nothing here sends a request; actions return what the application should do.

use appraiser_core::item::Item;
use appraiser_core::link::{query_link_realm, search_link_realm};
use appraiser_core::msg::Msg;
use appraiser_core::query::{
    build_query, filter_bounds, BuiltQuery, ModSelection, QueryOptions, Realm,
};
use appraiser_core::tiers::TierInference;
use appraiser_core::Num;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq)]
pub struct ModRow {
    /// 1-based modifier index.
    pub index: usize,
    pub checked: bool,
    pub text: String,
    pub stat_id: Option<String>,
    pub value: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// B10-2: the short tier line (`T4 / 4 (9–12)`), a message for the active language.
    pub tier_label: Option<Msg>,
    /// B10-2: the PoB mod key and affix name, shown only as a hover title.
    pub tier_title: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PseudoView {
    pub id: String,
    pub sum: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PriceKind {
    Ninja,
    Listings,
    Converted,
    Exchange,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PriceBlock {
    pub kind: PriceKind,
    pub lines: Vec<Msg>,
}

/// Rate-limit state shown in the panel (PM6).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RateState {
    #[default]
    Idle,
    /// Waiting up to 60 s; the request goes out by itself when the time is reached.
    Waiting { deadline_ms: u64 },
    /// More than 60 s: no automatic retry; Search works again after the time.
    Blocked { until_ms: u64 },
}

impl RateState {
    /// Whole seconds left, rounded up.
    pub fn countdown_s(&self, now_ms: u64) -> Option<u64> {
        match self {
            RateState::Idle => None,
            RateState::Waiting { deadline_ms: t } | RateState::Blocked { until_ms: t } => {
                Some(t.saturating_sub(now_ms).div_ceil(1000))
            }
        }
    }
}

/// Error states with their text (PM7). Never a panic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErrorState {
    /// B1-2: no league, or one not in the stored list; nothing is requested.
    NeedLeague,
    /// B2-2: Traditional Chinese text without the TW lists; the command to fetch them.
    NeedZhData(String),
    NoDataPack(String),
    Unsupported(String),
    Challenge {
        message: String,
        link: String,
    },
    InvalidLimit(String),
    Network(String),
}

impl ErrorState {
    pub fn text(&self) -> String {
        match self {
            ErrorState::NeedLeague => "Choose a league first".to_string(),
            ErrorState::NeedZhData(cmd) => format!(
                "The Traditional Chinese lists are missing; download them now or run: {cmd}"
            ),
            ErrorState::NoDataPack(cmd) => {
                format!("No data pack was found. Generate one with: {cmd}")
            }
            ErrorState::Unsupported(m) => format!("Not supported: {m}"),
            ErrorState::Challenge { message, link } => {
                format!("{message}. No retry; open the trade site in your browser: {link}")
            }
            ErrorState::InvalidLimit(m) => format!("Stopped: {m}"),
            ErrorState::Network(m) => format!("Network error: {m}"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PanelModel {
    pub header: String,
    pub language: Option<String>,
    pub realm: String,
    pub basic: bool,
    pub pseudo: Vec<PseudoView>,
    pub rows: Vec<ModRow>,
    pub absorbed: Vec<String>,
    pub unmatched: Vec<String>,
    pub prices: Vec<PriceBlock>,
    /// The item's rarity (canonical English word), its name and base, and its copied class.
    pub rarity: Option<String>,
    pub name_line: String,
    pub class_text: Option<String>,
    pub notes: Vec<Msg>,
    pub rate: RateState,
    pub error: Option<ErrorState>,
    pub request_preview: String,
    pub trade_link: String,
    pub search_id: Option<String>,
}

/// What the user did in the panel (UI1).
#[derive(Clone, Debug, PartialEq)]
pub enum PanelAction {
    Toggle(usize),
    SetBound {
        index: usize,
        min: Option<f64>,
        max: Option<f64>,
    },
    /// One step of a bound by the step buttons.
    Step {
        index: usize,
        up: bool,
    },
    Search,
    Trade,
    Report,
    Close,
}

/// What the application should do after an action.
#[derive(Clone, Debug, PartialEq)]
pub enum PanelEffect {
    Nothing,
    Search { league: String, body: String },
    Open(String),
    Report,
    Close,
}

/// A poe.ninja request on open.
#[derive(Clone, Debug, PartialEq)]
pub enum NinjaRequest {
    Items {
        kind: String,
        name: String,
        base: Option<String>,
    },
    Exchange {
        kind: String,
        name: String,
    },
}

/// What opening an item sends at once (PM2).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OpenPlan {
    pub ninja: Option<NinjaRequest>,
    pub search: bool,
    pub exchange: bool,
}

pub fn open_plan(item: &Item, realm: Realm, static_group: Option<&str>) -> OpenPlan {
    use appraiser_core::ninja::{exchange_type_for, item_type_for_class};
    let rarity = item.rarity.as_deref().unwrap_or("");
    let stackable = rarity == "Currency" || item.stack_size.is_some();
    let mut plan = OpenPlan::default();
    if rarity == "Unique" && !item.unidentified {
        plan.search = true;
        if realm == Realm::Intl {
            if let Some(kind) = item.item_class.as_deref().and_then(item_type_for_class) {
                plan.ninja = Some(NinjaRequest::Items {
                    kind: kind.to_string(),
                    name: item.name.clone().unwrap_or_default(),
                    base: item.base_type.clone(),
                });
            }
        }
    } else if stackable {
        match realm {
            Realm::Intl => {
                plan.ninja = Some(NinjaRequest::Exchange {
                    kind: exchange_type_for(static_group).to_string(),
                    name: item.base_type.clone().unwrap_or_default(),
                })
            }
            Realm::Tw => plan.exchange = true,
        }
    }
    plan
}

fn header_line(item: &Item) -> String {
    let mut s = item.rarity.clone().unwrap_or_else(|| "Item".into());
    match (&item.name, &item.base_type) {
        (Some(n), Some(b)) => s.push_str(&format!(" {n}, {b}")),
        (None, Some(b)) => s.push_str(&format!(" {b}")),
        (Some(n), None) => s.push_str(&format!(" {n}")),
        (None, None) => {}
    }
    if let Some(c) = item.item_class.as_ref().or(item.item_class_text.as_ref()) {
        s.push_str(&format!(" ({c})"));
    }
    s
}

/// One open panel: the item, its options and the model.
pub struct PanelSession {
    text: String,
    item: Item,
    tiers: Vec<TierInference>,
    opts: QueryOptions,
    league: String,
    custom: bool,
    selected: BTreeSet<usize>,
    overrides: BTreeMap<usize, (Option<f64>, Option<f64>)>,
    built: BuiltQuery,
    body: Value,
    model: PanelModel,
}

impl PanelSession {
    pub fn new(
        text: String,
        item: Item,
        tiers: Vec<TierInference>,
        opts: QueryOptions,
        league: String,
    ) -> Result<PanelSession, ErrorState> {
        let built =
            build_query(&item, &opts).map_err(|e| ErrorState::Unsupported(e.to_string()))?;
        let selected = built.filters.iter().map(|f| f.index).collect();
        let body = built.body.clone();
        let mut s = PanelSession {
            text,
            item,
            tiers,
            opts,
            league,
            custom: false,
            selected,
            overrides: BTreeMap::new(),
            built,
            body,
            model: PanelModel::default(),
        };
        s.rebuild();
        Ok(s)
    }

    fn rebuild(&mut self) {
        let mut opts = self.opts.clone();
        if self.custom {
            opts.mods = ModSelection::Indices(self.selected.iter().copied().collect());
        }
        if let Ok(b) = build_query(&self.item, &opts) {
            self.built = b;
        }
        let mut body = self.built.body.clone();
        for (index, (min, max)) in &self.overrides {
            let Some(row) = self.built.filters.iter().find(|f| f.index == *index) else {
                continue;
            };
            if let Some(groups) = body["query"]["stats"].as_array_mut() {
                for g in groups {
                    for f in g["filters"].as_array_mut().into_iter().flatten() {
                        if f["id"] == row.id {
                            let mut v = serde_json::Map::new();
                            if let Some(m) = min {
                                v.insert("min".into(), json!(Num(*m)));
                            }
                            if let Some(m) = max {
                                v.insert("max".into(), json!(Num(*m)));
                            }
                            if v.is_empty() {
                                f.as_object_mut().map(|o| o.remove("value"));
                            } else {
                                f["value"] = Value::Object(v);
                            }
                        }
                    }
                }
            }
        }
        self.body = body;
        self.refresh_model();
    }

    fn refresh_model(&mut self) {
        let item = &self.item;
        let m = &mut self.model;
        m.header = header_line(item);
        m.language = item.language.map(|l| match l {
            appraiser_core::lang::Language::En => "en".to_string(),
            appraiser_core::lang::Language::ZhTw => "zh-TW".to_string(),
        });
        m.realm = self.opts.realm.name().to_string();
        m.basic = self.built.basic;
        m.pseudo = self
            .built
            .pseudo
            .iter()
            .map(|p| PseudoView {
                id: p.id.clone(),
                sum: p.sum.0,
                min: p.min.map(|x| x.0),
                max: p.max.map(|x| x.0),
            })
            .collect();
        m.rows = item
            .modifiers
            .iter()
            .enumerate()
            .map(|(i, md)| {
                let index = i + 1;
                let row = self.built.filters.iter().find(|f| f.index == index);
                let value = md.stat.as_ref().and_then(|s| s.value).map(|v| v.0);
                let (min, max) = match self.overrides.get(&index) {
                    Some(o) => *o,
                    None => match row {
                        Some(r) => (r.min.map(|x| x.0), r.max.map(|x| x.0)),
                        None => {
                            let b = value.map(|v| filter_bounds(v, self.opts.tolerance_pct));
                            (
                                b.and_then(|b| b.min.map(|x| x.0)),
                                b.and_then(|b| b.max.map(|x| x.0)),
                            )
                        }
                    },
                };
                let tier = self.tiers.iter().find(|t| t.index == index);
                let tier_label = tier.map(|t| match t.candidates.first() {
                    Some(c) => {
                        let range = c
                            .range
                            .iter()
                            .map(|r| {
                                if r[0] == r[1] {
                                    fmt_num(r[0])
                                } else {
                                    format!("{}–{}", fmt_num(r[0]), fmt_num(r[1]))
                                }
                            })
                            .collect::<Vec<_>>()
                            .join(", ");
                        Msg::new("tier.label")
                            .p("tier", c.tier)
                            .p("count", c.tier_count)
                            .p("range", range)
                    }
                    None => Msg::new("tier.unknown"),
                });
                let tier_title = tier
                    .and_then(|t| t.candidates.first())
                    .map(|c| format!("{} ({}, {})", c.key, c.affix_name, c.affix_type));
                ModRow {
                    index,
                    checked: row.is_some(),
                    text: md.lines.join(" "),
                    stat_id: md.stat.as_ref().map(|s| s.id.clone()),
                    value,
                    min,
                    max,
                    tier_label,
                    tier_title,
                }
            })
            .collect();
        m.absorbed = self
            .built
            .absorbed
            .iter()
            .filter_map(|(i, pid)| {
                item.modifiers
                    .get(i - 1)
                    .map(|md| format!("[{i}] {} -> {pid}", md.lines.join(" ")))
            })
            .collect();
        m.unmatched = item.unmatched.iter().map(|u| u.text.clone()).collect();
        m.notes = self.built.messages.clone();
        m.rarity = item.rarity.clone();
        m.name_line = match (&item.name, &item.base_type) {
            (Some(n), Some(b)) => format!("{n}, {b}"),
            (None, Some(b)) => b.clone(),
            (Some(n), None) => n.clone(),
            (None, None) => String::new(),
        };
        m.class_text = item.item_class_text.clone().or(item.item_class.clone());
        m.request_preview = self.body.to_string();
        m.trade_link = match &m.search_id {
            Some(id) => search_link_realm(self.opts.realm, &self.league, id),
            None => query_link_realm(self.opts.realm, &self.league, &m.request_preview),
        };
    }

    pub fn model(&self) -> &PanelModel {
        &self.model
    }

    pub fn item(&self) -> &Item {
        &self.item
    }

    pub fn item_text(&self) -> &str {
        &self.text
    }

    pub fn league(&self) -> &str {
        &self.league
    }

    pub fn realm(&self) -> Realm {
        self.opts.realm
    }

    /// The current request body.
    pub fn body(&self) -> String {
        self.body.to_string()
    }

    pub fn body_json(&self) -> &Value {
        &self.body
    }

    pub fn apply(&mut self, action: &PanelAction) -> PanelEffect {
        match action {
            PanelAction::Toggle(i) => {
                self.custom = true;
                if !self.selected.remove(i) {
                    self.selected.insert(*i);
                }
                self.rebuild();
                PanelEffect::Nothing
            }
            PanelAction::SetBound { index, min, max } => {
                self.overrides.insert(*index, (*min, *max));
                self.rebuild();
                PanelEffect::Nothing
            }
            PanelAction::Step { index, up } => {
                let Some(row) = self.model.rows.iter().find(|r| r.index == *index).cloned() else {
                    return PanelEffect::Nothing;
                };
                let integer = row.value.is_none_or(|v| v.fract() == 0.0);
                let step = if integer { 1.0 } else { 0.01 };
                let d = if *up { step } else { -step };
                let round = |x: f64| (x * 100.0).round() / 100.0;
                let (min, max) = match (row.min, row.max) {
                    (Some(m), mx) => (Some(round(m + d)), mx),
                    (None, Some(m)) => (None, Some(round(m + d))),
                    (None, None) => (row.value.map(|v| round(v + d)), None),
                };
                self.overrides.insert(*index, (min, max));
                self.rebuild();
                PanelEffect::Nothing
            }
            PanelAction::Search => PanelEffect::Search {
                league: self.league.clone(),
                body: self.body(),
            },
            PanelAction::Trade => PanelEffect::Open(self.model.trade_link.clone()),
            PanelAction::Report => PanelEffect::Report,
            PanelAction::Close => PanelEffect::Close,
        }
    }

    pub fn set_search_id(&mut self, id: String) {
        self.model.search_id = Some(id);
        self.refresh_model();
    }

    pub fn set_rate(&mut self, r: RateState) {
        self.model.rate = r;
    }

    pub fn set_error(&mut self, e: Option<ErrorState>) {
        self.model.error = e;
    }

    pub fn push_price(&mut self, b: PriceBlock) {
        self.model.prices.retain(|x| x.kind != b.kind);
        self.model.prices.push(b);
    }

    pub fn add_note(&mut self, n: Msg) {
        if !self.model.notes.contains(&n) {
            self.model.notes.push(n);
        }
    }
}

fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}
