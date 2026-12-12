//! Tier inference from PoB's mod tables (gates TI1–TI7).

use crate::item::Item;
use crate::pack::{ModEntry, Pack};
use crate::stats::{stat_hash, ModKind};
use crate::text::{lookup_key, tokenize};
use serde::Serialize;
use std::collections::HashMap;

/// Which rank is called "Tier N" (TI4, B4-1): `false`, tier 1 is the best tier of a group, as
/// the game's own client counts (owner's report, 2026-12-02).
pub const TIER_ONE_IS_LOWEST: bool = false;

/// PoB base `type` → the game's item class (TI1).
pub const BASE_TYPE_CLASSES: &[(&str, &str)] = &[
    ("Ring", "Rings"),
    ("Amulet", "Amulets"),
    ("Belt", "Belts"),
    ("Body Armour", "Body Armours"),
    ("Helmet", "Helmets"),
    ("Gloves", "Gloves"),
    ("Boots", "Boots"),
    ("Shield", "Shields"),
    ("Buckler", "Bucklers"),
    ("Focus", "Foci"),
    ("Quiver", "Quivers"),
    ("Claw", "Claws"),
    ("Dagger", "Daggers"),
    ("One Hand Sword", "One Hand Swords"),
    ("One Hand Axe", "One Hand Axes"),
    ("One Hand Mace", "One Hand Maces"),
    ("Spear", "Spears"),
    ("Flail", "Flails"),
    ("Two Hand Sword", "Two Hand Swords"),
    ("Two Hand Axe", "Two Hand Axes"),
    ("Two Hand Mace", "Two Hand Maces"),
    ("Staff", "Staves"),
    ("Talisman", "Talismans"),
    ("Bow", "Bows"),
    ("Crossbow", "Crossbows"),
    ("Wand", "Wands"),
    ("Sceptre", "Sceptres"),
    ("Fishing Rod", "Fishing Rods"),
    ("Jewel", "Jewels"),
    ("Charm", "Charms"),
];

/// PoB base types with no single item class here (flasks split by sub-type in the game; trap
/// tools and limbs have no trade category in this tool; PoB 1.0's Prospero's Coin has none on the
/// trade site).
pub const NO_CLASS_TYPES: &[&str] = &["Flask", "TrapTool", "Transcendent Limb", "Prospero's Coin"];

pub fn class_for_base_type(base_type: &str) -> Option<&'static str> {
    BASE_TYPE_CLASSES
        .iter()
        .find(|(t, _)| *t == base_type)
        .map(|(_, c)| *c)
}

/// CF2: the item class of a base, using its sub-type (`Staff` + `Warstaff` → Quarterstaves).
/// Bucklers are `type = "Shield"` in PoB and carry the `buckler` tag (PoB's own test,
/// `Modules/CalcSetup.lua:710`), so a tagged shield is a Buckler.
pub fn class_for_base(b: &crate::pack::BaseEntry) -> Option<&'static str> {
    if b.item_type == "Staff" && b.sub_type.as_deref() == Some("Warstaff") {
        return Some("Quarterstaves");
    }
    if b.item_type == "Shield" && b.tags.iter().any(|t| t == "buckler") {
        return Some("Bucklers");
    }
    class_for_base_type(&b.item_type)
}

/// TI2: reading the mod's spawn tags in PoB's order, the first tag the base carries decides;
/// it must have a weight above zero.
pub fn can_spawn(m: &ModEntry, base_tags: &[String]) -> bool {
    m.spawn_weights
        .iter()
        .find(|w| base_tags.contains(&w.tag))
        .is_some_and(|w| w.weight > 0)
}

/// IL2: the highest required level of any prefix or suffix that can spawn on the base (TI2's
/// rule over the pack's item and jewel modifiers); above it an item level buys nothing.
pub fn base_ilvl_cap(base: &crate::pack::BaseEntry, pack: &Pack) -> Option<u32> {
    pack.mods()
        .iter()
        .filter(|m| matches!(m.source.as_str(), "ModItem" | "ModJewel"))
        .filter(|m| matches!(m.affix_type.as_str(), "Prefix" | "Suffix"))
        .filter(|m| can_spawn(m, &base.tags))
        .map(|m| m.level.clamp(1, 100))
        .max()
}

/// IL2: the cap for an item: its base's; with an unknown base the highest among the class's
/// bases; with an unknown class none.
pub fn ilvl_cap(item: &Item, pack: &Pack) -> Option<u32> {
    if let Some(b) = item.base_type.as_deref().and_then(|b| pack.base(b)) {
        return base_ilvl_cap(b, pack);
    }
    let class = item.item_class.as_deref()?;
    pack.bases()
        .iter()
        .filter(|b| class_for_base(b) == Some(class))
        .filter_map(|b| base_ilvl_cap(b, pack))
        .max()
}

