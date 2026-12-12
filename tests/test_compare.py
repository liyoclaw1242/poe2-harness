"""`compare`: a copied item against the player's build (gates IC1-IC10 in docs/research/2026-12-03-item-compare.md).

Builds: synthetic Witch builds made here and the sunder example only. Item texts are written here in the game's copy
format (Ctrl+C plain and Ctrl+Alt+C advanced); none is a player's copied item.
"""
import json
import re
import subprocess
import sys
from contextlib import contextmanager
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))

from pob_agent.engine import Engine  # noqa: E402

BUILD = ROOT / "examples" / "builds" / "sunder_gemling_pobbin_cbIdNpC1nKDX.code"
WITCH = ("for cid, c in pairs(build.spec.tree.classes) do if c.name == 'Witch' then build.spec:SelectClass(cid) end end "
         "build.spec:BuildAllDependsAndPaths() build.characterLevel = 90 build.characterLevelAutoMode = false "
         "recalc() return build.characterLevel")
SPARK = ["Spark 20/0  1\n"]

RING1 = "Rarity: RARE\nA\nSapphire Ring\nImplicits: 1\n+20% to Cold Resistance\n+30 to maximum Life"
RING2 = "Rarity: RARE\nB\nRuby Ring\nImplicits: 1\n+20% to Fire Resistance\n+30 to Intelligence"
# IC2: the copied ring, as the game copies it (Ctrl+C)
COPIED = """Item Class: Rings
Rarity: Rare
Gale Band
Iron Ring
--------
Item Level: 80
--------
+40% to Cold Resistance
Adds 1 to 40 Lightning Damage to Spells"""
# IC3: one ring, plain (Ctrl+C) and advanced (Ctrl+Alt+C), with a ranged implicit and a line PoB does not know
PLAIN = """Item Class: Rings
Rarity: Rare
Grim Loop
Sapphire Ring
--------
Requires: Level 40
--------
Item Level: 80
--------
+20% to Cold Resistance (implicit)
--------
+80 to maximum Life
+35% to Fire Resistance
+40 to Intelligence
Murmurs of a forgotten tide
--------
Corrupted"""
ADVANCED = """Item Class: Rings
Rarity: Rare
Grim Loop
Sapphire Ring
--------
Requires: Level 40
--------
Item Level: 80
--------
{ Implicit Modifier — Elemental, Cold, Resistance }
+20(20-30)% to Cold Resistance (implicit)
--------
{ Prefix Modifier "Virile" (Tier: 3) — Life }
+80(70-84) to maximum Life
{ Suffix Modifier "of the Furnace" (Tier: 2) — Elemental, Fire, Resistance }
+35(31-35)% to Fire Resistance
{ Suffix Modifier "of the Genius" (Tier: 1) — Attribute }
+40(38-40) to Intelligence
Murmurs of a forgotten tide
--------
Corrupted"""
# IC4: weapons and off-hands
MACE = "Rarity: RARE\nM\nSlim Mace\nImplicits: 0\n+10 to maximum Life"
SHIELD = "Rarity: RARE\nS\nSplintered Tower Shield\nImplicits: 0\n+50 to maximum Life"
GREATCLUB = "Rarity: RARE\nG\nFelled Greatclub\nImplicits: 0\n+20 to maximum Life"
BOW = "Rarity: RARE\nW\nCrude Bow\nImplicits: 0\n+10 to maximum Life"
QUIVER = "Rarity: RARE\nQ\nBroadhead Quiver\nImplicits: 0\n+40 to maximum Life"
COPIED_2H = "Item Class: Two Hand Maces\nRarity: Rare\nT\nFelled Greatclub\n--------\nItem Level: 80\n--------\n+100 to maximum Life"
COPIED_BOW = "Item Class: Bows\nRarity: Rare\nV\nCrude Bow\n--------\nItem Level: 80\n--------\n+60 to maximum Life"
COPIED_FOCUS = "Item Class: Foci\nRarity: Rare\nF\nSacred Focus\n--------\nItem Level: 80\n--------\n+10 to maximum Life"
COPIED_MACE = "Item Class: One Hand Maces\nRarity: Rare\nK\nSlim Mace\n--------\nItem Level: 80\n--------\n+30 to maximum Life"
COPIED_SHIELD = ("Item Class: Shields\nRarity: Rare\nH\nSplintered Tower Shield\n--------\nItem Level: 80\n--------\n"
                 "+30 to maximum Life")
# IC4c: a ring that caps fire, an amulet with +1% maximum fire resistance, a ring without fire resistance
FIRE_RING = "Rarity: RARE\nC\nRuby Ring\nImplicits: 0\n+150% to Fire Resistance"
MAX_FIRE_AMULET = "Rarity: RARE\nX\nCrimson Amulet\nImplicits: 0\n+1% to Maximum Fire Resistance"
PLAIN_RING = "Item Class: Rings\nRarity: Rare\nP\nIron Ring\n--------\nItem Level: 80\n--------\n+30 to maximum Life"
# IC4d: a ring with the Intelligence Spark needs
INT_RING = "Rarity: RARE\nI\nIron Ring\nImplicits: 0\n+200 to Intelligence"
# IC5
ZH = "物品種類: 戒指\n稀有度: 稀有\n冷酷 指環\n藍玉戒指\n--------\n+80 最大生命"

STATE = ("local it = build.itemsTab local eq = {} for n, s in pairs(it.slots) do local i = s.selItemId and it.items[s.selItemId] "
         "if i then eq[n] = i:BuildRaw() end end return { main = build.mainSocketGroup, eq = eq }")
# PoB's own value of a swap: the item equipped in the slot (off-hand cleared when asked), full recalc, the check-up's
# value (setsValue) on a fresh misc calculator; the same before; the build restored
POB_SWAP = (
    "local it = build.itemsTab build.mainSocketGroup = req.group recalc() "
    "local function val() return setsValue(build.calcsTab.calcs.getMiscCalculator(build), {}, {}) end "
    "local base = val() local out = {} "
    "for _, slot in ipairs(req.slots) do "
    "  local old = it.slots[slot].selItemId local off = it.slots['Weapon 2'].selItemId "
    "  local copy = new('Item'):Item(req.raw) it:AddItem(copy, true) it.slots[slot]:SetSelItemId(copy.id) "
    "  if req.clearOff then it.slots['Weapon 2']:SetSelItemId(0) end recalc() "
    "  local o = build.calcsTab.mainOutput "
    "  out[slot] = { ratio = val() / base, cold = o.ColdResist, life = o.Life, ehp = o.TotalEHP, "
    "    intReq = o['IntRequirementsOnWeapon 2'] or false, int = o.Int } "
    "  it.slots[slot]:SetSelItemId(old) it.slots['Weapon 2']:SetSelItemId(off) it:DeleteItem(copy) recalc() "
    "end return out")
VERDICT_WORDS = re.compile(r"\b(better|worse|upgrade|recommended|should)\b", re.I)


@contextmanager
def _witch(items=(RING1, RING2), groups=SPARK):
    """A synthetic level-90 Witch: one socket group per pasted text, then the items (each equipped in the first free
    slot PoB gives it)."""
    eng = Engine()
    eng.start()
    try:
        eng.call("new")
        assert eng.call("eval", code=WITCH) == 90
        for g in groups:
            eng.call("paste_skill", text=g, main=False)
        for raw in items:
            eng.call("add_item", raw=raw)
        eng.call("set_main", group=1)
        yield eng
    finally:
        eng.close()


