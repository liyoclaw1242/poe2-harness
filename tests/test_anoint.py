"""Anoint (Instill) recommendation (gates AN1-AN13 in docs/research/2026-12-02-anoint.md).

Builds: synthetic builds made here and the sunder example only. The AN8 reference (tests/data/anoint_reference.json)
was recorded by `python3 tests/test_anoint.py --record <out.json>` run in a checkout of aeb4240, before the feature;
on PoB 1.0 data it was re-recorded from this tree at cf4774a with the anoint section removed, as the test removes it
(aeb4240 cannot run on 1.0 data; docs/research/2026-12-12-pob-1-0-migration.md, Rebaseline).
"""
import concurrent.futures
import html
import json
import re
import subprocess
import sys
import time
from contextlib import contextmanager
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from pob_agent import sources  # noqa: E402
from pob_agent.engine import Engine  # noqa: E402

BUILD = ROOT / "examples" / "builds" / "sunder_gemling_pobbin_cbIdNpC1nKDX.code"
REFERENCE = Path(__file__).resolve().parent / "data" / "anoint_reference.json"

WITCH = ("for cid, c in pairs(build.spec.tree.classes) do if c.name == 'Witch' then build.spec:SelectClass(cid) end end "
         "build.spec:BuildAllDependsAndPaths() recalc() return true")
SPARK = ["Spark 20/0  1\n"]
PLAIN = "Rarity: RARE\nT\nCrimson Amulet\nImplicits: 0\n+50 to maximum Life"
ANOINTED = PLAIN + "\n{enchant}Allocates Giantslayer"                     # Giantslayer helps Spark
PER_NOTABLE = PLAIN + "\n+3 to maximum Life per allocated notable passive skill\n{enchant}Allocates Giantslayer"
TWO_SLOTS = "Rarity: RARE\nT\nCrimson Amulet\nImplicits: 0\nCan have 1 additional Instilled Modifier"
STRUGGLE = ("Rarity: UNIQUE\nStrugglescream\nStellar Amulet\nImplicits: 1\n+6 to all Attributes\n"
            "Can have 3 additional Instilled Modifiers\n{enchant}Allocates Giantslayer\n{enchant}Allocates Lightning Quick")
RAVEN_GLOVES = "Rarity: RARE\nG\nSectioned Bracers\nRaven-Touched\n{enchant}Allocates Electric Amplification"
# allocate the eight nearest notables (shortest path, then id), so the tree has allocated notables
ALLOC8 = ("for i = 1, 8 do local best for id, node in pairs(build.spec.nodes) do if not node.alloc and node.type == "
          "'Notable' and not node.ascendancyName and node.path and #node.path > 0 and (not best or #node.path < #best.path "
          "or (#node.path == #best.path and node.id < best.id)) then best = node end end build.spec:AllocNode(best) "
          "build.spec:BuildAllDependsAndPaths() end recalc() local r = {} for id, n in pairs(build.spec.allocNodes) do "
          "if n.type == 'Notable' then r[#r + 1] = id end end table.sort(r) return r")
FAST = "{ requirementsItems = true, requirementsGems = true, skipEHP = true }"
# the amulet rebuilt with only `req.line` as enchant (nil: none), as PoB parses an item; `amulet()` is defined here
AMULET = ("local slot = build.itemsTab.slots['Amulet'] local it = build.itemsTab.items[slot.selItemId] "
          "local function amulet(line) local item = new('Item'):Item(it:BuildRaw()) item.id = it.id "
          "item.enchantModLines = {} if line then table.insert(item.enchantModLines, { enchant = true, line = line }) end "
          "item:BuildAndParseRaw() return item end ")
