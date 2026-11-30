//! Pseudo stats (gates PS1–PS7): totals the trade site computes over the whole item.
//!
//! The table is written by us. Contributors are named by their English stat-list text and
//! resolved to ids when the pack loads; a text the pack lacks is skipped, never invented.

use crate::pack::StatEntry;
use std::collections::HashMap;

pub const TOTAL_FIRE: &str = "pseudo.pseudo_total_fire_resistance";
pub const TOTAL_COLD: &str = "pseudo.pseudo_total_cold_resistance";
pub const TOTAL_LIGHTNING: &str = "pseudo.pseudo_total_lightning_resistance";
pub const TOTAL_ELEMENTAL: &str = "pseudo.pseudo_total_elemental_resistance";
pub const TOTAL_CHAOS: &str = "pseudo.pseudo_total_chaos_resistance";
pub const TOTAL_STR: &str = "pseudo.pseudo_total_strength";
pub const TOTAL_DEX: &str = "pseudo.pseudo_total_dexterity";
pub const TOTAL_INT: &str = "pseudo.pseudo_total_intelligence";
pub const TOTAL_LIFE: &str = "pseudo.pseudo_total_life";
pub const TOTAL_MANA: &str = "pseudo.pseudo_total_mana";

/// (pseudo id, contributing English stat texts with their weight).
pub const TABLE: &[(&str, &[(&str, f64)])] = &[
    (
        TOTAL_FIRE,
        &[
            ("#% to Fire Resistance", 1.0),
            ("#% to Fire and Cold Resistances", 1.0),
            ("#% to Fire and Lightning Resistances", 1.0),
            ("#% to all Elemental Resistances", 1.0),
        ],
    ),
    (
        TOTAL_COLD,
        &[
            ("#% to Cold Resistance", 1.0),
            ("#% to Fire and Cold Resistances", 1.0),
            ("#% to Cold and Lightning Resistances", 1.0),
            ("#% to all Elemental Resistances", 1.0),
        ],
    ),
    (
        TOTAL_LIGHTNING,
        &[
            ("#% to Lightning Resistance", 1.0),
            ("#% to Fire and Lightning Resistances", 1.0),
            ("#% to Cold and Lightning Resistances", 1.0),
            ("#% to all Elemental Resistances", 1.0),
        ],
    ),
    (TOTAL_CHAOS, &[("#% to Chaos Resistance", 1.0)]),
    (
        TOTAL_STR,
        &[
            ("# to Strength", 1.0),
            ("# to Strength and Dexterity", 1.0),
            ("# to Strength and Intelligence", 1.0),
            ("# to all Attributes", 1.0),
        ],
    ),
    (
        TOTAL_DEX,
        &[
            ("# to Dexterity", 1.0),
            ("# to Strength and Dexterity", 1.0),
            ("# to Dexterity and Intelligence", 1.0),
            ("# to all Attributes", 1.0),
        ],
    ),
    (
        TOTAL_INT,
        &[
            ("# to Intelligence", 1.0),
            ("# to Strength and Intelligence", 1.0),
            ("# to Dexterity and Intelligence", 1.0),
            ("# to all Attributes", 1.0),
        ],
    ),
    (TOTAL_LIFE, &[("# to maximum Life", 1.0)]),
    (TOTAL_MANA, &[("# to maximum Mana", 1.0)]),
];

/// The element totals that make up the elemental total.
pub const ELEMENTS: [&str; 3] = [TOTAL_FIRE, TOTAL_COLD, TOTAL_LIGHTNING];

/// Emission order of pseudo filters (PS3): elemental total, chaos, life, mana, attributes.
pub const EMIT_ORDER: [&str; 7] = [
    TOTAL_ELEMENTAL,
    TOTAL_CHAOS,
    TOTAL_LIFE,
    TOTAL_MANA,
    TOTAL_STR,
    TOTAL_DEX,
    TOTAL_INT,
];

/// Stat id → contributions, for every non-local stat (any group) whose text is in the table.
pub(crate) fn contributions(stats: &[StatEntry]) -> HashMap<String, Vec<(&'static str, f64)>> {
    const GROUPS: [&str; 7] = [
        "explicit",
        "implicit",
        "rune",
        "enchant",
        "fractured",
        "desecrated",
        "crafted",
    ];
    let mut out: HashMap<String, Vec<(&'static str, f64)>> = HashMap::new();
    for s in stats {
        let group = s.id.split('.').next().unwrap_or("");
        if !GROUPS.contains(&group) {
            continue;
        }
        for (pseudo, contributors) in TABLE {
            for (text, weight) in contributors.iter() {
                // a local entry never matches: its text carries " (Local)"
                if s.text == *text || s.alt_texts.iter().any(|t| t == text) {
                    out.entry(s.id.clone()).or_default().push((pseudo, *weight));
                }
            }
        }
    }
    out
}
