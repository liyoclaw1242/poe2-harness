//! The holdings ("I have") pricing spec, pure parts (docs/research/2026-12-07-appraiser-holdings-
//! pricing.md): HP0 (the read region keeps the Remnant scale), HP1 (cells from word boxes in
//! three groupings), HP3 (names on the static lists), and review edit 2 (Remnant rows from the
//! words left of the 40% limit).

use appraiser_core::exchange::StaticEntry;
use appraiser_core::reward::*;
use appraiser_data::testpack;

// ---------------------------------------------------------------------------------------------
// HP0

#[test]
fn hp0_the_left_60_percent_keeps_the_remnant_scale_at_16_9_sizes() {
    // (width, height, the scale today's left-40% read gets)
    for (w, h, want) in [(1920, 1080, 2.0), (2560, 1440, 1.0), (3840, 2160, 1.0)] {
        let old = prepare_scale(w, h, LEFT_SHARE, 1200, 2600);
        let new = prepare_scale(w, h, READ_SHARE, 1200, 2600);
        assert_eq!(old, want, "{w}x{h} today");
        assert_eq!(
            new, want,
            "{w}x{h}: the left 60% reads at the Remnant's scale"
        );
    }
    // a whole-client read would not (review edit 1): 1080p and 4K lose scale
    assert!(prepare_scale(1920, 1080, 1.0, 1200, 2600) < 2.0);
    assert!(prepare_scale(3840, 2160, 1.0, 1200, 2600) < 1.0);
    assert_eq!(READ_SHARE, 0.6);
    assert_eq!(LEFT_SHARE, 0.4, "the Remnant limit is unchanged");
    assert_eq!(MAX_TYPES, 3, "the Remnant budget is unchanged");
    // prepare uses the same scale
    let img = Image {
        width: 200,
        height: 100,
        bgra: vec![128; 200 * 100 * 4],
    };
    let p = img.prepare(READ_SHARE, 1200, 2600);
    assert_eq!((p.width, p.height), (240, 200));
}

// ---------------------------------------------------------------------------------------------
// The synthetic grid, modelled on the owner's screenshots at 2560×1440: three columns of cells,
// an icon at the left of each cell with a small quantity over its top-left corner, the name to
// the right in larger text, wrapped names on a second line.

#[derive(Clone, Copy, PartialEq, Debug)]
enum Grouping {
    /// One engine line per cell line (quantity alone, name alone).
    Cell,
    /// One engine line per grid row (every quantity and first name line of the row), one for the
    /// row's second lines.
    Row,
    /// As `Cell`, with every digit its own word.
    Chars,
}

const COLS: [f64; 3] = [570.0, 860.0, 1150.0];
const ROW0: f64 = 220.0;
const ROW_STEP: f64 = 110.0;
const NAME_H: f64 = 24.0;
const QTY_H: f64 = 18.0;

struct Cell<'a> {
    col: usize,
    row: usize,
    qty: Option<&'a str>,
    lines: &'a [&'a str],
}

struct Builder {
    words: Vec<OcrWord>,
    lines: usize,
    zh: bool,
    g: Grouping,
}

