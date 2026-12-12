"""Check-up survival section (M1, M3, M4, M5); registered gates G1-G5 in docs/research/2026-11-30-survival-mechanics.md,
section (g). Synthetic builds: `new`, custom modifier lines, PoB's default enemy, resistance penalty pinned to -60.
Sunder tests go through the check-up; a "direct read" is mainOutput in the state the section reads."""
import contextlib
import io
import json
import re
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from pob_agent import checkup, cli, sources  # noqa: E402
from pob_agent.engine import Engine  # noqa: E402
from test_smoke import BUILD, _checkup_dict  # noqa: E402

ES = "+3000 to maximum Energy Shield\n+400 to maximum Life\n+60% to all Elemental Resistances"
TYPES = ("Physical", "Fire", "Cold", "Lightning", "Chaos")
HIT_KEYS = tuple(t + "MaximumHitTaken" for t in TYPES)
NOT_INTERRUPTED = "Energy Shield Recharge is not interrupted by Damage if Recharge began Recently"
ZEALOT = "Excess Life Recovery from Regeneration is applied to Energy Shield"

# one concrete line (or gem) per registry entry; norm_mod(line) must give the entry
REGISTRY_INSTANCES = {
    NOT_INTERRUPTED: NOT_INTERRUPTED,
    "Energy Shield Recharge starts on use": "Energy Shield Recharge starts on use",
    "Energy Shield Recharge starts when you are Stunned": "Energy Shield Recharge starts when you are Stunned",
    "Energy Shield Recharge starts when you use a Mana Flask": "Energy Shield Recharge starts when you use a Mana Flask",
    "#% chance for Energy Shield Recharge to start when you Kill an Enemy":
        "20% chance for Energy Shield Recharge to start when you Kill an Enemy",
    "#% chance for Energy Shield Recharge to start when you Block":
        "20% chance for Energy Shield Recharge to start when you Block",
    "Energy Shield Recharge starts after spending a total of # Mana, no more than once every # seconds":
        "Energy Shield Recharge starts after spending a total of 2000 Mana, no more than once every 2 seconds",
    "Your Energy Shield Recharge starts when your Minions are Reformed":
        "Your Energy Shield Recharge starts when your Minions are Reformed",
    "Sacrificing Energy Shield does not interrupt Recharge": "Sacrificing Energy Shield does not interrupt Recharge",
    "-# seconds to current Energy Shield Recharge delay per Combo expended when using Skills":
        "-0.2 seconds to current Energy Shield Recharge delay per Combo expended when using Skills",
    "Excess Life Recovery from Leech is applied to Energy Shield":
        "Excess Life Recovery from Leech is applied to Energy Shield",
    "Recover #% of Missing Life before being Hit by an Enemy": "Recover 20% of Missing Life before being Hit by an Enemy",
    "#% increased speed of Recoup Effects": "20% increased speed of Recoup Effects",
    "Recover #% of maximum Energy Shield on Kill": "Recover 4% of maximum Energy Shield on Kill",
    "Leech Life #% less quickly": "Leech Life 67% less quickly",
    "Life Leech can Overflow Maximum Life": "Life Leech can Overflow Maximum Life",
    "Flasks do not recover Life": "Flasks do not recover Life",
    "ConvalescencePlayer": "Convalescence",
    "GhostDancePlayer": "Ghost Dance",
    # PoB 1.0: no gem; the Blood Mage notable Sanguimancy grants it (a group with source "Tree:<id>")
    "LifeRemnantsPlayer": ("Blood Mage", "Sanguimancy"),
    ZEALOT: ZEALOT,
}

DIRECT = ("local o = build.calcsTab.mainOutput local r = {} for _, k in ipairs(req.keys) do local v = o[k] "
          "if v == math.huge then v = 'inf' end r[k] = v end return r")
STATE = """
local cs = build.configTab.configSets[build.configTab.activeConfigSetId]
local inp = {} for k, v in pairs(build.configTab.input) do inp[#inp + 1] = k .. '=' .. tostring(v) end table.sort(inp)
local nodes = {} for id in pairs(build.spec.allocNodes) do nodes[#nodes + 1] = tostring(id) end table.sort(nodes)
local items = {} for name, slot in pairs(build.itemsTab.slots) do items[#items + 1] = name .. '=' .. tostring(slot.selItemId) end
table.sort(items)
local sets = {}
for i, g in ipairs(build.skillsTab.socketGroupList) do
  for j, gi in ipairs(g.gemList) do
    local ge = gi.gemData and gi.gemData.grantedEffect
    sets[#sets + 1] = i .. '.' .. j .. '=' .. tostring(ge and gi.statSet and gi.statSet[ge.id]) .. tostring(g.enabled) .. tostring(gi.enabled)
  end
end
local mods = {} for _, b in ipairs(cs and cs.customModsList or {}) do mods[#mods + 1] = tostring(b.enabled) .. (b.text or '') end
return { inp = table.concat(inp, '|'), nodes = table.concat(nodes, ','), items = table.concat(items, '|'),
  sets = table.concat(sets, '|'), mods = table.concat(mods, '|'), main = build.mainSocketGroup,
  set = build.itemsTab.activeItemSet and build.itemsTab.activeItemSet.useSecondWeaponSet and 2 or 1 }"""


