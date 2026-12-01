//! Item model and the clipboard-text parser (gates P1–P6).

use crate::lang::{ClientStrings, Language, MARKERS};
use crate::num::Num;
use crate::pack::Pack;
use crate::stats::{
    is_false, match_stat_lang, LocalPolicy, MatchOptions, MatchOutcome, ModKind, StatMatch,
};
use crate::text::{numbers_in, tokenize};
use serde::{Deserialize, Serialize};

/// A parsed item. Absent and empty fields are left out of the JSON.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Language of the copied text; left out for English.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<crate::lang::Language>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_class: Option<String>,
    /// The class string as copied, when it differs from the canonical English class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_class_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rarity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quality: Option<Num>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<Property>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requirements: Option<Requirements>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sockets: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_level: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack_size: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack_max: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gem_level: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waystone_tier: Option<u32>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub corrupted: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub unidentified: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub mirrored: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modifiers: Vec<Modifier>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unmatched: Vec<Unmatched>,
    /// UL2: the section index of each modifier (parallel to `modifiers`); not serialised.
    #[serde(skip)]
    pub modifier_sections: Vec<usize>,
    /// UL2: the section that holds the `Item Level:` line; not serialised.
    #[serde(skip)]
    pub item_level_section: Option<usize>,
}

/// UL1/UL2: how many modifier-section lines were understood, of how many counted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LineCounts {
    pub understood: usize,
    pub total: usize,
}

impl LineCounts {
    pub fn unmatched(&self) -> usize {
        self.total - self.understood
    }

    /// UL2: at least two lines, and at least half of the counted lines, unmatched.
    pub fn patch_day(&self) -> bool {
        let u = self.unmatched();
        u >= 2 && u * 2 >= self.total
    }
}

impl Item {
    /// UL1/UL2: counts only lines of sections that hold at least one matched modifier, or of a
    /// rare or magic item's sections after the item-level line, so flavour text does not count.
    pub fn line_counts(&self) -> LineCounts {
        let rare_or_magic = matches!(self.rarity.as_deref(), Some("Rare" | "Magic"));
        let counted = |section: usize| {
            self.modifiers
                .iter()
                .zip(&self.modifier_sections)
                .any(|(m, s)| *s == section && m.stat.is_some())
                || (rare_or_magic && self.item_level_section.is_some_and(|l| section > l))
        };
        let understood: usize = self
            .modifiers
            .iter()
            .zip(&self.modifier_sections)
            .filter(|(_, s)| counted(**s))
            .map(|(m, _)| m.lines.len())
            .sum();
        let unmatched = self.unmatched.iter().filter(|u| counted(u.section)).count();
        LineCounts {
            understood,
            total: understood + unmatched,
        }
    }
}

/// A numeric property such as `Armour: 612 (augmented)`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Property {
    pub name: String,
    pub values: Vec<Num>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub augmented: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Requirements {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub str: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dex: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub int: Option<u32>,
}

/// Advanced-copy header data of a modifier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Affix {
    #[serde(rename = "type")]
    pub affix_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

/// One modifier: one trade stat, from one line or two consecutive lines (M5).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Modifier {
    pub kind: ModKind,
    /// The raw line(s) as copied.
    pub lines: Vec<String>,
    pub values: Vec<Num>,
    pub template: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stat: Option<StatMatch>,
    /// Set instead of `stat` when several stats fit (M6).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub affix: Option<Affix>,
    /// Advanced copy only: the range of each value, `[v, v]` when none is written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranges: Vec<[Num; 2]>,
    /// Pseudo contributions of the matched stat (id, weight); not part of the JSON model.
    #[serde(skip)]
    pub pseudo: Vec<(String, f64)>,
    /// Ids with the matched stat's hash in the explicit, fractured, desecrated, crafted and rune
    /// groups of the matching list (ME); not part of the JSON model.
    #[serde(skip)]
    pub mech_ids: Vec<String>,
}

/// A line of a modifier section that matched no stat (flavour text, help text).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unmatched {
    pub section: usize,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// Nothing but whitespace.
    Empty,
    /// No `Rarity:` line in the header section.
    MissingRarity,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::Empty => write!(f, "the item text is empty"),
            ParseError::MissingRarity => {
                write!(
                    f,
                    "no 'Rarity:' line found; is this an item copied with Ctrl+C?"
                )
            }
        }
    }
}

impl std::error::Error for ParseError {}

impl Item {
    /// Compact JSON of the item.
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

const SEPARATOR: &str = "--------";

/// The part of a copied line after a table key, if the line starts with it.
fn after<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.strip_prefix(key).map(str::trim)
}