def _equipped(eng):
    return eng.call("eval", code=STATE)["eq"]


def _rel(a, b, tol=1e-9):
    return abs(a - b) <= tol * max(1.0, abs(a), abs(b))


def _row(res, slot):
    return next(x for x in res["slots"] if x["slot"] == slot)


def _cli(*argv, stdin=None):
    out = subprocess.run([sys.executable, "-m", "pob_agent.cli", *argv], cwd=ROOT / "harness", input=stdin,
                         capture_output=True, text=True, timeout=1800)
    assert out.returncode == 0, out.stderr
    return out.stdout


def _write(eng, path):
    path.write_text(eng.call("save", xml=True)["xml"])
    return str(path)


# --- IC1 -------------------------------------------------------------------------------------------------------------

ROW_FIELDS = {"slot", "equipped", "mult", "value_before", "value_after", "full_dps", "ehp", "life", "es", "mana", "str",
              "dex", "int", "spirit", "spirit_unreserved", "movement", "max_hit", "resists", "requirements"}


def test_ic1_rpc_fields_determinism_state_and_slot_errors():
    with _witch(groups=SPARK + ["Contagion 20/0  1\n"]) as eng:
        eng.call("set_main", group=2)                      # the build's selection differs from the group measured
        s0, st0 = eng.call("stats"), eng.call("eval", code=STATE)
        a = eng.call("compare_item", raw=COPIED, group=1)
        s1, st1 = eng.call("stats"), eng.call("eval", code=STATE)
        b = eng.call("compare_item", raw=COPIED, group=1)
        # a slot whose calculation raises: reported in that row, the other row measured
        eng.call("eval", code="_G.COMPARE_ORIG = setsValue _G.setsValue = function(c, r, ov, o) "
                              "if ov and ov.repSlotName == 'Ring 2' then error('probe failure') end "
                              "return _G.COMPARE_ORIG(c, r, ov, o) end return true")
        c = eng.call("compare_item", raw=COPIED, group=1)
        eng.call("eval", code="_G.setsValue = _G.COMPARE_ORIG return true")
    assert a == b
    assert s0 == s1 and st0 == st1 and st0["main"] == 2 and len(st0["eq"]) == 2
    assert {"parsed", "base", "name", "rarity", "unparsed_lines", "slots", "skipped"} <= set(a)
    assert a["parsed"] is True and a["base"] == "Iron Ring" and a["name"] == "Gale Band, Iron Ring"
    assert a["rarity"] == "RARE" and a["unparsed_lines"] == [] and a["level"] == 90
    for x in a["slots"]:
        assert ROW_FIELDS <= set(x) and "error" not in x
        assert [m["type"] for m in x["max_hit"]] == ["Physical", "Fire", "Cold", "Lightning", "Chaos"]
        assert [r["type"] for r in x["resists"]] == ["Fire", "Cold", "Lightning", "Chaos"]
        assert set(x["requirements"]) == {"own", "unmet"}
    assert "probe failure" in _row(c, "Ring 2")["error"]
    assert "error" not in _row(c, "Ring 1") and _row(c, "Ring 1")["mult"] == _row(a, "Ring 1")["mult"]


# --- IC2 -------------------------------------------------------------------------------------------------------------

def test_ic2_ring_rows_equal_pobs_own_swap():
    with _witch() as eng:
        assert {k: v.split("\n")[1] for k, v in _equipped(eng).items()} == {"Ring 1": "A", "Ring 2": "B"}
        res = eng.call("compare_item", raw=COPIED, group=1)
        ref = eng.call("eval", code=POB_SWAP, raw=COPIED, group=1, slots=["Ring 1", "Ring 2"])
    assert res["level"] == 90
    assert [x["slot"] for x in res["slots"]] == ["Ring 1", "Ring 2"]           # no Ring 3
    assert res["skipped"] == []
    r1, r2 = _row(res, "Ring 1"), _row(res, "Ring 2")
    assert r1["equipped"] == "A, Sapphire Ring" and r2["equipped"] == "B, Ruby Ring"
    cold = {x["slot"]: next(r for r in x["resists"] if r["type"] == "Cold")["after"] for x in res["slots"]}
    assert cold["Ring 1"] != cold["Ring 2"]
    for slot in ("Ring 1", "Ring 2"):
        x = _row(res, slot)
        assert cold[slot] == ref[slot]["cold"]
        assert x["mult"] != 1 and _rel(x["mult"], ref[slot]["ratio"])
        assert x["life"]["after"] == ref[slot]["life"] and _rel(x["ehp"]["after"], ref[slot]["ehp"])


# --- IC3 -------------------------------------------------------------------------------------------------------------

def test_ic3_plain_and_advanced_copies_give_identical_rows():
    with _witch() as eng:
        a = eng.call("compare_item", raw=PLAIN, group=1)
        b = eng.call("compare_item", raw=ADVANCED, group=1)
    assert a["parsed"] and b["parsed"] and len(a["slots"]) == 2
    assert a["slots"] == b["slots"]
    assert a["unparsed_lines"] == b["unparsed_lines"] == ["Murmurs of a forgotten tide"]
    assert (a["base"], a["name"], a["rarity"]) == (b["base"], b["name"], b["rarity"])
    # the ranged implicit counts its rolled value (20), not the range
    r = next(x for x in _row(a, "Ring 1")["resists"] if x["type"] == "Cold")
    assert r["after"] - r["before"] == 0                     # Ring 1's own +20% cold replaced by the copied +20%


# --- IC4 -------------------------------------------------------------------------------------------------------------

def test_ic4a_two_hander_drops_the_off_hand_bow_keeps_the_quiver():
    with _witch(items=(MACE, SHIELD)) as eng:
        res = eng.call("compare_item", raw=COPIED_2H, group=1)
        ref = eng.call("eval", code=POB_SWAP, raw=COPIED_2H, group=1, slots=["Weapon 1"], clearOff=True)
    x = _row(res, "Weapon 1")
    assert x["offhand"] == {"slot": "Weapon 2", "name": "S, Splintered Tower Shield", "note": "not counted (two-handed)"}
    assert x["life"]["after"] == ref["Weapon 1"]["life"] and _rel(x["ehp"]["after"], ref["Weapon 1"]["ehp"])
    with _witch(items=(BOW, QUIVER)) as eng:
        assert {k: v.split("\n")[1] for k, v in _equipped(eng).items()} == {"Weapon 1": "W", "Weapon 2": "Q"}
        res = eng.call("compare_item", raw=COPIED_BOW, group=1)
        ref = eng.call("eval", code=POB_SWAP, raw=COPIED_BOW, group=1, slots=["Weapon 1"])
    x = _row(res, "Weapon 1")
    assert "offhand" not in x
    assert x["life"]["after"] == ref["Weapon 1"]["life"] and _rel(x["ehp"]["after"], ref["Weapon 1"]["ehp"])


