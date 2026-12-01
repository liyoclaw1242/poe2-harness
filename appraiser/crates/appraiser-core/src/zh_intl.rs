//! Phase 4.3 B12: Traditional Chinese text on the international realm. What can be resolved from
//! data already held (the two official static lists, the pack's uniques) is resolved here, in
//! one place the tray and the CLI both call; what cannot falls to a clear state (B12c).

use crate::exchange::{static_id, StaticEntry};
use crate::identify::{identify_unique, Candidate, UniqueMatch};
use crate::item::Item;
use crate::lang::Language;
use crate::pack::Pack;
use crate::query::QueryOptions;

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
    /// Nothing to resolve (English text, the TW realm, a rare or magic item, or a name the lists
    /// do not hold, which RL3 then refuses: B12c).
    Untouched,
}

/// A1, U2, U9: resolve zh text on the international realm only.
pub fn resolve(
    item: &Item,
    pack: &Pack,
    intl: bool,
    tw_static: Option<&[StaticEntry]>,
    intl_static: Option<&[StaticEntry]>,
) -> ZhResolution {
    if !intl || item.language != Some(Language::ZhTw) {
        return ZhResolution::Untouched;
    }
    let rarity = item.rarity.as_deref().unwrap_or("");
    if rarity == "Unique" {
        // U6: an unidentified unique stays refused (its candidates need the base's English name)
        return if item.unidentified {
            ZhResolution::Untouched
        } else {
            ZhResolution::Unique(identify_unique(item, pack))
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

/// The item and options a resolution searches with: an identified (or chosen) unique by its
/// English name and base (U3); a unique not recognised, or still to be chosen, by its modifiers
/// (U5, U4); a stackable by its English name (A1).
pub fn apply(item: &Item, opts: &QueryOptions, r: &ZhResolution) -> (Item, QueryOptions) {
    let mut item = item.clone();
    let mut opts = opts.clone();
    match r {
        ZhResolution::Unique(UniqueMatch::Identified(c)) => english_unique(&mut item, &mut opts, c),
        ZhResolution::Unique(_) => opts.unique_by_mods = true,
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