def _es(eng, extra=""):
    eng.call("new", level=1)
    eng.call("set_config", values={"resistancePenalty": -60}, customMods=ES + ("\n" + extra if extra else ""))


def _direct(eng, keys):
    eng.call("eval", code="recalc() return true")
    return eng.call("eval", code=DIRECT, keys=list(keys))


# a Witch ascendancy chosen, and with `req.node` its notable allocated
ASC = ("for cid, c in pairs(build.spec.tree.classes) do if c.name == 'Witch' then build.spec:SelectClass(cid) "
       "for aid, a in pairs(c.classes) do if a.name == req.asc then build.spec:SelectAscendClass(aid) end end end end "
       "build.spec:BuildAllDependsAndPaths() local n if req.node then for _, x in pairs(build.spec.nodes) do "
       "if x.dn == req.node then n = x end end build.spec:AllocNode(n) build.spec:BuildAllDependsAndPaths() end "
       "recalc() return true")


def _sv(extra="", gem=None, asc=None, node=None):
    with Engine() as eng:
        _es(eng, extra)
        if asc:
            eng.call("eval", code=ASC, asc=asc, **({"node": node} if node else {}))
        if gem:
            eng.call("paste_skill", text=f"{gem} 10/0  1\n", main=False)
        return checkup.survival_section(eng)


def _text(sv):
    buf = io.StringIO()
    with contextlib.redirect_stdout(buf):
        cli.render_survival(sv)
    return buf.getvalue()


def _row(sv, key):
    return next((x for x in sv["rows"] if x["key"] == key), None)


def _numbers(sv):
    """Every number of the section (labels and the registry list left out)."""
    d = {k: v for k, v in sv.items() if k not in ("unmodelled", "main_skill")}
    return json.dumps(d, sort_keys=True)


def _sunder_state(eng):
    """The state the check-up's survival call reads: load, checkup_prepare, the main group selected."""
    eng.call("load", **sources.resolve(str(BUILD)))
    eng.call("checkup_prepare")
    groups = sorted(eng.call("checkup_groups")["groups"], key=lambda g: -g["value"])
    eng.call("checkup_value", group=groups[0]["index"])
    return groups[0]["index"]


@pytest.fixture(scope="module")
def sunder():
    """(check-up result, its survival text, direct reads in the same state)."""
    r = checkup.run(str(BUILD), spirit=False, gear_check=False)
    with Engine() as eng:
        _sunder_state(eng)
        d = _direct(eng, HIT_KEYS + tuple(t + "EnemyPen" for t in TYPES) + (
            "LifeRegenRecovery", "EnergyShieldRegenRecovery", "WardRegenRecovery", "LifeRecoup", "LifeFlaskRecovery",
            "EnergyShieldRechargeDelay", "EnergyShieldRecharge", "EnergyShield", "EnergyShieldRecoveryCap",
            "LifeRecoverable", "Ward"))
    buf = io.StringIO()
    with contextlib.redirect_stdout(buf):
        cli.render_checkup(r)
    return r, buf.getvalue(), d


def _section(out):
    assert "### Survival (PoB's numbers)" in out
    return out.split("### Survival (PoB's numbers)", 1)[1].split("\n### ", 1)[0]


# --- G1: hit pool by type -------------------------------------------------------------------------------------------

def test_g1a_sunder_hit_row_sorted_with_lowest_and_ratio(sunder):
    r, out, d = sunder
    sv = r["survival"]
    assert [h["type"] for h in sv["max_hit"]] == ["Physical", "Fire", "Cold", "Lightning", "Chaos"]
    assert {h["type"]: h["value"] for h in sv["max_hit"]} == {t: d[t + "MaximumHitTaken"] for t in TYPES}
    assert (d["PhysicalMaximumHitTaken"], d["FireMaximumHitTaken"], d["ChaosMaximumHitTaken"]) == (4217, 13698, 14162)
    assert sv["lowest"] == ["Physical"] and abs(sv["ratio"] - 4217 / 13698) < 1e-9
    assert ("(`{Type}MaximumHitTaken`, ascending): Physical 4,217; Fire 13,698; Cold 13,698; Lightning 13,698; "
            "Chaos 14,162. Lowest: Physical, 0.31 of the next.") in _section(out)