def test_ic4b_focus_int_requirement_unmet():
    with _witch(items=(MACE, SHIELD)) as eng:
        res = eng.call("compare_item", raw=COPIED_FOCUS, group=1)
        ref = eng.call("eval", code=POB_SWAP, raw=COPIED_FOCUS, group=1, slots=["Weapon 2"])
    assert [x["slot"] for x in res["slots"]] == ["Weapon 2"]
    own = {r["attr"]: r for r in _row(res, "Weapon 2")["requirements"]["own"]}
    assert ref["Weapon 2"]["intReq"] > ref["Weapon 2"]["int"]
    assert own["Int"] == {"attr": "Int", "req": ref["Weapon 2"]["intReq"], "have": ref["Weapon 2"]["int"], "met": False}


def test_ic4c_resistance_below_max_uses_the_builds_own_maximum(tmp_path):
    with _witch(items=(RING1, FIRE_RING)) as eng:
        res = eng.call("compare_item", raw=PLAIN_RING, group=1)
        path = _write(eng, tmp_path / "fire.xml")
    fire = {x["slot"]: next(r for r in x["resists"] if r["type"] == "Fire") for x in res["slots"]}
    assert fire["Ring 2"]["missing_before"] == 0 and fire["Ring 2"]["missing_after"] > 0
    assert fire["Ring 2"]["below_max"] is True and fire["Ring 2"]["max_after"] == 75
    assert fire["Ring 1"]["below_max"] is False
    text = _cli("compare", path, stdin=PLAIN_RING)
    ring2 = next(line for line in text.splitlines() if line.startswith("| Ring 2 |"))
    assert "now below max 75%" in ring2
    with _witch(items=(RING1, FIRE_RING, MAX_FIRE_AMULET)) as eng:
        res = eng.call("compare_item", raw=PLAIN_RING, group=1)
    f2 = next(r for r in _row(res, "Ring 2")["resists"] if r["type"] == "Fire")
    assert f2["max_before"] == 76 and f2["before"] == 76
    assert f2["below_max"] is True and f2["max_after"] == 76


def test_ic4d_gem_requirement_that_becomes_unmet():
    with _witch(items=(RING1, INT_RING)) as eng:
        res = eng.call("compare_item", raw=PLAIN_RING, group=1)
    unmet = _row(res, "Ring 2")["requirements"]["unmet"]
    assert len(unmet) == 1
    u = unmet[0]
    assert u["kind"] == "gem" and u["name"] == "Spark" and u["attr"] == "Int" and u["req"] > u["have"]
    assert _row(res, "Ring 2")["int"]["delta"] == -200
    assert _row(res, "Ring 1")["requirements"]["unmet"] == []
    # without the Intelligence ring Spark is already unmet: a swap does not report it as new
    with _witch(items=(RING1, PLAIN_RING)) as eng:
        res = eng.call("compare_item", raw=PLAIN_RING, group=1)
    assert all(x["requirements"]["unmet"] == [] for x in res["slots"])


def test_ic4e_other_weapon_set_and_no_valid_slot():
    with _witch(items=(MACE, SHIELD)) as eng:
        res = eng.call("compare_item", raw=COPIED_MACE, group=1)
    assert res["slots"] and not any("Swap" in x["slot"] for x in res["slots"])
    assert {"slot": "Weapon 1 Swap", "reason": "other weapon set"} in res["skipped"]
    with _witch(items=(GREATCLUB,)) as eng:
        res = eng.call("compare_item", raw=COPIED_SHIELD, group=1)
    assert res["slots"] == []
    assert res["skipped"][0] == {"slot": "Weapon 2", "reason": "no valid slot with the current main hand"}


# --- IC5 -------------------------------------------------------------------------------------------------------------

COUNT_CALCS = ("local c = build.calcsTab.calcs _G.COMPARE_MISC = c.getMiscCalculator _G.MISC_CALLS = 0 "
               "c.getMiscCalculator = function(...) _G.MISC_CALLS = _G.MISC_CALLS + 1 return _G.COMPARE_MISC(...) end "
               "return true")


def test_ic5_unreadable_text(tmp_path):
    with _witch() as eng:
        eng.call("eval", code=COUNT_CALCS)
        out = {k: eng.call("compare_item", raw=raw, group=1)
               for k, raw in (("zh", ZH), ("empty", ""), ("junk", "hello world"))}
        calls = eng.call("eval", code="return _G.MISC_CALLS")
        # positive control: a readable item in the same counted window does reach the calculator
        eng.call("compare_item", raw=COPIED, group=1)
        control = eng.call("eval", code="local n = _G.MISC_CALLS build.calcsTab.calcs.getMiscCalculator = _G.COMPARE_MISC return n")
        path = _write(eng, tmp_path / "w.xml")
    assert calls == 0                                        # base-less text never reaches the calculator
    assert control > 0
    for r in out.values():
        assert r["parsed"] is False and r["slots"] == [] and r["base"] is None
        assert "type" in r and r["type"] is None             # the same shape as a parsed item's result
    zh = _cli("compare", path, stdin=ZH)
    assert zh.strip().splitlines() == ["PoB could not read this item.", "Only the English client's copy text is supported."]
    for raw in ("", "hello world"):
        assert _cli("compare", path, stdin=raw).strip().splitlines() == ["PoB could not read this item."]
    data = json.loads(_cli("--json", "compare", path, stdin=ZH))
    assert data["slots"] == [] and data["messages"][0] == "PoB could not read this item."


# --- IC6 / IC8 -------------------------------------------------------------------------------------------------------

def test_ic6_ic8_cli_table_json_and_notes(tmp_path):
    with _witch() as eng:
        path = _write(eng, tmp_path / "w.xml")
    item = tmp_path / "ring.txt"
    item.write_text(COPIED, encoding="utf-8")
    text = _cli("compare", path, str(item))
    assert text == _cli("compare", path, "-", stdin=COPIED) == _cli("compare", path, stdin=COPIED)
    head = "| slot | equipped | main skill | Full DPS | EHP | life | ES | mana | resistances | attributes | requirements |"
    assert head in text
    rows = [line for line in text.splitlines() if line.startswith("| Ring ")]
    assert [r.split(" | ")[0] for r in rows[:2]] == ["| Ring 1", "| Ring 2"]
    assert "| A, Sapphire Ring | x" in rows[0] and "| B, Ruby Ring | x" in rows[1]
    assert "cold " in rows[0]
    assert not VERDICT_WORDS.search(text)
    assert "not compared yet" not in text
    for note in ("Values are PoB's calculations on the build as exported", "The main skill is the check-up's",
                 "Conditional modifiers follow the export's configuration", "Only the English client's copy text is read",
                 "A flask or charm is measured as PoB's item tooltip measures it",
                 "A jewel is measured in every allocated passive-tree socket",
                 "PoB counts an item's stats even when its requirements are unmet",
                 "Full DPS counts only the skills marked for Full DPS in the export",
                 "A main skill granted by the replaced item reads 0"):
        assert note in text
    data = json.loads(_cli("--json", "compare", path, str(item)))
    with _witch() as eng:
        rpc = eng.call("compare_item", raw=COPIED, group=1)
    assert data["main_skill"] == "Spark" and data["messages"] == []
    assert {k: v for k, v in data.items() if k not in ("main_skill", "messages")} == rpc


