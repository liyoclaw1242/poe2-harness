//! Related items (gates RI1–RI4): fragment sets and what they lead to.

use crate::pack::UniqueEntry;

/// A set of fragment or key names and the boss they open, named exactly as PoB's `Source:`
/// lines write it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RelatedGroup {
    pub members: &'static [&'static str],
    pub boss: &'static str,
}

/// Written by us (at most 20 groups). Only pairs tied to the static list and a PoB source line.
pub const GROUPS: &[RelatedGroup] = &[RelatedGroup {
    members: &[
        "Primary Calamity Fragment",
        "Secondary Calamity Fragment",
        "Tertiary Calamity Fragment",
    ],
    boss: "Arbiter of Ash",
}];

/// The group an item name belongs to.
pub fn group_for<'a>(groups: &'a [RelatedGroup], name: &str) -> Option<&'a RelatedGroup> {
    groups.iter().find(|g| g.members.contains(&name))
}

/// Uniques whose source line names the boss (derived, never typed in; RI2).
pub fn drops<'a>(boss: &str, uniques: &'a [UniqueEntry]) -> Vec<&'a UniqueEntry> {
    let tagged = format!("unique{{{boss}}}");
    uniques
        .iter()
        .filter(|u| {
            u.source
                .as_deref()
                .is_some_and(|s| s.contains(&tagged) || s.contains(boss))
        })
        .collect()
}