def test_g1a_ties_all_named_and_no_ratio_without_a_second_value():
    def raw(vals):
        return {"maxHit": [{"type": t, "value": v, "immune": v == "inf"} for t, v in zip(TYPES, vals)],
                "out": {}, "enemy": {}}
    tie = checkup.survival(raw([5000, 3000, 3000, 3000, 6000]))
    assert tie["lowest"] == ["Fire", "Cold", "Lightning"] and abs(tie["ratio"] - 0.6) < 1e-9
    assert [h["type"] for h in tie["max_hit"]] == ["Fire", "Cold", "Lightning", "Physical", "Chaos"]
    assert "Lowest: Fire / Cold / Lightning, 0.60 of the next." in cli.sv_hit_line(tie)
    flat = checkup.survival(raw([3000] * 5))
    assert flat["lowest"] == list(TYPES) and flat["ratio"] is None
    assert cli.sv_hit_line(flat).endswith("Lowest: Physical / Fire / Cold / Lightning / Chaos.")
    one = checkup.survival(raw([3000, "inf", "inf", "inf", "inf"]))
    assert one["lowest"] == ["Physical"] and one["ratio"] is None


def test_sv_num_one_rounding_rule():
    assert [cli.sv_num(v) for v in (95.96, 95.94, 96.0, 1104, 562.5, 3.3, 60.6, 3000)] == \
        ["96", "95.9", "96", "1,104", "562.5", "3.3", "60.6", "3,000"]


def test_g1b_es_build_chaos_is_lowest():
    with Engine() as eng:
        _es(eng)
        sv = checkup.survival_section(eng)
        d = _direct(eng, HIT_KEYS)
    assert sv["lowest"] == ["Chaos"] and sv["max_hit"][0] == {"type": "Chaos", "value": d["ChaosMaximumHitTaken"],
                                                               "immune": False}
    assert d["ChaosMaximumHitTaken"] == 1985
    assert "Lowest: Chaos, 0.57 of the next." in _text(sv)


@pytest.mark.parametrize("ci", ["Maximum Life is 1\nImmune to Chaos Damage and Bleeding", "Chaos Inoculation"])
def test_g1b_chaos_immune_printed_physical_lowest(ci):
    with Engine() as eng:
        _es(eng, ci)
        raw = eng.call("checkup_survival")
        d = _direct(eng, HIT_KEYS)
    chaos = next(h for h in raw["maxHit"] if h["type"] == "Chaos")
    assert d["ChaosMaximumHitTaken"] == "inf" and chaos["immune"] is True and chaos["value"] is None
    sv = checkup.survival(raw)
    assert sv["max_hit"][-1] == {"type": "Chaos", "value": None, "immune": True}
    assert sv["lowest"] == ["Physical"] and sv["max_hit"][0]["value"] == d["PhysicalMaximumHitTaken"] == 3001
    js = json.loads(json.dumps(sv))
    assert js["max_hit"][-1]["immune"] is True and js["max_hit"][-1]["value"] is None
    assert "Chaos immune." in _text(sv)


def test_g1c_enemy_setting_read_from_pob(sunder):
    r, out, d = sunder
    pen = r["survival"]["enemy"]["penetration"]
    assert pen == {t: d[t + "EnemyPen"] for t in TYPES} == {"Physical": 0, "Fire": 3, "Cold": 3, "Lightning": 3, "Chaos": 0}
    assert ("Enemy setting PoB used: Is the enemy a Boss? Guardian/Pinnacle Boss (`enemyIsBoss`); enemy penetration "
            "(`{Type}EnemyPen`) Physical 0%, Fire 3%, Cold 3%, Lightning 3%, Chaos 0%; resistance penalty endgame "
            "-60%. Chance layers (block, evasion, deflection) are not in these numbers.") in _section(out)
    with Engine() as eng:
        _es(eng)
        es = checkup.survival_section(eng)
        eng.call("set_config", values={"enemyIsBoss": "None"})
        none = checkup.survival_section(eng)
        dn = _direct(eng, tuple(t + "EnemyPen" for t in TYPES))
        eng.call("set_config", values={"enemyIsBoss": None})
        unset = checkup.survival_section(eng)
    assert es["enemy"]["penetration"] == {"Physical": 0, "Fire": 3, "Cold": 3, "Lightning": 3, "Chaos": 0}
    assert none["enemy"]["penetration"] == {t: dn[t + "EnemyPen"] for t in TYPES}
    assert none["enemy"]["value"] == "None" and none["enemy"]["default"] is False
    assert unset["enemy"]["value"] == "Pinnacle" and unset["enemy"]["default"] is True
    assert "(`enemyIsBoss`, PoB default)" in cli.sv_enemy_line(unset)


def test_g1c_build_state_unchanged_by_the_rpc():
    with Engine() as eng:
        _sunder_state(eng)
        before = eng.call("eval", code=STATE)
        eng.call("checkup_survival")
        after = eng.call("eval", code=STATE)
        _es(eng, NOT_INTERRUPTED)
        es_before = eng.call("eval", code=STATE)
        eng.call("checkup_survival")
        es_after = eng.call("eval", code=STATE)
    assert before == after and es_before == es_after


