//! Builds the data pack from a Path of Building (PoE2) checkout. Development tool, never shipped.
//! It only reads under the given PoB directory and writes only the output directory.

use appraiser_core::num::Num;
use appraiser_core::pack::{
    BaseEntry, Meta, ModEntry, ModLine, SpawnWeight, StatEntry, UniqueEntry, SCHEMA_VERSION,
};
use appraiser_core::text::tokenize;
use mlua::{Lua, LuaOptions, StdLib, Table, Value};
use std::path::Path;

/// Mod files read for `mods.json`.
pub const MOD_FILES: [&str; 6] = [
    "ModItem",
    "ModJewel",
    "ModCorrupted",
    "ModRunes",
    "ModVeiled",
    "ModItemExclusive",
];

#[derive(Debug)]
pub enum GenError {
    Io(String),
    Lua(String),
    Data(String),
}

impl std::fmt::Display for GenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GenError::Io(m) => write!(f, "I/O error: {m}"),
            GenError::Lua(m) => write!(f, "Lua error: {m}"),
            GenError::Data(m) => write!(f, "unexpected PoB data: {m}"),
        }
    }
}

impl std::error::Error for GenError {}

/// Counts written, for the console.
#[derive(Debug, Default, Clone, Copy)]
pub struct GenReport {
    pub stats: usize,
    pub mods: usize,
    pub bases: usize,
    pub uniques: usize,
}

impl From<mlua::Error> for GenError {
    fn from(e: mlua::Error) -> Self {
        GenError::Lua(e.to_string())
    }
}

fn read(path: &Path) -> Result<String, GenError> {
    std::fs::read_to_string(path).map_err(|e| GenError::Io(format!("{}: {e}", path.display())))
}

fn eval(lua: &Lua, path: &Path) -> Result<Value, GenError> {
    let src = read(path)?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(lua.load(src).set_name(name).eval::<Value>()?)
}

fn as_string(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.to_string_lossy()),
        _ => None,
    }
}

fn as_i64(v: &Value) -> Option<i64> {
    match v {
        Value::Integer(i) => Some(*i),
        Value::Number(n) if n.fract() == 0.0 => Some(*n as i64),
        _ => None,
    }
}

fn field_str(t: &Table, k: &str) -> Result<Option<String>, GenError> {
    Ok(as_string(&t.raw_get::<Value>(k)?))
}

fn field_i64(t: &Table, k: &str) -> Result<Option<i64>, GenError> {
    Ok(as_i64(&t.raw_get::<Value>(k)?))
}

fn strings_of(t: &Table) -> Result<Vec<String>, GenError> {
    let mut out = Vec::new();
    for v in t.clone().sequence_values::<Value>() {
        if let Some(s) = as_string(&v?) {
            out.push(s);
        }
    }
    Ok(out)
}

/// PoB commit from `.git` under the PoB directory, read without running git.
fn pob_commit(pob: &Path) -> Result<String, GenError> {
    let git = pob.join(".git");
    let git_dir = if git.is_file() {
        let t = read(&git)?;
        let rel = t
            .trim()
            .strip_prefix("gitdir:")
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        pob.join(rel)
    } else {
        git
    };
    let head = read(&git_dir.join("HEAD"))?;
    let head = head.trim();
    let Some(r) = head.strip_prefix("ref:") else {
        return Ok(head.to_string());
    };
    let r = r.trim();
    if let Ok(h) = std::fs::read_to_string(git_dir.join(r)) {
        return Ok(h.trim().to_string());
    }
    let packed = read(&git_dir.join("packed-refs"))?;
    packed
        .lines()
        .find_map(|l| l.strip_suffix(r).map(|h| h.trim().to_string()))
        .ok_or_else(|| GenError::Data(format!("cannot resolve {r}")))
}