/// One candidate tier.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TierCandidate {
    pub key: String,
    pub affix_type: String,
    pub affix_name: String,
    pub level: u32,
    pub range: Vec<[f64; 2]>,
    /// Rank from the lowest tier of the group on this base (1 = lowest).
    pub rank_from_lowest: usize,
    /// Rank from the highest tier (1 = highest).
    pub rank_from_highest: usize,
    pub tier_count: usize,
    /// "Tier N" under `TIER_ONE_IS_LOWEST`.
    pub tier: usize,
}

/// The inference for one modifier.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TierInference {
    /// 1-based index into the item's modifiers.
    pub index: usize,
    /// `inferred` or `unknown`.
    pub label: String,
    pub candidates: Vec<TierCandidate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stated: Option<u32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub base_unknown: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// B11-3: modifiers whose every tier candidate has a single value on its line.
pub fn fixed_value_indices(tiers: &[TierInference]) -> Vec<usize> {
    tiers
        .iter()
        .filter(|t| {
            !t.candidates.is_empty()
                && t.candidates
                    .iter()
                    .all(|c| !c.range.is_empty() && c.range.iter().all(|r| r[0] == r[1]))
        })
        .map(|t| t.index)
        .collect()
}

/// The note for a stated tier (TI5, B4-2, B4-3): compared with each candidate's rank from the
/// highest; a stated tier beyond our tier count means the counts differ, not the tier.
pub fn stated_tier_note(stated: u32, cands: &[TierCandidate]) -> Option<String> {
    let stated = stated as usize;
    if cands.is_empty() || cands.iter().any(|c| c.rank_from_highest == stated) {
        return None;
    }
    let max_count = cands.iter().map(|c| c.tier_count).max().unwrap_or(0);
    if stated > max_count {
        return Some(format!(
            "stated tier {stated}: the game counts more tiers than our table ({max_count} that can spawn on this base), so the tier counts differ"
        ));
    }
    let inferred: Vec<String> = cands
        .iter()
        .map(|c| c.rank_from_highest.to_string())
        .collect();
    Some(format!(
        "stated tier {stated} differs from the inferred tier {}",
        inferred.join(" or ")
    ))
}

/// Infers tiers for the item's matched explicit, fractured and desecrated modifiers.
fn sources_for(kind: ModKind) -> &'static [&'static str] {
    match kind {
        ModKind::Explicit | ModKind::Fractured => &["ModItem", "ModJewel"],
        ModKind::Desecrated => &["ModVeiled"],
        _ => &[],
    }
}

/// The index of the mod line that carries a stat, by its English lookup key (or the swapped
/// increased/reduced form).
fn line_for(m: &ModEntry, key: &str) -> Option<usize> {
    if m.lines.len() == 1 {
        return Some(0);
    }
    let swapped: Vec<String> = [
        ("increased", "reduced"),
        ("reduced", "increased"),
        ("more", "less"),
        ("less", "more"),
    ]
    .iter()
    .filter_map(|(a, b)| {
        let words: Vec<&str> = key.split(' ').collect();
        let pos = words.iter().position(|w| w == a)?;
        let mut w = words.clone();
        w[pos] = b;
        Some(w.join(" "))
    })
    .collect();
    m.lines.iter().position(|l| {
        let k = lookup_key(&tokenize(&l.text).template);
        k == key || swapped.contains(&k)
    })
}

fn range_of(m: &ModEntry, line: usize) -> Vec<[f64; 2]> {
    m.lines[line]
        .ranges
        .iter()
        .map(|r| [r[0].0.min(r[1].0), r[0].0.max(r[1].0)])
        .collect()
}

fn fits(m: &ModEntry, line: usize, values: &[f64]) -> bool {
    let r = range_of(m, line);
    r.len() == values.len()
        && r.iter()
            .zip(values)
            .all(|(r, v)| *v >= r[0] - 1e-9 && *v <= r[1] + 1e-9)
}