fn split_sections(text: &str) -> Vec<Vec<String>> {
    let mut sections = vec![Vec::new()];
    for line in text.lines() {
        let t = line.trim();
        if t == SEPARATOR {
            sections.push(Vec::new());
        } else if !t.is_empty() {
            if let Some(last) = sections.last_mut() {
                last.push(t.to_string());
            }
        }
    }
    sections
}

/// `Key: value` with the key mapped to its canonical English name through the table.
fn key_value<'a>(s: &ClientStrings, line: &'a str) -> Option<(&'static str, &'a str)> {
    let (k, v) = line.split_once(": ")?;
    let k = k.trim();
    s.data_keys
        .iter()
        .find(|(copied, _)| *copied == k)
        .map(|(_, canonical)| (*canonical, v.trim()))
}

fn is_data_section(s: &ClientStrings, lines: &[String]) -> bool {
    lines
        .iter()
        .any(|l| s.requirements_block.is_some_and(|b| l == b) || key_value(s, l).is_some())
}

fn first_u32(v: &str) -> Option<u32> {
    numbers_in(&v.replace(',', ""))
        .first()
        .filter(|n| **n >= 0.0)
        .map(|n| *n as u32)
}

fn parse_requires(s: &ClientStrings, v: &str, req: &mut Requirements) {
    let [level, str_w, dex_w, int_w] = s.req_words;
    for part in v.split(',') {
        let part = part.replace("(augmented)", "").replace("(unmet)", "");
        let words: Vec<&str> = part.split_whitespace().collect();
        match words.as_slice() {
            [w, n, ..] if *w == level => req.level = first_u32(n),
            [n, attr, ..] => {
                let n = first_u32(n);
                if *attr == str_w {
                    req.str = n;
                } else if *attr == dex_w {
                    req.dex = n;
                } else if *attr == int_w {
                    req.int = n;
                }
            }
            _ => {}
        }
    }
}

fn parse_data(s: &ClientStrings, lines: &[String], item: &mut Item) {
    let mut in_requirements = false;
    for line in lines {
        if s.requirements_block.is_some_and(|b| line == b) {
            in_requirements = true;
            continue;
        }
        let Some((k, v)) = key_value(s, line) else {
            continue;
        };
        if in_requirements && matches!(k, "Level" | "Str" | "Dex" | "Int") {
            let req = item.requirements.get_or_insert_with(Requirements::default);
            let n = first_u32(v);
            match k {
                "Level" => req.level = n,
                "Str" => req.str = n,
                "Dex" => req.dex = n,
                _ => req.int = n,
            }
            continue;
        }
        match k {
            "Quality" => item.quality = numbers_in(v).first().map(|n| Num(*n)),
            "Requires" => {
                let req = item.requirements.get_or_insert_with(Requirements::default);
                parse_requires(s, v, req);
            }
            "Level" => item.gem_level = first_u32(v),
            "Stack Size" => {
                let v = v.replace(',', "");
                let mut it = v.split('/');
                item.stack_size = it.next().and_then(first_u32);
                item.stack_max = it.next().and_then(first_u32);
            }
            "Item Level" => item.item_level = first_u32(v),
            "Sockets" => item.sockets = Some(v.split_whitespace().count() as u32),
            "Waystone Tier" => item.waystone_tier = first_u32(v),
            _ => {
                let augmented = v.contains("(augmented)");
                let values = numbers_in(&v.replace("(augmented)", ""));
                if !values.is_empty() {
                    item.properties.push(Property {
                        name: k.to_string(),
                        values: values.into_iter().map(Num).collect(),
                        augmented,
                    });
                }
            }
        }
    }
}

fn is_header_line(line: &str) -> bool {
    line.starts_with('{') && line.ends_with('}')
}