def test_compare_on_sunder_ring():
    ring = PLAIN.replace("Murmurs of a forgotten tide\n", "")
    data = json.loads(_cli("--json", "compare", str(BUILD), stdin=ring))
    assert [x["slot"] for x in data["slots"]] == ["Ring 1", "Ring 2"] and data["main_skill"] == "Sunder"
    assert all("error" not in x and x["mult"] is not None for x in data["slots"])


# --- IC10 ------------------------------------------------------------------------------------------------------------

def test_ic10_skill_md_and_readme():
    assert "pob-agent compare <build> [ITEM_FILE|-]" in (ROOT / "harness" / "SKILL.md").read_text()
    assert "compare <build>" in (ROOT / "README.md").read_text()


# --- follow-up to the code review ------------------------------------------------------------------------------------

FOCUS = "Rarity: RARE\nF\nSacred Focus\nImplicits: 0\n+10 to maximum Life"
INT60_RING = "Rarity: RARE\nI\nIron Ring\nImplicits: 0\n+60 to Intelligence"
IGNORE_RING = "Rarity: RARE\nZ\nIron Ring\nImplicits: 0\nIgnore Attribute Requirements"
STR_RING = "Rarity: RARE\nS\nIron Ring\nImplicits: 0\n+200 to Strength"
HIGHEST_AMULET = ("Rarity: RARE\nH\nCrimson Amulet\nImplicits: 0\n"
                  "Attribute Requirements of Gems can be satisified by your highest Attribute")
COPIED_IGNORE_FOCUS = COPIED_FOCUS + "\nIgnore Attribute Requirements"
RESTORE = ("recalc() local o = build.calcsTab.mainOutput return { main = build.mainSocketGroup, life = o.Life, "
           "int = o.Int }")


def test_gem_unmet_behind_a_higher_item_requirement():
    # the focus needs more Intelligence than Spark 10, so PoB's ReqInt names the focus, not the gem
    with _witch(items=(MACE, FOCUS, RING1, INT60_RING), groups=["Spark 10/0  1\n"]) as eng:
        st = eng.call("eval", code="recalc() local o = build.calcsTab.mainOutput local g = "
                                   "build.skillsTab.socketGroupList[1].gemList[1] return { int = o.Int, reqInt = o.ReqInt, "
                                   "gem = g.reqInt, focus = o['IntRequirementsOnWeapon 2'] }")
        res = eng.call("compare_item", raw=PLAIN_RING, group=1)
    assert st["focus"] > st["int"] >= st["gem"] and st["reqInt"] == st["focus"]
    gems = [u for u in _row(res, "Ring 2")["requirements"]["unmet"] if u["kind"] == "gem"]
    assert gems == [{"kind": "gem", "name": "Spark", "attr": "Int", "req": st["gem"], "have": st["int"] - 60}]
    assert _row(res, "Ring 1")["requirements"]["unmet"] == []


def test_ignore_attribute_requirements_read_after_the_swap():
    # the copied item itself ignores requirements: its own Int requirement is met
    with _witch(items=(MACE, SHIELD)) as eng:
        res = eng.call("compare_item", raw=COPIED_IGNORE_FOCUS, group=1)
    own = {r["attr"]: r for r in _row(res, "Weapon 2")["requirements"]["own"]}
    assert own["Int"]["met"] is True and own["Int"]["req"] > own["Int"]["have"]
    # the replaced ring carried the ignore: the mace (Str), the focus (Int) and Spark become unmet once it is gone
    with _witch(items=(MACE, FOCUS, RING1, IGNORE_RING)) as eng:
        res = eng.call("compare_item", raw=PLAIN_RING, group=1)
    unmet = _row(res, "Ring 2")["requirements"]["unmet"]
    assert {(u["kind"], u["name"], u["attr"]) for u in unmet} == {
        ("item", "M, Slim Mace", "Str"), ("item", "F, Sacred Focus", "Int"), ("gem", "Spark", "Int")}
    assert _row(res, "Ring 1")["requirements"]["unmet"] == []


def test_gem_requirements_satisfied_by_highest_attribute():
    with _witch(items=(RING1, STR_RING, HIGHEST_AMULET)) as eng:
        res = eng.call("compare_item", raw=PLAIN_RING, group=1)
    unmet = _row(res, "Ring 2")["requirements"]["unmet"]
    assert [(u["kind"], u["name"], u["attr"]) for u in unmet] == [("gem", "Spark", "Int")]
    assert _row(res, "Ring 1")["requirements"]["unmet"] == []


def test_state_restored_when_the_measurement_raises():
    with _witch(groups=SPARK + ["Contagion 20/0  1\n"]) as eng:
        eng.call("set_main", group=2)
        before = eng.call("eval", code=RESTORE)
        eng.call("eval", code="local it = build.itemsTab _G.COMPARE_VALID = it.IsItemValidForSlot "
                              "it.IsItemValidForSlot = function() error('probe failure') end return true")
        try:
            eng.call("compare_item", raw=COPIED, group=1)
            raised = None
        except Exception as exc:            # the RPC error reaches the caller
            raised = str(exc)
        eng.call("eval", code="build.itemsTab.IsItemValidForSlot = _G.COMPARE_VALID return true")
        after = eng.call("eval", code=RESTORE)
    assert raised and "probe failure" in raised
    assert before == after and after["main"] == 2


def _row_with(**over):
    row = {"slot": "Ring 1", "equipped": None, "mult": None, "full_dps": {"ratio": None},
           "ehp": {"delta": None}, "life": {"delta": float("inf")}, "es": {"delta": float("nan")}, "mana": {"delta": None},
           "str": {"delta": None}, "dex": {"delta": float("inf")}, "int": {"delta": 3},
           "spirit": {"delta": None}, "spirit_unreserved": {"after": None}, "movement": {"delta": None},
           "max_hit": [{"type": "Chaos", "before": None, "after": float("inf"), "delta": None,
                        "immune_before": False, "immune_after": False}],
           "resists": [], "requirements": {"own": [{"attr": "Int", "req": None, "have": None, "met": False}], "unmet": []}}
    row.update(over)
    return {"parsed": True, "name": "Gale Band, Iron Ring", "base": "Iron Ring", "unparsed_lines": [], "skipped": [],
            "slots": [row], "main_skill": "Spark", "messages": []}


def test_text_render_survives_null_and_infinite_values(capsys):
    from pob_agent import cli
    cli.render_compare(_row_with())
    out = capsys.readouterr().out
    assert "| Ring 1 | empty | — | n/a | — | — | — | — |" in out and "Int +3" in out


def test_resistance_printed_only_when_something_changes(capsys):
    from pob_agent import cli
    same = {"type": "Fire", "before": 75, "after": 75, "overcap_before": 20, "overcap_after": 20, "missing_before": 0,
            "missing_after": 0, "max_before": 75, "max_after": 75, "below_max": False}
    moved = dict(same, type="Cold", overcap_after=30)
    cli.render_compare(_row_with(resists=[same, moved]))
    out = capsys.readouterr().out
    assert "fire " not in out and "cold 75→75% (over cap 20→30)" in out


def test_title_does_not_repeat_the_base_and_bom_file_reads(tmp_path):
    with _witch() as eng:
        path = _write(eng, tmp_path / "w.xml")
    item = tmp_path / "ring.txt"
    item.write_bytes(b"\xef\xbb\xbf" + COPIED.encode("utf-8"))
    text = _cli("compare", path, str(item))
    assert text.splitlines()[0] == "### Compare: Gale Band, Iron Ring"
    assert text == _cli("compare", path, stdin=COPIED)


