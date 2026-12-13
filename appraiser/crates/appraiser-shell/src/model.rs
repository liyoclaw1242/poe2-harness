//! The panel view-model (PM): plain data built from the core's results, and the actions that
//! change it. Nothing here sends a request; actions return what the application should do.

use appraiser_core::item::Item;
use appraiser_core::link::{query_link_realm, search_link_realm};
use appraiser_core::msg::Msg;
use appraiser_core::query::{
    build_query, filter_bounds, BuiltQuery, ModSelection, QueryOptions, Realm, PRICE_CURRENCIES,
    RARITY_CHOICES, STATUS_OPTIONS,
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
    /// Round (s) PD3: running from a release folder, the pack beside the program is missing or
    /// damaged; the fix is to download the zip again.
    NoDataPackRelease,
    /// PD3: the pack's schema is not this build's; both versions are named.
    PackSchema {
        found: u32,
        expected: u32,
        release: bool,
    },
    Unsupported(String),
    Challenge {
        message: String,
        link: String,
    },
    InvalidLimit(String),
    Network(String),
    /// QC3: the site refused the search as too complex; the filters stay as the user left them
    /// and the Trade link is still offered (QC5).
    TooComplex {
        message: String,
        repeat: bool,
        link: String,
    },
    /// SC1: the site answered in a form this version does not understand; what was being read,
    /// and the answer's key skeleton (names only) for Report. The filters stay; Trade, Copy link
    /// and Report still work.
    SiteChanged {
        what: String,
        skeleton: String,
        link: String,
    },
    /// LG4: the trade site does not know the configured league.
    UnknownLeague(String),
    /// B12c C2: Traditional Chinese text on the international realm that needs an English name
    /// the tool does not have; the panel offers "Open the trade site" instead.
    NeedsEnglishName(String),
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
            ErrorState::NoDataPackRelease => "The data pack beside the program is missing or damaged. Download the zip again and extract the whole folder.".to_string(),
            ErrorState::PackSchema { found, expected, .. } => format!(
                "The data pack has schema {found}; this program needs schema {expected}."
            ),
            ErrorState::Unsupported(m) | ErrorState::NeedsEnglishName(m) => {
                format!("Not supported: {m}")
            }
            ErrorState::Challenge { message, link } => {
                format!("{message}. No retry; open the trade site in your browser: {link}")
            }
            ErrorState::InvalidLimit(m) => format!("Stopped: {m}"),
            ErrorState::Network(m) => format!("Network error: {m}"),
            ErrorState::SiteChanged { what, link, .. } => format!(
                "The trade site answered in a form this version does not understand (reading {what}). The Trade link still works: {link}"
            ),
            ErrorState::UnknownLeague(l) => format!(
                "The league '{l}' is not known to the trade site; check its spelling or refresh the league list"
            ),
            ErrorState::TooComplex { link, .. } => format!(
                "The trade site refused the search as too complex. Untick some modifiers, or prefer the totals to their separate lines. The Trade link may still work: {link}"
            ),
        }
    }
}

/// RR2: the item-level line of the Search options block.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IlvlView {
    /// The minimum sent (`type_filters.ilvl.min`), or `None` when unticked.
    pub min: Option<u32>,
    /// The item's own level, shown when the filter is unticked.
    pub item_level: Option<u32>,
    /// A checkbox is offered (Normal equipment only, this round).
    pub toggle: bool,
}

/// LT4: the bulk-exchange request of an exchange check (what it sends besides nothing else).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExchangeView {
    pub want: String,
    pub have: String,
    /// The exchange's own listing status (E2).
    pub status: String,
}

/// PF1, IL1, CQ2, CQ3: one item-filter row: the item's value, ticked or not, and the minimum.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilterRow {
    /// A property name of `PROPERTY_FILTERS`, or `ilvl`, `quality`, `sockets`; round 5:
    /// `map_tier`, a map filter id (WP2), `uses_remaining`, `unrevealed_prefix`/`_suffix`.
    pub name: String,
    pub value: f64,
    pub on: bool,
    pub min: f64,
    /// WP2: the property lines as copied that this row came from (one row per filter, however
    /// many copied lines the table maps to it).
    pub copied: Vec<String>,
    /// UD3: shown disabled (the realm's list lacks the stat); nothing is sent.
    pub disabled: bool,
}

