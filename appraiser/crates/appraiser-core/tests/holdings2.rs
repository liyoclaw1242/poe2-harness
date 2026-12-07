//! Holdings round 2 (docs/research/2026-12-07-appraiser-holdings-pricing.md, "Round 2" and its
//! binding review): H2-1 (the tile builder), H2-2 (tile text to quantity), H2-3 (columns from
//! names), the coordinates table (review edit 4), the panel gate (edit 3) and the small-price
//! display (edit 11), on synthetic images. Pure: no screen, no recognition.

use appraiser_core::reward::*;
use appraiser_data::testpack;

// ---------------------------------------------------------------------------------------------
// A synthetic capture: the decoy's blue, a dark icon square left of each name, white digit bars
// over the square's top-left, a gold highlight that must not pass the mask, a white tier mark
// below the crop. All in units of the name box height `H` (scale 1: capture = prepared).

const H: f64 = 20.0;
const COLS: [f64; 3] = [300.0, 600.0, 900.0];
const ROWS: [f64; 3] = [200.0, 300.0, 400.0];
const BACK: [u8; 3] = [0xA0, 0x60, 0x20]; // BGR
const SQUARE: [u8; 3] = [0x80, 0x30, 0x40];
const GOLD: [u8; 3] = [0x40, 0xC0, 0xE0];
const WHITE: [u8; 3] = [0xF4, 0xF6, 0xF2];

fn canvas(w: u32, h: u32) -> Image {
    let mut bgra = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..w * h {
        bgra.extend_from_slice(&[BACK[0], BACK[1], BACK[2], 255]);
    }
    Image {
        width: w,
        height: h,
        bgra,
    }
}

fn fill(img: &mut Image, x0: f64, y0: f64, x1: f64, y1: f64, c: [u8; 3]) {
    for y in y0.max(0.0) as u32..(y1 as u32).min(img.height) {
        for x in x0.max(0.0) as u32..(x1 as u32).min(img.width) {
            let i = ((y * img.width + x) * 4) as usize;
            img.bgra[i..i + 3].copy_from_slice(&c);
        }
    }
}

/// How the cell's corner looks.
#[derive(Clone, Copy)]
enum Corner {
    /// `n` digit bars of full height (0.75 H), starting at `from` H left of the name.
    Digits(usize, f64),
    /// One bar of this height (in H): a digit cut at the scroll edge.
    Cut(f64),
    /// Only a speck.
    Speck,
}

/// Draws a cell whose name box is at (`left`, `top`) with height `H`.
fn cell(img: &mut Image, left: f64, top: f64, corner: Corner) {
    fill(
        img,
        left - 3.0 * H,
        top - H,
        left - 0.2 * H,
        top + 1.5 * H,
        SQUARE,
    );
    // the gold highlight inside the crop, and the tier mark below it
    fill(
        img,
        left - 0.9 * H,
        top - 0.3 * H,
        left - 0.6 * H,
        top + 0.1 * H,
        GOLD,
    );
    fill(
        img,
        left - H,
        top + 0.7 * H,
        left - 0.85 * H,
        top + 1.3 * H,
        WHITE,
    );
    let top_digit = top - 0.55 * H;
    match corner {
        Corner::Digits(n, from) => {
            for k in 0..n {
                let x = left - from * H + 0.45 * H * k as f64;
                fill(img, x, top_digit, x + 0.25 * H, top_digit + 0.75 * H, WHITE);
            }
        }
        Corner::Cut(hh) => {
            let x = left - 2.2 * H;
            fill(img, x, top_digit, x + 0.25 * H, top_digit + hh * H, WHITE);
        }
        Corner::Speck => {
            let x = left - 1.5 * H;
            fill(img, x, top - 0.1 * H, x + 2.0, top - 0.1 * H + 2.0, WHITE);
        }
    }
}

/// The name as the panel read gives it: one word per character, one line per name.
fn name_words(words: &mut Vec<OcrWord>, text: &str, left: f64, top: f64, scale: f64) {
    let line = words.iter().map(|w| w.line + 1).max().unwrap_or(0);
    for (i, c) in text.chars().enumerate() {
        words.push(OcrWord {
            text: c.to_string(),
            left: (left + H * i as f64) * scale,
            top: top * scale,
            width: H * scale,
            height: H * scale,
            line,
        });
    }
}

/// The scrolled screen of the round-2 facts: no quantity read in the panel read.
fn scrolled() -> (Image, Vec<OcrWord>) {
    let mut img = canvas(1300, 560);
    let mut words = Vec::new();
    let cells: [(usize, usize, &str, Corner); 9] = [
        (0, 0, "混沌石", Corner::Digits(2, 2.4)),
        (1, 0, "增幅石", Corner::Digits(4, 2.4)),
        (2, 0, "神聖石", Corner::Digits(1, 2.4)),
        (0, 1, "符文合金", Corner::Digits(1, 2.4)),
        (1, 1, "刷新之兆", Corner::Cut(0.4)),
        (2, 1, "肉體精髓", Corner::Digits(2, 2.75)),
        (0, 2, "未切割的技能寶石", Corner::Digits(1, 2.4)),
        (1, 2, "神秘碎片", Corner::Digits(1, 2.4)),
        (2, 2, "保存良好的顎骨", Corner::Digits(1, 2.4)),
    ];
    for (c, r, name, corner) in cells {
        cell(&mut img, COLS[c], ROWS[r], corner);
        name_words(&mut words, name, COLS[c], ROWS[r], 1.0);
    }
    // a centred header, and a header that is an item's name on the middle column's edge
    name_words(&mut words, "通貨", 640.0, 150.0, 1.0);
    name_words(&mut words, "維里西姆", COLS[1], 250.0, 1.0);
    // a speck-only cell under the last row of the middle column
    cell(&mut img, COLS[1], 500.0, Corner::Speck);
    name_words(&mut words, "增幅石", COLS[1], 500.0, 1.0);
    (img, words)
}