def test_disabled_gem_in_an_enabled_group_has_no_requirement():
    """Review fix: PoB counts only enabled gems (CalcSetup's requirementsTableGems); a gem switched off inside an enabled
    group never becomes "unmet"."""
    groups = ["Spark 20/0  1\n", "Contagion 20/0  1\n"]
    with _witch(items=(RING1, INT_RING), groups=groups) as eng:
        res = eng.call("compare_item", raw=PLAIN_RING, group=1)
        on = {u["name"] for u in _row(res, "Ring 2")["requirements"]["unmet"] if u["kind"] == "gem"}
        eng.call("eval", code="build.skillsTab.socketGroupList[2].gemList[1].enabled = false recalc() return true")
        res = eng.call("compare_item", raw=PLAIN_RING, group=1)
        off = {u["name"] for u in _row(res, "Ring 2")["requirements"]["unmet"] if u["kind"] == "gem"}
    assert "Contagion" in on and "Contagion" not in off and "Spark" in off


# --- phase 3b: flasks, charms and jewels (docs/research/2026-12-04-appraiser-compare-phase3b.md, J1-J7, edits 1-13) --

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_engine_reference import CHARM, FLASK, JEWEL  # noqa: E402

SUNDER_GROUP = 6                                         # the check-up's main group on sunder (Sunder)
SUNDER_SOCKETS = ["Jewel 7960", "Jewel 26196", "Jewel 54127"]
# edit 11: the exact keys of a toggle row (a charm row adds charms_empty) and of a jewel row
TOGGLE_KEYS = (ROW_FIELDS - {"equipped"}) | {"kind", "action", "equipped_items", "already_active"}
JEWEL_KEYS = ROW_FIELDS | {"socket"}

# written in the game's copy format (Ctrl+C): a unique jewel limited to 3, one limited to 1, two radius jewels
UNIQUE_JEWEL = """Item Class: Jewels
Rarity: Unique
Grand Spectrum
Ruby
--------
Limited to: 3
--------
Item Level: 80
--------
2% increased Maximum Life per socketed Grand Spectrum"""
LIMITED_JEWEL = """Item Class: Jewels
Rarity: Unique
The Adorned
Diamond
--------
Limited to: 1
--------
Item Level: 80
--------
120% increased Effect of Jewel Socket Passive Skills containing Corrupted Magic Jewels"""
RADIUS_A = """Item Class: Jewels
Rarity: Rare
Grim Halo
Time-Lost Ruby
--------
Radius: Medium
--------
Item Level: 80
--------
Small Passive Skills in Radius also grant 3% increased Armour
Notable Passive Skills in Radius also grant 3% increased Area of Effect"""
RADIUS_B = """Item Class: Jewels
Rarity: Rare
Pale Halo
Time-Lost Ruby
--------
Radius: Large
--------
Item Level: 80
--------
Small Passive Skills in Radius also grant 2% increased Armour
Notable Passive Skills in Radius also grant 7% increased Magnitude of Ailments you inflict"""
# PoB's own item format, equipped in the tests: a jewel for a socket, a helmet and a mace with two jewel sockets
HELD_JEWEL = "Rarity: RARE\nHeld Gleam\nEmerald\nImplicits: 0\n+15 to maximum Life"
HELMET_JJ = "Rarity: RARE\nDread Visage\nRusted Greathelm\nSockets: J J\nImplicits: 0\n+30 to maximum Life"
MACE_JJ = "Rarity: RARE\nSwap Maul\nSlim Mace\nSockets: J J\nImplicits: 0\n+10 to maximum Life"

# a level-90 Witch with the Lich ascendancy and three tree sockets allocated: 7960, the Lich's Crystalline Phylactery
# (17788, which refuses unique and radius jewels, ItemsTab.lua:2654-2659) and 61419
LICH = ("for cid, c in pairs(build.spec.tree.classes) do if c.name == 'Witch' then build.spec:SelectClass(cid) "
        "for aid, a in pairs(c.classes) do if a.name == 'Lich' then build.spec:SelectAscendClass(aid) end end end end "
        "for _, id in ipairs({ 7960, 61419, 17788 }) do build.spec:AllocNode(build.spec.nodes[id]) end "
        "build.spec:BuildAllDependsAndPaths() build.characterLevel = 90 build.characterLevelAutoMode = false recalc() "
        "local out = {} for id in pairs(build.itemsTab.sockets) do if build.spec.allocNodes[id] then out[#out + 1] = id end end "
        "table.sort(out) return { sockets = out, asc = build.spec.curAscendClassName }")
EQUIP = ("local it = build.itemsTab local i = new('Item'):Item(req.raw) it:AddItem(i, true) "
         "it.slots[req.slot]:SetSelItemId(i.id) recalc() return i.name")
SOCKET_STATE = ("local it = build.itemsTab local s = {} for id, sl in pairs(it.sockets) do "
                "s[tostring(id)] = { tostring(sl.inactive), tostring(sl.label) } end "
                "return { s = s, list = it.activeSocketList or false, init = it.initSockets, last = tostring(it.lastSlot) }")
# PoB's own tooltip calculator (CalcsTab:GetMiscCalculator, ItemsTab.lua:4381/4416/4436) for each target: a toggle key or
# a slot name; the value (setsValue) on a fresh misc calculator as the check-up measures it; the build restored
POB_TOOLTIP = (
    "local saved = build.mainSocketGroup build.mainSocketGroup = req.group recalc() "
    "local item = new('Item'):Item(req.raw) "
    "local calcFunc, base = build.calcsTab:GetMiscCalculator() "
    "local function pick(o) return { ehp = o.TotalEHP, life = o.Life, es = o.EnergyShield, mana = o.Mana, "
    "  fire = o.FireResist, cold = o.ColdResist, phys = o.PhysicalMaximumHitTaken or false, empty = o.EmptyCharms or false, "
    "  str = o.Str } end "
    "local function value(ov) return setsValue(build.calcsTab.calcs.getMiscCalculator(build), {}, ov, "
    "  { requirementsGems = true, skipEHP = true }) end "
    "local out = { base = pick(base), base_value = value({}), rows = {} } "
    "for _, t in ipairs(req.targets) do "
    "  local ov = (t == 'toggleFlask' or t == 'toggleCharm') and { [t] = item } or { repSlotName = t, repItem = item } "
    "  local r = pick(calcFunc(ov)) r.value = value(ov) out.rows[t] = r end "
    "build.mainSocketGroup = saved recalc() return out")


def _en8(a, b):
    """Edit 8 of the engine doc: integers, zeros and equal values exact, otherwise 1e-9 relative."""
    return a == b or abs(a - b) <= 1e-9 * max(abs(a), abs(b))