/// The round-3 item filters of an equipment check (absent on exchange, basic and by-name checks).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemFilters {
    pub props: Vec<FilterRow>,
    pub ilvl: Option<FilterRow>,
    /// IL2: the base's cap, when known.
    pub ilvl_cap: Option<u32>,
    pub quality: Option<FilterRow>,
    pub sockets: Option<FilterRow>,
    /// CQ1: `None` any, `Some(true)` corrupted, `Some(false)` not corrupted.
    pub corrupted: Option<bool>,
    /// CQ4: the copied item is corrupted (the sockets hint).
    pub item_corrupted: bool,
    /// WT3: a waystone's tier row.
    pub map_tier: Option<FilterRow>,
    /// WP2: waystone property lines bound to a map filter (off by default).
    pub map_props: Vec<FilterRow>,
    /// WP3: property lines the table does not know, as copied ("not used in the search").
    pub unbound: Vec<String>,
    /// WT4: a tablet's uses-remaining row.
    pub uses: Option<FilterRow>,
    /// UD2: one row per kind of unrevealed desecrated modifier present.
    pub unrevealed: Vec<FilterRow>,
}

/// Round 5 (C1): every row name an item filter can have, the closed set `set_filter` and
/// `set_filter_bound` accept (each still only when the open check shows that row).
pub fn filter_names() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = appraiser_core::query::PROPERTY_FILTERS.to_vec();
    v.extend(["ilvl", "quality", "sockets", "map_tier"]);
    v.extend(appraiser_core::endgame::MAP_FILTERS);
    v.extend(["uses_remaining", "unrevealed_prefix", "unrevealed_suffix"]);
    v
}

/// B12b U3–U5: what a zh unique on the international realm was resolved to, shown and
/// reversible in the panel.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ZhUniqueView {
    /// `identified`, `named` (0.4.1: from the zh → English name table), `chosen`, `offered` or
    /// `none`.
    pub state: String,
    /// The English name and base searched (identified or chosen).
    pub english: Option<(String, String)>,
    pub agree: usize,
    pub of: usize,
    /// U3: the identified unique's own modifier count ("identified from N of its M modifiers").
    pub own: usize,
    /// U4: the candidates the user can choose from (`choose_unique{index}`); the index one past
    /// the last is "none of these: search by its modifiers" (U5).
    pub candidates: Vec<appraiser_core::identify::Candidate>,
    /// U5: the name and base as copied, restored by "none of these".
    pub as_copied: (Option<String>, Option<String>),
    /// 0.4.1 R5: the unique named from the table (the first candidate); choosing it again
    /// returns to the named state and its name-only search.
    pub named: Option<String>,
}