fn tw() -> Vec<appraiser_core::exchange::StaticEntry> {
    testpack::static_entries("tw")
}

fn label(c: &NameCell) -> String {
    match &c.name {
        CellName::Matched(e) => e.id.clone(),
        CellName::NameOnly(n) | CellName::Unrecognised(n) => n.clone(),
    }
}

fn tile_of<'a>(m: &'a Mosaic, st: &NameStage, id: &str) -> Option<(usize, &'a Tile)> {
    m.tiles
        .iter()
        .enumerate()
        .find(|(_, t)| label(&st.cells[t.cell]) == id)
}

/// The mosaic read the engine would give: `text` at the middle of each named tile's slot.
fn answer(m: &Mosaic, st: &NameStage, texts: &[(&str, &str)]) -> Vec<OcrWord> {
    texts
        .iter()
        .map(|(id, text)| {
            let (_, t) = tile_of(m, st, id).unwrap_or_else(|| panic!("no tile for {id}"));
            let s = t.slot.unwrap_or_else(|| panic!("{id} not placed"));
            // inside the first copy (left of the line between the copies)
            OcrWord {
                text: text.to_string(),
                left: s.0 + 2.0,
                top: s.1 + s.3 * 0.2,
                width: t.mid - s.0 - 4.0,
                height: s.3 * 0.6,
                line: 0,
            }
        })
        .collect()
}

/// As `answer`, read in both copies of each tile.
fn answer_both(m: &Mosaic, st: &NameStage, texts: &[(&str, &str)]) -> Vec<OcrWord> {
    let mut out = answer(m, st, texts);
    let second: Vec<OcrWord> = texts
        .iter()
        .zip(out.iter())
        .map(|((id, _), w)| {
            let (_, t) = tile_of(m, st, id).unwrap();
            OcrWord {
                left: w.left + t.copy_dx,
                ..w.clone()
            }
        })
        .collect();
    out.extend(second);
    out
}

// ---------------------------------------------------------------------------------------------
// H2-1

#[test]
fn h2_1_crops_mask_scale_and_layout() {
    let (img, words) = scrolled();
    let st = holdings_names(&words, &tw());
    assert_eq!(st.h, H, "the median matched-name height");
    // a limit the full ×4 fits in (these crops are larger than 1440p's; the fit is tested below)
    let m = build_mosaic(&img, &st, 1.0, 4000);
    // the crop: x [left − 2.6h, left − 0.5h], y [c − 1.25h, c − 0.05h], c = top + h/2
    let (_, t) = tile_of(&m, &st, "chaos").unwrap();
    let (l, top) = (COLS[0], ROWS[0]);
    let c = top + H / 2.0;
    assert_eq!(
        (t.rect.x0, t.rect.y0, t.rect.x1, t.rect.y1),
        (
            (l - 2.6 * H) as u32,
            (c - 1.25 * H) as u32,
            (l - 0.2 * H) as u32,
            (c - 0.05 * H) as u32
        )
    );
    assert!(t.mask_ok && !t.edge);
    // the white digit bars are kept, the gold highlight and the dark square are not; the tier
    // mark lies below the crop
    assert_eq!(t.white, 2 * 5 * 15, "two bars of 5×15 px: {}", t.white);
    assert_eq!(t.tallest, 15);
    // ×4, six per row, gaps of one tile height, black on white
    let (cw, ch) = (t.rect.x1 - t.rect.x0, t.rect.y1 - t.rect.y0);
    assert_eq!(m.factor, 4.0);
    let s = t.slot.unwrap();
    // each tile twice: the second copy right after the first's ink, half a glyph height on
    // (Windows' engine skips a lone glyph, CI runs 47757063359 and 47760455514)
    let tw = f64::from(cw) * 4.0;
    let th = f64::from(ch) * 4.0;
    assert_eq!((s.2, s.3), (2.0 * tw + COPY_GAP * th, th));
    // the chaos tile's ink: two bars over crop x 4 to 17 (14 px), 15 px tall
    let glyph = 15.0 * 4.0;
    assert_eq!(t.copy_dx, 14.0 * 4.0 + COPY_GAP * glyph);
    assert_eq!(t.mid, s.0 + 18.0 * 4.0 + COPY_GAP * glyph / 2.0);
    let placed: Vec<&Tile> = m.tiles.iter().filter(|t| t.slot.is_some()).collect();
    assert!(placed.len() >= 7, "{}", placed.len());
    let gap = s.3;
    let first = placed[0].slot.unwrap();
    assert_eq!(
        (first.0, first.1),
        (gap, gap),
        "a margin of one tile height"
    );
    let seventh = placed[6].slot.unwrap();
    assert_eq!(seventh.0, first.0, "six per row");
    assert_eq!(seventh.1, first.1 + 2.0 * gap, "the next row one gap below");
    assert_eq!(placed[1].slot.unwrap().0, first.0 + first.2 + gap);
    let px = |x: f64, y: f64| m.image.bgra[((y as u32 * m.image.width + x as u32) * 4) as usize];
    assert_eq!(px(1.0, 1.0), 255, "white paper");
    // the first digit bar of the chaos tile: black, in both copies
    let bx = s.0 + ((l - 2.4 * H) - f64::from(t.rect.x0) + 2.0) * 4.0;
    let by = s.1 + ((top - 0.55 * H) - f64::from(t.rect.y0) + 5.0) * 4.0;
    assert_eq!(px(bx, by), 0, "the digit: black");
    assert_eq!(px(bx + t.copy_dx, by), 0, "the second copy");
    assert_eq!(px(t.mid, by), 255, "white between the copies");
    assert!(m.image.width <= 4000 && m.image.height <= 4000);
    // tiles: matched names (never an uncut gem) and the unknown name at a column's edge; the
    // centred header gets none
    let ids: Vec<String> = m.tiles.iter().map(|t| label(&st.cells[t.cell])).collect();
    assert!(
        !ids.iter().any(|i| i == "sep" || i.contains("未切割")),
        "{ids:?}"
    );
    assert!(!ids.iter().any(|i| i == "通貨"), "{ids:?}");
    assert!(ids.iter().any(|i| i == "神秘碎片"), "{ids:?}");
    assert!(
        ids.iter().any(|i| i == "verisium"),
        "the aligned header gets a tile: {ids:?}"
    );
    // the header's tile is empty (no icon) and not placed; a speck alone is no mask
    let (_, v) = tile_of(&m, &st, "verisium").unwrap();
    assert!(!v.mask_ok && v.slot.is_none());
    let speck = m
        .tiles
        .iter()
        .find(|t| label(&st.cells[t.cell]) == "aug" && st.cells[t.cell].top > 450.0)
        .unwrap();
    assert!(!speck.mask_ok, "one speck is not a non-empty tile");
    // a four-digit quantity inside the crop; digits past its left edge touch it
    let (_, aug) = tile_of(&m, &st, "aug").unwrap();
    assert!(aug.mask_ok && !aug.edge);
    let (_, ess) = tile_of(&m, &st, "essence-of-the-body").unwrap();
    assert!(ess.edge, "digits cut by the crop's edge");
}

