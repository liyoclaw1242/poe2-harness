"""Check-up fixes S1-S3 (stat set selection, unmet attribute requirements, usable gem level); gates in
docs/research/2026-11-30-retro-fixes.md."""
import sys

import pytest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from pob_agent import sources  # noqa: E402
from pob_agent.engine import Engine  # noqa: E402
from test_smoke import BUILD, _checkup_dict  # noqa: E402

WITCH = ("for cid, c in pairs(build.spec.tree.classes) do if c.name == 'Witch' then build.spec:SelectClass(cid) end end "
         "build.spec:BuildAllDependsAndPaths() recalc() return true")
SEL = ("local gi = build.skillsTab.socketGroupList[1].gemList[1] local ge = gi.gemData.grantedEffect "
       "return { sel = gi.statSet and gi.statSet[ge.id] or 0 }")


def _page(r, keys=("thresholds", "minions", "level")):
    from pob_agent import report_html
    from test_html import _icons, _text
    from test_guide import _guide_fixture
    g = _guide_fixture()
    g.update({k: r[k] for k in keys if k in r})
    return g, (lambda: _text(report_html.render(g, _icons())))


def _select(eng, i):
    eng.call("eval", code="local g = build.skillsTab.socketGroupList[1] local gi = g.gemList[1] "
                          f"gi.statSet = {{ [gi.gemData.grantedEffect.id] = {i} }} build.skillsTab:ProcessSocketGroup(g) "
                          "recalc() return true")


# --- S1: the stat set selected in PoB --------------------------------------------------------------------------------

def test_value_ignores_the_selected_stat_set_and_keeps_it():
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("eval", code=WITCH)
        eng.call("paste_skill", text="Essence Drain 12/0  1\n", main=True)
        _select(eng, 1)
        v1 = eng.call("checkup_value", group=1)["value"]
        _select(eng, 2)
        v2 = eng.call("checkup_value", group=1)["value"]
        after_value = eng.call("eval", code=SEL)["sel"]
        first_only = eng.call("eval", code="local v = setsValue(build.calcsTab:GetMiscCalculator(), "
                                           "{ firstSetOnly = true }, {}, {}) return { v = v or 0 }")["v"]
        after_first = eng.call("eval", code=SEL)["sel"]
        groups = eng.call("checkup_groups")["groups"]
        after_groups = eng.call("eval", code=SEL)["sel"]
        xml = eng.call("save", xml=True)["xml"]
    assert v1 > 0 and v2 == v1
    assert first_only > 0
    assert after_value == after_first == after_groups == 2
    assert 'grantedEffect="EssenceDrainPlayer"' in xml and 'index="2"' in xml
    assert groups[0]["statSetShown"] == "Damage over Time"


def test_no_stat_set_field_on_set_one_or_when_the_active_gem_is_not_first():
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("eval", code=WITCH)
        eng.call("paste_skill", text="Essence Drain 12/0  1\n", main=True)
        _select(eng, 1)
        on_one = eng.call("checkup_groups")["groups"]
        # a group whose first gem is a support: setsValue does not reach the skill's selection, so nothing is claimed
        eng.call("eval", code="local g = build.skillsTab.socketGroupList[1] local gi = g.gemList[1] "
                              "gi.statSet = { [gi.gemData.grantedEffect.id] = 2 } return true")
        eng.call("paste_skill", text="Swift Affliction I 1/0  1\nEssence Drain 12/0  1\n", main=False)
        eng.call("eval", code="local l = build.skillsTab.socketGroupList local g = l[#l] local gi = g.gemList[2] "
                              "gi.statSet = { [gi.gemData.grantedEffect.id] = 2 } build.skillsTab:ProcessSocketGroup(g) "
                              "recalc() return true")
        both = eng.call("checkup_groups")["groups"]
    assert "statSetShown" not in on_one[0]
    support_first = next(g for g in both if g["index"] == 2)
    assert support_first["skill"] == "Essence Drain" and "statSetShown" not in support_first


def test_sunder_value_and_groups_unchanged_by_the_forced_set():
    with Engine() as eng:
        eng.call("load", **sources.resolve(str(BUILD)))
        groups = eng.call("checkup_groups")["groups"]
        sel = eng.call("eval", code="local o = {} for i, g in ipairs(build.skillsTab.socketGroupList) do "
                                    "local gi = g.gemList[1] local ge = gi and gi.gemData and gi.gemData.grantedEffect "
                                    "if ge and gi.statSet then o[#o + 1] = tostring(gi.statSet[ge.id]) end end "
                                    "return { s = o }")["s"]
    assert all("statSetShown" not in g for g in groups)
    assert all(s in ("1", "nil") for s in sel)


def test_stat_set_flag_text_and_html(capsys):
    from pob_agent import cli
    r = _checkup_dict(level=64)
    r["main"][0]["statSetShown"] = "Damage over Time"
    cli.render_checkup(r)
    out = capsys.readouterr().out
    skill = r["main"][0]["skill"]
    assert (f"- {skill}: PoB shows the stat set 'Damage over Time'; the check-up values the skill from its stat sets "
            "as the leveling ranking does (first set plus the best DoT set), so its numbers differ from PoB's panel; "
            "the gear affix list still follows PoB's selected set.") in out
    r2 = _checkup_dict(level=64)
    cli.render_checkup(r2)
    assert "PoB shows the stat set" not in capsys.readouterr().out
    g, render = _page(r)
    g["main"][0]["statSetShown"] = "Damage over Time"
    page = render()
    assert "PoB 顯示的是「Damage over Time」這組數值" in page and "PoB shows the stat set" not in page