impl Builder {
    fn new(zh: bool, g: Grouping) -> Builder {
        Builder {
            words: Vec::new(),
            lines: 0,
            zh,
            g,
        }
    }
    fn line(&mut self) -> usize {
        self.lines += 1;
        self.lines - 1
    }
    fn word(&mut self, text: &str, left: f64, top: f64, width: f64, h: f64, line: usize) {
        self.words.push(OcrWord {
            text: text.into(),
            left,
            top,
            width,
            height: h,
            line,
        });
    }
    /// A run of text at `left`, `top` as the engine reads it: Chinese one word per character
    /// (ASCII runs kept together), English one word per space-separated token.
    fn text(&mut self, s: &str, left: f64, top: f64, h: f64, line: usize) -> f64 {
        let mut x = left;
        if self.zh {
            let mut ascii = String::new();
            let mut ax = x;
            let flush = |b: &mut Builder, ascii: &mut String, ax: f64| {
                if !ascii.is_empty() {
                    let w = 10.0 * ascii.chars().count() as f64;
                    b.word(ascii, ax, top, w, h, line);
                    ascii.clear();
                }
            };
            for c in s.chars() {
                if c == ' ' {
                    flush(self, &mut ascii, ax);
                    x += 8.0;
                } else if c.is_ascii_alphanumeric() && self.g == Grouping::Chars {
                    flush(self, &mut ascii, ax);
                    self.word(&c.to_string(), x, top, 10.0, h, line);
                    x += 10.0;
                } else if c.is_ascii_alphanumeric() {
                    if ascii.is_empty() {
                        ax = x;
                    }
                    ascii.push(c);
                    x += 10.0;
                } else {
                    flush(self, &mut ascii, ax);
                    self.word(&c.to_string(), x, top, 22.0, h, line);
                    x += 22.0;
                }
            }
            flush(self, &mut ascii, ax);
        } else {
            for t in s.split_whitespace() {
                let w = 9.0 * t.chars().count() as f64;
                self.word(t, x, top, w, h, line);
                x += w + 5.0;
            }
        }
        x
    }
    fn qty(&mut self, q: &str, left: f64, top: f64, line: usize) {
        if self.g == Grouping::Chars {
            for (i, c) in q.chars().enumerate() {
                self.word(
                    &c.to_string(),
                    left + 10.0 * i as f64,
                    top,
                    10.0,
                    QTY_H,
                    line,
                );
            }
        } else {
            self.word(q, left, top, 10.0 * q.chars().count() as f64, QTY_H, line);
        }
    }
    fn grid(&mut self, cells: &[Cell]) {
        let rows = cells.iter().map(|c| c.row).max().unwrap_or(0) + 1;
        for r in 0..rows {
            let (first, second) = (self.line(), self.line());
            for c in cells.iter().filter(|c| c.row == r) {
                let x = COLS[c.col];
                let y = ROW0 + ROW_STEP * r as f64;
                let (ql, nl, wl) = match self.g {
                    Grouping::Row => (first, first, second),
                    _ => (self.line(), self.line(), self.line()),
                };
                if let Some(q) = c.qty {
                    self.qty(q, x + 4.0, y + 2.0, ql);
                }
                self.text(c.lines[0], x + 80.0, y + 22.0, NAME_H, nl);
                if let Some(w) = c.lines.get(1) {
                    self.text(w, x + 80.0, y + 52.0, NAME_H, wl);
                }
            }
        }
    }
}

fn zh_cells() -> Vec<Cell<'static>> {
    vec![
        Cell {
            col: 0,
            row: 0,
            qty: Some("56"),
            lines: &["混沌石"],
        },
        Cell {
            col: 1,
            row: 0,
            qty: Some("1779"),
            lines: &["增幅石"],
        },
        Cell {
            col: 2,
            row: 0,
            qty: Some("3"),
            lines: &["神聖石"],
        },
        Cell {
            col: 0,
            row: 1,
            qty: Some("12"),
            lines: &["赫絲緹菈女士的寒冬", "符文"],
        },
        Cell {
            col: 1,
            row: 1,
            qty: Some("l2"),
            lines: &["符文合金"],
        },
        Cell {
            col: 2,
            row: 1,
            qty: None,
            lines: &["維里西姆"],
        },
        Cell {
            col: 0,
            row: 2,
            qty: Some("7"),
            lines: &["未切割的技能寶石", "（等級 19）"],
        },
        Cell {
            col: 1,
            row: 2,
            qty: Some("4"),
            lines: &["神秘碎片"],
        },
        Cell {
            col: 2,
            row: 2,
            qty: Some("2"),
            lines: &["刷新之兆"],
        },
    ]
}

/// The zh-TW screen: the grid, two section headers (one of them an item's name), inventory
/// stack numbers with no name, a lone `I` read from icon art.
fn zh_screen(g: Grouping) -> Vec<OcrWord> {
    let mut b = Builder::new(true, g);
    let l = b.line();
    b.text("通貨", 1000.0, ROW0 - 45.0, NAME_H, l);
    let l = b.line();
    b.text("維里西姆", 1010.0, ROW0 + ROW_STEP - 30.0, NAME_H, l);
    b.grid(&zh_cells());
    let l = b.line();
    b.word("20", 2100.0, 400.0, 20.0, QTY_H, l);
    b.word("5", 2160.0, 400.0, 10.0, QTY_H, l);
    let l = b.line();
    b.word("I", COLS[1] + 60.0, ROW0 + 30.0, 6.0, QTY_H, l);
    b.words
}

