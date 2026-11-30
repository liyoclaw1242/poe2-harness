//! M3 review fix: local block chance on shields and bucklers.

use appraiser_core::pack::{Pack, StatEntry};
use appraiser_core::stats::{
    match_stat, prefers_local, LocalPolicy, MatchOptions, MatchOutcome, ModKind,
};

fn s(id: &str, text: &str) -> StatEntry {
    StatEntry {
        id: id.into(),
        text: text.into(),
        kind: "explicit".into(),
        alt_texts: vec![],
    }
}

#[test]
fn shields_and_bucklers_pick_local_block_chance() {
    assert!(prefers_local("Shields", "#% increased Block chance"));
    assert!(prefers_local("Bucklers", "#% increased Block chance"));
    assert!(!prefers_local("Rings", "#% increased Block chance"));
    assert!(!prefers_local("Body Armours", "#% increased Block chance"));
    let pack = Pack::new(
        vec![
            s("explicit.stat_4147897060", "#% increased Block chance"),
            s(
                "explicit.stat_2481353198",
                "#% increased Block chance (Local)",
            ),
        ],
        vec![],
        vec![],
    );
    let opts = |c| MatchOptions {
        local: LocalPolicy::ItemClass(c),
        pob_tie_break: false,
    };
    let shield = match_stat(
        &pack,
        ModKind::Explicit,
        "#% increased Block chance",
        &[Some(20.0)],
        opts("Shields"),
    );
    assert!(
        matches!(&shield, MatchOutcome::Matched(m) if m.id == "explicit.stat_2481353198"),
        "{shield:?}"
    );
    let ring = match_stat(
        &pack,
        ModKind::Explicit,
        "#% increased Block chance",
        &[Some(20.0)],
        opts("Rings"),
    );
    assert!(
        matches!(&ring, MatchOutcome::Matched(m) if m.id == "explicit.stat_4147897060"),
        "{ring:?}"
    );
}