#[test]
fn h2_1_the_mosaic_fits_the_engine_and_has_a_floor() {
    let (img, words) = scrolled();
    let st = holdings_names(&words, &tw());
    let small = build_mosaic(&img, &st, 1.0, 600);
    assert!(
        small.factor < 4.0,
        "the factor shrinks to fit: {}",
        small.factor
    );
    assert!(small.image.width <= 600 && small.image.height <= 600);
    // one tile: both sides at least 40 px
    let one: Vec<OcrWord> = words
        .iter()
        .filter(|w| w.top == ROWS[0] && w.left < 400.0)
        .cloned()
        .collect();
    let st1 = holdings_names(&one, &tw());
    let m1 = build_mosaic(&img, &st1, 1.0, 2600);
    assert!(m1.image.width >= 40 && m1.image.height >= 40);
    // at most 60 tiles
    assert_eq!(MAX_TILES, 60);
    assert_eq!(TILES_PER_ROW, 6);
}

// ---------------------------------------------------------------------------------------------
// Review edit 4: coordinates

#[test]
fn edit4_tile_rects_in_capture_pixels_at_each_scale() {
    for (w, h, scale) in [
        (1920u32, 1080u32, 2.0),
        (2560, 1440, 1.0),
        (3840, 2160, 1.0),
    ] {
        assert_eq!(
            prepare_scale(w, h, READ_SHARE, 1200, 2600),
            scale,
            "{w}x{h}"
        );
        // a name at capture (700, 400), 17 px high, as the prepared read gives it
        let cellp = NameCell {
            name: CellName::Unrecognised("x".into()),
            raw: "x".into(),
            left: 700.0 * scale,
            top: 400.0 * scale,
            last_top: 400.0 * scale,
            height: 17.0 * scale,
            panel_qty: None,
            panel_text: None,
        };
        let r = tile_rect(&cellp, 17.0 * scale, scale, w, h).unwrap();
        assert_eq!(
            (r.x0, r.y0, r.x1, r.y1),
            (
                (700.0 - 2.6 * 17.0) as u32,
                (408.5 - 1.25 * 17.0) as u32,
                (700.0 - 0.2 * 17.0) as u32,
                (408.5 - 0.05 * 17.0) as u32
            ),
            "{w}x{h}"
        );
    }
    // clamped to the capture
    let edge = NameCell {
        name: CellName::Unrecognised("x".into()),
        raw: "x".into(),
        left: 20.0,
        top: 5.0,
        last_top: 5.0,
        height: 17.0,
        panel_qty: None,
        panel_text: None,
    };
    let r = tile_rect(&edge, 17.0, 1.0, 100, 100).unwrap();
    assert_eq!((r.x0, r.y0), (0, 0));
    let far = NameCell {
        left: 400.0,
        ..edge.clone()
    };
    assert!(
        tile_rect(&far, 17.0, 1.0, 100, 100).is_none(),
        "nothing of it in the capture"
    );
}

// ---------------------------------------------------------------------------------------------
// H2-2