# PoB's own enchant measurement of each id (repItem on a fresh calculator, never with requirementsItems) and the
# addNodes measurement against removeNodes[id of the current anoint] (the main calculator, accelerated)
ENCHANT_VS_ADD = AMULET + (
    "recalc() local fresh = build.calcsTab.calcs.getMiscCalculator(build) local calc = build.calcsTab:GetMiscCalculator() "
    "local item = { requirementsGems = true, skipEHP = true } local fast = " + FAST + " "
    "local cur = req.current local out = {} "
    "local ov0 = { repSlotName = 'Amulet', repItem = amulet(nil) } "
    "out.enchBase = { v = setsValue(fresh, {}, ov0, item), life = fresh(ov0, false, item).Life } "
    "out.enchBaseFull = setsValue(fresh, {}, { repSlotName = 'Amulet', repItem = amulet(nil) }) "
    "out.rmBase = setsValue(calc, {}, { removeNodes = { [cur] = true } }, fast) "
    "out.rows = {} for _, id in ipairs(req.ids) do local n = build.spec.nodes[id] "
    "local ov = { repSlotName = 'Amulet', repItem = amulet('Allocates ' .. n.dn) } "
    "local e = { v = setsValue(fresh, {}, ov, item) } e.life = fresh(ov, false, item).Life "
    "local ao = { removeNodes = { [cur] = true }, addNodes = { [n] = true } } "
    "local a = { v = setsValue(calc, {}, ao, fast) } a.life = calc(ao, false, fast).Life "
    "out.rows[tostring(id)] = { ench = e, add = a } end recalc() return out")
STATE = ("local slot = build.itemsTab.slots['Amulet'] local it = slot.selItemId and build.itemsTab.items[slot.selItemId] "
         "return { main = build.mainSocketGroup, amulet = it and it:BuildRaw() or false, id = slot.selItemId or 0 }")
NODES = ("local r = {} for _, id in ipairs(req.ids) do local n = build.spec.nodes[id] r[tostring(id)] = { type = n.type, "
         "asc = n.ascendancyName or false, recipe = n.recipe and #n.recipe or 0, alloc = n.alloc and true or false, "
         "dn = n.dn } end return r")
SOCKETS = ("local r = {} for id, n in pairs(build.spec.nodes) do if n.recipe and n.type ~= 'Notable' then "
           "r[#r + 1] = { id = id, dn = n.dn, type = n.type } end end return r")
NOT_ANOINTABLE = ("local r = { asc = {}, norecipe = {} } for id, n in pairs(build.spec.nodes) do if n.type == 'Notable' then "
                  "if n.ascendancyName and n.recipe then r.asc[#r.asc + 1] = id end "
                  "if not n.recipe and not n.ascendancyName then r.norecipe[#r.norecipe + 1] = id end end end return r")
VERDICT_WORDS = re.compile(r"\b(better|worse|recommended|should)\b", re.I)


# PoB 1.0's tree (1_0) carries no anoint recipes (node.recipe), so the measuring path runs on the 0_5 tree, which does;
# a new build starts on the newest tree and is converted (PoB's own tree version switch)
TREE = "build.treeTab:ConvertToVersion(req.tree, true) recalc() return build.spec.treeVersion"


@contextmanager
def _witch(groups=SPARK, items=(ANOINTED,), level=90, alloc=False, tree="0_5"):
    """A synthetic Witch build on `tree` (None: the newest): one socket group per pasted text, then the items."""
    eng = Engine()
    eng.start()
    try:
        eng.call("new", level=level)
        if tree:
            assert eng.call("eval", code=TREE, tree=tree) == tree
        eng.call("eval", code=WITCH)
        for g in groups:
            eng.call("paste_skill", text=g, main=False)
        for raw in items:
            eng.call("add_item", raw=raw)
        eng.call("set_main", group=1)
        if alloc:
            eng.call("eval", code=ALLOC8)
        yield eng
    finally:
        eng.close()


def _write(eng, path):
    path.write_text(eng.call("save", xml=True)["xml"])
    return str(path)


def _build_file(path, items, alloc=False):
    with _witch(items=items, alloc=alloc) as eng:
        return _write(eng, path)


def _cli(root, *argv):
    out = subprocess.run([sys.executable, "-m", "pob_agent.cli", *argv], cwd=Path(root) / "harness",
                         capture_output=True, text=True, timeout=1800)
    assert out.returncode == 0, out.stderr
    return out.stdout


def _rel(a, b):
    return abs(a - b) <= 1e-9 * max(1.0, abs(a), abs(b))


def _sunder(eng):
    """The sunder example loaded and prepared as the check-up prepares it; its main group."""
    eng.call("load", **sources.resolve(str(BUILD)))
    eng.call("checkup_prepare")
    return sorted(eng.call("checkup_groups")["groups"], key=lambda g: -g["value"])[0]


# --- AN8 reference: the same helper runs in this tree and in a checkout of aeb4240 ----------------------------------