fn now_rfc3339() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    // civil from days (proleptic Gregorian)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn read_stats(lua: &Lua, data: &Path) -> Result<Vec<StatEntry>, GenError> {
    let Value::Table(groups) = eval(lua, &data.join("TradeSiteStats.lua"))? else {
        return Err(GenError::Data(
            "TradeSiteStats.lua does not return a table".into(),
        ));
    };
    let mut out: Vec<StatEntry> = Vec::new();
    let mut by_id: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for g in groups.sequence_values::<Table>() {
        let g = g?;
        let entries: Table = g.raw_get("entries")?;
        for e in entries.sequence_values::<Table>() {
            let e = e?;
            let id =
                field_str(&e, "id")?.ok_or_else(|| GenError::Data("stat without id".into()))?;
            let text = field_str(&e, "text")?.unwrap_or_default();
            let kind = field_str(&e, "type")?.unwrap_or_default();
            match by_id.get(&id) {
                Some(&i) => {
                    if out[i].text != text && !out[i].alt_texts.contains(&text) {
                        out[i].alt_texts.push(text);
                    }
                }
                None => {
                    by_id.insert(id.clone(), out.len());
                    out.push(StatEntry {
                        id,
                        text,
                        kind,
                        alt_texts: Vec::new(),
                    });
                }
            }
        }
    }
    Ok(out)
}

fn mod_from(key: String, source: &str, t: &Table) -> Result<ModEntry, GenError> {
    let lines = strings_of(t)?
        .into_iter()
        .map(|text| {
            let tk = tokenize(&text);
            let ranges = tk
                .tokens
                .iter()
                .map(|x| match (x.range, x.value) {
                    (Some((a, b)), _) => [Num(a), Num(b)],
                    (None, Some(v)) => [Num(v), Num(v)],
                    (None, None) => [Num(0.0), Num(0.0)],
                })
                .collect();
            ModLine { text, ranges }
        })
        .collect();
    let mut spawn_weights = Vec::new();
    if let (Ok(keys), Ok(vals)) = (
        t.raw_get::<Table>("weightKey"),
        t.raw_get::<Table>("weightVal"),
    ) {
        let keys = strings_of(&keys)?;
        let vals: Vec<i64> = vals
            .sequence_values::<Value>()
            .filter_map(|v| v.ok().as_ref().and_then(as_i64))
            .collect();
        for (tag, weight) in keys.into_iter().zip(vals) {
            spawn_weights.push(SpawnWeight { tag, weight });
        }
    }
    let mut trade_hashes = Vec::new();
    if let Ok(th) = t.raw_get::<Table>("tradeHashes") {
        for pair in th.pairs::<Value, Value>() {
            let (k, _) = pair?;
            if let Some(h) = as_i64(&k) {
                trade_hashes.push(h as u64);
            }
        }
    }
    trade_hashes.sort_unstable();
    let level = field_i64(t, "level")?
        .or(field_i64(t, "levelReq")?)
        .unwrap_or(0)
        .max(0) as u32;
    Ok(ModEntry {
        key,
        source: source.to_string(),
        affix_type: field_str(t, "type")?
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Other".into()),
        affix_name: field_str(t, "affix")?.unwrap_or_default(),
        group: field_str(t, "group")?.unwrap_or_default(),
        level,
        lines,
        spawn_weights,
        trade_hashes,
    })
}

fn read_mods(lua: &Lua, data: &Path) -> Result<Vec<ModEntry>, GenError> {
    let mut out = Vec::new();
    for source in MOD_FILES {
        let Value::Table(t) = eval(lua, &data.join(format!("{source}.lua")))? else {
            return Err(GenError::Data(format!(
                "{source}.lua does not return a table"
            )));
        };
        for pair in t.pairs::<Value, Table>() {
            let (k, v) = pair?;
            let Some(key) = as_string(&k) else { continue };
            if source == "ModRunes" {
                // rune name → slot → mod
                for slot in v.pairs::<Value, Table>() {
                    let (sk, sv) = slot?;
                    let Some(slot) = as_string(&sk) else { continue };
                    out.push(mod_from(format!("{key}|{slot}"), source, &sv)?);
                }
            } else {
                out.push(mod_from(key, source, &v)?);
            }
        }
    }
    out.sort_by(|a, b| (&a.source, &a.key).cmp(&(&b.source, &b.key)));
    Ok(out)
}