#[test]
fn h2_2_tile_words_to_quantities() {
    let (img, words) = scrolled();
    let st = holdings_names(&words, &tw());
    let m = build_mosaic(&img, &st, 1.0, 2600);
    let mut ans = answer(
        &m,
        &st,
        &[
            ("chaos", "56"),
            ("aug", "1779"),
            ("divine", "l"),
            ("runic-alloy", "3"),
            ("omen-of-refreshment", "4"),
            ("essence-of-the-body", "12"),
            ("神秘碎片", "4"),
            ("preserved-jawbone", "05"),
        ],
    );
    // a word between two tiles is nobody's
    ans.push(OcrWord {
        text: "99".into(),
        left: 1.0,
        top: 1.0,
        width: 5.0,
        height: 5.0,
        line: 0,
    });
    let reads = read_tiles(&m, &ans);
    let q = |id: &str| {
        let (i, _) = tile_of(&m, &st, id).unwrap();
        (reads[i].qty, reads[i].text.clone())
    };
    assert_eq!(q("chaos"), (Some(56), Some("56".into())));
    assert_eq!(q("aug"), (Some(1779), Some("1779".into())));
    assert_eq!(
        q("divine").0,
        Some(1),
        "a lone full-height l in a tile is 1"
    );
    assert_eq!(q("runic-alloy").0, Some(3));
    assert_eq!(
        q("omen-of-refreshment").0,
        None,
        "a digit cut at the scroll edge (0.4h)"
    );
    assert_eq!(
        q("essence-of-the-body"),
        (None, Some("12".into())),
        "touching the crop's edge"
    );
    assert_eq!(q("神秘碎片").0, Some(4));
    assert_eq!(q("preserved-jawbone").0, None, "a leading zero");
    // a word spanning two tiles makes both unknown
    let (a, ta) = tile_of(&m, &st, "chaos").unwrap();
    let (b, _) = tile_of(&m, &st, "aug").unwrap();
    let sa = ta.slot.unwrap();
    let span = OcrWord {
        text: "5617".into(),
        left: sa.0 + sa.2 * 0.5,
        top: sa.1 + sa.3 * 0.2,
        width: sa.2 * 2.0,
        height: sa.3 * 0.5,
        line: 0,
    };
    let reads = read_tiles(&m, &[span]);
    assert_eq!((reads[a].qty, reads[b].qty), (None, None));
    // Details text keeps digits and confusables only
    let reads = read_tiles(&m, &answer(&m, &st, &[("chaos", "5б6")]));
    let (i, _) = tile_of(&m, &st, "chaos").unwrap();
    assert_eq!(reads[i].text.as_deref(), Some("56"));
}

#[test]
fn h2_2_glyph_height_rule_measured_on_synthetic_digits() {
    // full-height digits from 0.5h to 0.8h pass; a cut digit (0.4h) and a speck do not
    assert_eq!(SPECK, 0.35);
    assert!((DIGIT_H * DIGIT_ACCEPT - 0.45).abs() < 1e-9);
    for (hh, ok) in [
        (0.8, true),
        (0.75, true),
        (0.6, true),
        (0.5, true),
        (0.4, false),
    ] {
        let mut img = canvas(400, 200);
        fill(&mut img, 100.0, 60.0, 185.0, 130.0, SQUARE);
        let x = 200.0 - 2.2 * H;
        let top = 100.0 - 0.55 * H;
        fill(&mut img, x, top, x + 0.25 * H, top + hh * H, WHITE);
        let mut words = Vec::new();
        name_words(&mut words, "混沌石", 200.0, 100.0, 1.0);
        let st = holdings_names(&words, &tw());
        let m = build_mosaic(&img, &st, 1.0, 2600);
        let reads = read_tiles(&m, &answer(&m, &st, &[("chaos", "7")]));
        assert_eq!(reads[0].qty.is_some(), ok, "digit of {hh}h");
    }
}

// ---------------------------------------------------------------------------------------------
// H2-3 and the panel gate

fn shown(cells: &[HoldingCell]) -> Vec<(Option<u32>, String, QtySource)> {
    cells
        .iter()
        .map(|c| {
            let n = match &c.name {
                CellName::Matched(e) => format!("={}", e.id),
                CellName::NameOnly(n) => format!("~{n}"),
                CellName::Unrecognised(n) => format!("?{n}"),
            };
            (c.qty, n, c.source)
        })
        .collect()
}

#[test]
fn h2_3_a_scrolled_screen_yields_every_cell_from_names_and_tiles() {
    let (img, words) = scrolled();
    let st = holdings_names(&words, &tw());
    let m = build_mosaic(&img, &st, 1.0, 2600);
    let reads = read_tiles(
        &m,
        &answer(
            &m,
            &st,
            &[
                ("chaos", "56"),
                ("aug", "1779"),
                ("divine", "1"),
                ("runic-alloy", "3"),
                ("omen-of-refreshment", "4"),
                ("essence-of-the-body", "12"),
                ("神秘碎片", "4"),
                ("preserved-jawbone", "2"),
            ],
        ),
    );
    let cells = holdings_cells(&st, Some((&m, &reads)));
    use QtySource::*;
    assert_eq!(
        shown(&cells),
        vec![
            (Some(56), "=chaos".into(), Tile),
            (Some(1779), "=aug".into(), Tile),
            (Some(1), "=divine".into(), Tile),
            (Some(3), "=runic-alloy".into(), Tile),
            (None, "=omen-of-refreshment".into(), Unknown),
            (None, "=essence-of-the-body".into(), Unknown),
            (Some(4), "?神秘碎片".into(), Tile),
            (Some(2), "=preserved-jawbone".into(), Tile),
        ],
        "every cell of a screen with no quantity in the panel read; no header (centred, or an \
         item name on the middle column's edge), no uncut gem priced from a tile, no speck-only \
         cell"
    );
    assert!(holdings_gate(&cells));
    // the tile text is kept for Details
    assert_eq!(cells[0].tile_text.as_deref(), Some("56"));
}