BANNED = ("low", "weak", "weakest", "enough", "safe", "unsafe", "squishy", "too", "should", "must", "need", "needs",
          "bad", "good")


def test_g1d_templates_have_no_judging_words(sunder):
    texts = [_section(sunder[1])]
    svs = [sunder[0]["survival"]]
    for extra in ("", NOT_INTERRUPTED, "Life Recharges instead of Energy Shield", "Chaos Inoculation",
                  ZEALOT + "\nEnergy Shield does not Recharge\nRegenerate 3% of maximum Life per second",
                  "30% of Damage is taken from Mana before Life"):
        svs.append(_sv(extra))
    svs.append(_sv(gem="Convalescence"))
    texts += [_text(s) for s in svs[1:]]
    quoted = set()
    for s in svs:
        quoted |= {h["text"] for h in s["unmodelled"]} | {h["name"] for h in s["unmodelled"]}
        quoted |= {s["main_skill"] or "", s["enemy"]["label"] or "", s["enemy"]["value_label"] or ""}
    for t in texts:
        for q in sorted(quoted, key=len, reverse=True):
            if q:
                t = t.replace(q, " ")
        words = set(re.findall(r"[a-z]+", t.lower()))
        assert not words & set(BANNED), words & set(BANNED)
        assert "lowest" in words


# --- G2: recovery inventory -----------------------------------------------------------------------------------------

def test_g2a_sunder_recovery_rows(sunder):
    r, out, d = sunder
    sv = r["survival"]
    keys = [x["key"] for x in sv["rows"]]
    assert keys == ["LifeRegenRecovery", "EnergyShieldRegenRecovery", "WardRegenRecovery", "LifeRecoup",
                    "EnergyShieldRecoup", "LifeOnBlock", "EnergyShieldOnBlock", "LifeLeechRate", "EnergyShieldLeechRate",
                    "LifeOnHitRate", "EnergyShieldOnHitRate", "LifeOnKill", "EnergyShieldOnKill", "LifeFlaskRecovery"]
    v = {x["key"]: x["value"] for x in sv["rows"]}
    assert (v["LifeRegenRecovery"], v["EnergyShieldRegenRecovery"], v["WardRegenRecovery"], v["LifeRecoup"],
            v["LifeFlaskRecovery"]) == (d["LifeRegenRecovery"], d["EnergyShieldRegenRecovery"], d["WardRegenRecovery"],
                                        d["LifeRecoup"], d["LifeFlaskRecovery"]) == (95.9, 0, 3.3, 5, 1104)
    assert all(v[k] == 0 for k in ("LifeLeechRate", "LifeOnHitRate", "LifeOnKill", "EnergyShieldLeechRate",
                                   "EnergyShieldOnHitRate", "EnergyShieldOnKill"))
    sec = _section(out)
    assert "| always on | life regeneration | LifeRegenRecovery | 95.9/s | 3.0% of Life |" in sec
    assert "| always on | Energy Shield regeneration | EnergyShieldRegenRecovery | 0/s | 0.0% of Energy Shield |" in sec
    assert "| always on | Ward regeneration | WardRegenRecovery | 3.3/s | 5.0% of Ward |" in sec
    assert "| on damage taken | life recoup | LifeRecoup | 5% of damage taken, over 8 s | — |" in sec
    assert "| on a button | life flask | LifeFlaskRecovery | 1,104 per use | 34.5% of Life |" in sec
    assert ("| on dealing damage (main skill, configured enemy: Sunder) | life leech | LifeLeechRate | 0/s | "
            "0.0% of Life |") in sec
    assert "ManaRegenRecovery" not in sec and "NetLifeRegen" not in sec


def test_g2a_nil_is_not_zero_and_es_rows_need_es():
    sv = _sv()
    assert _row(sv, "LifeFlaskRecovery")["value"] is None
    assert "| on a button | life flask | LifeFlaskRecovery | no life flask | — |" in _text(sv)
    raw = {"maxHit": [], "enemy": {}, "out": {"Life": 100, "EnergyShield": 0, "LifeRegenRecovery": None}}
    plain = checkup.survival(raw)
    assert not any("EnergyShield" in x["key"] for x in plain["rows"])
    assert "| always on | life regeneration | LifeRegenRecovery | not given by PoB | — |" in _text(plain)
    assert plain["recharge"] is None


def test_g2a_mana_rows_only_with_mana_in_the_pool():
    sv = _sv("30% of Damage is taken from Mana before Life")
    assert _row(sv, "ManaRegenRecovery") is not None and _row(sv, "ManaRecoup") is not None
    assert _row(_sv(), "ManaRegenRecovery") is None


