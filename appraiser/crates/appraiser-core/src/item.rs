//! Item model and the clipboard-text parser (gates P1–P6).

use crate::num::Num;
use crate::pack::Pack;
use crate::stats::{
    is_false, match_stat, LocalPolicy, MatchOptions, MatchOutcome, ModKind, StatMatch,
};
use crate::text::{numbers_in, tokenize};
use serde::{Deserialize, Serialize};

/// A parsed item. Absent and empty fields are left out of the JSON.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_class: Option<String>,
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

/// Line suffixes that name the modifier kind in a plain copy.
const MARKERS: [(&str, ModKind); 6] = [
    (" (implicit)", ModKind::Implicit),
    (" (rune)", ModKind::Rune),
    (" (enchant)", ModKind::Enchant),
    (" (fractured)", ModKind::Fractured),
    (" (desecrated)", ModKind::Desecrated),
    (" (crafted)", ModKind::Crafted),
];

/// `Key: value` keys that mark a section as data (properties, requirements, …), not modifiers.
const DATA_KEYS: &[&str] = &[
    "Quality",
    "Armour",
    "Evasion Rating",
    "Energy Shield",
    "Ward",
    "Block chance",
    "Physical Damage",
    "Fire Damage",
    "Cold Damage",
    "Lightning Damage",
    "Chaos Damage",
    "Elemental Damage",
    "Critical Hit Chance",
    "Attacks per Second",
    "Reload Time",
    "Spirit",
    "Level",
    "Stack Size",
    "Item Level",
    "Requires",
    "Str",
    "Dex",
    "Int",
    "Sockets",
    "Waystone Tier",
    "Item Quantity",
    "Item Rarity",
    "Monster Pack Size",
    "Monster Level",
    "Area Level",
    "Revives Available",
    "Cost",
    "Mana Cost",
    "Cast Time",
    "Cooldown Time",
    "Charm Slots",
    "Limited to",
    "Radius",
    "Weapon Range",
    "Reservation",
    "Lasts",
    "Recovers",
    "Consumes",
    "Currently has",
];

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

fn key_value(line: &str) -> Option<(&str, &str)> {
    line.split_once(": ").map(|(k, v)| (k.trim(), v.trim()))
}

fn is_data_section(lines: &[String]) -> bool {
    lines
        .iter()
        .any(|l| l == "Requirements:" || key_value(l).is_some_and(|(k, _)| DATA_KEYS.contains(&k)))
}

fn first_u32(v: &str) -> Option<u32> {
    numbers_in(&v.replace(',', ""))
        .first()
        .filter(|n| **n >= 0.0)
        .map(|n| *n as u32)
}