def reference_outputs(tmp: Path, root: Path = ROOT) -> dict:
    """Check-up text and JSON on the sunder example and the synthetic builds (anointed amulet, no amulet, a build that
    counts allocated notables)."""
    builds = {"sunder": str(BUILD), "anointed": _build_file(tmp / "anointed.xml", [ANOINTED], alloc=True),
              "no_amulet": _build_file(tmp / "no_amulet.xml", []),
              "per_notable": _build_file(tmp / "per_notable.xml", [PER_NOTABLE], alloc=True)}
    jobs = {}
    for name, b in builds.items():
        jobs[f"checkup:{name}:text"] = ["checkup", b, "--no-spirit"]
        jobs[f"checkup:{name}:json"] = ["--json", "checkup", b, "--no-spirit"]
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        futs = {k: pool.submit(_cli, root, *argv) for k, argv in jobs.items()}
        return {k: f.result() for k, f in futs.items()}


def _without_anoint(key, text):
    if key.endswith(":json"):
        d = json.loads(text)
        d.pop("anoint", None)
        return json.dumps(d, ensure_ascii=False, indent=1) + "\n"     # the CLI's own json.dump settings
    return re.sub(r"\n### Anoint \(amulet\)\n.*?(?=\n### )", "", text, flags=re.S)


# --- AN1 -------------------------------------------------------------------------------------------------------------

def test_an1_rpc_fields_order_determinism_and_state_restored():
    with _witch(groups=SPARK + ["Contagion 20/0  1\n"], alloc=True) as eng:
        eng.call("set_main", group=2)                      # the build's selection differs from the group measured
        s0, st0 = eng.call("stats"), eng.call("eval", code=STATE)
        a = eng.call("anoint_candidates", group=1)
        s1, st1 = eng.call("stats"), eng.call("eval", code=STATE)
        b = eng.call("anoint_candidates", group=1)
    assert a == b
    assert s0 == s1 and st0 == st1 and st0["main"] == 2 and st0["amulet"]
    assert a["amulet"] == {"filled": True, "has_anoint": True, "name": "T, Crimson Amulet", "corrupted": False, "slots": 1}
    rows = a["rows"]
    assert len(rows) > 600
    for x in rows:
        assert {"name", "id", "recipe", "level", "mult", "life", "es", "res", "regen", "path", "beats_current"} <= set(x)
        assert len(x["recipe"]) == 3 and all(set(e) == {"name", "level"} for e in x["recipe"])
        assert x["level"] == max(e["level"] for e in x["recipe"])
        assert all(e["name"].endswith(("Ire", "Guilt", "Greed", "Paranoia", "Envy", "Disgust", "Despair", "Fear",
                                       "Suffering", "Isolation", "Melancholy", "Ferocity", "Contempt")) for e in x["recipe"])
        assert x.get("potent", False) == any(e["name"].startswith("Potent ") for e in x["recipe"])
        assert x["path"] is None or isinstance(x["path"], int)
        assert x["beats_current"] == (x["mult"] > a["current"]["mult"])
    mults = [round(x["mult"], 10) for x in rows]
    assert mults == sorted(mults, reverse=True)
    for p, q in zip(rows, rows[1:]):
        if round(p["mult"], 10) == round(q["mult"], 10):
            assert (p["name"], p["id"]) < (q["name"], q["id"])
    assert any(x.get("potent") for x in rows)
    assert {"Diluted Liquid Ire", "Concentrated Liquid Isolation"} <= {e["name"] for x in rows for e in x["recipe"]}
    lvl = {e["name"]: e["level"] for x in rows for e in x["recipe"]}
    assert (lvl["Concentrated Liquid Fear"], lvl["Concentrated Liquid Suffering"], lvl["Concentrated Liquid Isolation"]) \
        == (69, 73, 77)
    assert all(v == 65 for k, v in lvl.items() if k.startswith("Potent "))
    cur = a["current"]
    assert cur["name"] == "Giantslayer" and cur["line"] == "Allocates Giantslayer" and cur["mult"] > 1
    assert a["candidates"] == len(rows) + a["unmeasured"]


# --- AN2 -------------------------------------------------------------------------------------------------------------