fn en_screen(g: Grouping) -> Vec<OcrWord> {
    let cells = [
        Cell {
            col: 0,
            row: 0,
            qty: Some("3"),
            lines: &["Chaos Orb"],
        },
        Cell {
            col: 1,
            row: 0,
            qty: Some("1779"),
            lines: &["Orb of Augmentation"],
        },
        Cell {
            col: 2,
            row: 0,
            qty: Some("12"),
            lines: &["Lady Hestra's Rune of", "Winter"],
        },
        Cell {
            col: 0,
            row: 1,
            qty: None,
            lines: &["Divine Orb"],
        },
        Cell {
            col: 1,
            row: 1,
            qty: Some("2l"),
            lines: &["Runic Alloy"],
        },
        Cell {
            col: 2,
            row: 1,
            qty: Some("4"),
            lines: &["Mystery Shard"],
        },
    ];
    let mut b = Builder::new(false, g);
    let l = b.line();
    b.text("Currency", 990.0, ROW0 - 45.0, NAME_H, l);
    b.grid(&cells);
    let l = b.line();
    b.word("20", 2100.0, 400.0, 20.0, QTY_H, l);
    b.words
}

fn shown(cells: &[HoldingCell]) -> Vec<(Option<u32>, String)> {
    cells
        .iter()
        .map(|c| {
            let n = match &c.name {
                CellName::Matched(e) => format!("={}", e.id),
                CellName::NameOnly(n) => format!("~{n}"),
                CellName::Unrecognised(n) => format!("?{n}"),
            };
            (c.qty, n)
        })
        .collect()
}

#[test]
fn hp1_zh_grid_in_three_groupings() {
    let tw = testpack::static_entries("tw");
    let want = vec![
        (Some(56), "=chaos".to_string()),
        (Some(1779), "=aug".into()),
        (Some(3), "=divine".into()),
        (Some(12), "=lady-hestras-rune-of-winter".into()),
        (Some(12), "=runic-alloy".into()),
        (None, "=verisium".into()),
        (Some(7), "~未切割的技能寶石（等級19）".into()),
        (Some(4), "?神秘碎片".into()),
        (Some(2), "=omen-of-refreshment".into()),
    ];
    for g in [Grouping::Cell, Grouping::Row, Grouping::Chars] {
        let cells = parse_holdings(&zh_screen(g), &tw);
        assert_eq!(
            shown(&cells),
            want,
            "{g:?}: row then column; 4-digit and confusable quantities; the wrapped name \
             joined; the level-qualified gem name-only (never its generic first line); an \
             unknown name with a quantity not recognised; a name with no quantity unknown; \
             headers, inventory numbers and a lone I dropped"
        );
        // Details: raw text of paired and unrecognised cells only, never the headers
        let raw: Vec<&str> = cells.iter().map(|c| c.raw.as_str()).collect();
        assert!(
            raw.iter()
                .any(|r| r.contains("神秘碎片") && r.contains('4')),
            "{raw:?}"
        );
        assert!(!raw.iter().any(|r| r.contains("通貨")), "{raw:?}");
        assert!(!raw.iter().any(|r| r.contains("20")), "{raw:?}");
    }
}

#[test]
fn hp1_en_grid_in_three_groupings() {
    let intl = testpack::static_entries("intl");
    let want = vec![
        (Some(3), "=chaos".to_string()),
        (Some(1779), "=aug".into()),
        (Some(12), "=lady-hestras-rune-of-winter".into()),
        (None, "=divine".into()),
        (Some(21), "=runic-alloy".into()),
        (Some(4), "?Mystery Shard".into()),
    ];
    for g in [Grouping::Cell, Grouping::Row, Grouping::Chars] {
        let cells = parse_holdings(&en_screen(g), &intl);
        assert_eq!(shown(&cells), want, "{g:?}");
    }
}

