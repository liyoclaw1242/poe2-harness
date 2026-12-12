"""Appraiser item compare, phase 3a (docs/research/2026-12-04-appraiser-compare-phase3a.md), the harness side.

Edit 1 (N1): `load` refuses a build made with a newer Path of Building (an unknown tree version, or a target version
other than live) with a fixed token, before the loaded build is touched, and reports anything else PoB could not read;
a refused load leaves the engine working, so the next load gives the right facts (P6 a, b, c).
Edits 2 and 3 (P3): `checkup_groups` rows carry PoB's weapon-set label and the result the item set's `weaponSet` (1/2/3
since PoB 1.0, which replaced `useSecondWeaponSet`), on the sunder XML edited here (a Set 2 group, the rest "Both"),
with weapon set 1, 2 (the 0.5 `useSecondWeaponSet="true"`, which PoB still reads) and 3 active.
Local only, as the other harness tests (needs luajit and vendor/PathOfBuilding-PoE2).
"""
import json
import re
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from pob_agent.engine import Engine, EngineError  # noqa: E402
from test_engine_reference import BUILD, REFERENCE, SET2_GROUP, apply_edits, set2_edits, sunder_xml  # noqa: E402

REFUSED_TREE = "build refused: tree_version"
REFUSED_TARGET = "build refused: target_version"
REFUSED_TARGET_OLD = "build refused: target_version_old"


def error_line(e: EngineError) -> str:
    """The first line of the Lua error (the harness client prefixes `load failed: `)."""
    return str(e).removeprefix("load failed: ").splitlines()[0]


def variants() -> dict[str, tuple[str, str]]:
    xml = sunder_xml()
    assert xml.count('targetVersion="0_1"') == 1 and len(re.findall(r'treeVersion="[^"]*"', xml)) == 1
    return {
        # (a) newer: refused with the newer tokens
        "tree_unknown": (re.sub(r'treeVersion="[^"]*"', 'treeVersion="9_9"', xml), REFUSED_TREE),
        "target_0_2": (xml.replace('targetVersion="0_1"', 'targetVersion="0_2"'), REFUSED_TARGET),
        # (b) older or missing target: refused as not newer ("could not read" in the appraiser)
        "target_0_0": (xml.replace('targetVersion="0_1"', 'targetVersion="0_0"'), REFUSED_TARGET_OLD),
        "target_missing": (xml.replace('targetVersion="0_1" ', ""), REFUSED_TARGET_OLD),
        # not a PoB XML at all
        "not_xml": ("this is not a build", "could not read the build"),
    }


def reference_load() -> dict:
    return json.loads(REFERENCE.read_text(encoding="utf-8"))["calls"][0]["result"]


@pytest.mark.parametrize("first", [False, True], ids=["fresh", "after_sunder"])
def test_refused_builds_leave_the_loaded_build_alone(first):
    code = (ROOT / BUILD).read_text(encoding="utf-8").strip()
    want = reference_load()
    with Engine() as eng:
        if first:
            assert eng.call("load", code=code) == want
        for name, (xml, token) in variants().items():
            with pytest.raises(EngineError) as e:
                eng.call("load", xml=xml)
            assert error_line(e.value) == token, name
            # (c) the same engine: the next load gives sunder's reference facts
            assert eng.call("load", code=code) == want, f"after {name}"


def test_load_reports_versions():
    load = reference_load()
    assert (load["treeVersion"], load["targetVersion"]) == ("0_5", "0_1")
    assert (load["latestTreeVersion"], load["liveTargetVersion"]) == ("1_0", "0_1")


def skills_of(eng: Engine) -> list[dict]:
    return eng.call("skills")["groups"]