def _measured_ids(rows, n):
    """n rows that move something: the top multiples, then the life / ES / resistance rows."""
    moving = [x for x in rows if abs(x["mult"] - 1) > 1e-9] + \
        [x for x in rows if x["life"] or x["es"] or x["res"] or x["regen"]]
    out = []
    for x in moving:
        if x["id"] not in out and not x.get("name_unresolved"):
            out.append(x["id"])
    return out[:n]


def test_an2_add_nodes_equals_pobs_enchant():
    with _witch(alloc=True) as eng:
        a = eng.call("anoint_candidates")
        ids = _measured_ids(a["rows"], 30)
        cmp = eng.call("eval", code=ENCHANT_VS_ADD, ids=ids, current=a["current"]["id"])
    assert a["mode"] == "addNodes" and len(ids) >= 20
    assert _rel(cmp["rmBase"], a["base"]) and _rel(cmp["enchBase"]["v"], a["base"])
    assert _rel(cmp["enchBaseFull"], a["base"])
    by = {x["id"]: x for x in a["rows"]}
    moved = 0
    for i in ids:
        c = cmp["rows"][str(i)]
        assert _rel(c["add"]["v"], c["ench"]["v"]), (by[i]["name"], c)
        assert c["add"]["life"] == c["ench"]["life"], by[i]["name"]
        assert _rel(by[i]["mult"] * a["base"], c["ench"]["v"]), by[i]["name"]
        moved += abs(c["ench"]["v"] - cmp["enchBase"]["v"]) > 1e-9
    assert moved >= 15


def test_an2_allocated_notable_divergence_is_measured_by_enchant():
    with _witch(items=(PER_NOTABLE,), alloc=True) as eng:
        a = eng.call("anoint_candidates")
        ids = _measured_ids(a["rows"], 25)
        cmp = eng.call("eval", code=ENCHANT_VS_ADD, ids=ids, current=a["current"]["id"])
    assert a["mode"] == "enchant" and len(ids) >= 20
    by = {x["id"]: x for x in a["rows"]}
    for i in ids:
        c = cmp["rows"][str(i)]
        assert by[i]["measured"] == "enchant"
        # addNodes counts the anoint as an allocated notable (+3 life before increases); PoB's enchant does not
        assert c["add"]["life"] > c["ench"]["life"], by[i]["name"]
        assert by[i]["life"] == c["ench"]["life"] - cmp["enchBase"]["life"], by[i]["name"]
        assert _rel(by[i]["mult"] * a["base_item"], c["ench"]["v"]), by[i]["name"]
    # a candidate whose name resolves to another node is measured by addNodes only, and flagged
    odd = {x["id"]: x for x in a["rows"] if x.get("name_unresolved")}
    assert odd and all(x["measured"] == "addNodes" for x in odd.values())
    assert odd[62210]["name"] == "Puppet Master chance"
    assert _rel(odd[62210]["mult"] * a["base"], odd[62210]["mult"] * cmp["rmBase"])


# --- AN3 -------------------------------------------------------------------------------------------------------------

def test_an3_current_anoint_and_base_without_it():
    with _witch(alloc=True) as eng:
        a = eng.call("anoint_candidates")
        gid = a["current"]["id"]
        rm = eng.call("eval", code=AMULET + "recalc() local calc = build.calcsTab:GetMiscCalculator() "
                      "local fresh = build.calcsTab.calcs.getMiscCalculator(build) "
                      "local r = { rm = setsValue(calc, {}, { removeNodes = { [req.node] = true } }, " + FAST + "), "
                      "strip = setsValue(fresh, {}, { repSlotName = 'Amulet', repItem = amulet(nil) }) } recalc() return r",
                      node=gid)
    with _witch(items=(PLAIN,), alloc=True) as eng:
        plain = eng.call("anoint_candidates")
    assert a["current"]["name"] == "Giantslayer" and a["current"]["mult"] > 1 + a["noise"]
    assert a["replaced"] == "Giantslayer" and a["free_slot"] is False
    assert "Giantslayer" not in {x["name"] for x in a["rows"]}
    assert "Giantslayer" in {x["name"] for x in plain["rows"]} and plain["current"] is None
    # the base is the build with the line removed, and so is every candidate's
    assert _rel(a["base"], plain["base"]) and _rel(rm["rm"], rm["strip"]) and _rel(rm["rm"], a["base"])
    pb = {x["id"]: x for x in plain["rows"]}
    for x in a["rows"][:40]:
        assert _rel(x["mult"], pb[x["id"]]["mult"]), x["name"]
    assert _rel(a["current"]["mult"], pb[gid]["mult"])