/// `{ Prefix Modifier "Name" (Tier: 4) — Tag, Tag }` → affix and the kind it implies.
fn parse_header(s: &ClientStrings, line: &str) -> (Affix, Option<ModKind>) {
    let inner = line.trim_start_matches('{').trim_end_matches('}').trim();
    let (left, tags) = match inner.split_once('\u{2014}') {
        Some((l, r)) => (
            l.trim(),
            r.split(',')
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect(),
        ),
        None => (inner, Vec::new()),
    };
    let mut rest = left.to_string();
    let mut name = None;
    if let Some(a) = rest.find('"') {
        if let Some(b) = rest[a + 1..].find('"') {
            name = Some(rest[a + 1..a + 1 + b].to_string());
            rest = format!("{}{}", &rest[..a], &rest[a + 2 + b..]);
        }
    }
    let mut tier = None;
    for label in s.tier_labels {
        if let Some(a) = rest.find(label) {
            if let Some(b) = rest[a..].find(')') {
                tier = first_u32(&rest[a + label.len()..a + b]);
                rest = format!("{}{}", &rest[..a], &rest[a + b + 1..]);
            }
        }
    }
    let words: Vec<&str> = rest
        .split_whitespace()
        .take_while(|w| Some(*w) != s.header_modifier_word)
        .collect();
    let copied = words.join(" ");
    let affix_type = if copied.is_empty() {
        "Modifier".to_string()
    } else if s.header_words.is_empty() {
        copied
    } else {
        s.header_words
            .iter()
            .find(|(w, _)| *w == copied)
            .map(|(_, c)| c.to_string())
            .unwrap_or(copied)
    };
    let kind = if affix_type.contains("Implicit") {
        Some(ModKind::Implicit)
    } else if affix_type.contains("Enchant") {
        Some(ModKind::Enchant)
    } else if affix_type.contains("Rune") || affix_type.contains("Augment") {
        Some(ModKind::Rune)
    } else if affix_type.contains("Desecrated") {
        Some(ModKind::Desecrated)
    } else if affix_type.contains("Crafted") {
        Some(ModKind::Crafted)
    } else if affix_type.contains("Fractured") {
        Some(ModKind::Fractured)
    } else {
        None
    };
    (
        Affix {
            affix_type,
            name,
            tier,
            tags,
        },
        kind,
    )
}

fn strip_marker(line: &str) -> (&str, Option<ModKind>) {
    for (m, k) in MARKERS {
        if let Some(s) = line.strip_suffix(m) {
            return (s, Some(k));
        }
    }
    (line, None)
}

struct Found {
    template: String,
    values: Vec<Num>,
    ranges: Vec<[Num; 2]>,
    stat: Option<StatMatch>,
    candidates: Vec<String>,
}

struct Ctx<'a> {
    lang: Language,
    class: &'a str,
    pack: &'a Pack,
}

fn try_match(clean: &str, kind: ModKind, ctx: &Ctx) -> Option<Found> {
    let t = tokenize(clean);
    let values: Vec<Option<f64>> = t.tokens.iter().map(|x| x.value).collect();
    let opts = MatchOptions {
        local: LocalPolicy::ItemClass(ctx.class),
        pob_tie_break: true,
    };
    let (stat, candidates) =
        match match_stat_lang(ctx.pack, ctx.lang, kind, &t.template, &values, opts) {
            MatchOutcome::Matched(s) => (Some(s), Vec::new()),
            MatchOutcome::Ambiguous(c) => (None, c),
            MatchOutcome::NoMatch => return None,
        };
    let ranges = t
        .tokens
        .iter()
        .filter_map(|x| {
            x.value.map(|v| match x.range {
                Some((a, b)) => [Num(a), Num(b)],
                None => [Num(v), Num(v)],
            })
        })
        .collect();
    Some(Found {
        template: t.template.clone(),
        values: t.values().into_iter().map(Num).collect(),
        ranges,
        stat,
        candidates,
    })
}

fn parse_mod_section(index: usize, lines: &[String], ctx: &Ctx, item: &mut Item) {
    let s = ctx.lang.strings();
    let advanced = lines.iter().any(|l| is_header_line(l));
    let mut header: Option<(Affix, Option<ModKind>)> = None;
    let mut j = 0;
    while j < lines.len() {
        let raw = &lines[j];
        if is_header_line(raw) {
            header = Some(parse_header(s, raw));
            j += 1;
            continue;
        }
        let header_kind = header.as_ref().and_then(|h| h.1);
        let (clean, marker) = strip_marker(raw);
        let kind = marker.or(header_kind).unwrap_or(ModKind::Explicit);
        let mut used = vec![raw.clone()];
        let mut found = try_match(clean, kind, ctx);
        if found.is_none() && j + 1 < lines.len() && !is_header_line(&lines[j + 1]) {
            let (clean2, marker2) = strip_marker(&lines[j + 1]);
            let kind2 = marker
                .or(marker2)
                .or(header_kind)
                .unwrap_or(ModKind::Explicit);
            let joined = format!("{clean} {clean2}");
            if let Some(f) = try_match(&joined, kind2, ctx) {
                found = Some(f);
                used.push(lines[j + 1].clone());
            }
        }
        match found {
            Some(f) => {
                j += used.len();
                let kind = if used.len() == 2 {
                    marker
                        .or(strip_marker(&used[1]).1)
                        .or(header_kind)
                        .unwrap_or(ModKind::Explicit)
                } else {
                    kind
                };
                let (pseudo, mech_ids) = match &f.stat {
                    Some(st) => (
                        ctx.pack
                            .pseudo
                            .get(&st.id)
                            .map(|v| v.iter().map(|(p, w)| (p.to_string(), *w)).collect())
                            .unwrap_or_default(),
                        crate::stats::mechanism_ids(ctx.pack, ctx.lang, &st.id),
                    ),
                    None => (Vec::new(), Vec::new()),
                };
                item.modifier_sections.push(index);
                item.modifiers.push(Modifier {
                    kind,
                    lines: used,
                    values: f.values,
                    template: f.template,
                    stat: f.stat,
                    candidates: f.candidates,
                    affix: if advanced {
                        header.as_ref().map(|h| h.0.clone())
                    } else {
                        None
                    },
                    ranges: if advanced { f.ranges } else { Vec::new() },
                    pseudo,
                    mech_ids,
                });
            }
            None => {
                item.unmatched.push(Unmatched {
                    section: index,
                    text: raw.clone(),
                });
                j += 1;
            }
        }
    }
}