@pytest.mark.parametrize("weapon_set", [1, 2, 3], ids=["weapon_set_1", "weapon_set_2", "weapon_set_3"])
def test_checkup_groups_weapon_set_label(weapon_set):
    xml = apply_edits(sunder_xml(), set2_edits(sunder_xml()))
    item_set = '<ItemSet title="Default" id="1" useSecondWeaponSet="nil">'
    assert xml.count(item_set) == 1
    if weapon_set == 2:
        xml = xml.replace(item_set, item_set.replace('"nil"', '"true"'))
    elif weapon_set == 3:
        xml = xml.replace(item_set, item_set.replace('useSecondWeaponSet="nil"', 'weaponSet="3"'))
    with Engine() as eng:
        eng.call("load", xml=xml)
        eng.call("checkup_prepare")
        res = eng.call("checkup_groups")
        labels = eng.call("eval", code="local out = {} for i, g in ipairs(build.skillsTab.socketGroupList) do "
                                       "out[i] = build.skillsTab:GetSocketGroupWeaponSetLabel(g) end return out")
        all_groups = skills_of(eng)
    # useSecondWeaponSet stays for the appraiser's compare (round 2 moves it to weaponSet): true iff set 2 is active
    assert res["weaponSet"] == weapon_set and res["useSecondWeaponSet"] is (weapon_set == 2)
    rows = {g["index"]: g for g in res["groups"]}
    # each row's label is PoB's own for that group
    for i, g in rows.items():
        assert g["weaponSet"] == labels[i - 1], i
    # a Set 1 group (the weapon's default attack), the Set 2 group with a value, and "Both" groups
    assert rows[1]["weaponSet"] == "Set 1"
    assert rows[SET2_GROUP]["skill"] == "Spark" and rows[SET2_GROUP]["weaponSet"] == "Set 2"
    assert rows[SET2_GROUP]["value"] > 0
    # a group PoB keeps on both sets (the mace skills become "Set 1": PoB finds them invalid on the empty set 2 once
    # the Set 2 group is measured, SkillsTab.lua:1471-1490)
    # (with three weapon sets PoB calls it "All", SkillsTab.lua:1450)
    assert rows[7]["skill"] == "Seismic Cry" and rows[7]["weaponSet"] == ("All" if weapon_set == 3 else "Both")
    # a group without a value is not listed
    assert all(g["value"] > 0 for g in rows.values())
    assert any(g["index"] not in rows for g in all_groups), "the build has groups without a value"


# --- code review fixes ------------------------------------------------------------------------------------------------

@pytest.mark.parametrize("live,target,token", [
    ("0_9", "0_10", REFUSED_TARGET),        # whole-number minor: 0_10 is newer than 0_9
    ("0_10", "0_9", REFUSED_TARGET_OLD),
    ("0_9", "1_0", REFUSED_TARGET),
    ("1_0", "0_99", REFUSED_TARGET_OLD),
    ("0_9", "nine", REFUSED_TARGET_OLD),
])
def test_target_versions_compare_major_then_minor_as_whole_numbers(live, target, token):
    xml = sunder_xml().replace('targetVersion="0_1"', f'targetVersion="{target}"')
    with Engine() as eng:
        eng.call("eval", code=f'_G.liveTargetVersion = "{live}" return true')
        with pytest.raises(EngineError) as e:
            eng.call("load", xml=xml)
        assert error_line(e.value) == token


def test_a_prompt_left_by_an_earlier_load_does_not_fail_later_loads():
    code = (ROOT / BUILD).read_text(encoding="utf-8").strip()
    want = reference_load()
    with Engine() as eng:
        # a load whose PoB opens an error prompt (as LoadDB's ShowErrMsg does), once
        eng.call("eval", code="local f = _G.loadBuildFromXML; _G.loadBuildFromXML = function(...) f(...); "
                              "launch.promptMsg = 'Error: something PoB could not read'; _G.loadBuildFromXML = f end "
                              "return true")
        with pytest.raises(EngineError) as e:
            eng.call("load", code=code)
        assert error_line(e.value) == "could not read the build"
        # the prompt it opened is dismissed: the next loads in the same process give sunder's facts
        assert eng.call("eval", code="return launch.promptMsg == nil") is True
        assert eng.call("load", code=code) == want
        assert eng.call("load", code=code) == want