def test_an3_unresolved_anoint_is_reported():
    with _witch(items=(PLAIN + "\n{enchant}Allocates Nonexistent Thing",)) as eng:
        a = eng.call("anoint_candidates")
    assert a["current"]["unresolved"] == "Allocates Nonexistent Thing"
    assert a["rows"] and a["replaced"] is None and a["amulet"]["has_anoint"]


def test_an3_sunder_carries_crushing_verdict():
    with Engine() as eng:
        main = _sunder(eng)
        a = eng.call("anoint_candidates", group=main["index"])
        rm = eng.call("eval", code=AMULET + "build.mainSocketGroup = req.group recalc() "
                      "local calc = build.calcsTab:GetMiscCalculator() "
                      "local fresh = build.calcsTab.calcs.getMiscCalculator(build) "
                      "local r = { rm = setsValue(calc, {}, { removeNodes = { [req.node] = true } }, " + FAST + "), "
                      "strip = setsValue(fresh, {}, { repSlotName = 'Amulet', repItem = amulet(nil) }) } recalc() return r",
                      node=a["current"]["id"], group=main["index"])
    assert a["current"]["name"] == "Crushing Verdict" and a["current"]["mult"] > 1 + a["noise"]
    assert "Crushing Verdict" not in {x["name"] for x in a["rows"]}
    assert _rel(rm["rm"], rm["strip"]) and _rel(rm["rm"], a["base"])


# --- AN4 -------------------------------------------------------------------------------------------------------------

def test_an4_no_amulet_corrupted_and_raven_touched():
    from pob_agent import cli
    from test_guide import _render
    with _witch(items=()) as eng:
        none = eng.call("anoint_candidates")
        value = eng.call("eval", code="recalc() local v = setsValue(build.calcsTab:GetMiscCalculator(), {}, {}, "
                         + FAST + ") recalc() return v")
    assert none["needs_amulet"] and not none["amulet"]["filled"] and none["rows"] and none["current"] is None
    assert _rel(none["base"], value)
    for x in none["rows"][:3]:
        x["best_for"] = ["main skill"]
    text = _render(cli.render_anoint, dict(none, rows=none["rows"][:3], main_skill="Spark"))
    assert "No amulet equipped: every row is measured on the build as is and needs an amulet." in text
    with _witch(items=(PLAIN + "\nCorrupted", RAVEN_GLOVES)) as eng:
        bad = eng.call("anoint_candidates")
    assert bad["amulet"]["corrupted"] and bad["also_instillable"] == [{"slot": "Gloves", "name": "G, Sectioned Bracers"}]
    text = _render(cli.render_anoint, dict(bad, rows=[], main_skill="Spark"))
    assert "Note: corrupted: can it still be instilled? not modelled." in text
    assert "Gloves: G, Sectioned Bracers can also be instilled; not ranked separately — the same list applies." in text


def test_an4_extra_instill_slots():
    # Strugglescream: four slots, two anoints -> a slot is free, rows on top of the build as is
    with _witch(items=(STRUGGLE,)) as eng:
        s = eng.call("anoint_candidates")
        value = eng.call("eval", code="recalc() local v = setsValue(build.calcsTab:GetMiscCalculator(), {}, {}, "
                         + FAST + ") recalc() return v")
    assert s["amulet"]["slots"] == 4 and s["free_slot"] and s["replaced"] is None
    assert {x["name"] for x in s["anoints"]} == {"Giantslayer", "Lightning Quick"}
    assert _rel(s["base"], value)
    assert not {"Giantslayer", "Lightning Quick"} & {x["name"] for x in s["rows"]}
    # two slots, both full -> rows replace the lowest-multiple anoint, which is named
    full = TWO_SLOTS + "\n{enchant}Allocates Giantslayer\n{enchant}Allocates Lightning Quick"
    with _witch(items=(full,)) as eng:
        f = eng.call("anoint_candidates")
    with _witch(items=(TWO_SLOTS + "\n{enchant}Allocates Giantslayer",)) as eng:
        one = eng.call("anoint_candidates")
    low = min(f["anoints"], key=lambda x: x["mult"])
    assert f["amulet"]["slots"] == 2 and not f["free_slot"] and f["replaced"] == low["name"] == f["current"]["name"]
    keep = next(x["name"] for x in f["anoints"] if x is not low)
    with _witch(items=(TWO_SLOTS + f"\n{{enchant}}Allocates {keep}",)) as eng:
        kept = eng.call("anoint_candidates")
    assert kept["free_slot"] and _rel(f["base"], kept["base"])
    assert one["free_slot"]