/// V1: the Search options block: everything the request sends besides the modifier rows and
/// pseudo totals, read from the request body itself so nothing sent can be missing from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SearchOptionsView {
    /// LT1: the listing type sent (`query.status.option`).
    pub status: String,
    /// LT4: false for a bulk-exchange check (no listing-type or currency control there).
    pub item_search: bool,
    /// RR3: the rarity control's choice (`as-copied`, …), present for non-unique equipment.
    pub rarity_choice: Option<String>,
    /// The rarity option sent (`type_filters.rarity.option`).
    pub rarity: Option<String>,
    /// RR3: the option the "as copied" choice sends, from the copied item (not the current choice).
    pub copied_rarity: Option<String>,
    /// LT4: the exchange request of an exchange check.
    pub exchange: Option<ExchangeView>,
    /// UC1: the copied class when it is not in the category table (no category is sent).
    pub unknown_class: Option<String>,
    /// UC2: the "search this base type" tick, offered for rare and magic checks.
    pub base: Option<bool>,
    /// PF, IL, CQ: the item filters, for equipment checks only (V3).
    pub filters: Option<ItemFilters>,
    /// B12c C2: the base tick is shown disabled (zh text on the international realm).
    pub base_disabled: bool,
    /// B12a A5: a stackable matched in the trade site's list (no id shown).
    pub zh_matched: bool,
    /// B12b: the unique resolution.
    pub zh_unique: Option<ZhUniqueView>,
    /// `type_filters.category.option`.
    pub category: Option<String>,
    /// `query.type`.
    pub base_type: Option<String>,
    /// `query.name`.
    pub name: Option<String>,
    /// PC2: the active buyout-currency choice; `any` means nothing is sent.
    pub price_currency: String,
    /// RR2: the item-level filter.
    pub ilvl: Option<IlvlView>,
    /// `misc_filters.gem_level.min`.
    pub gem_level: Option<f64>,
    /// `map_filters.map_tier` (min, max).
    pub map_tier: Option<(Option<f64>, Option<f64>)>,
    /// `misc_filters.corrupted.option`.
    pub corrupted: Option<bool>,
    /// `equipment_filters`: (property, min, max).
    pub properties: Vec<(String, Option<f64>, Option<f64>)>,
    /// Stat groups of type `count` (mechanism `any`): (ids, min).
    pub count_groups: Vec<(Vec<String>, Option<f64>, Option<f64>)>,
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
    /// V1: the Search options block.
    pub search_options: SearchOptionsView,
    /// LT3: the listing type the shown result was searched with.
    pub result_status: Option<String>,
    /// LT2: the last `securable` search found nothing; offer one wider search.
    pub offer_available: bool,
    /// CL1: "Link copied." until the selection changes.
    pub link_copied: bool,
    /// UL1: (understood, counted) modifier-section lines, when some were not understood.
    pub lines: Option<(usize, usize)>,
    /// UL2: the patch-day note: one line per list in use with its age, and the realm whose
    /// lists the "Update the lists" button refreshes.
    pub patch_day: Option<(Vec<Msg>, String)>,
    /// TD3: (unreadable, all) entries of the last result, when some could not be read.
    pub unreadable: Option<(usize, usize)>,
    /// SC5: three "site changed" answers in a row: a newer version may be needed.
    pub newer_version: bool,
    /// XR1: which line of the listings block belongs to which fetched listing (line, listing).
    pub listing_rows: Vec<(usize, usize)>,
    /// XR1/XR4: the expanded listing and its detail (`None` detail: "no detail", KD5); only
    /// the expanded one is in the view.
    pub expanded: Option<(usize, Option<appraiser_core::detail::ListingDetail>)>,
    /// IX: the site marked the result inexact.
    pub inexact: bool,
    /// XR2: the expanded listing's age line.
    pub expanded_age: Option<Msg>,
    /// B13 S1: the item waits for Search (no search sent, none automatic).
    pub press_search: bool,
    /// B12a: no item search can be sent (the English name is unknown); Search is not offered.
    pub search_disabled: bool,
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
    /// LT1: the listing type for this check only.
    SetStatus(String),
    /// RR3: the rarity for this check only.
    SetRarity(String),
    /// PC2: the buyout currency for this check only.
    SetPriceCurrency(String),
    /// RR2: the Normal item-level filter on or off.
    SetIlvlFilter(bool),
    /// SA1.
    SelectAll,
    ClearAll,
    /// LT2: one search with another listing type, by the user's press.
    SearchAs(String),
    /// UC2: the base type on or off for this check.
    SetBase(bool),
    /// PF2, IL1, CQ2, CQ3: tick or untick an item filter (`name` checked by the bridge).
    SetFilter {
        name: String,
        on: bool,
    },
    /// The minimum of an item filter.
    SetFilterBound {
        name: String,
        min: f64,
    },
    /// CQ1: any, corrupted, not corrupted.
    SetCorrupted(Option<bool>),
    /// U4: choose one of the offered (or alternative) uniques, by index.
    ChooseUnique(usize),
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
    /// LT4: the bulk-exchange request of an exchange check.
    exchange: Option<ExchangeView>,
    /// LT3: the listing type of the last search sent.
    searched_status: Option<String>,
    /// LT2/JS1: the total of the last result.
    last_total: Option<u64>,
    /// PF, IL, CQ: the item filters of this check (never remembered, V2); `None` where they do
    /// not apply (exchange, basic and by-name checks, V3).
    filters: Option<ItemFilters>,
    /// B12: the name line as copied (shown instead of the English one searched).
    copied_name: Option<String>,
    zh_matched: bool,
    zh_unique: Option<ZhUniqueView>,
}