fn read_bases(lua: &Lua, data: &Path) -> Result<Vec<BaseEntry>, GenError> {
    let dir = data.join("Bases");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .map_err(|e| GenError::Io(format!("{}: {e}", dir.display())))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "lua"))
        .collect();
    files.sort();
    let all = lua.create_table()?;
    for f in files {
        match eval(lua, &f)? {
            Value::Function(func) => func.call::<()>(all.clone())?,
            _ => {
                return Err(GenError::Data(format!(
                    "{} does not return a function",
                    f.display()
                )))
            }
        }
    }
    // PoB 1.0 keys bases by their `Metadata/` id and names them in `name`; 0.5 keyed them by name.
    // Several ids share a display name (34 in 1.0): one entry per name, PoB's default
    // (`Modules/Data.lua` `itemBasesByName` order: not hidden first, then the lowest `req.level`,
    // missing as 1, then the lowest id), which is what `data.getItemBase(name)` returns.
    let mut found: Vec<((bool, i64, String), BaseEntry)> = Vec::new();
    for pair in all.pairs::<Value, Table>() {
        let (k, t) = pair?;
        let Some(id) = as_string(&k) else { continue };
        let name = field_str(&t, "name")?.unwrap_or_else(|| id.clone());
        let hidden = matches!(t.raw_get::<Value>("hidden")?, Value::Boolean(true));
        let mut tags = Vec::new();
        if let Ok(tt) = t.raw_get::<Table>("tags") {
            for p in tt.pairs::<Value, Value>() {
                let (tk, tv) = p?;
                if matches!(tv, Value::Boolean(true)) {
                    if let Some(s) = as_string(&tk) {
                        tags.push(s);
                    }
                }
            }
        }
        tags.sort();
        let mut sig = appraiser_core::pack::BaseSignature::default();
        let mut req_level = None;
        let level = match t.raw_get::<Value>("req")? {
            Value::Table(r) => {
                sig.str = field_i64(&r, "str")?.unwrap_or(0).max(0) as u32;
                sig.dex = field_i64(&r, "dex")?.unwrap_or(0).max(0) as u32;
                sig.int = field_i64(&r, "int")?.unwrap_or(0).max(0) as u32;
                req_level = field_i64(&r, "level")?;
                req_level.unwrap_or(0).max(0) as u32
            }
            _ => 0,
        };
        if let Value::Table(w) = t.raw_get::<Value>("weapon")? {
            sig.attack_rate = w.raw_get::<Option<f64>>("AttackRateBase").ok().flatten();
            sig.crit = w.raw_get::<Option<f64>>("CritChanceBase").ok().flatten();
        }
        let entry = BaseEntry {
            name,
            item_type: field_str(&t, "type")?.unwrap_or_default(),
            sub_type: field_str(&t, "subType")?.filter(|s| !s.is_empty()),
            tags,
            implicit: field_str(&t, "implicit")?,
            level,
            sig: Some(sig),
        };
        found.push(((hidden, req_level.unwrap_or(1), id), entry));
    }
    found.sort_by(|(ka, a), (kb, b)| a.name.cmp(&b.name).then_with(|| ka.cmp(kb)));
    let mut out: Vec<BaseEntry> = Vec::with_capacity(found.len());
    for (_, e) in found {
        if out.last().is_none_or(|l| l.name != e.name) {
            out.push(e);
        }
    }
    Ok(out)
}

/// One unique text block of PoB's tables: name, base, and the `League:` / `Source:` lines.
fn unique_from(block: &str) -> Option<UniqueEntry> {
    let lines: Vec<&str> = block
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let (name, base) = (lines.first()?, lines.get(1)?);
    let field = |key: &str| {
        lines
            .iter()
            .find_map(|l| l.strip_prefix(key))
            .map(|v| v.trim().to_string())
    };
    // U1: the modifier lines (every variant), after the header fields; tags `{...}` removed
    let implicits = field("Implicits:")
        .and_then(|n| n.parse::<usize>().ok())
        .unwrap_or(0);
    const FIELDS: [&str; 12] = [
        "League:",
        "Source:",
        "Variant:",
        "Implicits:",
        "Requires",
        "LevelReq:",
        "Selected Variant:",
        "Has Alt Variant",
        "Sockets:",
        "Radius:",
        "Limited to:",
        "Upgrade:",
    ];
    let start = lines
        .iter()
        .position(|l| l.starts_with("Implicits:"))
        .map_or(2, |i| i + 1);
    let mods: Vec<String> = lines
        .iter()
        .skip(start)
        .filter(|l| !FIELDS.iter().any(|f| l.starts_with(f)))
        .map(|l| strip_tags(l))
        .filter(|l| !l.is_empty())
        .collect();
    Some(UniqueEntry {
        name: name.to_string(),
        base_type: base.to_string(),
        league: field("League:"),
        source: field("Source:"),
        lines: mods,
        implicits,
    })
}