#[test]
fn h2_3_the_tile_wins_over_the_panel_read_and_the_panel_read_fills_a_gap() {
    let (img, mut words) = scrolled();
    // the panel read saw "50" beside the chaos orbs and "6" beside the omens
    let line = words.iter().map(|w| w.line + 1).max().unwrap();
    for (t, l, top) in [("50", COLS[0], ROWS[0]), ("6", COLS[1], ROWS[1])] {
        words.push(OcrWord {
            text: t.into(),
            left: l - 2.4 * H,
            top: top - 0.55 * H,
            width: 0.45 * H * t.len() as f64,
            height: 0.75 * H,
            line: line + words.len(),
        });
    }
    let st = holdings_names(&words, &tw());
    let m = build_mosaic(&img, &st, 1.0, 2600);
    // both copies read "56" (one copy alone against "50" would be unknown: review 2)
    let ans = answer_both(&m, &st, &[("chaos", "56")]);
    let reads = read_tiles(&m, &ans);
    let cells = holdings_cells(&st, Some((&m, &reads)));
    let chaos = &cells[0];
    assert_eq!((chaos.qty, chaos.source), (Some(56), QtySource::Tile));
    assert_eq!(chaos.panel_qty, Some(50), "both kept for Details");
    let omen = cells
        .iter()
        .find(|c| matches!(&c.name, CellName::Matched(e) if e.id == "omen-of-refreshment"))
        .unwrap();
    assert_eq!((omen.qty, omen.source), (Some(6), QtySource::Panel));
}

#[test]
fn edit3_aligned_names_alone_never_select_holdings() {
    // the grid with no icon art and no quantity in either read
    let (_, words) = scrolled();
    let st = holdings_names(&words, &tw());
    let m = build_mosaic(&canvas(1300, 560), &st, 1.0, 2600);
    assert!(m.tiles.iter().all(|t| t.slot.is_none()), "nothing to read");
    let cells = holdings_cells(&st, Some((&m, &read_tiles(&m, &[]))));
    assert!(!holdings_gate(&cells));
    let read = OcrRead {
        lines: Vec::new(),
        words,
    };
    let p = choose_panel(&read, 160.0, &tw(), |_| None);
    assert!(matches!(p, PanelRead::Nothing(_)));
}

// ---------------------------------------------------------------------------------------------
// Review edit 11: small prices

#[test]
fn edit11_small_amounts_keep_two_significant_digits() {
    for (v, unit, want) in [
        (0.03, "exalted", "0.03"),
        (0.0333, "exalted", "0.033"),
        (0.42, "exalted", "0.42"),
        (2.4, "exalted", "2.4"),
        (2.44, "exalted", "2.4"),
        (0.6000000000000001, "exalted", "0.6"),
        (9.96, "exalted", "10"),
        (177.9, "exalted", "178"),
        (572.0, "exalted", "572"),
        (1.43, "divine", "1.43"),
        (0.034, "divine", "0.034"),
        (0.0, "exalted", "0"),
    ] {
        assert_eq!(fmt_amount(v, unit), want, "{v} {unit}");
    }
}

#[test]
fn h2_2_digits_split_into_words_join_a_far_word_does_not() {
    // Windows' engine may give "1779" as four words; a digit leaked from the icon sits further
    // right ("8 4"); each read in both copies, as the engine sees them
    let (img, words) = scrolled();
    let st = holdings_names(&words, &tw());
    let m = build_mosaic(&img, &st, 1.0, 2600);
    let (aug, t) = tile_of(&m, &st, "aug").unwrap();
    let s = t.slot.unwrap();
    let h = s.3 * 0.6;
    let both = |parts: &[(&str, f64)]| -> Vec<OcrWord> {
        let mut out = Vec::new();
        for dx in [0.0, t.copy_dx] {
            for (text, x) in parts {
                out.push(OcrWord {
                    text: text.to_string(),
                    left: s.0 + dx + x,
                    top: s.1 + s.3 * 0.2,
                    width: h * 0.4,
                    height: h,
                    line: 0,
                });
            }
        }
        out
    };
    let split = both(&[
        ("I", 4.0),
        ("7", 4.0 + 0.5 * h),
        ("7", 4.0 + h),
        ("9", 4.0 + 1.5 * h),
    ]);
    assert!(
        split.iter().take(4).all(|w| w.left + w.width < t.mid),
        "inside the first copy"
    );
    assert_eq!(read_tiles(&m, &split)[aug].qty, Some(1779));
    let leak = both(&[("8", 4.0), ("4", 4.0 + 1.2 * h)]);
    assert!(leak[1].left + leak[1].width < t.mid);
    assert_eq!(read_tiles(&m, &leak)[aug].qty, Some(8));
}