impl PanelSession {
    pub fn new(
        text: String,
        item: Item,
        tiers: Vec<TierInference>,
        opts: QueryOptions,
        league: String,
    ) -> Result<PanelSession, ErrorState> {
        let built = build_query(&item, &opts).map_err(|e| match e {
            appraiser_core::query::QueryError::NeedsEnglishName(_) => {
                ErrorState::NeedsEnglishName(e.to_string())
            }
            e => ErrorState::Unsupported(e.to_string()),
        })?;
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
            exchange: None,
            searched_status: None,
            last_total: None,
            filters: None,
            copied_name: None,
            zh_matched: false,
            zh_unique: None,
        };
        s.filters = s.initial_filters();
        s.rebuild();
        Ok(s)
    }

    fn rebuild(&mut self) {
        // CL1: "Link copied." lasts until the selection changes
        self.model.link_copied = false;
        let mut opts = self.opts.clone();
        if self.custom {
            opts.mods = ModSelection::Indices(self.selected.iter().copied().collect());
        }
        // PF2, IL1, CQ1–CQ3: only what is ticked reaches the request
        if let Some(f) = self.filters.as_ref().filter(|_| self.exchange.is_none()) {
            opts.props = f
                .props
                .iter()
                .filter(|r| r.on)
                .map(|r| r.name.clone())
                .collect();
            opts.prop_mins = f
                .props
                .iter()
                .filter(|r| r.on)
                .map(|r| (r.name.clone(), r.min))
                .collect();
            opts.normal_ilvl = false;
            opts.ilvl_min = f.ilvl.as_ref().filter(|r| r.on).map(|r| r.min as u32);
            opts.quality_min = f.quality.as_ref().filter(|r| r.on).map(|r| r.min as u32);
            opts.sockets_min = f.sockets.as_ref().filter(|r| r.on).map(|r| r.min as u32);
            opts.corrupted = f.corrupted;
            // WT3, WP2, WT4, UD2: the round-5 rows, only what is ticked
            opts.map_tier = f.map_tier.as_ref().is_some_and(|r| r.on);
            opts.map_tier_min = f.map_tier.as_ref().map(|r| r.min as u32);
            opts.map_filters = f
                .map_props
                .iter()
                .filter(|r| r.on)
                .map(|r| (r.name.clone(), r.min))
                .collect();
            opts.uses_remaining = f.uses.as_ref().is_some_and(|r| r.on);
            opts.uses_min = f.uses.as_ref().map(|r| r.min);
            opts.unrevealed = f
                .unrevealed
                .iter()
                .filter(|r| r.on && !r.disabled)
                .map(|r| (r.name.trim_start_matches("unrevealed_").to_string(), r.min))
                .collect();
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
                // UC4: an unknown class never blocks tiers silently
                // UC4: an unknown class keeps the candidates inference found, and says "unknown
                // for this class" only where it found none
                let unknown = self.built.unknown_class.is_some()
                    && md.stat.is_some()
                    && tier.is_none_or(|t| t.candidates.is_empty());
                let tier_label = if unknown {
                    Some(Msg::new("tier.unknown_class"))
                } else {
                    tier.map(|t| match t.candidates.first() {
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
                            // TL1: the item level each candidate needs, in candidate order
                            let levels = t
                                .candidates
                                .iter()
                                .map(|c| c.level.to_string())
                                .collect::<Vec<_>>()
                                .join(" / ");
                            Msg::new("tier.label")
                                .p("tier", c.tier)
                                .p("count", c.tier_count)
                                .p("range", range)
                                .p("levels", levels)
                        }
                        None => Msg::new("tier.unknown"),
                    })
                };
                let tier_title = tier
                    .and_then(|t| t.candidates.first())
                    .map(|c| format!("{} ({}, {})", c.key, c.affix_name, c.affix_type));
                ModRow {
                    index,
                    checked: row.is_some(),
                    text: md.lines.join(" "),
                    // V2: the id sent when the row is a filter (a mechanism may change its
                    // prefix), otherwise the matched one
                    stat_id: row
                        .map(|r| r.id.clone())
                        .or_else(|| md.stat.as_ref().map(|s| s.id.clone())),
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
        if let Some(n) = &self.copied_name {
            m.name_line = n.clone();
        }
        m.request_preview = self.body.to_string();
        m.search_options = search_options(&self.body, item, &self.opts, self.exchange.as_ref());
        // UC1, UC2: the unknown class, and the base tick for rare and magic checks (not where
        // a Traditional Chinese base cannot be sent on the international realm)
        m.search_options.unknown_class = self.built.unknown_class.clone();
        m.search_options.filters = self.filters.clone().filter(|_| self.exchange.is_none());
        m.search_options.zh_matched = self.zh_matched;
        // B12a: an item search would name no item; Search is not offered, with the reason
        m.search_disabled = self.built.needs_english_name;
        m.search_options.zh_unique = self.zh_unique.clone();
        // C2: the base tick is shown disabled with its reason instead of failing after a click
        m.search_options.base_disabled = item.language
            == Some(appraiser_core::lang::Language::ZhTw)
            && self.opts.realm == Realm::Intl
            && matches!(item.rarity.as_deref(), Some("Rare" | "Magic"))
            && m.search_options.rarity_choice.is_some();
        if m.search_options.filters.is_some() {
            // IL1: every equipment check has the item-level row (the filters block shows it)
            m.search_options.ilvl = item.item_level.map(|l| IlvlView {
                min: self.body["query"]["filters"]["type_filters"]["filters"]["ilvl"]["min"]
                    .as_u64()
                    .map(|x| x as u32),
                item_level: Some(l),
                toggle: true,
            });
        }
        let zh_on_intl = item.language == Some(appraiser_core::lang::Language::ZhTw)
            && self.opts.realm == Realm::Intl;
        m.search_options.base = (matches!(item.rarity.as_deref(), Some("Rare" | "Magic"))
            && m.search_options.rarity_choice.is_some()
            && !zh_on_intl)
            .then_some(self.opts.include_base);
        // UL1: how many modifier lines were understood, when not all
        let c = item.line_counts();
        m.lines = (c.unmatched() > 0).then_some((c.understood, c.total));
        // LT3: `result_status` is set only when a result arrives (set_result_total)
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

    /// PM2 for this session's item: a unique searched by its name only (0.4.1 R2) asks
    /// poe.ninja by the name alone too, since its base is not known (any of the name's bases).
    pub fn open_plan(&self, realm: Realm, static_group: Option<&str>) -> OpenPlan {
        let mut plan = open_plan(&self.item, realm, static_group);
        if self.opts.unique_name_only {
            if let Some(NinjaRequest::Items { base, .. }) = plan.ninja.as_mut() {
                *base = None;
            }
        }
        plan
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
            // U4: nothing is searched until a unique is chosen
            PanelAction::Search
                if self
                    .zh_unique
                    .as_ref()
                    .is_some_and(|u| u.state == "offered") =>
            {
                PanelEffect::Nothing
            }
            PanelAction::Search => self.search_effect(),
            PanelAction::ChooseUnique(i) => {
                let Some(u) = self.zh_unique.as_mut() else {
                    return PanelEffect::Nothing;
                };
                match u.candidates.get(*i).cloned() {
                    Some(c) if u.named.as_deref() == Some(c.name.as_str()) => {
                        appraiser_core::zh_intl::named_unique(&mut self.item, &mut self.opts, &c);
                        u.state = "named".into();
                        u.english = Some((c.name.clone(), c.base_type.clone()));
                        u.agree = c.agree;
                        u.of = c.of;
                        u.own = c.own;
                    }
                    Some(c) => {
                        appraiser_core::zh_intl::english_unique(&mut self.item, &mut self.opts, &c);
                        u.state = "chosen".into();
                        u.english = Some((c.name.clone(), c.base_type.clone()));
                        u.agree = c.agree;
                        u.of = c.of;
                        u.own = c.own;
                    }
                    // U5: "none of these: search by its modifiers"
                    None if *i == u.candidates.len() => {
                        let (name, base) = u.as_copied.clone();
                        appraiser_core::zh_intl::by_modifiers(
                            &mut self.item,
                            &mut self.opts,
                            name,
                            base,
                        );
                        u.state = "none".into();
                        u.english = None;
                    }
                    None => return PanelEffect::Nothing,
                }
                // the old prices belong to the old choice; a unique is searched as on open (PM2)
                self.model.prices.clear();
                self.model.listing_rows.clear();
                self.model.expanded = None;
                self.last_total = None;
                self.rebuild();
                self.search_effect()
            }
            PanelAction::SearchAs(status) => {
                if !STATUS_OPTIONS.contains(&status.as_str()) || self.exchange.is_some() {
                    return PanelEffect::Nothing;
                }
                self.opts.status = status.clone();
                self.rebuild();
                self.search_effect()
            }
            PanelAction::SetStatus(status) => {
                if STATUS_OPTIONS.contains(&status.as_str()) && self.exchange.is_none() {
                    self.opts.status = status.clone();
                    self.rebuild();
                }
                PanelEffect::Nothing
            }
            PanelAction::SetRarity(r) => {
                if RARITY_CHOICES.contains(&r.as_str())
                    && self.model.search_options.rarity_choice.is_some()
                {
                    self.opts.rarity = r.clone();
                    self.rebuild();
                }
                PanelEffect::Nothing
            }
            PanelAction::SetPriceCurrency(c) => {
                if PRICE_CURRENCIES.contains(&c.as_str()) && self.exchange.is_none() {
                    self.opts.price_currency = c.clone();
                    self.rebuild();
                }
                PanelEffect::Nothing
            }
            // C1: round 1's tag is now an alias of the item-level filter row
            PanelAction::SetIlvlFilter(on) => self.apply(&PanelAction::SetFilter {
                name: "ilvl".into(),
                on: *on,
            }),
            PanelAction::SelectAll | PanelAction::ClearAll => {
                // SA2: the same selection as the CLI's `--mods all` / `--mods none`
                self.opts.mods = if *action == PanelAction::SelectAll {
                    ModSelection::All
                } else {
                    ModSelection::None
                };
                self.custom = false;
                self.rebuild();
                self.selected = self.built.filters.iter().map(|f| f.index).collect();
                PanelEffect::Nothing
            }
            PanelAction::Trade => PanelEffect::Open(self.model.trade_link.clone()),
            PanelAction::Report => PanelEffect::Report,
            PanelAction::Close => PanelEffect::Close,
            PanelAction::SetFilter { name, on } => {
                if let Some(r) = self.filter_row(name).filter(|r| !r.disabled) {
                    r.on = *on;
                    self.rebuild();
                }
                PanelEffect::Nothing
            }
            PanelAction::SetFilterBound { name, min } => {
                if bound_ok(name, *min) {
                    if let Some(r) = self.filter_row(name).filter(|r| !r.disabled) {
                        r.min = *min;
                        self.rebuild();
                    }
                }
                PanelEffect::Nothing
            }
            PanelAction::SetCorrupted(c) => {
                if let Some(f) = self.filters.as_mut().filter(|_| self.exchange.is_none()) {
                    f.corrupted = *c;
                    self.rebuild();
                }
                PanelEffect::Nothing
            }
            PanelAction::SetBase(on) => {
                if self.model.search_options.base.is_some() {
                    self.opts.include_base = *on;
                    self.rebuild();
                }
                PanelEffect::Nothing
            }
        }
    }

    /// PM2: Search sends the body as shown; LT3 remembers the listing type it went with.
    fn search_effect(&mut self) -> PanelEffect {
        // B12a: never send an item search that names no item (every search path comes here)
        if self.built.needs_english_name {
            return PanelEffect::Nothing;
        }
        self.mark_searched();
        PanelEffect::Search {
            league: self.league.clone(),
            body: self.body(),
        }
    }

    /// PF1, IL1/IL2, CQ1–CQ3: the rows an equipment check offers, all off but the item level of a
    /// Normal item (RR2), with their default minimums.
    fn initial_filters(&self) -> Option<ItemFilters> {
        let item = &self.item;
        let rarity = item.rarity.as_deref().unwrap_or("");
        let equipment = matches!(rarity, "Normal" | "Magic" | "Rare")
            && self.built.body["query"]["filters"]["type_filters"]["filters"]["rarity"].is_object();
        if !equipment {
            return None;
        }
        let props = appraiser_core::query::PROPERTY_FILTERS
            .iter()
            .filter_map(|n| {
                let v = appraiser_core::query::property_value(item, n)?;
                let min = filter_bounds(v, self.opts.tolerance_pct)
                    .min
                    .map_or(v, |m| m.0);
                Some(FilterRow {
                    name: n.to_string(),
                    value: v,
                    on: false,
                    min,
                    ..FilterRow::default()
                })
            })
            .collect();
        let ilvl = item.item_level.map(|l| {
            let min = self.opts.ilvl_cap.map_or(l, |c| l.min(c));
            FilterRow {
                name: "ilvl".into(),
                value: f64::from(l),
                on: rarity == "Normal" && !appraiser_core::endgame::is_map_item(item),
                min: f64::from(min),
                ..FilterRow::default()
            }
        });
        let row = |name: &str, v: f64| FilterRow {
            name: name.into(),
            value: v,
            on: false,
            min: v,
            ..FilterRow::default()
        };
        // WT3: the tier row, on; WP2/WP3: the property lines, bound (off) or not used
        let map_tier = item
            .waystone_tier
            .filter(|_| appraiser_core::endgame::is_map_item(item))
            .map(|t| FilterRow {
                on: true,
                ..row("map_tier", f64::from(t))
            });
        let bound = appraiser_core::endgame::bind(item);
        // one row per filter: a second copied line for the same filter joins the first row (its
        // value from the first line), and the row shows every line it came from
        let mut map_props: Vec<FilterRow> = Vec::new();
        for b in &bound {
            let (Some(target), Some(v)) = (
                b.target.filter(|t| *t != appraiser_core::endgame::USES_ROW),
                b.value,
            ) else {
                continue;
            };
            match map_props.iter_mut().find(|r| r.name == target) {
                Some(r) => r.copied.push(b.text.clone()),
                None => {
                    let min = filter_bounds(v, self.opts.tolerance_pct)
                        .min
                        .map_or(v, |m| m.0);
                    map_props.push(FilterRow {
                        min,
                        copied: vec![b.text.clone()],
                        ..row(target, v)
                    });
                }
            }
        }
        let unbound = bound
            .iter()
            .filter(|b| b.target.is_none())
            .map(|b| b.text.clone())
            .collect();
        // WT4: on by default when the item states its uses
        let uses = item
            .uses_remaining
            .filter(|_| appraiser_core::endgame::is_tablet(item))
            .map(|u| FilterRow {
                on: true,
                disabled: !self.realm_has(appraiser_core::item::USES_REMAINING_ID),
                ..row("uses_remaining", f64::from(u))
            });
        // UD2/UD3: a row per kind present, off; disabled when the realm lacks the pseudo stat
        let unrevealed = [
            ("prefix", item.unrevealed_prefixes),
            ("suffix", item.unrevealed_suffixes),
        ]
        .iter()
        .filter(|(_, n)| *n > 0)
        .map(|(kind, n)| FilterRow {
            disabled: !appraiser_core::query::unrevealed_id(kind)
                .is_some_and(|id| self.realm_has(id)),
            ..row(&format!("unrevealed_{kind}"), f64::from(*n))
        })
        .collect();
        Some(ItemFilters {
            props,
            ilvl,
            ilvl_cap: self.opts.ilvl_cap,
            quality: item.quality.map(|q| row("quality", q.0.round())),
            sockets: item.sockets.map(|s| row("sockets", f64::from(s))),
            corrupted: None,
            item_corrupted: item.corrupted,
            map_tier,
            map_props,
            unbound,
            uses,
            unrevealed,
        })
    }

    /// DR3: whether the realm's stat list has an id (no list: every id).
    fn realm_has(&self, id: &str) -> bool {
        self.opts.realm_ids.as_ref().is_none_or(|s| s.contains(id))
    }

    fn filter_row(&mut self, name: &str) -> Option<&mut FilterRow> {
        if self.exchange.is_some() {
            return None;
        }
        let f = self.filters.as_mut()?;
        match name {
            "ilvl" => f.ilvl.as_mut(),
            "quality" => f.quality.as_mut(),
            "sockets" => f.sockets.as_mut(),
            "map_tier" => f.map_tier.as_mut(),
            "uses_remaining" => f.uses.as_mut(),
            n if n.starts_with("unrevealed_") => f.unrevealed.iter_mut().find(|r| r.name == n),
            n if n.starts_with("map_") => f.map_props.iter_mut().find(|r| r.name == n),
            n => f.props.iter_mut().find(|r| r.name == n),
        }
    }

    /// LT4, PC3: marks a bulk-exchange check; the currency filter does not apply there, so it
    /// is not sent (and not shown).
    pub fn set_exchange(&mut self, request: Option<ExchangeView>) {
        let on = request.is_some();
        self.exchange = request;
        if on {
            self.opts.price_currency = "any".into();
        }
        self.rebuild();
    }

    /// UL2: the patch-day note (set by the application, which knows the lists' ages).
    pub fn set_patch_day(&mut self, note: Option<(Vec<Msg>, String)>) {
        self.model.patch_day = note;
    }

    /// TD3: how many entries of the last result could not be read.
    pub fn set_unreadable(&mut self, skipped: usize, all: usize) {
        self.model.unreadable = (skipped > 0).then_some((skipped, all));
    }

    /// SC5: a newer version may be needed.
    pub fn set_newer_version(&mut self, on: bool) {
        self.model.newer_version = on;
    }

    /// JS1: the listing status the result was searched with, from the job.
    pub fn set_result_status(&mut self, status: &str) {
        self.model.result_status = Some(status.to_string());
        self.model.offer_available = self.last_total == Some(0) && status == "securable";
    }

    /// XR1: which listings-block line belongs to which fetched listing.
    pub fn set_listing_rows(&mut self, rows: Vec<(usize, usize)>) {
        self.model.listing_rows = rows;
    }

    /// XR1/XR4: the expanded listing (one at a time) and its detail, or none.
    pub fn set_expanded(
        &mut self,
        e: Option<(usize, Option<appraiser_core::detail::ListingDetail>)>,
    ) {
        if e.is_none() {
            self.model.expanded_age = None;
        }
        self.model.expanded = e;
    }

    /// XR2: the age line of the expanded listing.
    pub fn set_expanded_age(&mut self, age: Option<Msg>) {
        self.model.expanded_age = age;
    }

    /// B12: the name line as copied, shown instead of the English one searched.
    pub fn set_copied_name(&mut self, name: Option<String>) {
        self.copied_name = name;
        self.refresh_model();
    }

    /// B12a A5 / B12b U3–U5.
    pub fn set_zh(&mut self, matched: bool, unique: Option<ZhUniqueView>) {
        self.zh_matched = matched;
        self.zh_unique = unique;
        self.refresh_model();
    }

    /// B12a: the item search would name no item (Traditional Chinese stackable without its
    /// English name); only the bulk exchange is run.
    pub fn needs_english_name(&self) -> bool {
        self.built.needs_english_name
    }

    /// B13 S1: the item waits for Search.
    pub fn set_press_search(&mut self, on: bool) {
        self.model.press_search = on;
    }

    /// CL1: the link was copied.
    pub fn set_link_copied(&mut self) {
        self.model.link_copied = true;
    }

    /// LT3: the listing type of the last search sent.
    pub fn searched_status(&self) -> Option<&str> {
        self.searched_status.as_deref()
    }

    /// LT2: the search result arrived with this total; an empty `securable` result offers one
    /// wider search (never run by itself).
    pub fn set_result_total(&mut self, total: u64) {
        self.last_total = Some(total);
        self.model.result_status = self.searched_status.clone();
        self.model.offer_available =
            total == 0 && self.searched_status.as_deref() == Some("securable");
    }

    /// LT3: a search is being sent (by Search, by the wider-search button, or on open, PM2).
    pub fn mark_searched(&mut self) {
        self.model.press_search = false;
        self.searched_status = Some(self.opts.status.clone());
        self.model.offer_available = false;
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

/// V1: the Search options block, read from the request body itself (so nothing sent can be
/// missing from it), with the per-check choices the controls start from.
fn search_options(
    body: &Value,
    item: &Item,
    opts: &QueryOptions,
    exchange: Option<&ExchangeView>,
) -> SearchOptionsView {
    let q = &body["query"];
    let filters = &q["filters"];
    let tf = &filters["type_filters"]["filters"];
    let mf = &filters["misc_filters"]["filters"];
    let s = |v: &Value| v.as_str().map(str::to_string);
    let n = |v: &Value| v.as_f64();
    let rarity = s(&tf["rarity"]["option"]);
    let copied = item.rarity.as_deref().unwrap_or("");
    // RR3: a control for non-unique equipment (the searches that carry a chosen rarity)
    let rarity_choice = (rarity.is_some() && copied != "Unique").then(|| opts.rarity.clone());
    // RR3: what "as copied" sends, from the copied item whatever the current choice
    let copied_rarity = rarity_choice.as_ref().map(|_| {
        match copied {
            "Magic" => "magic",
            "Normal" => "normal",
            _ => "nonunique",
        }
        .to_string()
    });
    let normal = copied == "Normal" && rarity.is_some();
    let ilvl_min = tf["ilvl"]["min"].as_u64().map(|x| x as u32);
    let ilvl = if normal || ilvl_min.is_some() {
        Some(IlvlView {
            min: ilvl_min,
            item_level: item.item_level,
            toggle: normal && opts.ilvl_min.is_none(),
        })
    } else {
        None
    };
    let map_tier = filters["map_filters"]["filters"]["map_tier"]
        .as_object()
        .map(|m| {
            (
                m.get("min").and_then(Value::as_f64),
                m.get("max").and_then(Value::as_f64),
            )
        });
    let properties = filters["equipment_filters"]["filters"]
        .as_object()
        .map(|m| {
            m.iter()
                .map(|(k, v)| (k.clone(), n(&v["min"]), n(&v["max"])))
                .collect()
        })
        .unwrap_or_default();
    let count_groups = q["stats"]
        .as_array()
        .map(|gs| {
            gs.iter()
                .filter(|g| g["type"] == "count")
                .map(|g| {
                    let fs = g["filters"].as_array().cloned().unwrap_or_default();
                    let ids = fs.iter().filter_map(|f| s(&f["id"])).collect();
                    let first = fs.first().cloned().unwrap_or(Value::Null);
                    (ids, n(&first["value"]["min"]), n(&first["value"]["max"]))
                })
                .collect()
        })
        .unwrap_or_default();
    SearchOptionsView {
        status: s(&q["status"]["option"]).unwrap_or_default(),
        item_search: exchange.is_none(),
        rarity_choice,
        copied_rarity,
        exchange: exchange.cloned(),
        unknown_class: None,
        base: None,
        filters: None,
        base_disabled: false,
        zh_matched: false,
        zh_unique: None,
        rarity,
        category: s(&tf["category"]["option"]),
        base_type: s(&q["type"]),
        name: s(&q["name"]),
        price_currency: s(&filters["trade_filters"]["filters"]["price"]["option"])
            .unwrap_or_else(|| "any".into()),
        ilvl,
        gem_level: n(&mf["gem_level"]["min"]),
        map_tier,
        corrupted: s(&mf["corrupted"]["option"]).map(|c| c == "true"),
        properties,
        count_groups,
    }
}

/// C1: the range of an item filter's minimum: item level 1..100, quality 0..100, sockets 0..10
/// (whole numbers), a property any finite number from 0.
pub fn bound_ok(name: &str, min: f64) -> bool {
    let whole = min.fract() == 0.0;
    match name {
        "ilvl" => whole && (1.0..=100.0).contains(&min),
        "quality" => whole && (0.0..=100.0).contains(&min),
        "sockets" => whole && (0.0..=10.0).contains(&min),
        "map_tier" => whole && (1.0..=16.0).contains(&min),
        "uses_remaining" => whole && (0.0..=100.0).contains(&min),
        "unrevealed_prefix" | "unrevealed_suffix" => whole && (1.0..=6.0).contains(&min),
        n if appraiser_core::endgame::MAP_FILTERS.contains(&n) => {
            min.is_finite() && (0.0..=1e6).contains(&min)
        }
        n if appraiser_core::query::PROPERTY_FILTERS.contains(&n) => {
            min.is_finite() && (0.0..=1e9).contains(&min)
        }
        _ => false,
    }
}

fn fmt_num(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}
