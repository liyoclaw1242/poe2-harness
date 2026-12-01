//! The data pack: trade stats, mods and bases. Pure data; loading lives in `appraiser-data`.

use crate::lang::Language;
use crate::num::Num;
use crate::stats::StatIndex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Version of the on-disk pack layout. Bumped whenever a file's shape changes.
/// 4: uniques carry their modifier lines (B12b U1).
pub const SCHEMA_VERSION: u32 = 4;

/// One entry of the trade site's stat list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StatEntry {
    pub id: String,
    pub text: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// Further texts the stat list gives for the same id, in file order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alt_texts: Vec<String>,
}

/// One stat line of a mod with the range of every number in it (`[n, n]` for a fixed number).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModLine {
    pub text: String,
    pub ranges: Vec<[Num; 2]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpawnWeight {
    pub tag: String,
    pub weight: i64,
}

/// One mod from PoB's mod tables.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModEntry {
    /// PoB's key (for runes: `<rune name>|<slot>`).
    pub key: String,
    /// PoB file stem the mod comes from, e.g. `ModItem`.
    pub source: String,
    /// `Prefix`, `Suffix`, or PoB's other type label (`Other` when PoB gives none).
    pub affix_type: String,
    pub affix_name: String,
    pub group: String,
    pub level: u32,
    pub lines: Vec<ModLine>,
    pub spawn_weights: Vec<SpawnWeight>,
    pub trade_hashes: Vec<u64>,
}

/// One base item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BaseEntry {
    pub name: String,
    #[serde(rename = "type")]
    pub item_type: String,
    /// PoB's sub-type (e.g. `Warstaff` for a quarterstaff), when it has one (CF2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sub_type: Option<String>,
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implicit: Option<String>,
    pub level: u32,
    /// C3 (measurement only): what a copied item could show of its base.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sig: Option<BaseSignature>,
}

/// C3: a base's attribute requirements, base attack rate and critical chance (weapons).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BaseSignature {
    #[serde(default)]
    pub str: u32,
    #[serde(default)]
    pub dex: u32,
    #[serde(default)]
    pub int: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack_rate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crit: Option<f64>,
}

/// One unique item from PoB's unique tables (`uniques.json`, UU1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UniqueEntry {
    pub name: String,
    pub base_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub league: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// U1: the unique's modifier lines as PoB writes them (all variants; tags removed), the
    /// first `implicits` of them implicit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub implicits: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// `meta.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub schema_version: u32,
    pub pob_commit: String,
    pub generated_at: String,
}

/// A loaded pack with its lookup index.
#[derive(Debug)]
pub struct Pack {
    stats: Vec<StatEntry>,
    mods: Vec<ModEntry>,
    bases: Vec<BaseEntry>,
    uniques: Vec<UniqueEntry>,
    /// U1: each unique's lines resolved to trade stat ids by the production matcher.
    unique_stats: Vec<Vec<String>>,
    pub(crate) index: StatIndex,
    /// Traditional Chinese stat list (TW texts), indexed with zh rules, when one is loaded.
    zh_stats: Vec<StatEntry>,
    pub(crate) zh_index: Option<StatIndex>,
    /// Stat id → (pseudo id, weight) contributions (PS).
    pub(crate) pseudo: HashMap<String, Vec<(&'static str, f64)>>,
}

impl Pack {
    pub fn new(stats: Vec<StatEntry>, mods: Vec<ModEntry>, bases: Vec<BaseEntry>) -> Pack {
        let index = StatIndex::build(&stats, &mods, Language::En, None);
        let pseudo = crate::pseudo::contributions(&stats);
        Pack {
            stats,
            mods,
            bases,
            uniques: Vec::new(),
            unique_stats: Vec::new(),
            index,
            zh_stats: Vec::new(),
            zh_index: None,
            pseudo,
        }
    }

    /// Adds PoB's uniques (`uniques.json`).
    pub fn with_uniques(mut self, uniques: Vec<UniqueEntry>) -> Pack {
        self.unique_stats = uniques.iter().map(|u| self.resolve_unique(u)).collect();
        self.uniques = uniques;
        self
    }