/// PoB's leading `{tags:…}{variant:…}` groups removed from a unique's line.
fn strip_tags(l: &str) -> String {
    let mut s = l.trim();
    while s.starts_with('{') {
        match s.find('}') {
            Some(i) => s = s[i + 1..].trim_start(),
            None => break,
        }
    }
    s.to_string()
}

/// `uniques.json` from `Data/Uniques/*.lua` and the files of `Special/` that have the same
/// shape (a returned list of text blocks); files of another shape there are skipped.
fn read_uniques(lua: &Lua, data: &Path) -> Result<Vec<UniqueEntry>, GenError> {
    let mut out: Vec<UniqueEntry> = Vec::new();
    let dirs = [
        (data.join("Uniques"), true),
        (data.join("Uniques").join("Special"), false),
    ];
    for (dir, strict) in dirs {
        let mut files: Vec<_> = match std::fs::read_dir(&dir) {
            Ok(rd) => rd
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == "lua"))
                .collect(),
            Err(e) if strict => return Err(GenError::Io(format!("{}: {e}", dir.display()))),
            Err(_) => continue,
        };
        files.sort();
        for f in files {
            let value = match eval(lua, &f) {
                Ok(v) => v,
                Err(e) if strict => return Err(e),
                Err(_) => continue,
            };
            let Value::Table(t) = value else {
                if strict {
                    return Err(GenError::Data(format!(
                        "{} does not return a list",
                        f.display()
                    )));
                }
                continue;
            };
            for block in t.sequence_values::<Value>() {
                if let Some(u) = as_string(&block?).as_deref().and_then(unique_from) {
                    out.push(u);
                }
            }
        }
    }
    out.sort_by(|a, b| (&a.name, &a.base_type).cmp(&(&b.name, &b.base_type)));
    out.dedup_by(|a, b| a.name == b.name && a.base_type == b.base_type);
    Ok(out)
}

/// The Lua state used to read PoB's data files: base functions plus the table, string and math
/// libraries only (no io, os, package or debug).
pub fn new_lua() -> Result<Lua, GenError> {
    Ok(Lua::new_with(
        StdLib::TABLE | StdLib::STRING | StdLib::MATH,
        LuaOptions::default(),
    )?)
}

/// Generates `stats.json`, `mods.json`, `bases.json`, `meta.json` into `out`.
pub fn generate(pob: &Path, out: &Path) -> Result<GenReport, GenError> {
    let data = pob.join("src").join("Data");
    if !data.join("TradeSiteStats.lua").is_file() {
        return Err(GenError::Io(format!(
            "{} has no src/Data/TradeSiteStats.lua; run scripts/setup.sh from the repository root",
            pob.display()
        )));
    }
    let lua = new_lua()?;
    let stats = read_stats(&lua, &data)?;
    let mods = read_mods(&lua, &data)?;
    let bases = read_bases(&lua, &data)?;
    let uniques = read_uniques(&lua, &data)?;
    let meta = Meta {
        schema_version: SCHEMA_VERSION,
        pob_commit: pob_commit(pob)?,
        generated_at: now_rfc3339(),
    };
    appraiser_data::write_pack_full(out, &stats, &mods, &bases, &uniques, &meta)
        .map_err(|e| GenError::Io(format!("{}: {e}", out.display())))?;
    Ok(GenReport {
        stats: stats.len(),
        mods: mods.len(),
        bases: bases.len(),
        uniques: uniques.len(),
    })
}
