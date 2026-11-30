//! Mod line → trade stat id (gates M1–M9).

use crate::lang::Language;
use crate::num::Num;
use crate::pack::{ModEntry, StatEntry};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Where a modifier line comes from, which decides the stat group it is looked up in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModKind {
    Implicit,
    Explicit,
    Rune,
    Enchant,
    Fractured,
    Desecrated,
    Crafted,
}

impl ModKind {
    /// Id prefix of the stat group for this kind.
    pub fn group(self) -> &'static str {
        match self {
            ModKind::Implicit => "implicit",
            ModKind::Explicit => "explicit",
            ModKind::Rune => "rune",
            ModKind::Enchant => "enchant",
            ModKind::Fractured => "fractured",
            ModKind::Desecrated => "desecrated",
            ModKind::Crafted => "crafted",
        }
    }
}

/// How to choose between `X` and `X (Local)` (M3).
#[derive(Clone, Copy, Debug)]
pub enum LocalPolicy<'a> {
    /// Decide from the item class and the stat text.
    ItemClass(&'a str),
    /// Take the local entry when both exist.
    Local,
    /// Take the global entry when both exist.
    Global,
}

/// Matching options.
#[derive(Clone, Copy, Debug)]
pub struct MatchOptions<'a> {
    pub local: LocalPolicy<'a>,
    /// Apply the M6a tie-break on PoB's trade hashes.
    pub pob_tie_break: bool,
}

/// A matched stat.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StatMatch {
    pub id: String,
    /// Filter value after M2 (negation) and M4 (mean). Absent for lines without numbers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Num>,
    /// Found in `explicit.` after the kind's own group had no entry (M1).
    #[serde(default, skip_serializing_if = "is_false")]
    pub fallback: bool,
    /// Matched through the opposite word with the value negated (M2).
    #[serde(default, skip_serializing_if = "is_false")]
    pub negated: bool,
    /// Set to `pob_hash` when M6a chose among duplicates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_by: Option<String>,
}

pub(crate) fn is_false(b: &bool) -> bool {
    !*b
}

/// Result of matching one template.
#[derive(Clone, Debug, PartialEq)]
pub enum MatchOutcome {
    Matched(StatMatch),
    /// Several stats fit and no rule chose (M6). Ids in stat-list order.
    Ambiguous(Vec<String>),
    NoMatch,
}

#[derive(Clone, Debug)]
pub(crate) struct Cand {
    pub idx: usize,
    pub local: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct WildCand {
    pub idx: usize,
    pub local: bool,
    pub slots: Vec<Option<f64>>,
}

/// Lookup tables built once per pack.
#[derive(Debug, Default)]
pub struct StatIndex {
    pub(crate) exact: HashMap<(String, String), Vec<Cand>>,
    pub(crate) wild: HashMap<(String, String), Vec<WildCand>>,
    pub(crate) ids: Vec<String>,
    pub(crate) texts: Vec<String>,
    pub(crate) mod_hashes: HashMap<&'static str, HashSet<u64>>,
    pub(crate) id_set: HashSet<String>,
}

/// Mod sources whose trade hashes serve the M6a tie-break for each kind.
fn sources_for(kind: ModKind) -> &'static [&'static str] {
    match kind {
        ModKind::Explicit | ModKind::Fractured | ModKind::Crafted => {
            &["ModItem", "ModJewel", "ModItemExclusive"]
        }
        ModKind::Enchant => &["ModCorrupted"],
        ModKind::Desecrated => &["ModVeiled"],
        ModKind::Rune => &["ModRunes"],
        ModKind::Implicit => &[],
    }
}

const KINDS: [ModKind; 7] = [
    ModKind::Implicit,
    ModKind::Explicit,
    ModKind::Rune,
    ModKind::Enchant,
    ModKind::Fractured,
    ModKind::Desecrated,
    ModKind::Crafted,
];

/// Splits a stat-list text into (text without " (Local)", is_local).
fn strip_local(text: &str) -> (&str, bool) {
    match text.strip_suffix(" (Local)") {
        Some(t) => (t, true),
        None => (text, false),
    }
}

