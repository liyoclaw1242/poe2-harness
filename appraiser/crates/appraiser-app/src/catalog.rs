//! The data the app prices with: the PoB pack and the refreshed lists (as the CLI loads them).

use appraiser_core::exchange::StaticEntry;
use appraiser_core::msg::Msg;
use appraiser_core::pack::Pack;
use appraiser_core::query::Realm;
use appraiser_data::{load_pack, refresh, LoadError, DATAGEN_COMMAND};
use appraiser_shell::model::ErrorState;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

pub struct Catalog {
    pub pack: Pack,
    pub realm: Realm,
    pub realm_ids: Option<Arc<HashSet<String>>>,
    pub static_entries: Option<Vec<StaticEntry>>,
    pub notes: Vec<Msg>,
    /// (realm, kind, fetch time) of every list file this catalog read, for B3-2.
    pub fetched: Vec<(String, String, Option<u64>)>,
    /// UL5: the data pack's own stat count (the measure for a first refresh).
    pub pack_stats: usize,
    /// UL2/UL3: the data pack's date and PoB commit.
    pub pack_date: String,
    pub pob_commit: String,
}

impl Catalog {
    /// Whether a list file it read was rewritten since (a later fetch time, or one appeared or
    /// went away), checked at a user action (B3-2).
    pub fn is_stale(&self, cache: Option<&Path>) -> bool {
        let Some(c) = cache else {
            return false;
        };
        self.fetched
            .iter()
            .any(|(r, k, t)| refresh::fetched_at(c, r, k) != *t)
    }
}

/// The list files a catalog for this realm reads.
fn files_for(realm: Realm) -> Vec<(String, String)> {
    let mut v = vec![("tw".to_string(), "stats".to_string())];
    if realm == Realm::Intl {
        v.push(("intl".into(), "stats".into()));
    }
    v.push((realm.name().to_string(), "static".to_string()));
    v
}

/// Loads the pack and the refreshed lists for a realm.
pub fn load(
    data_dir: Option<&Path>,
    cache: Option<&Path>,
    realm: Realm,
    now_ms: u64,
) -> Result<Catalog, ErrorState> {
    load_in(data_dir, cache, realm, now_ms, false)
}

/// Round (s) PD3: the error state of a pack that cannot be used; in a release folder it says to
/// download the zip again (no `cargo` command), and a schema mismatch names both versions.
pub fn pack_error(e: Option<&LoadError>, release: bool) -> ErrorState {
    match e {
        Some(LoadError::SchemaMismatch { found, expected }) => ErrorState::PackSchema {
            found: *found,
            expected: *expected,
            release,
        },
        _ if release => ErrorState::NoDataPackRelease,
        _ => ErrorState::NoDataPack(DATAGEN_COMMAND.to_string()),
    }
}

/// [`load`], knowing whether the program runs from a release folder.
pub fn load_in(
    data_dir: Option<&Path>,
    cache: Option<&Path>,
    realm: Realm,
    now_ms: u64,
    release: bool,
) -> Result<Catalog, ErrorState> {
    let dir = data_dir.ok_or_else(|| pack_error(None, release))?;
    let (pob, meta) = load_pack(dir).map_err(|e| pack_error(Some(&e), release))?;
    let pack_stats = pob.stats().len();
    let mut notes = Vec::new();
    let mut stats = |r: &str| -> Option<Vec<appraiser_core::pack::StatEntry>> {
        let c = cache?;
        let (loaded, warnings) = refresh::load_stats(c, r, now_ms);
        if !warnings.is_empty() {
            notes.push(
                Msg::new("note.list_unreadable")
                    .p("command", format!("appraiser data refresh --realm {r}")),
            );
        }
        let l = loaded?;
        if refresh::age_note("stats", r, l.age_ms).is_some() {
            notes.push(
                Msg::new("note.list_age")
                    .p("days", l.age_ms / 86_400_000)
                    .p("command", format!("appraiser data refresh --realm {r}")),
            );
        }
        Some(l.value)
    };
    let tw = stats("tw");
    let intl = if realm == Realm::Intl {
        stats("intl")
    } else {
        None
    };
    if realm == Realm::Tw && tw.is_none() {
        return Err(ErrorState::Unsupported(
            "the TW stat list is missing; fetch it with: appraiser data refresh --realm tw".into(),
        ));
    }
    let uniques = pob.uniques().to_vec();
    let mut pack = match intl {
        Some(list) => {
            Pack::new(list, pob.mods().to_vec(), pob.bases().to_vec()).with_uniques(uniques)
        }
        None => pob,
    };
    let realm_ids: HashSet<String> = match realm {
        Realm::Intl => pack.stat_ids(),
        Realm::Tw => tw.iter().flatten().map(|s| s.id.clone()).collect(),
    };
    if let Some(tw) = tw {
        pack = pack.with_zh_stats(tw);
    }
    let static_entries = cache.and_then(|c| {
        refresh::load_static(c, realm.name(), now_ms)
            .0
            .map(|l| l.value)
    });
    let fetched = files_for(realm)
        .into_iter()
        .map(|(r, k)| {
            let t = cache.and_then(|c| refresh::fetched_at(c, &r, &k));
            (r, k, t)
        })
        .collect();
    Ok(Catalog {
        pack,
        realm,
        realm_ids: Some(Arc::new(realm_ids)),
        static_entries,
        notes,
        fetched,
        pack_stats,
        pack_date: meta.generated_at.chars().take(10).collect(),
        pob_commit: meta.pob_commit.chars().take(8).collect(),
    })
}