def _equals_pob(x, ref, target):
    r, b = ref["rows"][target], ref["base"]
    assert _en8(x["value_before"], ref["base_value"]) and _en8(x["value_after"], r["value"]), target
    assert _en8(x["ehp"]["before"], b["ehp"]) and _en8(x["ehp"]["after"], r["ehp"]), target
    for k, key in (("life", "life"), ("es", "es"), ("mana", "mana"), ("str", "str")):
        assert _en8(x[k]["before"], b[key]) and _en8(x[k]["after"], r[key]), (target, k)
    res = {e["type"]: e for e in x["resists"]}
    assert res["Fire"]["after"] == r["fire"] and res["Cold"]["after"] == r["cold"], target
    phys = next(m for m in x["max_hit"] if m["type"] == "Physical")
    assert (phys["after"] if phys["after"] is not None else False) == r["phys"] or _en8(phys["after"], r["phys"]), target
    if "charms_empty" in x:
        assert x["charms_empty"] == {"before": b["empty"], "after": r["empty"]}, target


def _changes(x):
    """The fields of a row whose before and after differ."""
    out = [k for k in ("ehp", "life", "es", "mana", "str", "dex", "int", "spirit", "movement") if x[k]["delta"] != 0]
    out += ["value"] * (x["value_before"] != x["value_after"]) + ["full_dps"] * (x["full_dps"]["before"] != x["full_dps"]["after"])
    out += ["spirit_unreserved"] * (x["spirit_unreserved"]["before"] != x["spirit_unreserved"]["after"])
    out += [r["type"] for r in x["resists"] if (r["before"], r["overcap_before"], r["missing_before"])
            != (r["after"], r["overcap_after"], r["missing_after"])]
    out += ["max_hit " + m["type"] for m in x["max_hit"] if (m["before"], m["immune_before"]) != (m["after"], m["immune_after"])]
    return out


@contextmanager
def _sunder():
    eng = Engine()
    eng.start()
    try:
        eng.call("load", code=BUILD.read_text(encoding="utf-8").strip())
        eng.call("checkup_prepare")
        yield eng
    finally:
        eng.close()


@contextmanager
def _lich(jewel_in_61419=True, items=()):
    """The Lich build with a Spark group: sockets 7960 and 17788 empty, 61419 holding a jewel; then `items`."""
    eng = Engine()
    eng.start()
    try:
        eng.call("new")
        made = eng.call("eval", code=LICH)
        assert made == {"sockets": [7960, 17788, 61419], "asc": "Lich"}
        eng.call("paste_skill", text=SPARK[0], main=False)
        eng.call("set_main", group=1)
        if jewel_in_61419:
            assert eng.call("eval", code=EQUIP, raw=HELD_JEWEL, slot="Jewel 61419") == "Held Gleam, Emerald"
        for raw in items:
            eng.call("add_item", raw=raw)
        yield eng
    finally:
        eng.close()


def _render(res, capsys):
    from pob_agent import cli
    cli.render_compare({**res, "main_skill": "Sunder", "messages": []})
    return capsys.readouterr().out


def test_j1_flask_toggle_row_equals_pob_and_changes_nothing(capsys):
    with _sunder() as eng:
        st0 = eng.call("eval", code=STATE)
        res = eng.call("compare_item", raw=FLASK, group=SUNDER_GROUP)
        st1 = eng.call("eval", code=STATE)
        ref = eng.call("eval", code=POB_TOOLTIP, raw=FLASK, group=SUNDER_GROUP, targets=["toggleFlask"])
        flasks = eng.call("eval", code="local n = 0 for _ in pairs(build.calcsTab.mainEnv.flasks) do n = n + 1 end "
                                        "local s = build.itemsTab.slots['Flask 1'] return { n = n, active = s.active == true, "
                                        "base = build.itemsTab.items[s.selItemId].baseName }")
    assert st0 == st1
    assert res["parsed"] and res["type"] == "Flask" and res["skipped"] == [] and len(res["slots"]) == 1
    x = res["slots"][0]
    assert set(x) == TOGGLE_KEYS
    assert (x["kind"], x["slot"], x["action"], x["already_active"]) == ("toggle", "Flask 1", "activate", None)
    # the equipped flask has the copied flask's base and other mods: a different item, activated (edit 1)
    assert flasks == {"n": 0, "active": False, "base": "Ultimate Life Flask"}
    assert x["equipped_items"] == [{"slot": "Flask 1", "name": "Effervescent Ultimate Life Flask of the Medic",
                                    "active": False}]
    assert [r["attr"] for r in x["requirements"]["own"]] == ["Level"] and x["requirements"]["unmet"] == []
    _equals_pob(x, ref, "toggleFlask")
    # edit 2: PoB models no effect of this flask on any value the row carries
    assert _changes(x) == [] and x["mult"] == 1 and x["full_dps"]["ratio"] is None
    text = _render(res, capsys)
    assert "| activate this flask (Flask 1) | Flask 1: Effervescent Ultimate Life Flask of the Medic (not active) |" in text
    assert "activate this flask (Flask 1): No change in the values shown." in text
    assert not VERDICT_WORDS.search(text) and "not compared yet" not in text


def test_j1_edit1_the_active_flasks_own_text_activates_with_already_active():
    with _sunder() as eng:
        raw = eng.call("eval", code="local s = build.itemsTab.slots['Flask 1'] s.active = true recalc() "
                                    "return build.itemsTab.items[s.selItemId]:BuildRaw()")
        counted = eng.call("eval", code="local n = 0 for _ in pairs(build.calcsTab.mainEnv.flasks) do n = n + 1 end return n")
        res = eng.call("compare_item", raw=raw, group=SUNDER_GROUP)
        ref = eng.call("eval", code=POB_TOOLTIP, raw=raw, group=SUNDER_GROUP, targets=["toggleFlask"])
    assert counted == 1                                      # the build counts its own flask
    x = res["slots"][0]
    assert set(x) == TOGGLE_KEYS and len(res["slots"]) == 1
    assert (x["action"], x["already_active"]) == ("activate", "Flask 1")
    assert x["equipped_items"] == [{"slot": "Flask 1", "name": "Effervescent Ultimate Life Flask of the Medic",
                                    "active": True}]
    _equals_pob(x, ref, "toggleFlask")


def test_j2_for_utopia_charm_row_equals_pob(capsys):
    with _sunder() as eng:
        res = eng.call("compare_item", raw=CHARM, group=SUNDER_GROUP)
        ref = eng.call("eval", code=POB_TOOLTIP, raw=CHARM, group=SUNDER_GROUP, targets=["toggleCharm"])
    assert res["type"] == "Charm" and res["skipped"] == [] and len(res["slots"]) == 1
    x = res["slots"][0]
    assert set(x) == TOGGLE_KEYS | {"charms_empty"}
    assert (x["kind"], x["slot"], x["action"], x["already_active"]) == ("toggle", "Charm", "activate", None)
    assert x["equipped_items"] == [{"slot": "Charm 1", "name": "Sapphire Charm", "active": False},
                                   {"slot": "Charm 2", "name": "Mistbound Thawing Charm of the Verdant", "active": False}]
    assert x["charms_empty"] == {"before": 2, "after": 1}
    # edit 2: For Utopia changes a shown field (EHP) and the maximum hits
    assert "ehp" in _changes(x) and x["ehp"]["delta"] > 0
    _equals_pob(x, ref, "toggleCharm")
    text = _render(res, capsys)
    assert "| activate this charm | Charm 1: Sapphire Charm (not active); Charm 2:" in text
    assert "No change in the values shown" not in text and "charm slots" not in text