# --- AN5 -------------------------------------------------------------------------------------------------------------

def test_an5_never_listed():
    with _witch(items=(ANOINTED, RAVEN_GLOVES), alloc=True) as eng:
        a = eng.call("anoint_candidates")
        ids = [x["id"] for x in a["rows"]]
        nodes = eng.call("eval", code=NODES, ids=ids)
        socks = eng.call("eval", code=SOCKETS)
        other = eng.call("eval", code=NOT_ANOINTABLE)
        allocated = eng.call("eval", code="local r = {} for id, n in pairs(build.spec.allocNodes) do "
                                          "if n.type == 'Notable' then r[#r + 1] = id end end return r")
    for i, n in nodes.items():
        assert n["type"] == "Notable" and not n["asc"] and n["recipe"] >= 1 and not n["alloc"], n
    shown = set(ids)
    assert len(allocated) >= 8 and not shown & set(allocated)
    assert other["asc"] or other["norecipe"]
    assert not shown & set(other["asc"]) and not shown & set(other["norecipe"])
    names = {x["name"] for x in a["rows"]} | set(a["unmeasured_names"])
    assert socks and all(s["id"] not in shown and s["dn"] not in names for s in socks)
    # granted by an item: the amulet's own anoint and the Raven-Touched gloves' anoint
    assert "Giantslayer" not in names and "Electric Amplification" not in names


# --- AN6 / AN7 / AN9 / AN12: text, JSON, HTML -------------------------------------------------------------------------

@pytest.fixture(scope="module")
def anointed(tmp_path_factory):
    d = tmp_path_factory.mktemp("anoint")
    b = _build_file(d / "anointed.xml", [ANOINTED], alloc=True)
    jobs = {"text": ["checkup", b, "--no-spirit"], "json": ["--json", "checkup", b, "--no-spirit"],
            "top3": ["checkup", b, "--no-spirit", "--anoint-top", "3"], "cmd": ["anoint", b],
            "cmd8": ["anoint", b, "--top", "8"], "cmdjson": ["--json", "anoint", b],
            "cmdjson2": ["anoint", b, "--json", "--top", "8"]}
    with concurrent.futures.ThreadPoolExecutor(len(jobs)) as pool:
        futs = {k: pool.submit(_cli, ROOT, *argv) for k, argv in jobs.items()}
        out = {k: f.result() for k, f in futs.items()}
    out["json"] = json.loads(out["json"])
    out["cmdjson"] = json.loads(out["cmdjson"])
    out["cmdjson2"] = json.loads(out["cmdjson2"])
    return b, out


def _section(text, head="### Anoint (amulet)"):
    return re.search(rf"\n{re.escape(head)}\n(.*?)(?=\n### |\Z)", text, re.S).group(1)


def _rows(sec):
    return [x for x in sec.splitlines() if x.startswith("| ") and not x.startswith("| best for")]


def test_an6_checkup_section_after_next_passives(anointed):
    from pob_agent import cli
    _, out = anointed
    text, r = out["text"], out["json"]
    heads = re.findall(r"^### (.+)$", text, re.M)
    assert heads[heads.index("Next passives (notables within 7 points)") + 1] == "Anoint (amulet)"
    sec = _section(text)
    a = r["anoint"]
    cur = a["current"]
    assert sec.splitlines()[0] == (f"Amulet: T, Crimson Amulet; current anoint: Giantslayer {cli.fx(cur['mult'])} "
                                   f"({cli._anoint_recipe(cur)}; level {cur['level']}); every row replaces it.")
    rows = _rows(sec)
    assert len(rows) == len(a["rows"])
    main = [x for x in a["rows"] if "main skill" in x["best_for"]]
    assert len(main) == 8 and [x["mult"] for x in main] == sorted((x["mult"] for x in main), reverse=True)
    assert sum("life + ES" in x["best_for"] for x in a["rows"]) <= 3
    assert sum("resistances" in x["best_for"] for x in a["rows"]) <= 3
    first = a["rows"][0]
    assert rows[0].startswith(f"| main skill | {first['name']} | {cli.fx(first['mult'])} |")
    assert len([x for x in _rows(_section(out["top3"])) if x.startswith("| main skill")]) == 3
    # JSON: the key is appended; only the shown rows, with the counts and the unmeasured names
    assert list(r)[-1] == "anoint"
    assert {"rows", "candidates", "unmeasured", "unmeasured_names", "current", "amulet"} <= set(a)
    assert a["candidates"] > 800 and a["unmeasured"] == len(a["unmeasured_names"]) > 0


