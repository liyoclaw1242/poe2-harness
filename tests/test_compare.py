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
FLASK = "Item Class: Life Flasks\nRarity: Magic\nUltimate Life Flask\n--------\nItem Level: 80"
JEWEL = "Item Class: Jewels\nRarity: Rare\nJ\nRuby\n--------\nItem Level: 80\n--------\n+10 to maximum Life"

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


def test_ic5_unreadable_text_flask_and_jewel(tmp_path):
    with _witch() as eng:
        eng.call("eval", code=COUNT_CALCS)
        out = {k: eng.call("compare_item", raw=raw, group=1)
               for k, raw in (("zh", ZH), ("empty", ""), ("junk", "hello world"))}
        calls = eng.call("eval", code="local n = _G.MISC_CALLS build.calcsTab.calcs.getMiscCalculator = _G.COMPARE_MISC return n")
        fl = eng.call("compare_item", raw=FLASK, group=1)
        jw = eng.call("compare_item", raw=JEWEL, group=1)
        path = _write(eng, tmp_path / "w.xml")
    assert calls == 0                                        # base-less text never reaches the calculator
    for r in out.values():
        assert r["parsed"] is False and r["slots"] == [] and r["base"] is None
    assert fl["parsed"] and fl["slots"] == [] and fl["skipped"] == [{"slot": "Flasks", "reason": "not compared yet"}]
    assert jw["parsed"] and jw["slots"] == [] and jw["skipped"] == [{"slot": "Jewel sockets", "reason": "not compared yet"}]
    zh = _cli("compare", path, stdin=ZH)
    assert zh.strip().splitlines() == ["PoB could not read this item.", "Only the English client's copy text is supported."]
    for raw in ("", "hello world"):
        assert _cli("compare", path, stdin=raw).strip().splitlines() == ["PoB could not read this item."]
    data = json.loads(_cli("--json", "compare", path, stdin=ZH))
    assert data["slots"] == [] and data["messages"][0] == "PoB could not read this item."
    assert "Not compared: Flasks: not compared yet." in _cli("compare", path, stdin=FLASK)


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
    for note in ("Values are PoB's calculations on the build as exported", "The main skill is the check-up's",
                 "Conditional modifiers follow the export's configuration", "Only the English client's copy text is read",
                 "Flasks, charms and jewels are not compared yet",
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