/// The hash part of an id such as `explicit.stat_3299347043` or `explicit.stat_448592698|186`.
pub fn stat_hash(id: &str) -> Option<u64> {
    let rest = id.split_once(".stat_")?.1;
    rest.split('|').next()?.parse().ok()
}

/// Lookup key of a template in the given language: `+#` equals `#`; English collapses
/// whitespace, Traditional Chinese ignores all of it, ASCII and full-width (ZH3).
pub fn key_for(lang: Language, template: &str) -> String {
    match lang {
        Language::En => crate::text::lookup_key(template),
        Language::ZhTw => {
            let t: String = template.chars().filter(|c| !c.is_whitespace()).collect();
            t.replace("+#", "#")
        }
    }
}

/// Drops a trailing parenthesised note, ASCII or full-width (`#命中值 (部分)`).
fn strip_trailing_note(text: &str) -> &str {
    let t = text.trim_end();
    if t.ends_with(')') || t.ends_with('）') {
        if let Some(pos) = t.rfind(['(', '（']) {
            return t[..pos].trim_end();
        }
    }
    text
}

/// Extra input for a Traditional Chinese index: ids marked `(Local)` in the English list, and
/// the English text of each id (M3 reads English words).
pub type ZhContext<'a> = (&'a HashSet<String>, &'a HashMap<String, String>);

impl StatIndex {
    pub(crate) fn build(
        stats: &[StatEntry],
        mods: &[ModEntry],
        lang: Language,
        zh: Option<ZhContext>,
    ) -> StatIndex {
        let mut ix = StatIndex::default();
        for (idx, s) in stats.iter().enumerate() {
            ix.ids.push(s.id.clone());
            ix.id_set.insert(s.id.clone());
            let en_text = zh.and_then(|(_, en)| en.get(&s.id)).cloned();
            ix.texts.push(en_text.unwrap_or_else(|| s.text.clone()));
            let group = s.id.split('.').next().unwrap_or("").to_string();
            for text in std::iter::once(&s.text).chain(s.alt_texts.iter()) {
                let (bare, local) = match zh {
                    None => strip_local(text),
                    Some((locals, _)) => {
                        if locals.contains(&s.id) {
                            (strip_trailing_note(text), true)
                        } else {
                            (text.as_str(), false)
                        }
                    }
                };
                let key = key_for(lang, bare);
                let list = ix.exact.entry((group.clone(), key)).or_default();
                if !list.iter().any(|c| c.idx == idx && c.local == local) {
                    list.push(Cand { idx, local });
                }
                let (wkey, slots) = crate::text::wild_key(bare);
                let wkey = key_for(lang, &wkey);
                if slots.iter().any(Option::is_some) {
                    ix.wild
                        .entry((group.clone(), wkey))
                        .or_default()
                        .push(WildCand { idx, local, slots });
                }
            }
        }
        for kind in KINDS {
            let srcs = sources_for(kind);
            let set: HashSet<u64> = mods
                .iter()
                .filter(|m| srcs.contains(&m.source.as_str()))
                .flat_map(|m| m.trade_hashes.iter().copied())
                .collect();
            ix.mod_hashes.insert(kind.group(), set);
        }
        ix
    }
}

const WEAPON_CLASSES: &[&str] = &[
    "Claws",
    "Daggers",
    "Wands",
    "One Hand Swords",
    "One Hand Axes",
    "One Hand Maces",
    "Sceptres",
    "Spears",
    "Flails",
    "Bows",
    "Staves",
    "Two Hand Swords",
    "Two Hand Axes",
    "Two Hand Maces",
    "Quarterstaves",
    "Crossbows",
    "Talismans",
    "Fishing Rods",
];

const ARMOUR_CLASSES: &[&str] = &[
    "Body Armours",
    "Helmets",
    "Gloves",
    "Boots",
    "Shields",
    "Bucklers",
    "Foci",
];