#[test]
fn hp1_quantities_are_digit_runs_never_confusables_alone_never_digits_of_a_name() {
    let intl = testpack::static_entries("intl");
    let w = |text: &str, left: f64, top: f64, width: f64, h: f64, line: usize| OcrWord {
        text: text.into(),
        left,
        top,
        width,
        height: h,
        line,
    };
    // a lone confusable left of a name is no quantity: the name stays unknown
    let cells = parse_holdings(
        &[
            w("l", 100.0, 100.0, 6.0, 18.0, 0),
            w("Chaos", 180.0, 120.0, 45.0, 24.0, 1),
            w("Orb", 230.0, 120.0, 27.0, 24.0, 1),
        ],
        &intl,
    );
    assert_eq!(shown(&cells), vec![]);
    // a leading zero, six digits: no quantity
    for bad in ["05", "123456", "OO"] {
        let cells = parse_holdings(
            &[
                w(bad, 100.0, 100.0, 30.0, 18.0, 0),
                w("Chaos", 180.0, 120.0, 45.0, 24.0, 1),
                w("Orb", 230.0, 120.0, 27.0, 24.0, 1),
            ],
            &intl,
        );
        assert!(
            cells.iter().all(|c| c.qty.is_none()),
            "{bad}: {:?}",
            shown(&cells)
        );
    }
    // a quantity on the name's own line right before it (the `12 X…` row) pairs
    let cells = parse_holdings(
        &[
            w("12", 100.0, 100.0, 20.0, 24.0, 0),
            w("Chaos", 125.0, 100.0, 45.0, 24.0, 0),
            w("Orb", 175.0, 100.0, 27.0, 24.0, 0),
        ],
        &intl,
    );
    assert_eq!(shown(&cells), vec![(Some(12), "=chaos".to_string())]);
    // a quantity too far left, or below the name's centre, does not pair
    for (left, top) in [(20.0, 100.0), (150.0, 140.0)] {
        let cells = parse_holdings(
            &[
                w("7", left, top, 10.0, 18.0, 0),
                w("Chaos", 180.0, 120.0, 45.0, 24.0, 1),
                w("Orb", 230.0, 120.0, 27.0, 24.0, 1),
            ],
            &intl,
        );
        assert!(cells.iter().all(|c| c.qty.is_none()), "{left},{top}");
    }
    // one quantity, two names in its window: the nearer takes it, one to one
    let cells = parse_holdings(
        &[
            w("9", 150.0, 100.0, 10.0, 18.0, 0),
            w("Chaos", 180.0, 110.0, 45.0, 24.0, 1),
            w("Orb", 230.0, 110.0, 27.0, 24.0, 1),
            w("Divine", 210.0, 112.0, 54.0, 24.0, 2),
            w("Orb", 270.0, 112.0, 27.0, 24.0, 2),
        ],
        &intl,
    );
    let paired: Vec<_> = cells.iter().filter(|c| c.qty.is_some()).collect();
    assert_eq!(paired.len(), 1);
    assert!(matches!(&paired[0].name, CellName::Matched(e) if e.id == "chaos"));
}

#[test]
fn hp1_pairing_constants_are_named() {
    assert_eq!(QTY_MAX_LEFT, 3.0);
    assert_eq!(QTY_ABOVE, 1.0);
    assert_eq!(WRAP_LEFT, 0.5);
    assert_eq!(WRAP_TOP, 1.6);
    assert_eq!(WORD_GAP, 1.0);
}

// ---------------------------------------------------------------------------------------------
// Review edit 2: Remnant rows from the words left of the limit

#[test]
fn edit2_a_line_spanning_the_limit_keeps_its_words_left_of_it() {
    let words = vec![
        OcrWord {
            text: "3x".into(),
            left: 100.0,
            top: 50.0,
            width: 20.0,
            height: 20.0,
            line: 0,
        },
        OcrWord {
            text: "點金石".into(),
            left: 125.0,
            top: 50.0,
            width: 60.0,
            height: 20.0,
            line: 0,
        },
        OcrWord {
            text: "1779".into(),
            left: 420.0,
            top: 50.0,
            width: 40.0,
            height: 20.0,
            line: 0,
        },
        OcrWord {
            text: "混沌石".into(),
            left: 470.0,
            top: 50.0,
            width: 60.0,
            height: 20.0,
            line: 0,
        },
    ];
    let lines = vec![
        OcrLine {
            text: "3x 點金石 1779 混沌石".into(),
            left: 100.0,
            top: 50.0,
            width: 430.0,
            height: 20.0,
        },
        // a line without words (as a test gives it) is kept as it is
        OcrLine {
            text: "2x 崇高石".into(),
            left: 100.0,
            top: 90.0,
            width: 80.0,
            height: 20.0,
        },
    ];
    let clipped = clip_lines(&lines, &words, 400.0);
    assert_eq!(clipped[0].text, "3x 點金石");
    assert_eq!(clipped[0].width, 85.0);
    let rows = parse_rows(&clipped, 400.0);
    let got: Vec<(u32, &str)> = rows.iter().map(|r| (r.qty, r.name.as_str())).collect();
    assert_eq!(got, vec![(3, "點金石"), (2, "崇高石")]);
    // unclipped, the joined line would be no row of the list
    let tw = testpack::static_entries("tw");
    let whole = parse_rows(&lines[..1], 1000.0);
    assert!(whole.iter().all(|r| match_name(&r.name, &tw).is_none()));
}