def test_g2b_es_regen_and_recoup_shown_and_pob_ehp_unchanged():
    keys = HIT_KEYS + ("TotalEHP",)
    with Engine() as eng:
        _es(eng)
        base = _direct(eng, keys)
        _es(eng, "Regenerate 2% of maximum Energy Shield per second\n10% of Damage taken Recouped as Energy Shield")
        sv = checkup.survival_section(eng)
        after = _direct(eng, keys)
    assert _row(sv, "EnergyShieldRegenRecovery")["value"] == 60 and _row(sv, "EnergyShieldRecoup")["value"] == 10
    assert after == base
    t = _text(sv)
    assert "| always on | Energy Shield regeneration | EnergyShieldRegenRecovery | 60/s | 2.0% of Energy Shield |" in t
    assert "| on damage taken | Energy Shield recoup | EnergyShieldRecoup | 10% of damage taken, over 8 s | — |" in t


def test_g2c_every_registry_entry_has_a_test_instance():
    entries = {e["match"] for e in checkup.UNMODELLED}
    assert entries == set(REGISTRY_INSTANCES)
    for e in checkup.UNMODELLED:
        if e["kind"] != "skill":
            assert checkup.norm_mod(REGISTRY_INSTANCES[e["match"]]) == e["match"]


@pytest.fixture(scope="module")
def es_numbers():
    return _numbers(_sv())


@pytest.mark.parametrize("entry", list(REGISTRY_INSTANCES))
def test_g2c_registry_entry_changes_no_survival_number(entry, es_numbers):
    kind = next(e["kind"] for e in checkup.UNMODELLED if e["match"] == entry)
    inst = REGISTRY_INSTANCES[entry]
    if isinstance(inst, tuple):     # a skill granted by an ascendancy notable: against the same ascendancy without it
        sv, base = _sv(asc=inst[0], node=inst[1]), _numbers(_sv(asc=inst[0]))
    else:
        sv, base = (_sv(gem=inst) if kind == "skill" else _sv(inst)), es_numbers
    assert _numbers(sv) == base
    assert [h["text"] for h in sv["unmodelled"]] == [entry if kind == "skill" else inst]


def test_g2c_not_interrupted_line_from_config():
    with Engine() as eng:
        _es(eng)
        base = _direct(eng, HIT_KEYS + ("TotalEHP", "EnergyShieldRecharge", "EnergyShieldRechargeDelay"))
        n0 = _numbers(checkup.survival_section(eng))
        _es(eng, NOT_INTERRUPTED)
        sv = checkup.survival_section(eng)
        after = _direct(eng, HIT_KEYS + ("TotalEHP", "EnergyShieldRecharge", "EnergyShieldRechargeDelay"))
    assert after == base and _numbers(sv) == n0
    assert sv["unmodelled"] == [{"kind": "line", "text": NOT_INTERRUPTED, "source": "config", "name": ""}]
    t = _text(sv)
    assert f"\nPresent but not in PoB's numbers:\n- {NOT_INTERRUPTED} — custom modifier (config)\n" in t


def test_g2c_line_on_an_equipped_item_is_listed_with_its_name():
    raw = f"Rarity: RARE\nTest Shell\nHeavy Plate\n+10 to maximum Life\n{NOT_INTERRUPTED}"
    with Engine() as eng:
        _es(eng)
        eng.call("eval", code=f"build.itemsTab:CreateDisplayItemFromRaw({raw!r}) local it = build.itemsTab.displayItem "
                              "build.itemsTab:AddDisplayItem(true) build.itemsTab.slots['Body Armour']:SetSelItemId(it.id) "
                              "build.itemsTab:PopulateSlots() recalc() return true")
        sv = checkup.survival_section(eng)
    assert sv["unmodelled"] == [{"kind": "line", "text": NOT_INTERRUPTED, "source": "item", "name": "Test Shell, Heavy Plate"}]
    assert f"- {NOT_INTERRUPTED} — Test Shell, Heavy Plate" in _text(sv)


def _wand(slot, name, line):
    raw = f"Rarity: RARE\n{name}\nWithered Wand\n+10 to maximum Mana\n{line}"
    return (f"build.itemsTab:CreateDisplayItemFromRaw({raw!r}) local it = build.itemsTab.displayItem "
            f"build.itemsTab:AddDisplayItem(true) build.itemsTab.slots[{slot!r}]:SetSelItemId(it.id) "
            "build.itemsTab:PopulateSlots() return true")