/// Infers tiers for the item's matched explicit, fractured and desecrated modifiers.
pub fn infer_tiers(item: &Item, pack: &Pack) -> Vec<TierInference> {
    if !matches!(item.rarity.as_deref(), Some("Rare") | Some("Magic")) {
        return Vec::new();
    }
    let base = item
        .base_type
        .as_deref()
        .filter(|_| item.language.is_none())
        .and_then(|b| pack.base(b));
    let class = item.item_class.as_deref().unwrap_or("");
    let class_bases: Vec<&crate::pack::BaseEntry> = pack
        .bases()
        .iter()
        .filter(|b| class_for_base(b) == Some(class))
        .collect();
    let spawnable = |m: &ModEntry| -> bool {
        match base {
            Some(b) => can_spawn(m, &b.tags),
            None => !class_bases.is_empty() && class_bases.iter().all(|b| can_spawn(m, &b.tags)),
        }
    };
    let en_text: HashMap<&str, &str> = pack
        .stats()
        .iter()
        .map(|s| (s.id.as_str(), s.text.as_str()))
        .collect();
    let mut out: Vec<(TierInference, Option<&crate::item::Affix>)> = Vec::new();
    for (i, md) in item.modifiers.iter().enumerate() {
        let Some(stat) = &md.stat else { continue };
        let srcs = sources_for(md.kind);
        if srcs.is_empty() {
            continue;
        }
        let Some(h) = stat_hash(&stat.id) else {
            continue;
        };
        let text = en_text.get(stat.id.as_str()).copied().unwrap_or("");
        let key = lookup_key(text.strip_suffix(" (Local)").unwrap_or(text));
        let values: Vec<f64> = md.values.iter().map(|v| v.0).collect();
        let mut cands: Vec<TierCandidate> = Vec::new();
        for m in pack.mods() {
            if !srcs.contains(&m.source.as_str()) || !m.trade_hashes.contains(&h) || !spawnable(m) {
                continue;
            }
            if item.item_level.is_some_and(|l| m.level > l) {
                continue;
            }
            let Some(line) = line_for(m, &key) else {
                continue;
            };
            if !fits(m, line, &values) {
                continue;
            }
            let mut group: Vec<&ModEntry> = pack
                .mods()
                .iter()
                .filter(|g| {
                    g.group == m.group
                        && g.source == m.source
                        && g.trade_hashes == m.trade_hashes
                        && spawnable(g)
                })
                .collect();
            group.sort_by(|a, b| {
                a.level.cmp(&b.level).then_with(|| {
                    let ra = range_of(a, line.min(a.lines.len() - 1))
                        .first()
                        .map(|r| r[0])
                        .unwrap_or(0.0);
                    let rb = range_of(b, line.min(b.lines.len() - 1))
                        .first()
                        .map(|r| r[0])
                        .unwrap_or(0.0);
                    ra.total_cmp(&rb)
                })
            });
            let pos = group.iter().position(|g| g.key == m.key).unwrap_or(0);
            let n = group.len().max(1);
            let low = pos + 1;
            let high = n - pos;
            cands.push(TierCandidate {
                key: m.key.clone(),
                affix_type: m.affix_type.clone(),
                affix_name: m.affix_name.clone(),
                level: m.level,
                range: range_of(m, line),
                rank_from_lowest: low,
                rank_from_highest: high,
                tier_count: n,
                tier: if TIER_ONE_IS_LOWEST { low } else { high },
            });
        }
        cands.sort_by(|a, b| a.level.cmp(&b.level).then_with(|| a.key.cmp(&b.key)));
        let stated = md.affix.as_ref().and_then(|a| a.tier);
        let note = stated.and_then(|t| stated_tier_note(t, &cands));
        out.push((
            TierInference {
                index: i + 1,
                label: if cands.is_empty() {
                    "unknown"
                } else {
                    "inferred"
                }
                .into(),
                candidates: cands,
                stated,
                base_unknown: base.is_none(),
                note,
            },
            md.affix.as_ref(),
        ));
    }
    // TI6: keys shared with another modifier (same advanced header, or any in plain copy) first
    let keys: Vec<Vec<String>> = out
        .iter()
        .map(|(t, _)| t.candidates.iter().map(|c| c.key.clone()).collect())
        .collect();
    for a in 0..out.len() {
        let mut shared = Vec::new();
        for b in 0..out.len() {
            if a == b {
                continue;
            }
            let same_group = match (out[a].1, out[b].1) {
                (Some(x), Some(y)) => x == y,
                (None, None) => true,
                _ => false,
            };
            if same_group {
                shared.extend(keys[a].iter().filter(|k| keys[b].contains(k)).cloned());
            }
        }
        if !shared.is_empty() {
            out[a]
                .0
                .candidates
                .sort_by_key(|c| !shared.contains(&c.key));
        }
    }
    out.into_iter().map(|(t, _)| t).collect()
}
