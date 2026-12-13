//! B12b U2: a unique copied in Chinese, identified on the international realm from its
//! modifiers against the pack's uniques of its class. Nothing is guessed: below the thresholds
//! the user is offered candidates, and with none the search is by modifiers.

use crate::item::Item;
use crate::pack::Pack;
use serde::Serialize;

// U2 thresholds (gate edit 2026-12-02). Edit them here only; every caller reads these.
/// An identified unique explains at least this share of the item's matched modifier hashes.
pub const IDENTIFY_EXPLAINED: f64 = 0.8;
/// ... and the item covers at least this share of the unique's own hashes (all variants).
pub const IDENTIFY_COVERED: f64 = 0.8;
/// ... from at least this many agreeing hashes (never one or two).
pub const IDENTIFY_MIN_AGREE: usize = 3;
/// ... with the runner-up's explained share at least this much lower.
pub const IDENTIFY_MARGIN: f64 = 0.2;
/// Offered candidates explain at least this share; at most `MAX_OFFERED` of them.
pub const OFFER_SCORE: f64 = 0.4;
pub const MAX_OFFERED: usize = 5;

/// One candidate unique with how many of the item's matched modifiers it has.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Candidate {
    pub name: String,
    pub base_type: String,
    /// |I ∩ U|: hashes the item and the unique share.
    pub agree: usize,
    /// |I|: the item's matched hashes.
    pub of: usize,
    /// |U|: the unique's own hashes, all variants together (U3 "N of its M modifiers").
    pub own: usize,
}

impl Candidate {
    pub fn explained(&self) -> f64 {
        self.agree as f64 / self.of.max(1) as f64
    }
    pub fn covered(&self) -> f64 {
        self.agree as f64 / self.own.max(1) as f64
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum UniqueMatch {
    Identified(Candidate),
    Offered(Vec<Candidate>),
    None,
}

/// The id part shared by every mechanism (`explicit.stat_123` → `stat_123`).
fn hash_of(id: &str) -> &str {
    id.split_once('.').map_or(id, |(_, h)| h)
}

/// U2: score each unique of the item's canonical class by the share of the item's matched stat
/// hashes it has.
pub fn identify_unique(item: &Item, pack: &Pack) -> UniqueMatch {
    let ids: Vec<&str> = item
        .modifiers
        .iter()
        .filter_map(|m| m.stat.as_ref().map(|s| s.id.as_str()))
        .collect();
    match item.item_class.as_deref() {
        Some(class) => identify_by_stats(class, &ids, pack),
        None => UniqueMatch::None,
    }
}

/// U2 on a class and a set of matched stat ids (the item's, or U7's synthetic ones).
pub fn identify_by_stats(class: &str, ids: &[&str], pack: &Pack) -> UniqueMatch {
    identify_excluding(class, ids, pack, None)
}

/// U2 with one unique left out of the candidates (U7's "a unique the pack does not know").
pub fn identify_excluding(
    class: &str,
    ids: &[&str],
    pack: &Pack,
    exclude: Option<&str>,
) -> UniqueMatch {
    let scored = score(class, ids, pack, exclude);
    let Some(top) = scored.first() else {
        return UniqueMatch::None;
    };
    let runner = scored.get(1).map_or(0.0, Candidate::explained);
    if top.explained() >= IDENTIFY_EXPLAINED
        && top.covered() >= IDENTIFY_COVERED
        && top.agree >= IDENTIFY_MIN_AGREE
        && top.explained() - runner >= IDENTIFY_MARGIN
    {
        return UniqueMatch::Identified(top.clone());
    }
    let offered = offered_of(scored);
    if offered.is_empty() {
        UniqueMatch::None
    } else {
        UniqueMatch::Offered(offered)
    }
}

/// U3/U4: the candidates offered for a choice (explained at least `OFFER_SCORE`, at most
/// `MAX_OFFERED`), the identified one first when there is one.
pub fn candidates(class: &str, ids: &[&str], pack: &Pack) -> Vec<Candidate> {
    match identify_by_stats(class, ids, pack) {
        UniqueMatch::Offered(cs) => cs,
        UniqueMatch::Identified(top) => {
            let mut all = offered_of(score(class, ids, pack, None));
            all.retain(|c| c.name != top.name);
            all.insert(0, top);
            all.truncate(MAX_OFFERED);
            all
        }
        UniqueMatch::None => Vec::new(),
    }
}

/// 0.4.1 Z3: one pack unique by name, scored as `score` scores it (its variants and bases
/// merged, the first base kept), whatever its class; `None` when the pack lacks the name.
pub fn score_name(name: &str, ids: &[&str], pack: &Pack) -> Option<Candidate> {
    let mut mine: Vec<&str> = ids.iter().map(|i| hash_of(i)).collect();
    mine.sort_unstable();
    mine.dedup();
    let mut base: Option<&str> = None;
    let mut hs: Vec<&str> = Vec::new();
    for (u, stats) in pack.uniques().iter().zip(pack.unique_stats()) {
        if u.name == name {
            base.get_or_insert(u.base_type.as_str());
            hs.extend(stats.iter().map(|s| hash_of(s)));
        }
    }
    let base = base?;
    hs.sort_unstable();
    hs.dedup();
    Some(Candidate {
        name: name.to_string(),
        base_type: base.to_string(),
        agree: mine.iter().filter(|h| hs.binary_search(h).is_ok()).count(),
        of: mine.len(),
        own: hs.len(),
    })
}

fn offered_of(scored: Vec<Candidate>) -> Vec<Candidate> {
    scored
        .into_iter()
        .filter(|c| c.explained() >= OFFER_SCORE)
        .take(MAX_OFFERED)
        .collect()
}

/// Every unique of the class sharing at least one hash, one entry per name (its variants and
/// bases merged), best explained first.
fn score(class: &str, ids: &[&str], pack: &Pack, exclude: Option<&str>) -> Vec<Candidate> {
    let mut mine: Vec<&str> = ids.iter().map(|i| hash_of(i)).collect();
    mine.sort_unstable();
    mine.dedup();
    let of = mine.len();
    if of == 0 {
        return Vec::new();
    }
    // name -> (first base, the union of its hashes)
    let mut by_name: Vec<(String, String, Vec<&str>)> = Vec::new();
    for (u, stats) in pack.uniques().iter().zip(pack.unique_stats()) {
        if exclude == Some(u.name.as_str())
            || pack
                .base(&u.base_type)
                .and_then(crate::tiers::class_for_base)
                != Some(class)
        {
            continue;
        }
        let at = match by_name.iter().position(|e| e.0 == u.name) {
            Some(i) => i,
            None => {
                by_name.push((u.name.clone(), u.base_type.clone(), Vec::new()));
                by_name.len() - 1
            }
        };
        by_name[at].2.extend(stats.iter().map(|s| hash_of(s)));
    }
    let mut out: Vec<Candidate> = by_name
        .into_iter()
        .map(|(name, base_type, mut hs)| {
            hs.sort_unstable();
            hs.dedup();
            let agree = mine.iter().filter(|h| hs.binary_search(h).is_ok()).count();
            Candidate {
                name,
                base_type,
                agree,
                of,
                own: hs.len(),
            }
        })
        .filter(|c| c.agree > 0)
        .collect();
    out.sort_by(|a, b| {
        b.explained()
            .total_cmp(&a.explained())
            .then_with(|| b.covered().total_cmp(&a.covered()))
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}