def test_j2_edit3_charm_limit_reached_is_noted(capsys):
    with _sunder() as eng:
        lim = eng.call("eval", code="local it = build.itemsTab it.slots['Charm 1'].active = true "
                                    "it.slots['Charm 2'].active = true recalc() local n = 0 "
                                    "for _ in pairs(build.calcsTab.mainEnv.charms) do n = n + 1 end "
                                    "return { n = n, limit = build.calcsTab.mainOutput.CharmLimit }")
        res = eng.call("compare_item", raw=CHARM, group=SUNDER_GROUP)
        ref = eng.call("eval", code=POB_TOOLTIP, raw=CHARM, group=SUNDER_GROUP, targets=["toggleCharm"])
    assert lim == {"n": 2, "limit": 2}
    x = res["slots"][0]
    assert x["charms_empty"] == {"before": 0, "after": 0}
    assert [e["active"] for e in x["equipped_items"]] == [True, True]
    _equals_pob(x, ref, "toggleCharm")
    text = _render(res, capsys)
    assert ("activate this charm: The build's charm slots are all in use; PoB counts this charm ahead of the "
            "equipped ones.") in text


def test_review1_a_build_without_charm_slots_gets_no_charm_slots_sentence(capsys):
    # the Witch wears no belt: PoB's charm limit is 0, it counts no charm, EmptyCharms is 0 before and after
    with _witch() as eng:
        lim = eng.call("eval", code="return build.calcsTab.mainOutput.CharmLimit or false")
        res = eng.call("compare_item", raw=CHARM, group=1)
        ref = eng.call("eval", code=POB_TOOLTIP, raw=CHARM, group=1, targets=["toggleCharm"])
    assert lim == 0
    x = res["slots"][0]
    assert x["charms_empty"] == {"before": 0, "after": 0} and x["equipped_items"] == []
    _equals_pob(x, ref, "toggleCharm")
    text = _render(res, capsys)
    assert "charm slots" not in text
    assert "activate this charm: No change in the values shown." in text


def test_j3_edits_4_6_jewel_rows_on_sunder_equal_pob_and_leave_the_state(capsys):
    with _sunder() as eng:
        def snapshot():
            return {"state": eng.call("eval", code=STATE), "sockets": eng.call("eval", code=SOCKET_STATE),
                    "groups": eng.call("checkup_groups"), "value": eng.call("checkup_value", group=SUNDER_GROUP),
                    "next": eng.call("checkup_next", group=SUNDER_GROUP),
                    "feel": eng.call("feel_skills", mainGroup=SUNDER_GROUP, sustainGroup=SUNDER_GROUP)}
        before = snapshot()
        res = eng.call("compare_item", raw=JEWEL, group=SUNDER_GROUP)
        after = snapshot()
        ref = eng.call("eval", code=POB_TOOLTIP, raw=JEWEL, group=SUNDER_GROUP, targets=SUNDER_SOCKETS)
        n = eng.call("eval", code="local n, a = 0, 0 for id in pairs(build.itemsTab.sockets) do n = n + 1 "
                                  "if build.spec.allocNodes[id] then a = a + 1 end end return { n, a }")
    assert before == after                                  # edit 4: STATE, sockets, check-up and feel JSON unchanged
    assert before["sockets"]["list"] is False               # headless PoB never ran UpdateSockets before (edit 13)
    # 64 unallocated sockets give no row (PoB 1.0 makes a socket slot per socket of the newest tree, 1_0's 67,
    # ItemsTab.lua:339-349; 0.5 data: 19)
    assert n == [67, 3]
    assert res["type"] == "Jewel" and res["skipped"] == []
    assert [x["slot"] for x in res["slots"]] == SUNDER_SOCKETS
    assert [x["socket"] for x in res["slots"]] == [{"kind": "tree", "index": i} for i in (1, 2, 3)]
    assert [x["equipped"] for x in res["slots"]] == ["Carrion Spark, Ruby", "Brood Ember, Ruby", "Split Personality, Ruby"]
    for x in res["slots"]:
        assert set(x) == JEWEL_KEYS and "offhand" not in x
        _equals_pob(x, ref, x["slot"])
    text = _render(res, capsys)
    assert [line.split(" | ")[0] for line in text.splitlines() if line.startswith("| jewel socket")][:3] == \
        ["| jewel socket 1", "| jewel socket 2", "| jewel socket 3"]


def test_j3_lich_build_numbering_unique_refused_and_no_socket():
    with _lich() as eng:
        rare = eng.call("compare_item", raw=JEWEL, group=1)
        uniq = eng.call("compare_item", raw=UNIQUE_JEWEL, group=1)
        ref = eng.call("eval", code=POB_TOOLTIP, raw=JEWEL, group=1, targets=["Jewel 7960", "Jewel 17788", "Jewel 61419"])
        refu = eng.call("eval", code=POB_TOOLTIP, raw=UNIQUE_JEWEL, group=1, targets=["Jewel 7960", "Jewel 61419"])
        valid = eng.call("eval", code="local i = new('Item'):Item(req.raw) local it = build.itemsTab "
                                      "return { it:IsItemValidForSlot(i, 'Jewel 7960') == true, "
                                      "it:IsItemValidForSlot(i, 'Jewel 17788') == true }", raw=UNIQUE_JEWEL)
    assert [(x["slot"], x["socket"]["index"], x["equipped"]) for x in rare["slots"]] == [
        ("Jewel 7960", 1, None), ("Jewel 17788", 2, None), ("Jewel 61419", 3, "Held Gleam, Emerald")]
    for x in rare["slots"]:
        _equals_pob(x, ref, x["slot"])
    # the Lich's socket refuses a unique; the others keep PoB's numbers (edit 6)
    assert valid == [True, False]
    assert [(x["slot"], x["socket"]) for x in uniq["slots"]] == [
        ("Jewel 7960", {"kind": "tree", "index": 1}), ("Jewel 61419", {"kind": "tree", "index": 3})]
    for x in uniq["slots"]:
        _equals_pob(x, refu, x["slot"])
    # a build with no allocated socket: the skip line, no row
    with _witch() as eng:
        none = eng.call("compare_item", raw=JEWEL, group=1)
    assert none["parsed"] and none["slots"] == [] and none["skipped"] == [{"slot": None, "reason": "no allocated socket"}]


