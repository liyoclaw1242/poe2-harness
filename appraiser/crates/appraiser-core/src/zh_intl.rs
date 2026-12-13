//! Phase 4.3 B12: Traditional Chinese text on the international realm. What can be resolved from
//! data already held (the two official static lists, the pack's uniques) is resolved here, in
//! one place the tray and the CLI both call; what cannot falls to a clear state (B12c).

use crate::exchange::{static_id, StaticEntry};
use crate::identify::{identify_unique, score_name, Candidate, UniqueMatch, MAX_OFFERED};
use crate::item::Item;
use crate::lang::Language;
use crate::pack::Pack;
use crate::query::QueryOptions;
use serde::Deserialize;

/// 0.4.1 R11: the table's file name, in the data folder beside the pack (not compiled in).
pub const ZH_UNIQUE_NAMES_FILE: &str = "unique_names_zh_tw.json";

/// Z1: one zh unique name and base with the English unique name (poe2db.tw/tw/Unique_item).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ZhUniqueName {
    pub zh_name: String,
    pub zh_base: String,
    pub en_name: String,
}

/// Z1: the zh → English unique name table, with where it came from.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct ZhUniqueNames {
    pub source: String,
    pub fetched: String,
    pub licence: String,
    pub entries: Vec<ZhUniqueName>,
}

impl ZhUniqueNames {
    /// Parses the table; refuses an empty field and a `(zh_name, zh_base)` pair given twice.
    pub fn from_json(text: &str) -> Result<ZhUniqueNames, String> {
        let t: ZhUniqueNames = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if t.source.is_empty() || t.fetched.is_empty() || t.licence.is_empty() {
            return Err("source, fetched and licence are required".into());
        }
        let mut pairs = std::collections::HashSet::new();
        for e in &t.entries {
            if e.zh_name.is_empty() || e.zh_base.is_empty() || e.en_name.is_empty() {
                return Err(format!("an entry has an empty field: {e:?}"));
            }
            if !pairs.insert((e.zh_name.as_str(), e.zh_base.as_str())) {
                return Err(format!("pair repeated: {} {}", e.zh_name, e.zh_base));
            }
        }
        Ok(t)
    }

    /// Z3.1: the English name of a zh name and base; without a pair hit, of the name alone when
    /// the table holds exactly one entry for it.
    pub fn lookup(&self, zh_name: &str, zh_base: Option<&str>) -> Option<&str> {
        self.lookup_by(zh_name, zh_base).map(|(en, _)| en)
    }

    /// `lookup`, also telling whether the pair matched (`true`) or the name alone (`false`).
    pub fn lookup_by(&self, zh_name: &str, zh_base: Option<&str>) -> Option<(&str, bool)> {
        if let Some(b) = zh_base {
            if let Some(e) = self
                .entries
                .iter()
                .find(|e| e.zh_name == zh_name && e.zh_base == b)
            {
                return Some((&e.en_name, true));
            }
        }
        let mut named = self.entries.iter().filter(|e| e.zh_name == zh_name);
        match (named.next(), named.next()) {
            (Some(e), None) => Some((&e.en_name, false)),
            _ => None,
        }
    }
}