/// Whether the local entry is preferred for this item class and stat text (M3).
pub fn prefers_local(item_class: &str, stat_text: &str) -> bool {
    if WEAPON_CLASSES.contains(&item_class) {
        ["Damage", "Accuracy", "Attack Speed", "Critical Hit Chance"]
            .iter()
            .any(|w| stat_text.contains(w))
    } else if ARMOUR_CLASSES.contains(&item_class) {
        ["Armour", "Evasion", "Energy Shield"]
            .iter()
            .any(|w| stat_text.contains(w))
            || (matches!(item_class, "Shields" | "Bucklers") && stat_text.contains("Block chance"))
    } else {
        false
    }
}

/// Swaps the first standalone occurrence of `from` with `to`.
fn swap_word(key: &str, from: &str, to: &str) -> Option<String> {
    let words: Vec<&str> = key.split(' ').collect();
    let pos = words.iter().position(|w| *w == from)?;
    let mut out: Vec<&str> = words.clone();
    out[pos] = to;
    Some(out.join(" "))
}

/// Candidates of one group for one key, with the values that remain filter values.
fn lookup(
    ix: &StatIndex,
    group: &str,
    key: &str,
    values: &[Option<f64>],
) -> Option<(Vec<Cand>, Vec<Option<f64>>)> {
    if let Some(c) = ix.exact.get(&(group.to_string(), key.to_string())) {
        if !c.is_empty() {
            return Some((c.clone(), values.to_vec()));
        }
    }
    // M9: stat texts with literal numbers
    let wild = ix.wild.get(&(group.to_string(), key.to_string()))?;
    let mut out = Vec::new();
    let mut kept_values: Option<Vec<Option<f64>>> = None;
    for w in wild {
        if w.slots.len() != values.len() {
            continue;
        }
        let fits = w.slots.iter().zip(values).all(|(slot, v)| match slot {
            None => true,
            Some(lit) => matches!(v, Some(x) if (x - lit).abs() < 1e-9),
        });
        if fits {
            out.push(Cand {
                idx: w.idx,
                local: w.local,
            });
            if kept_values.is_none() {
                kept_values = Some(
                    w.slots
                        .iter()
                        .zip(values)
                        .filter(|(slot, _)| slot.is_none())
                        .map(|(_, v)| *v)
                        .collect(),
                );
            }
        }
    }
    if out.is_empty() {
        None
    } else {
        Some((out, kept_values.unwrap_or_default()))
    }
}

/// Filter value: mean of two values for `# to #` templates (M4), else the first value.
fn filter_value(lang: Language, key: &str, values: &[Option<f64>]) -> Option<f64> {
    let present: Vec<f64> = values.iter().flatten().copied().collect();
    if values.len() == 2 && present.len() == 2 && key.contains(lang.strings().two_value_join) {
        Some((present[0] + present[1]) / 2.0)
    } else {
        values.first().copied().flatten()
    }
}

fn resolve(ix: &StatIndex, mut cands: Vec<Cand>, opts: &MatchOptions) -> Result<usize, Vec<usize>> {
    let mut seen = HashSet::new();
    cands.retain(|c| seen.insert(c.idx));
    let has_local = cands.iter().any(|c| c.local);
    let has_global = cands.iter().any(|c| !c.local);
    if has_local && has_global {
        let want_local = match opts.local {
            LocalPolicy::Local => true,
            LocalPolicy::Global => false,
            LocalPolicy::ItemClass(class) => {
                let text = strip_local(&ix.texts[cands[0].idx]).0;
                prefers_local(class, text)
            }
        };
        cands.retain(|c| c.local == want_local);
    }
    if cands.len() == 1 {
        return Ok(cands[0].idx);
    }
    Err(cands.iter().map(|c| c.idx).collect())
}

/// Matches one template (numbers already replaced by `#`) with its values.
///
/// `values` holds one entry per `#` of the template: the number written there, or `None` for a
/// placeholder without a rolled number (a range in PoB's tables).
pub fn match_stat(
    pack: &crate::pack::Pack,
    kind: ModKind,
    template: &str,
    values: &[Option<f64>],
    opts: MatchOptions,
) -> MatchOutcome {
    match_in(&pack.index, Language::En, kind, template, values, opts)
}