fn parse_requires(v: &str, req: &mut Requirements) {
    for part in v.split(',') {
        let part = part.replace("(augmented)", "").replace("(unmet)", "");
        let words: Vec<&str> = part.split_whitespace().collect();
        match words.as_slice() {
            ["Level", n, ..] => req.level = first_u32(n),
            [n, attr, ..] => {
                let n = first_u32(n);
                match *attr {
                    "Str" => req.str = n,
                    "Dex" => req.dex = n,
                    "Int" => req.int = n,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

fn parse_data(lines: &[String], item: &mut Item) {
    let mut in_requirements = false;
    for line in lines {
        if line == "Requirements:" {
            in_requirements = true;
            continue;
        }
        let Some((k, v)) = key_value(line) else {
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
                parse_requires(v, req);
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
fn parse_header(line: &str) -> (Affix, Option<ModKind>) {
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
    for label in ["(Tier: ", "(Rank: "] {
        if let Some(a) = rest.find(label) {
            if let Some(b) = rest[a..].find(')') {
                tier = first_u32(&rest[a + label.len()..a + b]);
                rest = format!("{}{}", &rest[..a], &rest[a + b + 1..]);
            }
        }
    }
    let words: Vec<&str> = rest
        .split_whitespace()
        .take_while(|w| *w != "Modifier")
        .collect();
    let affix_type = if words.is_empty() {
        "Modifier".to_string()
    } else {
        words.join(" ")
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

fn try_match(clean: &str, kind: ModKind, class: &str, pack: &Pack) -> Option<Found> {
    let t = tokenize(clean);
    let values: Vec<Option<f64>> = t.tokens.iter().map(|x| x.value).collect();
    let opts = MatchOptions {
        local: LocalPolicy::ItemClass(class),
        pob_tie_break: true,
    };
    let (stat, candidates) = match match_stat(pack, kind, &t.template, &values, opts) {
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

fn parse_mod_section(index: usize, lines: &[String], class: &str, pack: &Pack, item: &mut Item) {
    let advanced = lines.iter().any(|l| is_header_line(l));
    let mut header: Option<(Affix, Option<ModKind>)> = None;
    let mut j = 0;
    while j < lines.len() {
        let raw = &lines[j];
        if is_header_line(raw) {
            header = Some(parse_header(raw));
            j += 1;
            continue;
        }
        let header_kind = header.as_ref().and_then(|h| h.1);
        let (clean, marker) = strip_marker(raw);
        let kind = marker.or(header_kind).unwrap_or(ModKind::Explicit);
        let mut used = vec![raw.clone()];
        let mut found = try_match(clean, kind, class, pack);
        if found.is_none() && j + 1 < lines.len() && !is_header_line(&lines[j + 1]) {
            let (clean2, marker2) = strip_marker(&lines[j + 1]);
            let kind2 = marker
                .or(marker2)
                .or(header_kind)
                .unwrap_or(ModKind::Explicit);
            let joined = format!("{clean} {clean2}");
            if let Some(f) = try_match(&joined, kind2, class, pack) {
                found = Some(f);
                used.push(lines[j + 1].clone());
            }
        }
        match found {
            Some(f) => {
                j += used.len();
                item.modifiers.push(Modifier {
                    kind: if used.len() == 2 {
                        marker
                            .or(strip_marker(&used[1]).1)
                            .or(header_kind)
                            .unwrap_or(ModKind::Explicit)
                    } else {
                        kind
                    },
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
pub fn parse(text: &str, pack: &Pack) -> Result<Item, ParseError> {
    let normalised = text.replace("\r\n", "\n").replace('\r', "\n");
    if normalised.trim().is_empty() {
        return Err(ParseError::Empty);
    }
    let sections = split_sections(&normalised);
    let header = &sections[0];
    let rarity_at = header
        .iter()
        .position(|l| l.starts_with("Rarity:"))
        .ok_or(ParseError::MissingRarity)?;
    let mut item = Item {
        rarity: Some(header[rarity_at]["Rarity:".len()..].trim().to_string()),
        item_class: header
            .iter()
            .find_map(|l| l.strip_prefix("Item Class:"))
            .map(|s| s.trim().to_string()),
        ..Item::default()
    };
    let class = item.item_class.clone().unwrap_or_default();

    for (i, lines) in sections.iter().enumerate().skip(1) {
        if lines.is_empty() {
            continue;
        }
        if lines
            .iter()
            .all(|l| matches!(l.as_str(), "Corrupted" | "Unidentified" | "Mirrored"))
        {
            for l in lines {
                match l.as_str() {
                    "Corrupted" => item.corrupted = true,
                    "Unidentified" => item.unidentified = true,
                    _ => item.mirrored = true,
                }
            }
        } else if let Some(n) = lines[0].strip_prefix("Note:") {
            item.note = Some(n.trim().to_string());
        } else if is_data_section(lines) {
            parse_data(lines, &mut item);
        } else {
            parse_mod_section(i, lines, &class, pack, &mut item);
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
            item.base_type = pack
                .bases()
                .iter()
                .filter(|b| !b.name.is_empty() && line.contains(b.name.as_str()))
                .max_by_key(|b| b.name.len())
                .map(|b| b.name.clone());
        }
        (_, [line, ..]) => item.base_type = Some(line.to_string()),
    }
    Ok(item)
}