/// A stackable matched by exact text in the TW static list (A1).
#[derive(Clone, Debug, PartialEq)]
pub struct Stackable {
    pub id: String,
    pub group: String,
    /// The international list's text for the same id, when that list is cached (A4).
    pub english: Option<String>,
    /// A2: `Some(false)` when the international list is cached and lacks the id (not tradable
    /// on this realm's exchange); `None` when that list is not cached.
    pub on_intl: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ZhResolution {
    Stackable(Stackable),
    Unique(UniqueMatch),
    /// 0.4.1 Z3/R4: a unique named from the zh → English table (a pack unique): searched by its
    /// English name only (R2). `by_mods` is what the modifier route gives, kept for the
    /// candidate list (R5) and the log line of a disagreement (Z5).
    NamedUnique {
        c: Candidate,
        by_mods: UniqueMatch,
    },
    /// Nothing to resolve (English text, the TW realm, a rare or magic item, or a name the lists
    /// do not hold, which RL3 then refuses: B12c).
    Untouched,
}

/// A1, U2, U9: resolve zh text on the international realm only. 0.4.1 Z3: an identified
/// unique is looked up in `names` first (R6: the app and CLI pass the table they loaded).
pub fn resolve(
    item: &Item,
    pack: &Pack,
    intl: bool,
    tw_static: Option<&[StaticEntry]>,
    intl_static: Option<&[StaticEntry]>,
    names: Option<&ZhUniqueNames>,
) -> ZhResolution {
    if !intl || item.language != Some(Language::ZhTw) {
        return ZhResolution::Untouched;
    }
    let rarity = item.rarity.as_deref().unwrap_or("");
    if rarity == "Unique" {
        // U6: an unidentified unique stays refused (its candidates need the base's English name)
        if item.unidentified {
            return ZhResolution::Untouched;
        }
        let by_mods = identify_unique(item, pack);
        // Z3: a name hit that names a pack unique; otherwise the modifier route, unchanged.
        // A hit on the name alone (the base not the table's) yields to a modifier route that
        // confidently identifies a different unique.
        let named = names
            .zip(item.name.as_deref())
            .and_then(|(t, n)| t.lookup_by(n, item.base_type.as_deref()))
            .filter(|(en, by_pair)| {
                *by_pair || !matches!(&by_mods, UniqueMatch::Identified(w) if w.name != *en)
            })
            .and_then(|(en, _)| score_name(en, &stat_ids(item), pack));
        return match named {
            Some(c) => ZhResolution::NamedUnique { c, by_mods },
            None => ZhResolution::Unique(by_mods),
        };
    }
    if matches!(rarity, "Rare" | "Magic") {
        return ZhResolution::Untouched;
    }
    let name = item.base_type.as_deref().unwrap_or("");
    match tw_static.and_then(|s| static_id(s, name)) {
        Some(e) => {
            let en = intl_static.map(|s| s.iter().find(|x| x.id == e.id));
            ZhResolution::Stackable(Stackable {
                id: e.id.clone(),
                group: e.group.clone(),
                english: en.flatten().map(|x| x.text.clone()),
                on_intl: en.map(|x| x.is_some()),
            })
        }
        None => ZhResolution::Untouched,
    }
}

fn stat_ids(item: &Item) -> Vec<&str> {
    item.modifiers
        .iter()
        .filter_map(|m| m.stat.as_ref().map(|s| s.id.as_str()))
        .collect()
}

/// U4, R5: the candidates a zh unique's panel and CLI offer: the modifier route's (identified
/// first); for a named unique, the named one first, then the modifier-route winner when it
/// differs, then the rest, at most `MAX_OFFERED`.
pub fn unique_candidates(item: &Item, pack: &Pack, r: &ZhResolution) -> Vec<Candidate> {
    let ids = stat_ids(item);
    let mut cs = crate::identify::candidates(item.item_class.as_deref().unwrap_or(""), &ids, pack);
    if let ZhResolution::NamedUnique { c, .. } = r {
        cs.retain(|x| x.name != c.name);
        cs.insert(0, c.clone());
        cs.truncate(MAX_OFFERED);
    }
    cs
}

/// The item and options a resolution searches with: an identified (or chosen) unique by its
/// English name and base (U3); a unique not recognised, or still to be chosen, by its modifiers
/// (U5, U4); a stackable by its English name (A1).
pub fn apply(item: &Item, opts: &QueryOptions, r: &ZhResolution) -> (Item, QueryOptions) {
    let mut item = item.clone();
    let mut opts = opts.clone();
    match r {
        ZhResolution::Unique(UniqueMatch::Identified(c)) => english_unique(&mut item, &mut opts, c),
        ZhResolution::NamedUnique { c, .. } => named_unique(&mut item, &mut opts, c),
        ZhResolution::Unique(UniqueMatch::Offered(_) | UniqueMatch::None) => {
            opts.unique_by_mods = true
        }
        ZhResolution::Stackable(s) => {
            opts.zh_resolved = true;
            opts.english_type = s.english.clone();
        }
        ZhResolution::Untouched => {}
    }
    (item, opts)
}

/// U3/U4: search a unique by the chosen candidate's English name and base.
pub fn english_unique(item: &mut Item, opts: &mut QueryOptions, c: &Candidate) {
    item.name = Some(c.name.clone());
    item.base_type = Some(c.base_type.clone());
    opts.zh_resolved = true;
    opts.unique_by_mods = false;
    opts.unique_name_only = false;
}

/// 0.4.1 R2: a unique named from the table, searched by its English name only (no `type`: many
/// names sit on more than one base).
pub fn named_unique(item: &mut Item, opts: &mut QueryOptions, c: &Candidate) {
    english_unique(item, opts, c);
    opts.unique_name_only = true;
}

/// U5 by choice ("none of these"): back to the name and base as copied, searched by modifiers.
pub fn by_modifiers(
    item: &mut Item,
    opts: &mut QueryOptions,
    name: Option<String>,
    base: Option<String>,
) {
    item.name = name;
    item.base_type = base;
    opts.zh_resolved = false;
    opts.unique_by_mods = true;
    opts.unique_name_only = false;
}

/// A7: the assumption the id route rests on, checked on a pair of static lists: the same ids,
/// the same group for each id, and no text repeated within either list.
pub fn lists_agree(tw: &[StaticEntry], intl: &[StaticEntry]) -> Result<usize, String> {
    use std::collections::{HashMap, HashSet};
    let index = |l: &[StaticEntry]| -> Result<HashMap<String, String>, String> {
        let mut m = HashMap::new();
        let mut texts = HashSet::new();
        for e in l {
            if !texts.insert(e.text.clone()) {
                return Err(format!("text repeated: {}", e.text));
            }
            m.insert(e.id.clone(), e.group.clone());
        }
        Ok(m)
    };
    let (a, b) = (index(tw)?, index(intl)?);
    if a.len() != b.len() || a.keys().any(|k| !b.contains_key(k)) {
        return Err(format!("id sets differ ({} / {})", a.len(), b.len()));
    }
    if let Some((k, _)) = a.iter().find(|(k, g)| b.get(*k) != Some(*g)) {
        return Err(format!("group differs for {k}"));
    }
    Ok(a.len())
}