def test_an7_anoint_command(anointed):
    _, out = anointed
    cmd = out["cmd"]
    assert cmd.startswith("\n### Anoint (amulet)\n")
    assert len([x for x in _rows(_section(cmd)) if x.startswith("| main skill")]) == 15
    # --top 8 prints the check-up's section
    assert _section(out["cmd8"]).rstrip() == _section(out["text"]).rstrip()
    assert out["cmdjson2"] == out["json"]["anoint"]
    assert len([x for x in out["cmdjson"]["rows"] if "main skill" in x["best_for"]]) == 15


def test_an9_notes(anointed):
    from pob_agent import cli
    _, out = anointed
    sec = _section(out["text"])
    for n in cli.ANOINT_NOTES:
        assert f"- {n}" in sec
    joined = " ".join(cli.ANOINT_NOTES)
    for phrase in ("measured alone", "not additive", "prices are not looked up", "no network", "PoB's data",
                   "corrupted or unique amulet can be instilled is not modelled", "drop level, not a price",
                   "Potent emotions are marked", "parses only in part", "measured only for what PoB parses",
                   "Conditional notables follow the export's configuration"):
        assert phrase in joined, phrase
    assert not VERDICT_WORDS.search(sec)


def test_an12_unmeasured_are_counted_not_ranked(anointed):
    _, out = anointed
    a = out["json"]["anoint"]
    assert "Tribal Fury" in a["unmeasured_names"]
    assert "Tribal Fury" not in {x["name"] for x in a["rows"]}
    line = next(x for x in _section(out["text"]).splitlines() if "PoB cannot calculate" in x)
    assert line == f"{a['unmeasured']} notables PoB cannot calculate (not ranked): " + ", ".join(a["unmeasured_names"]) + "."
    with _witch() as eng:
        full = eng.call("anoint_candidates")
    assert "Tribal Fury" in full["unmeasured_names"]
    # a name in both lists is two nodes: the row is the one whose name PoB resolves to the other (Puppet Master chance)
    both = [x for x in full["rows"] if x["name"] in set(full["unmeasured_names"])]
    assert all(x.get("name_unresolved") for x in both)


def _visible(fragment):
    return html.unescape(re.sub(r"\s+", " ", re.sub(r"<[^>]+>", " ", fragment)))


def test_an6_html_section_is_zh(anointed):
    from pob_agent import cli, report_html
    from test_guide import CJK, _render
    from test_html import _gv1
    _, out = anointed
    r = out["json"]
    page = report_html.render(r, None)
    assert _gv1(page, r) > 0
    sec = re.search(r'<section class="sec" id="anoint">.*?</section>', page, re.S).group(0)
    assert '<a href="#anoint">' in page
    rest = re.sub(r'<span class="name"[^>]*>(?:<span[^>]*>[^<]*</span> ?)+</span>', " ", sec)
    rest = re.sub(r'<span lang="en">[^<]*</span>|<code>[^<]*</code>', " ", rest)
    rest = _visible(rest)
    assert not re.search(r"[A-Za-z]{2,} [A-Za-z]{2,}", rest), rest
    assert CJK.search(rest)
    names = report_html.load_names()["passives"]
    for x in r["anoint"]["rows"]:
        zh = names.get(x["name"])
        want = (f'<span class="zh" lang="zh-Hant">{html.escape(zh)}</span> ' if zh else "") + \
            f'<span class="en" lang="en">{html.escape(x["name"])}</span>'
        assert want in sec, x["name"]
    assert any(names.get(x["name"]) for x in r["anoint"]["rows"])
    for e in r["anoint"]["rows"][0]["recipe"]:
        assert f'<span lang="en">{e["name"]}</span>' in sec
    # the same numbers as the text section
    text = _render(cli.render_anoint, r["anoint"])
    assert set(re.findall(r"\d+\.\d+", _visible(sec))) <= set(re.findall(r"\d+\.\d+", text))
    assert set(re.findall(r"x\d\.\d\d", _visible(sec).replace("×", "x"))) == set(re.findall(r"x\d\.\d\d", text))