@pytest.mark.parametrize("main_set", [1, 2])
def test_g2c_items_follow_the_weapon_set_pob_computes_with(main_set):
    # PoB takes the weapon set from the main group's Set 1 / Set 2 flags (env.weaponSet), not only from the item set's
    # swap toggle; the scan reads the same set
    with Engine() as eng:
        _es(eng)
        eng.call("eval", code=_wand("Weapon 1", "Set One", NOT_INTERRUPTED))
        eng.call("eval", code=_wand("Weapon 1 Swap", "Set Two", "Leech Life 67% less quickly"))
        eng.call("paste_skill", text="Spark 1/0  1\n", main=True)
        eng.call("eval", code="local g = build.skillsTab.socketGroupList[build.mainSocketGroup] "
                              f"g.set1 = {str(main_set == 1).lower()} g.set2 = {str(main_set == 2).lower()} "
                              "recalc() return true")
        ws = eng.call("eval", code="recalc() return { ws = build.calcsTab.mainEnv.weaponSet }")["ws"]
        sv = checkup.survival_section(eng)
    assert ws == main_set
    want = ([(NOT_INTERRUPTED, "Set One, Withered Wand")] if main_set == 1
            else [("Leech Life 67% less quickly", "Set Two, Withered Wand")])
    assert [(h["text"], h["name"]) for h in sv["unmodelled"]] == want


def test_g2c_convalescence_socketed_is_listed():
    sv = _sv(gem="Convalescence")
    assert sv["unmodelled"] == [{"kind": "skill", "text": "ConvalescencePlayer", "source": "gem", "name": "Convalescence"}]
    assert "- skill Convalescence (`ConvalescencePlayer`) — gem Convalescence" in _text(sv)


def test_g2c_plain_es_build_and_sunder_list_nothing(sunder):
    sv = _sv("Regenerate 2% of maximum Energy Shield per second")
    assert sv["unmodelled"] == [] and "Present but not in PoB's numbers" not in _text(sv)
    assert _sv()["unmodelled"] == []
    assert sunder[0]["survival"]["unmodelled"] == [] and "Present but not in PoB's numbers" not in _section(sunder[1])


def test_g2c_two_runs_are_byte_identical():
    with Engine() as eng:
        _es(eng, NOT_INTERRUPTED + "\nLeech Life 67% less quickly\nLife Leech can Overflow Maximum Life")
        eng.call("paste_skill", text="Convalescence 10/0  1\n", main=False)
        a = checkup.survival_section(eng)
        b = checkup.survival_section(eng)
    assert json.dumps(a) == json.dumps(b) and _text(a) == _text(b)
    assert [h["text"] for h in a["unmodelled"]] == [NOT_INTERRUPTED, "Leech Life 67% less quickly",
                                                   "Life Leech can Overflow Maximum Life", "ConvalescencePlayer"]


def test_g2d_zealots_oath_listed_as_conditional():
    sv = _sv(ZEALOT + "\nEnergy Shield does not Recharge\nRegenerate 3% of maximum Life per second")
    assert _row(sv, "EnergyShieldRegenRecovery")["value"] == 0
    assert sv["recharge"]["on"] is False
    assert sv["unmodelled"] == [{"kind": "conditional", "text": ZEALOT, "source": "config", "name": "",
                                 "condition": "Full Life"}]
    t = _text(sv)
    assert f"- {ZEALOT} — custom modifier (config); PoB applies this only with Full Life ticked" in t
    assert "| only without being hit | Energy Shield recharge | EnergyShieldRecharge | off in PoB | — |" in t


# --- G3: ES recharge timing -----------------------------------------------------------------------------------------

def test_g3a_sunder_recharge_row(sunder):
    r, out, d = sunder
    rc = r["survival"]["recharge"]
    assert rc["on"] and rc["delay"] == d["EnergyShieldRechargeDelay"] and rc["rate"] == d["EnergyShieldRecharge"]
    assert rc["full"] == d["EnergyShieldRechargeDelay"] + d["EnergyShield"] / d["EnergyShieldRecharge"]
    assert ("| only without being hit | Energy Shield recharge | EnergyShieldRechargeDelay, EnergyShieldRecharge | "
            "starts 3.57 s after the last interruption, then 69.1/s; full from empty 11.6 s") in _section(out)


@pytest.mark.parametrize("extra,want", [
    ("", "starts 4.0 s after the last interruption, then 375/s; full from empty 12.0 s"),
    ("20% slower start of Energy Shield Recharge", "starts 5.0 s after the last interruption, then 375/s; full from "
                                                    "empty 13.0 s"),
    ("40% faster start of Energy Shield Recharge\n50% increased Energy Shield Recharge Rate",
     "starts 2.86 s after the last interruption, then 562.5/s; full from empty 8.2 s"),
])
def test_g3b_es_build_recharge_timing(extra, want):
    with Engine() as eng:
        _es(eng, extra)
        sv = checkup.survival_section(eng)
        d = _direct(eng, ("EnergyShieldRechargeDelay", "EnergyShieldRecharge", "EnergyShield"))
    assert sv["recharge"]["delay"] == d["EnergyShieldRechargeDelay"] and sv["recharge"]["rate"] == d["EnergyShieldRecharge"]
    assert want in _text(sv)