/// Parses copied item text. Does no I/O; the same text and pack always give the same item.
/// English and Traditional Chinese texts are told apart by the `Rarity:` key (RL2).
pub fn parse(text: &str, pack: &Pack) -> Result<Item, ParseError> {
    let normalised = text.replace("\r\n", "\n").replace('\r', "\n");
    if normalised.trim().is_empty() {
        return Err(ParseError::Empty);
    }
    let sections = split_sections(&normalised);
    let header = &sections[0];
    let (lang, rarity_at) = [Language::En, Language::ZhTw]
        .into_iter()
        .find_map(|lang| {
            header
                .iter()
                .position(|l| l.starts_with(lang.strings().rarity))
                .map(|i| (lang, i))
        })
        .ok_or(ParseError::MissingRarity)?;
    let s = lang.strings();
    let copied_rarity = header[rarity_at][s.rarity.len()..].trim();
    let rarity = s
        .rarities
        .iter()
        .find(|(c, _)| *c == copied_rarity)
        .map(|(_, canonical)| canonical.to_string())
        .unwrap_or_else(|| copied_rarity.to_string());
    let class_text = header
        .iter()
        .find_map(|l| after(l, s.item_class))
        .map(str::to_string);
    let (item_class, item_class_text) = match (lang, class_text) {
        (Language::En, c) => (c, None),
        (_, Some(c)) => (
            crate::lang::canonical_class(lang, &c).map(str::to_string),
            Some(c),
        ),
        (_, None) => (None, None),
    };
    let mut item = Item {
        language: (lang != Language::En).then_some(lang),
        rarity: Some(rarity),
        item_class,
        item_class_text,
        ..Item::default()
    };
    let class = item.item_class.clone().unwrap_or_default();
    let ctx = Ctx {
        lang,
        class: &class,
        pack,
    };

    for (i, lines) in sections.iter().enumerate().skip(1) {
        if lines.is_empty() {
            continue;
        }
        let flag = |l: &String| l == s.corrupted || l == s.unidentified || l == s.mirrored;
        if lines.iter().all(flag) {
            for l in lines {
                if l == s.corrupted {
                    item.corrupted = true;
                } else if l == s.unidentified {
                    item.unidentified = true;
                } else {
                    item.mirrored = true;
                }
            }
        } else if let Some(n) = after(&lines[0], s.note) {
            item.note = Some(n.to_string());
        } else if is_data_section(s, lines) {
            let had_level = item.item_level.is_some();
            parse_data(s, lines, &mut item);
            if !had_level && item.item_level.is_some() {
                item.item_level_section = Some(i);
            }
        } else {
            parse_mod_section(i, lines, &ctx, &mut item);
        }
    }

    let names: Vec<&String> = header[rarity_at + 1..].iter().collect();
    match (item.rarity.as_deref(), names.as_slice()) {
        (_, []) => {}
        (Some("Rare") | Some("Unique"), [name, base, ..]) => {
            item.name = Some(name.to_string());
            item.base_type = Some(base.to_string());
        }
        (Some("Magic"), [line, ..]) => {
            item.base_type = if lang == Language::En {
                pack.bases()
                    .iter()
                    .filter(|b| !b.name.is_empty() && line.contains(b.name.as_str()))
                    .max_by_key(|b| b.name.len())
                    .map(|b| b.name.clone())
            } else {
                None
            };
        }
        (_, [line, ..]) => item.base_type = Some(line.to_string()),
    }
    Ok(item)
}