#[test]
fn h2_2_the_two_copies_of_a_tile_must_agree() {
    let (img, words) = scrolled();
    let st = holdings_names(&words, &tw());
    let m = build_mosaic(&img, &st, 1.0, 2600);
    let (i, t) = tile_of(&m, &st, "chaos").unwrap();
    let s = t.slot.unwrap();
    let half = t.mid - s.0;
    let w = |text: &str, left: f64, width: f64| OcrWord {
        text: text.into(),
        left,
        top: s.1 + s.3 * 0.2,
        width,
        height: s.3 * 0.6,
        line: 0,
    };
    let a = |text: &str| w(text, s.0 + 4.0, half * 0.4);
    let b = |text: &str| w(text, t.mid + 4.0, half * 0.4);
    let q = |ws: Vec<OcrWord>| read_tiles(&m, &ws)[i].qty;
    assert_eq!(q(vec![a("3"), b("3")]), Some(3), "both copies agree");
    assert_eq!(q(vec![b("3")]), Some(3), "only the second copy read");
    assert_eq!(q(vec![a("3"), b("8")]), None, "the copies disagree");
    // one word over both copies: the same text twice, or nothing
    assert_eq!(q(vec![w("33", s.0 + 4.0, 2.0 * half)]), Some(3));
    assert_eq!(q(vec![w("3 3", s.0 + 4.0, 2.0 * half)]), Some(3));
    assert_eq!(q(vec![w("1212", s.0 + 4.0, 2.0 * half)]), Some(12));
    assert_eq!(q(vec![w("38", s.0 + 4.0, 2.0 * half)]), None);
    assert_eq!(COPY_GAP, 0.5);
}

// ---------------------------------------------------------------------------------------------
// The owner's screenshots, through `dev tiles` and macOS Vision (coordinator's eval of 73b6e39)

/// One cell on its own canvas: the name's words, the picture, its stage and mosaic.
fn one_cell(draw: impl Fn(&mut Image, f64, f64)) -> (NameStage, Mosaic) {
    let mut img = canvas(500, 300);
    let (l, t) = (300.0, 120.0);
    fill(
        &mut img,
        l - 3.0 * H,
        t - H,
        l - 0.2 * H,
        t + 1.5 * H,
        SQUARE,
    );
    draw(&mut img, l, t);
    let mut words = Vec::new();
    name_words(&mut words, "混沌石", l, t, 1.0);
    let st = holdings_names(&words, &tw());
    let m = build_mosaic(&img, &st, 1.0, 2600);
    (st, m)
}

#[test]
fn fix1_a_four_digit_number_ending_043h_before_the_name_is_whole() {
    assert_eq!(TILE_RIGHT, 0.2, "the crop ends 0.2h before the name");
    // four digits with the game's spacing, the last ending 0.43h before the name, with an
    // anti-aliased (grey) end column as the engine's font draws it
    let (_, m) = one_cell(|img, l, t| {
        for k in 0..4 {
            let x = l - 2.03 * H + 0.45 * H * k as f64;
            fill(img, x, t - 0.55 * H, x + 0.25 * H, t + 0.2 * H, WHITE);
        }
        let end = l - 2.03 * H + 0.45 * H * 3.0 + 0.25 * H;
        fill(
            img,
            end,
            t - 0.55 * H,
            end + 1.0,
            t + 0.2 * H,
            [0x90, 0x90, 0x90],
        );
    });
    let tile = &m.tiles[0];
    assert_eq!(tile.rect.x1, (300.0 - 0.2 * H) as u32);
    assert!(!tile.edge, "whole and clear of the edge band: {tile:?}");
    assert_eq!(tile.white, 4 * 5 * 15, "all four digits");
}

#[test]
fn fix1_a_digit_fading_out_near_the_side_edge_makes_the_tile_unknown() {
    // the anti-aliased end of a cut "9": white up to two pixels before the crop's right edge,
    // then grey
    let cellp = NameCell {
        name: CellName::Unrecognised("x".into()),
        raw: "x".into(),
        left: 300.0,
        top: 120.0,
        last_top: 120.0,
        height: H,
        panel_qty: None,
        panel_text: None,
    };
    let r = tile_rect(&cellp, H, 1.0, 500, 300).unwrap();
    let (_, m) = one_cell(|img, _, t| {
        let x1 = f64::from(r.x1);
        fill(img, x1 - 8.0, t - 0.55 * H, x1 - 2.0, t + 0.2 * H, WHITE);
        fill(
            img,
            x1 - 2.0,
            t - 0.55 * H,
            x1,
            t + 0.2 * H,
            [0x90, 0x90, 0x90],
        );
    });
    assert!(m.tiles[0].edge, "within 0.1h of the right edge: unknown");
}

#[test]
fn fix1_the_tier_mark_cut_by_the_bottom_edge_is_dropped_not_read() {
    for digits in [1usize, 2] {
        let (st, m) = one_cell(|img, l, t| {
            for k in 0..digits {
                let x = l - 2.4 * H + 0.45 * H * k as f64;
                fill(img, x, t - 0.55 * H, x + 0.25 * H, t + 0.2 * H, WHITE);
            }
            // "II" from c − 0.33h downward, at left − 0.55h … − 0.27h
            let c = t + H / 2.0;
            for x in [l - 0.55 * H, l - 0.37 * H] {
                fill(img, x, c - 0.33 * H, x + 0.1 * H, c + 0.6 * H, WHITE);
            }
        });
        let t = &m.tiles[0];
        assert!(!t.edge, "{digits}: the tier mark is not a cut digit: {t:?}");
        assert_eq!(t.white, digits * 5 * 15, "{digits}: digits only");
        // the copy follows the digits' ink, not the tier mark's
        let ink = (0.45 * H * (digits - 1) as f64 + 0.25 * H) * m.factor;
        assert_eq!(t.copy_dx, ink + COPY_GAP * 15.0 * m.factor, "{digits}");
        let _ = &st;
    }
}