    /// U1: a unique's lines to trade stat ids with the production matcher; a range `(a-b)` is
    /// read as its lower bound, so the line has the shape a copied item shows.
    fn resolve_unique(&self, u: &UniqueEntry) -> Vec<String> {
        use crate::stats::{match_stat, LocalPolicy, MatchOptions, MatchOutcome, ModKind};
        let class = self
            .base(&u.base_type)
            .and_then(crate::tiers::class_for_base)
            .unwrap_or("");
        let mut out = Vec::new();
        for (i, line) in u.lines.iter().enumerate() {
            let flat = lower_bounds(line);
            let t = crate::text::tokenize(&flat);
            let values: Vec<Option<f64>> = t.tokens.iter().map(|x| x.value).collect();
            let kind = if i < u.implicits {
                ModKind::Implicit
            } else {
                ModKind::Explicit
            };
            let opts = MatchOptions {
                local: LocalPolicy::ItemClass(class),
                pob_tie_break: true,
            };
            if let MatchOutcome::Matched(s) = match_stat(self, kind, &t.template, &values, opts) {
                if !out.contains(&s.id) {
                    out.push(s.id);
                }
            }
        }
        out
    }

    /// U1/U2: the resolved stat ids of each unique, parallel to [`Pack::uniques`].
    pub fn unique_stats(&self) -> &[Vec<String>] {
        &self.unique_stats
    }

    /// Adds a Traditional Chinese stat list (the TW site's texts). Local entries are recognised
    /// by id, from the English list's `(Local)` marks (ZH5).
    pub fn with_zh_stats(mut self, zh: Vec<StatEntry>) -> Pack {
        let local: HashSet<String> = self
            .stats
            .iter()
            .filter(|s| {
                s.text.ends_with(" (Local)") || s.alt_texts.iter().any(|t| t.ends_with(" (Local)"))
            })
            .map(|s| s.id.clone())
            .collect();
        let en_text: HashMap<String, String> = self
            .stats
            .iter()
            .map(|s| (s.id.clone(), s.text.clone()))
            .collect();
        self.zh_index = Some(StatIndex::build(
            &zh,
            &self.mods,
            Language::ZhTw,
            Some((&local, &en_text)),
        ));
        self.zh_stats = zh;
        self
    }

    pub fn uniques(&self) -> &[UniqueEntry] {
        &self.uniques
    }

    pub fn zh_stats(&self) -> &[StatEntry] {
        &self.zh_stats
    }

    pub fn has_zh(&self) -> bool {
        self.zh_index.is_some()
    }

    /// Ids of the English stat list (the realm list for `intl` when no refreshed list is used).
    pub fn stat_ids(&self) -> HashSet<String> {
        self.stats.iter().map(|s| s.id.clone()).collect()
    }

    pub fn stats(&self) -> &[StatEntry] {
        &self.stats
    }

    pub fn mods(&self) -> &[ModEntry] {
        &self.mods
    }

    pub fn bases(&self) -> &[BaseEntry] {
        &self.bases
    }

    pub fn base(&self, name: &str) -> Option<&BaseEntry> {
        self.bases.iter().find(|b| b.name == name)
    }
}

/// U1: `(30-40)` becomes `30`, `(-10-10)` becomes `-10`; other text is kept.
fn lower_bounds(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('(') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find(')') {
            Some(close) => {
                let inner = &after[..close];
                let lower = inner
                    .char_indices()
                    .skip(1)
                    .find(|(_, c)| *c == '-')
                    .map(|(i, _)| &inner[..i]);
                match lower.filter(|l| l.trim().parse::<f64>().is_ok()) {
                    Some(l) => out.push_str(l.trim()),
                    None => {
                        out.push('(');
                        out.push_str(inner);
                        out.push(')');
                    }
                }
                rest = &after[close + 1..];
            }
            None => {
                out.push_str(&rest[open..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}
