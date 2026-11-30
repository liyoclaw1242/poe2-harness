//! The data pack: trade stats, mods and bases. Pure data; loading lives in `appraiser-data`.

use crate::num::Num;
use crate::stats::StatIndex;
use serde::{Deserialize, Serialize};

/// Version of the on-disk pack layout. Bumped whenever a file's shape changes.
pub const SCHEMA_VERSION: u32 = 1;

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
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub implicit: Option<String>,
    pub level: u32,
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
    pub(crate) index: StatIndex,
}

impl Pack {
    pub fn new(stats: Vec<StatEntry>, mods: Vec<ModEntry>, bases: Vec<BaseEntry>) -> Pack {
        let index = StatIndex::build(&stats, &mods);
        Pack {
            stats,
            mods,
            bases,
            index,
        }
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