#[test]
fn fix2_a_wrapped_name_takes_its_tile_from_the_whole_name() {
    // lines at t and t + 1.5h; the digits at c − 0.8h … c − 0.4h of the whole name
    let mut img = canvas(500, 300);
    let (l, t) = (300.0, 120.0);
    fill(
        &mut img,
        l - 3.0 * H,
        t - H,
        l - 0.2 * H,
        t + 2.5 * H,
        SQUARE,
    );
    let c = (t + t + 1.5 * H + H) / 2.0;
    for k in 0..2 {
        let x = l - 2.4 * H + 0.45 * H * k as f64;
        fill(
            &mut img,
            x,
            c - 0.8 * H,
            x + 0.25 * H,
            c - 0.4 * H + 0.2 * H,
            WHITE,
        );
    }
    let mut words = Vec::new();
    name_words(&mut words, "赫絲緹菈女士的寒冬", l, t, 1.0);
    name_words(&mut words, "符文", l, t + 1.5 * H, 1.0);
    let st = holdings_names(&words, &tw());
    assert_eq!(st.cells.len(), 1, "one name, joined");
    let m = build_mosaic(&img, &st, 1.0, 2600);
    let tile = &m.tiles[0];
    assert!(tile.mask_ok && !tile.edge, "{tile:?}");
    assert_eq!(tile.white, 2 * 5 * 12);
}

#[test]
fn fix3_a_parenthesised_line_is_never_a_name_of_its_own() {
    // the level line too far below its first line to be joined, at the column's edge, with white
    // under its corner: no cell, no tile
    let (mut img, mut words) = scrolled();
    let (l, t) = (COLS[0], 470.0);
    cell(&mut img, l, t, Corner::Digits(2, 2.4));
    name_words(&mut words, "（等級", l, t, 1.0);
    let st = holdings_names(&words, &tw());
    assert!(
        !st.cells.iter().any(|c| c.raw.starts_with('（')),
        "{:?}",
        st.cells.iter().map(|c| c.raw.clone()).collect::<Vec<_>>()
    );
    let m = build_mosaic(&img, &st, 1.0, 2600);
    let cells = holdings_cells(&st, Some((&m, &read_tiles(&m, &[]))));
    assert!(!cells.iter().any(|c| c.raw.contains('（')));
}

#[test]
fn fix_b_a_leaked_icon_blob_after_a_wide_gap_is_dropped() {
    assert_eq!(LEAK_GAP, 0.25);
    // the game's digits are 0.05h–0.1h apart; the icon's sparkle sits about 0.25h–0.3h after the
    // number. Measured here: digits at 0.05h and 0.1h gaps stay; a blob at 0.3h goes.
    let digit = |img: &mut Image, x: f64, t: f64, w: f64| {
        fill(img, x, t - 0.55 * H, x + w * H, t + 0.2 * H, WHITE);
    };
    // "8" then a blob 0.3h on
    let (_, m) = one_cell(|img, l, t| {
        let x = l - 2.3 * H;
        digit(img, x, t, 0.4);
        let bx = x + 0.4 * H + 0.3 * H;
        fill(img, bx, t - 0.45 * H, bx + 0.4 * H, t + 0.05 * H, WHITE);
    });
    assert_eq!(m.tiles[0].white, 8 * 15, "the digit only: {:?}", m.tiles[0]);
    assert!(!m.tiles[0].edge);
    // "1779": four digits 0.05h apart (1 px), all kept
    let (_, m) = one_cell(|img, l, t| {
        for k in 0..4 {
            digit(img, l - 2.3 * H + 0.45 * H * k as f64, t, 0.4);
        }
    });
    assert_eq!(m.tiles[0].white, 4 * 8 * 15);
    // "11": two thin strokes 0.1h apart (2 px), both kept
    let (_, m) = one_cell(|img, l, t| {
        digit(img, l - 2.3 * H, t, 0.15);
        digit(img, l - 2.3 * H + 0.25 * H, t, 0.15);
    });
    assert_eq!(m.tiles[0].white, 2 * 3 * 15);
    // a gap of exactly 0.25h (5 px) still joins
    let (_, m) = one_cell(|img, l, t| {
        digit(img, l - 2.3 * H, t, 0.25);
        digit(img, l - 2.3 * H + 0.5 * H, t, 0.25);
    });
    assert_eq!(m.tiles[0].white, 2 * 5 * 15);
}

// ---------------------------------------------------------------------------------------------
// Code review (Fable) of 5b9b068

#[test]
fn review1_a_digit_merged_with_art_into_the_bottom_band_makes_the_tile_unknown() {
    // "27": the 7 joined to near-white art running down into the bottom band; dropping it as a
    // tier mark would read "2"
    let (_, m) = one_cell(|img, l, t| {
        for k in 0..2 {
            let x = l - 2.4 * H + 0.45 * H * k as f64;
            fill(img, x, t - 0.55 * H, x + 0.25 * H, t + 0.2 * H, WHITE);
        }
        let x = l - 2.4 * H + 0.45 * H;
        fill(img, x, t + 0.2 * H, x + 0.1 * H, t + 0.6 * H, WHITE);
    });
    assert!(
        m.tiles[0].edge,
        "unknown, never a shorter number: {:?}",
        m.tiles[0]
    );
}

