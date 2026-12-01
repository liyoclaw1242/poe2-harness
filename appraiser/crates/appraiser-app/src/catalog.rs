//! The data the app prices with: the PoB pack and the refreshed lists (as the CLI loads them).

use appraiser_core::exchange::StaticEntry;
use appraiser_core::pack::Pack;
use appraiser_core::query::Realm;
use appraiser_data::{load_pack, refresh, DATAGEN_COMMAND};
use appraiser_shell::model::ErrorState;
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

pub struct Catalog {
    pub pack: Pack,
    pub realm: Realm,
    pub realm_ids: Option<Arc<HashSet<String>>>,
    pub static_entries: Option<Vec<StaticEntry>>,
    pub notes: Vec<String>,
}

/// Loads the pack and the refreshed lists for a realm.
pub fn load(
    data_dir: Option<&Path>,
    cache: Option<&Path>,
    realm: Realm,
    now_ms: u64,
) -> Result<Catalog, ErrorState> {
    let dir = data_dir.ok_or_else(|| ErrorState::NoDataPack(DATAGEN_COMMAND.to_string()))?;
    let (pob, _) =
        load_pack(dir).map_err(|_| ErrorState::NoDataPack(DATAGEN_COMMAND.to_string()))?;
    let mut notes = Vec::new();
    let mut stats = |r: &str| -> Option<Vec<appraiser_core::pack::StatEntry>> {
        let c = cache?;
        let (loaded, warnings) = refresh::load_stats(c, r, now_ms);
        notes.extend(warnings);
        let l = loaded?;
        if let Some(n) = refresh::age_note("stats", r, l.age_ms) {
            notes.push(n);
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
    Ok(Catalog {
        pack,
        realm,
        realm_ids: Some(Arc::new(realm_ids)),
        static_entries,
        notes,
    })
}