def test_g3c_recharge_off_and_eternal_youth():
    off = _sv("Energy Shield does not Recharge")
    assert off["recharge"] == {"on": False, "rate": 0}
    t = _text(off)
    assert "| only without being hit | Energy Shield recharge | EnergyShieldRecharge | off in PoB | — |" in t
    assert "after the last interruption" not in t and "full from empty" not in t
    ey = _sv("Life Recharges instead of Energy Shield")
    assert ey["recharge"] == {"on": False, "rate": None} and ey["life_recharge"] == {"rate": 60.6, "delay": 4}
    t = _text(ey)
    assert "| only without being hit | Energy Shield recharge | EnergyShieldRecharge | off in PoB | — |" in t
    assert ("| only without being hit | life recharge | EnergyShieldRechargeDelay, LifeRecharge | starts 4.0 s after "
            "the last interruption, then 60.6/s") in t


def test_g3d_row_says_pob_does_not_model_interruption(sunder):
    assert "full from empty 11.6 s (PoB does not model what interrupts recharge) |" in _section(sunder[1])


def test_g3e_no_recharge_row_without_es():
    with Engine() as eng:
        eng.call("new", level=1)
        eng.call("set_config", values={"resistancePenalty": -60}, customMods="+400 to maximum Life")
        sv = checkup.survival_section(eng)
        es = _direct(eng, ("EnergyShield",))["EnergyShield"]
    assert es == 0 and sv["recharge"] is None
    t = _text(sv)
    assert "### Survival (PoB's numbers)" in t and "recharge" not in t and "Energy Shield regeneration" not in t


# --- G4: coverage statement -----------------------------------------------------------------------------------------

ES_STATEMENT = ("In PoB's numbers, Energy Shield (3,000, 86% of life + Energy Shield) returns only by recharge: 4.0 s "
                "without interruption, then 375 per second.")
LIFE_STATEMENT = "In PoB's numbers, Life (485, 14% of life + Energy Shield) has no recovery row above 0."


def test_g4a_es_build_statement():
    with Engine() as eng:
        _es(eng)
        sv = checkup.survival_section(eng)
        d = _direct(eng, ("EnergyShieldRecoveryCap", "LifeRecoverable"))
    st = next(s for s in sv["statements"] if s["pool"] == "Energy Shield")
    assert st["amount"] == d["EnergyShieldRecoveryCap"] == 3000
    assert st["share"] == d["EnergyShieldRecoveryCap"] / (d["LifeRecoverable"] + d["EnergyShieldRecoveryCap"])
    assert ES_STATEMENT in _text(sv)


def test_g4b_es_regeneration_removes_the_es_statement():
    sv = _sv("Regenerate 2% of maximum Energy Shield per second")
    t = _text(sv)
    assert "### Survival (PoB's numbers)" in t
    assert "Energy Shield (3,000" not in t and "| EnergyShieldRegenRecovery | 60/s |" in t


def test_g4c_statement_kept_and_followed_by_the_unmodelled_line():
    t = _text(_sv(NOT_INTERRUPTED))
    assert ES_STATEMENT in t
    assert t.index(ES_STATEMENT) < t.index("Present but not in PoB's numbers:") < t.index(f"- {NOT_INTERRUPTED}")


def test_g4d_life_statement_forms():
    with Engine() as eng:
        _es(eng)
        sv = checkup.survival_section(eng)
        life = _direct(eng, ("Life",))["Life"]
    assert LIFE_STATEMENT.replace("485", f"{life:,.0f}") in _text(sv) and ES_STATEMENT in _text(sv)
    ey = _text(_sv("Life Recharges instead of Energy Shield"))
    assert ("In PoB's numbers, Life (485, 14% of life + Energy Shield) returns only by recharge: 4.0 s without "
            "interruption, then 60.6 per second.") in ey
    assert "In PoB's numbers, Energy Shield (3,000, 86% of life + Energy Shield) has no recovery row above 0." in ey
    off = _text(_sv("Energy Shield does not Recharge"))
    assert "In PoB's numbers, Energy Shield (3,000, 86% of life + Energy Shield) has no recovery row above 0." in off
    zo = _text(_sv(ZEALOT + "\nEnergy Shield does not Recharge\nRegenerate 3% of maximum Life per second"))
    assert "Energy Shield (3,000, 86% of life + Energy Shield) has no recovery row above 0." in zo
    assert "In PoB's numbers, Life" not in zo