#[test]
fn review1_a_dropped_middle_digit_makes_the_tile_unknown() {
    // "1779" whose second digit is joined to art reaching the bottom: never "1"
    let (_, m) = one_cell(|img, l, t| {
        for k in 0..4 {
            let x = l - 2.03 * H + 0.45 * H * k as f64;
            fill(img, x, t - 0.55 * H, x + 0.25 * H, t + 0.2 * H, WHITE);
        }
        let x = l - 2.03 * H + 0.45 * H;
        fill(img, x, t + 0.2 * H, x + 0.1 * H, t + 0.6 * H, WHITE);
    });
    assert!(m.tiles[0].edge, "{:?}", m.tiles[0]);
}

#[test]
fn review1_the_tier_mark_still_drops_and_a_too_tall_component_is_unknown() {
    // the tier mark of a high-tier icon (from c − 0.33h down) beside a 2-digit and a 1-digit number
    for digits in [2usize, 1] {
        let (_, m) = one_cell(|img, l, t| {
            for k in 0..digits {
                let x = l - 2.4 * H + 0.45 * H * k as f64;
                fill(img, x, t - 0.55 * H, x + 0.25 * H, t + 0.2 * H, WHITE);
            }
            let c = t + H / 2.0;
            for x in [l - 0.55 * H, l - 0.37 * H] {
                fill(img, x, c - 0.33 * H, x + 0.1 * H, c + 0.6 * H, WHITE);
            }
        });
        assert!(
            !m.tiles[0].edge && m.tiles[0].white == digits * 5 * 15,
            "{digits}"
        );
    }
    // a white stroke taller than 1.1 digit heights is no digit
    assert!((MAX_GLYPH - 1.1 * DIGIT_H).abs() < 1e-9);
    let (_, m) = one_cell(|img, l, t| {
        let x = l - 2.4 * H;
        fill(img, x, t - 0.7 * H, x + 0.25 * H, t + 0.25 * H, WHITE);
    });
    assert!(m.tiles[0].edge, "{:?}", m.tiles[0]);
}

#[test]
fn review2_one_copy_read_against_a_different_panel_quantity_is_unknown() {
    let (img, mut words) = scrolled();
    // the panel read saw "50" beside the chaos orbs
    let line = words.iter().map(|w| w.line + 1).max().unwrap();
    words.push(OcrWord {
        text: "50".into(),
        left: COLS[0] - 2.4 * H,
        top: ROWS[0] - 0.55 * H,
        width: 0.9 * H,
        height: 0.75 * H,
        line,
    });
    let st = holdings_names(&words, &tw());
    let m = build_mosaic(&img, &st, 1.0, 2600);
    // only the first copy read, as "56"
    let reads = read_tiles(&m, &answer(&m, &st, &[("chaos", "56")]));
    let cells = holdings_cells(&st, Some((&m, &reads)));
    let chaos = &cells[0];
    assert_eq!((chaos.qty, chaos.source), (None, QtySource::Unknown));
    assert_eq!(
        (chaos.panel_qty, chaos.tile_text.as_deref()),
        (Some(50), Some("56")),
        "both for Details"
    );
    // both copies read "56": the tile wins
    let (i, t) = tile_of(&m, &st, "chaos").unwrap();
    let mut two = answer(&m, &st, &[("chaos", "56")]);
    let mut b = two[0].clone();
    b.left += t.copy_dx;
    two.push(b);
    let reads = read_tiles(&m, &two);
    assert!(!reads[i].single);
    let cells = holdings_cells(&st, Some((&m, &reads)));
    assert_eq!((cells[0].qty, cells[0].source), (Some(56), QtySource::Tile));
    // one copy read and no panel quantity: the reading stands
    let st2 = holdings_names(&scrolled().1, &tw());
    let m2 = build_mosaic(&img, &st2, 1.0, 2600);
    let reads = read_tiles(&m2, &answer(&m2, &st2, &[("chaos", "56")]));
    assert!(reads[tile_of(&m2, &st2, "chaos").unwrap().0].single);
    let cells = holdings_cells(&st2, Some((&m2, &reads)));
    assert_eq!(cells[0].qty, Some(56));
}

#[test]
fn review4_a_word_over_both_copies_counts_only_inside_the_token() {
    let (img, words) = scrolled();
    let st = holdings_names(&words, &tw());
    let m = build_mosaic(&img, &st, 1.0, 2600);
    let (i, t) = tile_of(&m, &st, "aug").unwrap();
    let s = t.slot.unwrap();
    let h = s.3 * 0.6;
    let w = |text: &str, left: f64, width: f64| OcrWord {
        text: text.into(),
        left,
        top: s.1 + s.3 * 0.2,
        width,
        height: h,
        line: 0,
    };
    // the token is "44" (two close words left of the line); the word over the line, "77", lies
    // after a wide gap and is not in it: the token says nothing about both copies
    let ws = vec![
        w("4", s.0 + 2.0, 0.3 * h),
        w("4", s.0 + 2.0 + 0.35 * h, 0.3 * h),
        w("77", t.mid - 0.2 * h, 0.4 * h),
    ];
    assert_eq!(read_tiles(&m, &ws)[i].qty, None);
}

#[test]
fn review7_details_compares_by_quantity() {
    assert_eq!(tile_quantity("l2"), Some(12));
    assert_eq!(tile_quantity("05"), None);
}