def test_j3_edit7_item_sockets_and_the_other_weapon_sets(capsys):
    with _lich(items=(HELMET_JJ,)) as eng:
        assert eng.call("eval", code=EQUIP, raw=MACE_JJ, slot="Weapon 1 Swap") == "Swap Maul, Slim Mace"
        counts = eng.call("eval", code="local it = build.itemsTab local function c(s) local i = it.items[it.slots[s].selItemId] "
                                       "return i and i.jewelSocketCount or false end return { c('Helmet'), c('Weapon 1 Swap') }")
        res = eng.call("compare_item", raw=JEWEL, group=1)
        targets = ["Helmet Jewel Socket 1", "Helmet Jewel Socket 2"]
        ref = eng.call("eval", code=POB_TOOLTIP, raw=JEWEL, group=1, targets=targets)
        uniq = eng.call("compare_item", raw=UNIQUE_JEWEL, group=1)
    assert counts == [2, 2]
    assert [x["slot"] for x in res["slots"]] == targets + ["Jewel 7960", "Jewel 17788", "Jewel 61419"]
    assert [x["socket"] for x in res["slots"][:2]] == [{"kind": "item", "parent": "Helmet", "index": 1},
                                                     {"kind": "item", "parent": "Helmet", "index": 2}]
    for x in res["slots"][:2]:
        assert set(x) == JEWEL_KEYS and x["equipped"] is None
        _equals_pob(x, ref, x["slot"])
    assert res["skipped"] == [{"slot": "Weapon 1 Swap Jewel Socket 1", "reason": "other weapon set"},
                              {"slot": "Weapon 1 Swap Jewel Socket 2", "reason": "other weapon set"}]
    # a unique jewel goes in no item socket (ItemsTab.lua:2689)
    assert [x["slot"] for x in uniq["slots"]] == ["Jewel 7960", "Jewel 61419"] and uniq["skipped"] == []
    text = _render(res, capsys)
    assert "| Helmet socket 1 | empty |" in text and "| Helmet socket 2 | empty |" in text


def test_j3_edit8_a_limited_unique_compares_only_with_its_own_socket():
    with _lich() as eng:
        assert eng.call("eval", code=EQUIP, raw=LIMITED_JEWEL, slot="Jewel 7960") == "The Adorned, Diamond"
        res = eng.call("compare_item", raw=LIMITED_JEWEL, group=1)
        ref = eng.call("eval", code=POB_TOOLTIP, raw=LIMITED_JEWEL, group=1, targets=["Jewel 7960"])
        other = eng.call("compare_item", raw=UNIQUE_JEWEL, group=1)
    assert [x["slot"] for x in res["slots"]] == ["Jewel 7960"]          # 61419 takes it too, but no more fit
    assert res["slots"][0]["equipped"] == "The Adorned, Diamond"
    _equals_pob(res["slots"][0], ref, "Jewel 7960")
    assert [x["slot"] for x in other["slots"]] == ["Jewel 7960", "Jewel 61419"]   # control: another unique


def _radius_runs():
    with _sunder() as eng:
        a = eng.call("compare_item", raw=RADIUS_A, group=SUNDER_GROUP)
        b = eng.call("compare_item", raw=RADIUS_B, group=SUNDER_GROUP)
        a2 = eng.call("compare_item", raw=RADIUS_A, group=SUNDER_GROUP)
        ref = eng.call("eval", code=POB_TOOLTIP, raw=RADIUS_A, group=SUNDER_GROUP, targets=SUNDER_SOCKETS)
        radius = eng.call("eval", code="local i = new('Item'):Item(req.raw) return { i.jewelRadiusIndex or false, "
                                       "i.base.subType or false }", raw=RADIUS_A)
    return a, b, a2, ref, radius


def test_j3_edit9_radius_jewel_equals_pob_and_repeats_after_another():
    a, b, a2, ref, radius = _radius_runs()
    assert radius[0] and radius[1] == "Radius"
    assert a["unparsed_lines"] == [] and [x["slot"] for x in a["slots"]] == SUNDER_SOCKETS
    assert a == a2
    for x in a["slots"]:
        _equals_pob(x, ref, x["slot"])


@pytest.mark.xfail(strict=True, reason="PoB 1.0 data sets PassiveTreeJewelDistanceMultiplier to 0.84 (0.5: 1.2; "
                   "Data/Misc.lua:38) and applies it to every tree version (Modules/Data.lua:670-671), so on sunder's 0_5 "
                   "tree the radii reach 0.7x as far: no small passive is left in these jewels' radius (both rows equal "
                   "PoB's own tooltip); turns red if PoB scales a 0_5 tree by its own constant again")
def test_j3_edit9_radius_jewel_reaches_small_passives_on_sunder():
    a, b, _, _, _ = _radius_runs()
    assert a["slots"] != b["slots"]
    assert any("ehp" in _changes(x) for x in a["slots"])


def test_j4_cli_shows_the_flask_charm_and_jewel_rows(tmp_path):
    texts = {k: _cli("compare", str(BUILD), stdin=raw) for k, raw in (("flask", FLASK), ("charm", CHARM), ("jewel", JEWEL))}
    assert "| activate this flask (Flask 1) |" in texts["flask"]
    assert "No change in the values shown." in texts["flask"]
    assert "| activate this charm |" in texts["charm"]
    assert [line.split(" | ")[0] for line in texts["jewel"].splitlines() if line.startswith("| jewel socket")] == \
        ["| jewel socket 1", "| jewel socket 2", "| jewel socket 3"] * 2
    for t in texts.values():
        assert not VERDICT_WORDS.search(t) and "not compared" not in t.lower()
    data = json.loads(_cli("--json", "compare", str(BUILD), stdin=JEWEL))
    assert data["main_skill"] == "Sunder" and [x["socket"]["index"] for x in data["slots"]] == [1, 2, 3]
    with _witch() as eng:
        path = _write(eng, tmp_path / "w.xml")
    assert "Not compared: no allocated socket." in _cli("compare", path, stdin=JEWEL)


# code review item 2 (amendment to edit 11): a one-handed mace with two jewel sockets in Weapon 1
MACE_W1_JJ = "Rarity: RARE\nSocket Maul\nSlim Mace\nSockets: J J\nImplicits: 0\n+10 to maximum Life"


def test_review2_a_jewel_in_a_weapon_1_socket_names_the_off_hand_pob_drops(capsys):
    with _lich(items=(MACE_W1_JJ, SHIELD)) as eng:
        eq = {k: v.split("\n")[1] for k, v in _equipped(eng).items() if k.startswith("Weapon")}
        res = eng.call("compare_item", raw=JEWEL, group=1)
        targets = ["Weapon 1 Jewel Socket 1", "Weapon 1 Jewel Socket 2"]
        ref = eng.call("eval", code=POB_TOOLTIP, raw=JEWEL, group=1, targets=targets)
    assert eq == {"Weapon 1": "Socket Maul", "Weapon 2": "S"}
    rows = {x["slot"]: x for x in res["slots"]}
    off = {"slot": "Weapon 2", "name": "S, Splintered Tower Shield",
           "note": "not counted (PoB treats a jewel in this socket like a two-handed item)"}
    for t in targets:
        assert set(rows[t]) == JEWEL_KEYS | {"offhand"} and rows[t]["offhand"] == off
        _equals_pob(rows[t], ref, t)
        # PoB drops the shield (+50 life): the row loses life; without a shield the same jewel loses none
        assert rows[t]["life"]["delta"] < 0
    for t in ("Jewel 7960", "Jewel 17788", "Jewel 61419"):
        assert set(rows[t]) == JEWEL_KEYS
    text = _render(res, capsys)
    assert "| Weapon 1 socket 1 | empty; Weapon 2: S, Splintered Tower Shield not counted (PoB treats a jewel" in text
    # an empty Weapon 2: no off-hand
    with _lich(items=(MACE_W1_JJ,)) as eng:
        res = eng.call("compare_item", raw=JEWEL, group=1)
    w1 = [x for x in res["slots"] if x["slot"].startswith("Weapon 1")]
    assert len(w1) == 2 and all(set(x) == JEWEL_KEYS and x["life"]["delta"] >= 0 for x in w1)