# --- AN8 -------------------------------------------------------------------------------------------------------------

def test_an8_no_served_number_moves(tmp_path):
    ref = json.loads(REFERENCE.read_text(encoding="utf-8"))
    assert ref["commit"] == "cf4774a"            # re-recorded on PoB 1.0 data (was aeb4240, before the feature)
    now = reference_outputs(tmp_path)
    assert set(ref["outputs"]) == set(now)
    for k in ref["outputs"]:
        assert "### Anoint" not in ref["outputs"][k] and '"anoint"' not in ref["outputs"][k]
        assert _without_anoint(k, now[k]) == ref["outputs"][k], k
    for name in ("sunder", "anointed", "no_amulet", "per_notable"):
        assert "\n### Anoint (amulet)\n" in now[f"checkup:{name}:text"]
        assert json.loads(now[f"checkup:{name}:json"])["anoint"]["rows"]
    assert json.loads(now["checkup:per_notable:json"])["anoint"]["mode"] == "enchant"
    assert json.loads(now["checkup:no_amulet:json"])["anoint"]["needs_amulet"]


# --- AN11 / AN13 -----------------------------------------------------------------------------------------------------

def test_an11_skill_md_and_readme():
    skill = (ROOT / "harness" / "SKILL.md").read_text(encoding="utf-8")
    assert "pob-agent anoint <build>" in skill and "### Anoint (amulet)" in skill
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    assert sum("anoint <build>" in x for x in readme.splitlines()) == 1


def test_an13_runtime_on_sunder():
    with Engine() as eng:
        main = _sunder(eng)
        t0 = time.monotonic()
        a = eng.call("anoint_candidates", group=main["index"])
        secs = time.monotonic() - t0
    assert a["rows"] and secs <= 15, secs


if __name__ == "__main__":
    # python3 tests/test_anoint.py --record OUT.json: the AN8 reference of the tree this file sits in
    import tempfile
    if sys.argv[1:2] != ["--record"] or len(sys.argv) != 3:
        raise SystemExit("usage: test_anoint.py --record OUT.json")
    with tempfile.TemporaryDirectory() as d:
        commit = subprocess.run(["git", "rev-parse", "--short=7", "HEAD"], cwd=ROOT, capture_output=True,
                                text=True).stdout.strip()
        Path(sys.argv[2]).write_text(json.dumps({"commit": commit, "outputs": reference_outputs(Path(d))},
                                                ensure_ascii=False, indent=1) + "\n", encoding="utf-8")


def test_rows_not_above_the_replaced_anoint_are_marked(anointed):
    """Review nit: when every row replaces the current anoint, a main-skill row that does not beat it says so (text and
    HTML), so a worse notable never reads as a plain recommendation."""
    from pob_agent import cli, report_html
    _, out = anointed
    a = out["json"]["anoint"]
    assert a.get("replaced")
    rows = _rows(_section(out["cmd"]))
    shown = out["cmdjson"]["rows"]
    assert len(rows) == len(shown)
    for line, x in zip(rows, shown):
        below = "main skill" in x["best_for"] and x["beats_current"] is False
        assert (cli.ANOINT_BELOW in line) == below, (line, x["beats_current"])
    if any("main skill" in x["best_for"] and x["beats_current"] is False for x in shown):
        assert "does not beat the anoint it would replace" in out["cmd"]
    # no current anoint: never marked
    free = dict(a, replaced=None)
    assert not any(cli._anoint_below(free, x) for x in a["rows"])
    assert report_html.L["an_below"] and report_html.L["an_below_note"]


def test_marker_shows_on_sunder_below_crushing_verdict():
    """The sunder example replaces Crushing Verdict; its 15-row list reaches notables that do not beat it."""
    from pob_agent import cli
    text = _cli(ROOT, "anoint", str(BUILD))
    marked = [x for x in _rows(_section(text)) if cli.ANOINT_BELOW in x]
    assert marked and "does not beat the anoint it would replace" in text