# --- S2: gear whose attribute requirement is not met ----------------------------------------------------------------

def _armour(extra=""):
    raw = "Rarity: RARE\nTest Shell\nHeavy Plate\n" + extra
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("eval", code=WITCH)
        eng.call("paste_skill", text="Essence Drain 12/0  1\n", main=True)
        eng.call("eval", code=f"build.itemsTab:CreateDisplayItemFromRaw({raw!r}) local it = build.itemsTab.displayItem "
                              "build.itemsTab:AddDisplayItem(true) build.itemsTab.slots['Body Armour']:SetSelItemId(it.id) "
                              "build.itemsTab:PopulateSlots() recalc() return true")
        return eng.call("checkup_unmet_requirements")["items"]


def test_unmet_strength_requirement_is_listed():
    items = _armour()
    assert len(items) == 1
    u = items[0]
    assert (u["slot"], u["name"], u["attr"]) == ("Body Armour", "Test Shell, Heavy Plate", "Str")
    assert u["req"] == 94 and u["have"] < 94


def test_met_requirement_and_sunder_list_nothing():
    assert _armour("+100 to Strength\n") == []
    with Engine() as eng:
        eng.call("load", **sources.resolve(str(BUILD)))
        assert eng.call("checkup_unmet_requirements")["items"] == []


@pytest.mark.parametrize("weapon_set,slot", [(2, "Weapon 1 Swap"), (3, "Weapon 1 Set 3")])
def test_unmet_weapon_in_the_active_swap_set_is_named(weapon_set, slot):
    # PoB 1.0 keys a weapon set's requirements by the base slot name; the row names the active set's own slot
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("eval", code=WITCH)
        eng.call("paste_skill", text="Essence Drain 12/0  1\n", main=True)
        eng.call("eval", code="build.itemsTab:CreateDisplayItemFromRaw('Rarity: RARE\\nSwap Bow\\nDualstring Bow') "
                              "local it = build.itemsTab.displayItem build.itemsTab:AddDisplayItem(true) "
                              "build.itemsTab.slots[req.slot]:SetSelItemId(it.id) "
                              "build.itemsTab.activeItemSet.weaponSet = req.set build.itemsTab:PopulateSlots() recalc() "
                              "return true", slot=slot, set=weapon_set)
        items = eng.call("checkup_unmet_requirements", group=1)["items"]
    assert [(u["slot"], u["name"], u["attr"]) for u in items] == [(slot, "Swap Bow, Dualstring Bow", "Dex")]


def test_unmet_flag_text_and_html(capsys):
    from pob_agent import cli
    r = _checkup_dict(level=64)
    r["unmet_requirements"] = [{"slot": "Body Armour", "name": "Test Shell, Heavy Plate", "attr": "Str", "req": 94,
                                "have": 20},
                               {"slot": "Boots", "name": "Skull Dash, Bastion Sabatons", "attr": "Str", "req": 72,
                                "have": 20}]
    cli.render_checkup(r)
    out = capsys.readouterr().out
    assert ("- Gear whose attribute requirement is not met (PoB counts it, the game does not until it is met; 'have' "
            "includes what these items give): Body Armour Test Shell, Heavy Plate needs Str 94, have 20; Boots Skull "
            "Dash, Bastion Sabatons needs Str 72, have 20.") in out
    assert out.count("Gear whose attribute requirement is not met") == 1
    page = _page(r, ("thresholds", "minions", "level", "unmet_requirements"))[1]()
    assert "屬性需求未達成的裝備" in page and "需要力量 94，目前 20" in page and "鞋子" in page
    assert "Gear whose attribute" not in page
    cli.render_checkup(_checkup_dict(level=64))
    assert "attribute requirement" not in capsys.readouterr().out


# --- S3: gem levels the character can use ---------------------------------------------------------------------------

def _gem_levels(char_level, gem_level, max_level):
    with Engine() as eng:
        eng.call("new", level=char_level)
        eng.call("eval", code=WITCH)
        eng.call("paste_skill", text=f"Essence Drain {gem_level}/0  1\n", main=True)
        return eng.call("checkup_gem_levels", group=1, maxLevel=max_level, charLevel=char_level)


def test_gem_rows_stop_at_the_character_level_requirement():
    r = _gem_levels(62, 13, 15)                         # drop cap 15 at 62; PoB: gem 15 needs 64
    assert [x["level"] for x in r["rows"]] == [14] and r["usable"] == 14


def test_gem_above_usable_gives_no_rows_and_the_flag_uses_it(capsys):
    from pob_agent import cli
    r = _gem_levels(62, 15, 15)
    assert r["rows"] == [] and r["usable"] == 14
    d = _checkup_dict(level=62)
    d["gem_max"] = 15
    d["main"][0].update(level=15, levels={"base": 1, "level": 15, "rows": [], "usable": 14})
    d["main"][0].pop("source", None)
    cli.render_checkup(d)
    assert "is gem level 15, above the level-14 cap for this character level" in capsys.readouterr().out