// ---------------------------------------------------------------------------------------------
// HP3

#[test]
fn hp3_holdings_names_resolve_through_the_test_pack() {
    let tw = testpack::static_entries("tw");
    let intl = testpack::static_entries("intl");
    let find = |es: &[StaticEntry], n: &str| match_name(n, es).map(|e| e.id.clone());
    for (zh, id) in [
        ("增幅石", "aug"),
        ("混沌石", "chaos"),
        ("神聖石", "divine"),
        ("符文合金", "runic-alloy"),
        ("維里西姆", "verisium"),
        ("赫絲緹菈女士的寒冬符文", "lady-hestras-rune-of-winter"),
        ("刷新之兆", "omen-of-refreshment"),
        ("特卡蒂靈魂核心", "soul-core-of-tacati"),
        ("肉體精髓", "essence-of-the-body"),
        ("保存良好的顎骨", "preserved-jawbone"),
    ] {
        assert_eq!(find(&tw, zh).as_deref(), Some(id), "{zh}");
    }
    for (en, id) in [
        ("Orb of Augmentation", "aug"),
        ("Runic Alloy", "runic-alloy"),
        ("Verisium", "verisium"),
        (
            "Lady Hestra's Rune of Winter",
            "lady-hestras-rune-of-winter",
        ),
        ("Omen of Refreshment", "omen-of-refreshment"),
        ("Xopec's Soul Core of Power", "xopecs-soul-core-of-power"),
    ] {
        assert_eq!(find(&intl, en).as_deref(), Some(id), "{en}");
    }
    // a name with no entry is not recognised, never guessed
    assert_eq!(find(&tw, "最後通牒碎片"), None);
    assert_eq!(find(&tw, "符文合"), None);
    // the groups poe.ninja prices (no Currency fallback): a soul core's group is not one
    let group = |id: &str| tw.iter().find(|e| e.id == id).unwrap().group.clone();
    assert_eq!(exchange_type(&group("runic-alloy")), Some("Verisium"));
    assert_eq!(exchange_type(&group("omen-of-refreshment")), Some("Ritual"));
    assert_eq!(exchange_type(&group("soul-core-of-tacati")), None);
    assert!(testpack::STATIC.len() <= 40);
    // a holdings scan may ask for every exchange type; a Remnant scan stays at three
    let groups = [
        "Currency",
        "Verisium",
        "Runes",
        "Ritual",
        "Essences",
        "Abyss",
        "Fragments",
    ];
    assert_eq!(types_to_request(groups).len(), 3);
    assert_eq!(types_up_to(groups, HOLDINGS_MAX_TYPES).len(), 7);
    assert_eq!(HOLDINGS_MAX_TYPES, 14);
}

#[test]
fn fix7_a_tall_unpaired_text_does_not_merge_rows() {
    let tw = testpack::static_entries("tw");
    let mut words = zh_screen(Grouping::Cell);
    let n = words.iter().map(|w| w.line).max().unwrap() + 1;
    // a very tall heading far to the right, paired with nothing
    words.push(OcrWord {
        text: "標".into(),
        left: 2200.0,
        top: 100.0,
        width: 200.0,
        height: 260.0,
        line: n,
    });
    let ids: Vec<(Option<u32>, String)> = shown(&parse_holdings(&words, &tw));
    assert_eq!(
        ids,
        shown(&parse_holdings(&zh_screen(Grouping::Cell), &tw)),
        "row order kept"
    );
}