/// `match_stat` for a template in the given language: Traditional Chinese templates are matched
/// against the pack's zh list (no match when none is loaded).
pub fn match_stat_lang(
    pack: &crate::pack::Pack,
    lang: Language,
    kind: ModKind,
    template: &str,
    values: &[Option<f64>],
    opts: MatchOptions,
) -> MatchOutcome {
    match lang {
        Language::En => match_stat(pack, kind, template, values, opts),
        Language::ZhTw => match &pack.zh_index {
            Some(ix) => match_in(ix, lang, kind, template, values, opts),
            None => MatchOutcome::NoMatch,
        },
    }
}

/// ME: ids with the same hash (and suffix) in the explicit, fractured, desecrated, crafted and
/// rune groups of the list the item was matched against.
pub fn mechanism_ids(pack: &crate::pack::Pack, lang: Language, id: &str) -> Vec<String> {
    let ix = match lang {
        Language::En => &pack.index,
        Language::ZhTw => match &pack.zh_index {
            Some(ix) => ix,
            None => return Vec::new(),
        },
    };
    let Some((_, rest)) = id.split_once('.') else {
        return Vec::new();
    };
    ["explicit", "fractured", "desecrated", "crafted", "rune"]
        .iter()
        .map(|g| format!("{g}.{rest}"))
        .filter(|cand| ix.id_set.contains(cand))
        .collect()
}

/// Substring swap of the first occurrence (Traditional Chinese has no word boundaries, ZH4).
fn swap_substring(key: &str, from: &str, to: &str) -> Option<String> {
    key.contains(from).then(|| key.replacen(from, to, 1))
}

fn match_in(
    ix: &StatIndex,
    lang: Language,
    kind: ModKind,
    template: &str,
    values: &[Option<f64>],
    opts: MatchOptions,
) -> MatchOutcome {
    let key = key_for(lang, template);
    let mut groups = vec![kind.group()];
    if kind != ModKind::Explicit {
        groups.push("explicit");
    }
    for (gi, group) in groups.iter().enumerate() {
        let mut attempts: Vec<(String, bool)> = vec![(key.clone(), false)];
        let [(inc, red), (more, less)] = lang.strings().word_pairs;
        for (a, b) in [(inc, red), (red, inc), (more, less), (less, more)] {
            let swapped = match lang {
                Language::En => swap_word(&key, a, b),
                Language::ZhTw => swap_substring(&key, a, b),
            };
            if let Some(k) = swapped {
                attempts.push((k, true));
            }
        }
        for (k, negated) in attempts {
            let Some((cands, vals)) = lookup(ix, group, &k, values) else {
                continue;
            };
            let value = filter_value(lang, &k, &vals).map(|v| if negated { -v } else { v });
            return match resolve(ix, cands, &opts) {
                Ok(idx) => MatchOutcome::Matched(StatMatch {
                    id: ix.ids[idx].clone(),
                    value: value.map(Num),
                    fallback: gi > 0,
                    negated,
                    resolved_by: None,
                }),
                Err(idxs) => {
                    if opts.pob_tie_break {
                        if let Some(set) = ix.mod_hashes.get(kind.group()) {
                            let narrowed: Vec<usize> = idxs
                                .iter()
                                .copied()
                                .filter(|i| {
                                    stat_hash(&ix.ids[*i]).is_some_and(|h| set.contains(&h))
                                })
                                .collect();
                            if narrowed.len() == 1 {
                                return MatchOutcome::Matched(StatMatch {
                                    id: ix.ids[narrowed[0]].clone(),
                                    value: value.map(Num),
                                    fallback: gi > 0,
                                    negated,
                                    resolved_by: Some("pob_hash".into()),
                                });
                            }
                        }
                    }
                    MatchOutcome::Ambiguous(idxs.iter().map(|i| ix.ids[*i].clone()).collect())
                }
            };
        }
    }
    MatchOutcome::NoMatch
}
