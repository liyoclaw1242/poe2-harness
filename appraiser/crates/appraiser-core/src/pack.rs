//! The data pack: trade stats, mods and bases. Pure data; loading lives in `appraiser-data`.

use crate::lang::Language;
use crate::num::Num;
use crate::stats::StatIndex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Version of the on-disk pack layout. Bumped whenever a file's shape changes.
pub const SCHEMA_VERSION: u32 = 3;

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
            index,
            zh_stats: Vec::new(),
            zh_index: None,
            pseudo,
        }
    }

    /// Adds PoB's uniques (`uniques.json`).
    pub fn with_uniques(mut self, uniques: Vec<UniqueEntry>) -> Pack {
        self.uniques = uniques;
        self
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