def test_g4d_sunder_es_statement_and_no_life_statement(sunder):
    r, out, d = sunder
    sec = _section(out)
    assert ("In PoB's numbers, Energy Shield (553, 15% of life + Energy Shield) returns only by recharge: 3.57 s "
            "without interruption, then 69.1 per second.") in sec
    st = r["survival"]["statements"]
    assert [s["pool"] for s in st] == ["Energy Shield"]
    assert st[0]["share"] == d["EnergyShieldRecoveryCap"] / (d["LifeRecoverable"] + d["EnergyShieldRecoveryCap"])
    assert "In PoB's numbers, Life" not in out


def test_g4e_statement_once_and_not_a_do_now_flag(sunder):
    r, out, _ = sunder
    assert out.count("In PoB's numbers, Energy Shield") == 1 and "In PoB's numbers" in _section(out)
    without = {k: v for k, v in r.items() if k != "survival"}
    assert cli._do_now_flags(r) == cli._do_now_flags(without)
    assert not any("In PoB's numbers" in f for f in cli._do_now_flags(r)["flags"])


# --- G5: rendering and no regression --------------------------------------------------------------------------------

def _page(sv):
    from pob_agent import report_html
    from test_html import _icons, _text as page_text
    from test_guide import _guide_fixture
    g = _guide_fixture()
    g["survival"] = sv
    return page_text(report_html.render(g, _icons()))


ENGLISH = ("In PoB's numbers", "returns only by recharge", "has no recovery row above 0", "Present but not in PoB's",
           "not given by PoB", "Chance layers", "does not model", "Lowest:", "of the next", "Largest single hit",
           "Enemy setting PoB used", "always on", "on damage taken", "on a button", "only without being hit",
           "on dealing damage", "life regeneration", "per use", "per block", "per kill", "off in PoB", "no life flask",
           "custom modifier", "full from empty", "after the last interruption", "applies this only")


def test_g5a_html_section_in_zh_with_english_names(sunder):
    page = _page(sunder[0]["survival"])
    assert "生存（PoB 的數值）" in page
    assert "依 PoB 的數值，能量護盾（553，佔生命 + 能量護盾的 15%）只靠充能回來：不被中斷 3.57 秒後，每秒 69.1。" in page
    assert "物理 4,217" in page and "最小：物理，為次小值的 0.31。" in page
    assert "Sunder" in page and "LifeRegenRecovery" in page and "Guardian/Pinnacle Boss" in page
    assert not [e for e in ENGLISH if e in page]
    # game terms: 回復 = regeneration, 恢復 = recovery (poe2db zh-TW pages)
    assert "生命回復 LifeRegenRecovery" in page and "能量護盾回復 EnergyShieldRegenRecovery" in page
    assert "Ward 回復 WardRegenRecovery" in page and "生命藥劑每次恢復 LifeFlaskRecovery" in page
    assert "時機 恢復 PoB 鍵值" in page and "再生" not in page
    zo = _page(_sv(ZEALOT + "\nEnergy Shield does not Recharge\nRegenerate 3% of maximum Life per second"))
    assert ZEALOT in zo and "PoB 只在勾選 Full Life 時套用" in zo and "PoB 中為關閉" in zo
    assert "沒有任何大於 0 的恢復項目" in zo
    conv = _page(_sv(NOT_INTERRUPTED, gem="Convalescence"))
    assert NOT_INTERRUPTED in conv and "技能 恢復期 Convalescence（ConvalescencePlayer）（寶石 恢復期 Convalescence）" in conv
    assert not [e for e in ENGLISH if e in zo + conv]
    ci = _page(_sv("Chaos Inoculation"))
    assert "混沌 免疫" in ci


def test_g5b_text_without_the_section_is_the_old_text(sunder):
    r, out, _ = sunder
    without = {k: v for k, v in r.items() if k != "survival"}
    buf = io.StringIO()
    with contextlib.redirect_stdout(buf):
        cli.render_checkup(without)
    sec = "\n### Survival (PoB's numbers)" + _section(out)
    assert sec in out and out.replace(sec, "", 1) == buf.getvalue()
    d = _checkup_dict(level=64)
    buf2 = io.StringIO()
    with contextlib.redirect_stdout(buf2):
        cli.render_checkup(dict(d, survival=r["survival"]))
    assert "### Survival (PoB's numbers)" in buf2.getvalue()


def test_g5c_state_thresholds_value_unchanged_and_runs_identical():
    with Engine() as eng:
        g = _sunder_state(eng)
        th0 = eng.call("thresholds", label=True)
        v0 = eng.call("checkup_value", group=g)
        s0 = eng.call("eval", code=STATE)
        a = eng.call("checkup_survival")
        b = eng.call("checkup_survival")
        s1 = eng.call("eval", code=STATE)
        th1 = eng.call("thresholds", label=True)
        v1 = eng.call("checkup_value", group=g)
    assert s0 == s1 and th0 == th1 and v0 == v1
    assert json.dumps(a, sort_keys=True) == json.dumps(b, sort_keys=True)
    assert _text(checkup.survival(a)) == _text(checkup.survival(b))
