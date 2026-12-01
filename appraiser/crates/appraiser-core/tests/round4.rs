//! Loop round 4 (section (o)) in the core: TX2 (term markup), KD4 (line bound).
use appraiser_core::detail::{bound_line, strip_markup, CUT_MARK, MAX_LINE_CHARS};

#[test]
fn tx2_term_markup_becomes_the_shown_words() {
    assert_eq!(
        strip_markup("+31% to [Fire] Resistance"),
        "+31% to Fire Resistance"
    );
    assert_eq!(
        strip_markup("+52 to maximum [Life|Life]"),
        "+52 to maximum Life"
    );
    assert_eq!(
        strip_markup("[ColdDamage|Cold] and [Fire] and [Key|Two Words]"),
        "Cold and Fire and Two Words"
    );
    // unbalanced and nested brackets are left as they are
    assert_eq!(strip_markup("+11 to [Strength"), "+11 to [Strength");
    assert_eq!(strip_markup("a ] b"), "a ] b");
    assert_eq!(strip_markup("[outer [inner|x] y]"), "[outer [inner|x] y]");
}

#[test]
fn kd4_a_long_line_is_cut_with_a_visible_mark() {
    let long = "x".repeat(MAX_LINE_CHARS + 50);
    let (s, cut) = bound_line(&long);
    assert!(cut);
    assert!(s.ends_with(CUT_MARK));
    assert_eq!(s.chars().count(), MAX_LINE_CHARS + CUT_MARK.chars().count());
    assert_eq!(bound_line("short"), ("short".to_string(), false));
}
