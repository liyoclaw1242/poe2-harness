"""PoB-PoE2 1.0 data, round 1 of docs/research/2026-12-12-pob-1-0-migration.md: one test (at least) per code fix
(plan items 2-8), each red on the harness before the fix against 1.0 data, and the synthetic 1_0-tree fixture
(examples/builds/synthetic_witch_1_0.xml, made by tests/fixture_1_0.py): known numbers, id-keyed bases, sprite icons,
the anoint refusal and byte-identical `checkup --html`. Builds: that fixture and in-engine synthetic builds only."""
import concurrent.futures
import json
import re
import subprocess
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from pob_agent import checkup, sources  # noqa: E402
from pob_agent.engine import Engine, EngineError  # noqa: E402

FIXTURE = ROOT / "examples" / "builds" / "synthetic_witch_1_0.xml"
WITCH = ("for cid, c in pairs(build.spec.tree.classes) do if c.name == 'Witch' then build.spec:SelectClass(cid) end end "
         "build.spec:BuildAllDependsAndPaths() recalc() return true")


def _cli(*argv, timeout=1800):
    out = subprocess.run([sys.executable, "-m", "pob_agent.cli", *argv], cwd=ROOT / "harness", capture_output=True,
                         text=True, timeout=timeout)
    assert out.returncode == 0, out.stderr
    return out.stdout


def _load(eng, build=FIXTURE):
    return eng.call("load", **sources.resolve(str(build)))


# --- the 1_0 fixture: known numbers --------------------------------------------------------------------------------

def test_fixture_is_on_the_1_0_tree_with_known_numbers():
    with Engine() as eng:
        info = _load(eng)
    assert (info["treeVersion"], info["latestTreeVersion"], info["className"], info["level"]) == ("1_0", "1_0", "Witch", 60)
    assert info["mainSkill"] == {"name": "Fireball", "supports": ["Controlled Destruction", "Fire Attunement"]}
    # recorded on 76a451c47 when the fixture was made
    assert info["stats"]["TotalDPS"] == pytest.approx(133.95, rel=0.02)
    assert info["stats"]["TotalEHP"] == pytest.approx(1044.08, rel=0.02)
    assert info["stats"]["Life"] == 1071


# --- item 2: bases by display name ---------------------------------------------------------------------------------

def test_items_and_base_lists_use_display_names_once():
    with Engine() as eng:
        _load(eng)
        items = eng.call("items")["items"]
        boots = eng.call("checkup_gear_bases", slot="Boots")
        studded = eng.call("eval", code="local b = data.getItemBase('Studded Boots') return { id = b.id, n = "
                                        "#data.itemBasesByName['Studded Boots'] }")
    assert all(not i["base"].startswith("Metadata/") for i in items)
    assert {i["slot"]: i["base"] for i in items}["Weapon 1"] == "Attuned Wand"
    names = [c["base"] for c in boots["candidates"]]
    assert names and names == sorted(set(names)) and not any(n.startswith("Metadata/") for n in names)
    # a name two ids share (PoB 1.0) is listed once, as the base getItemBase picks for it
    assert studded["n"] >= 2 and names.count("Studded Boots") == 1


def test_add_item_with_an_unknown_base_is_a_clear_error():
    with Engine() as eng:
        eng.call("new", level=10)
        with pytest.raises(EngineError, match="item text did not parse"):
            eng.call("add_item", raw="Rarity: RARE\nTest\nNo Such Base At All")
        # the engine still works
        assert eng.call("add_item", raw="Rarity: RARE\nTest\nAttuned Wand")["stats"]


def test_template_weapon_and_offhand_probes_find_bases():
    from pob_agent import scan
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("add_item", raw="Rarity: RARE\nMain\nAttuned Wand")
        off = eng.call("checkup_gear_slot", slot="Weapon 2")
    with Engine() as eng:
        probe = scan.run_scan(eng, tier="mid", skills=["Sunder"])[0]
    assert off == {"empty": True, "blocked": False}
    # an attack is probed with a template weapon of its type (a base picked by display name)
    assert probe["weaponType"] == "One Hand Mace" and probe["baseDPS"] > 0


# --- item 3: weapon sets 1/2/3 ---------------------------------------------------------------------------------------

SET3 = '''
local set = build.itemsTab.activeItemSet
local id = set["Weapon 1"].selItemId
build.itemsTab.slots["Weapon 1"]:SetSelItemId(0)
set.weaponSet = 3
build.itemsTab.slots["Weapon 1 Set 3"]:SetSelItemId(id)
recalc()
return true
'''


def test_trade_query_skips_the_blocked_offhand_of_weapon_set_three(tmp_path, capsys):
    from pob_agent import cli
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("add_item", raw="Rarity: RARE\nMain\nAnvil Maul")
        eng.call("eval", code=SET3)
        assert eng.call("items")["weaponSet"] == 3
        path = tmp_path / "b.xml"
        path.write_text(eng.call("save", xml=True)["xml"])
    cli.main(["--json", "trade-query", str(path), "--league", "Standard", "--top", "3"])
    rows = {r["slot"]: r for r in json.loads(capsys.readouterr().out)}
    assert rows["Weapon 2 Set 3"].get("skipped") and "Weapon 2" not in rows and "Weapon 2 Swap" not in rows


def test_readiness_items_follow_the_active_weapon_set():
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("add_item", raw="Rarity: RARE\nMain\nAnvil Maul")
        eng.call("eval", code=SET3)
        slots = [i["slot"] for i in eng.call("readiness_facts")["items"]]
    assert "Weapon 1 Set 3" in slots and "Weapon 1" not in slots


# --- item 4: no anoint recipes in the 1_0 tree --------------------------------------------------------------------

def test_recipes_0_5_tree_has_them_1_0_has_none():
    from pob_agent.engine import POB_SRC
    t = json.loads((POB_SRC / "TreeData" / "0_5" / "tree.json").read_text(encoding="utf-8"))
    assert sum(1 for n in t["nodes"].values() if isinstance(n, dict) and n.get("recipe")) == 875
    assert "recipe=" not in (POB_SRC / "TreeData" / "1_0" / "tree.lua").read_text(encoding="utf-8")


def test_anoint_refusal_on_a_1_0_build():
    from pob_agent import cli, report_html
    from test_guide import _render
    with Engine() as eng:
        _load(eng)
        raw = eng.call("anoint_candidates", group=1)
    assert raw == {"refused": True, "reason": "no-recipes", "treeVersion": "1_0"}
    a = checkup.anoint_build(str(FIXTURE))
    assert a["refused"] and a["main_skill"] == "Fireball"
    text = _render(cli.render_anoint, a)
    assert text == "\n### Anoint (amulet)\nPoB 1.0 data has no anoint recipes yet; anoint advice is off.\n"
    r = {"level": 60, "gem_max": 14, "support_tier": 5, "groups": [], "main": [], "minions": {}, "next": None,
         "thresholds": {}, "tree": None, "anoint": a}
    page = report_html.render(r, None)
    sec = re.search(r'<section class="sec" id="anoint">.*?</section>', page, re.S).group(0)
    assert "PoB 1.0 資料尚無灌注配方；灌注建議已關閉。" in sec and "<table" not in sec


# --- item 5: the build's tree, sprite icons ------------------------------------------------------------------------

def test_tree_lua_is_read_as_pob_loads_it():
    from pob_agent.engine import POB_SRC
    from pob_agent.icons import load_tree
    t = load_tree(POB_SRC, "1_0")
    old = load_tree(POB_SRC, "0_5")
    assert t and old and "skills.webp" in t["spriteCoords"] and "ddsCoords" in old
    notables = [n for n in t["nodes"].values() if n.get("isNotable")]
    assert len(notables) > 500 and all(n.get("name") for n in notables)
    assert {c["name"] for c in t["classes"]} >= {"Witch", "Sorceress", "Warrior"}


def test_node_icons_follow_the_builds_tree():
    from pob_agent.icons import Icons
    with Engine() as eng:
        _load(eng)
        lua = eng.call("eval", code="local out = {} for id, n in pairs(build.spec.allocNodes) do "
                                    "if n.type == 'Notable' then local c = build.spec.tree.spriteCoords['skills.webp'][n.icon] "
                                    "out[tostring(id)] = { icon = n.icon, dn = n.dn, x = c.x, y = c.y, w = c.w, h = c.h } end end "
                                    "return out")
    assert len(lua) == 6
    ic = Icons(art=True, tree="1_0")
    for i, want in lua.items():
        # a Witch's class option of a node (Raw Power -> Raw Destruction) keeps the option's icon, by name
        assert ic.node_key(int(i), want["dn"]) == want["icon"]
        assert ic.lookup_node(int(i), want["dn"]) == ("TreeData/1_0/skills.webp",
                                                      (want["x"], want["y"], want["w"], want["h"]))
        assert ic.node(int(i), want["dn"])
    css = ic.css()
    assert css.count("data:image/webp;base64,") == 1 and "data:image/png" not in css and ic.error is None


# --- item 6: SkillType names do not depend on `pairs` order --------------------------------------------------------

def _types():
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("eval", code=WITCH)
        eng.call("paste_skill", text="Fireball 12/0  1\n", main=True)
        return eng.call("feel_skills")["groups"][0]["skills"][0]["types"]


def test_feel_type_names_are_the_same_in_every_process():
    # Damage and Hit are one SkillType value in 1.0 (as MeleeSingleTarget and Strike): the first name, sorted
    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        runs = list(pool.map(lambda _: _types(), range(6)))
    assert all(r == runs[0] for r in runs)
    assert "Damage" in runs[0] and "Hit" not in runs[0]


# --- item 7: leech rate ---------------------------------------------------------------------------------------------

def test_survival_reads_the_1_0_leech_rate():
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("eval", code=WITCH)
        eng.call("paste_skill", text="Fireball 12/0  1\n", main=True)
        eng.call("set_config", customMods="20% of Spell Damage Leeched as Life\n+500 to maximum Life")
        sv = checkup.survival_section(eng)
        direct = eng.call("eval", code="recalc() local o = build.calcsTab.mainOutput "
                                       "return { total = o.LifeLeechRateTotal, old = o.LifeLeechRate or false }")
    row = next(x for x in sv["rows"] if x["key"] == "LifeLeechRate")
    assert direct["old"] is False and direct["total"] > 0
    assert row["value"] == direct["total"]
    assert not any(s["pool"] == "Life" for s in sv["statements"])     # leech is recovery: no "returns only by" line


# --- item 8: a group whose gem PoB does not resolve -----------------------------------------------------------------

def _living_bomb(path):
    """Fireball, then a group Living Bomb + Magnified Area I made main. Living Bomb is item-granted in PoB 1.0
    (`fromItem`), so PoB does not resolve it by name (SkillsTab.lua:1266)."""
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("eval", code=WITCH)
        eng.call("paste_skill", text="Fireball 12/0  1\n", main=True)
        eng.call("paste_skill", text="Living Bomb 12/0  1\nMagnified Area I 1/0  1\n", main=True)
        path.write_text(eng.call("save", xml=True)["xml"])
    return str(path)


def test_unresolved_gem_group_is_reported_not_measured(tmp_path):
    b = _living_bomb(tmp_path / "lb.xml")
    with Engine() as eng:
        _load(eng, b)
        eng.call("checkup_prepare")
        groups = eng.call("checkup_groups")
    assert groups["unresolved"] == [{"index": 2, "names": ["Living Bomb"], "supports": ["Magnified Area I"]}]
    assert [g["index"] for g in groups["groups"]] == [1]
    text = _cli("checkup", b, "--no-spirit")
    assert ("Group 2: Living Bomb: gem not found in PoB data; not measured; its supports (Magnified Area I) are not "
            "judged.") in text
    assert "Magnified Area" not in text.replace("its supports (Magnified Area I) are not judged", "")
    r = json.loads(_cli("--json", "checkup", b, "--no-spirit"))
    assert r["unresolved_groups"] == groups["unresolved"]
    assert [g["skill"] for g in r["groups"]] == ["Fireball"]


def test_a_group_whose_skill_resolves_is_not_flagged():
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("eval", code=WITCH)
        eng.call("paste_skill", text="Fireball 12/0  1\nControlled Destruction 1/0  1\n", main=True)
        res = eng.call("checkup_groups")
    assert "unresolved" not in res and [g["skill"] for g in res["groups"]] == ["Fireball"]


# --- determinism: checkup --html twice on the 1_0 fixture ---------------------------------------------------------

def test_checkup_html_on_the_1_0_fixture_is_byte_identical(tmp_path):
    pages = [tmp_path / "a.html", tmp_path / "b.html"]
    with concurrent.futures.ThreadPoolExecutor(2) as pool:
        texts = list(pool.map(lambda p: _cli("checkup", str(FIXTURE), "--html", str(p)), pages))
    assert texts[0] == texts[1]
    a, b = (p.read_bytes() for p in pages)
    assert a == b
    page = a.decode("utf-8")
    assert page.count("data:image/webp;base64,") == 1             # node icons from the one skills.webp sheet
    assert "PoB 1.0 資料尚無灌注配方" in page


# --- code review (round 1) -----------------------------------------------------------------------------------------

@pytest.mark.parametrize("weapon_set", [1, 2, 3])
def test_checkup_groups_keeps_use_second_weapon_set_next_to_weapon_set(weapon_set):
    # the appraiser's compare reads useSecondWeaponSet until round 2: kept, true iff set 2 is active
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("eval", code=WITCH)
        eng.call("paste_skill", text="Fireball 12/0  1\n", main=True)
        eng.call("eval", code="build.itemsTab.activeItemSet.weaponSet = req.set recalc() return true", set=weapon_set)
        res = eng.call("checkup_groups")
    assert res["weaponSet"] == weapon_set and res["useSecondWeaponSet"] is (weapon_set == 2)


# a group holding a skill PoB gives by skillId (item-granted, no gem: grantedEffect only) with its name, as a loaded
# export has it (SkillsTab.lua:350-356)
SKILL_ID_GROUP = """
local g = { label = "", enabled = true, set1 = true, set2 = true, set3 = true, mainActiveSkill = 1,
  mainActiveSkillCalcs = 1, gemList = { { skillId = req.skill, nameSpec = req.name, level = 10, quality = 0,
  enabled = true, enableGlobal1 = true, enableGlobal2 = true, count = 1, statSet = { index = 1 }, statSetCalcs = { index = 1 } } } }
table.insert(build.skillsTab.socketGroupList, g)
build.skillsTab:ProcessSocketGroup(g) recalc()
local gi = g.gemList[1]
return { gem = gi.gemData ~= nil, granted = gi.grantedEffect and gi.grantedEffect.id or false }
"""


def test_a_skill_given_by_skill_id_is_not_reported_unresolved():
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("eval", code=WITCH)
        eng.call("paste_skill", text="Fireball 12/0  1\n", main=True)
        made = eng.call("eval", code=SKILL_ID_GROUP, skill="BloodbarrierPlayer", name="Bloodbarrier")
        res = eng.call("checkup_groups")
    assert made == {"gem": False, "granted": "BloodbarrierPlayer"}
    assert "unresolved" not in res


def test_living_bomb_with_its_game_gem_id_resolves_and_is_measured(tmp_path):
    # the same Living Bomb group as an in-game export stores it (gemId, skillId, variantId): PoB resolves it
    b = _living_bomb(tmp_path / "lb.xml")
    xml = Path(b).read_text(encoding="utf-8")
    xml = xml.replace('level="12" nameSpec="Living Bomb"', 'gemId="Metadata/Items/Gem/SkillGemLivingBombPlayer" '
                      'level="12" nameSpec="Living Bomb" skillId="LivingBombPlayer" variantId="LivingBombPlayer"')
    assert "SkillGemLivingBombPlayer" in xml
    with Engine() as eng:
        eng.call("load", xml=xml)
        eng.call("checkup_prepare")
        res = eng.call("checkup_groups")
    lb = [g for g in res["groups"] if g["skill"] == "Living Bomb"]
    assert "unresolved" not in res and lb and lb[0]["value"] > 0
    assert [s["name"] for s in lb[0]["supports"]] == ["Magnified Area I"]


def test_survival_skills_follow_the_active_weapon_set_three():
    # set 3 active: a group on sets 1 and 2 only is not the build's now; its gems are not among the skills the
    # survival registry is matched against (a Spirit skill would be kept on every set by PoB: forcedBoth)
    with Engine() as eng:
        eng.call("new", level=60)
        eng.call("eval", code=WITCH)
        eng.call("paste_skill", text="Fireball 12/0  1\n", main=True)
        eng.call("paste_skill", text="Spark 10/0  1\n", main=False)
        eng.call("eval", code="local g = build.skillsTab.socketGroupList[2] g.forcedBoth = nil g.set3 = false "
                              "build.itemsTab.activeItemSet.weaponSet = 3 recalc() return true")
        state = eng.call("eval", code="recalc() local g = build.skillsTab.socketGroupList[2] "
                                      "return { build.calcsTab.mainEnv.weaponSet, g.set1, g.set2, g.set3 }")
        off = [x["id"] for x in eng.call("checkup_survival")["skills"]]
        eng.call("eval", code="build.skillsTab.socketGroupList[2].set3 = true recalc() return true")
        on = [x["id"] for x in eng.call("checkup_survival")["skills"]]
    assert state == [3, True, True, False]
    assert "SparkPlayer" not in off and "SparkPlayer" in on and "FireballPlayer" in off


def test_anoint_refusal_names_the_tree_and_pob_1_0_only_for_1_0():
    from pob_agent import cli, report_html
    from test_guide import _render
    old = {"refused": True, "reason": "no-recipes", "treeVersion": "0_4", "main_skill": "Spark"}
    text = _render(cli.render_anoint, old)
    assert "This build's passive tree (0_4) has no anoint recipes in PoB's data; anoint advice is off." in text
    assert "PoB 1.0" not in text
    r = {"level": 60, "gem_max": 14, "support_tier": 5, "groups": [], "main": [], "minions": {}, "next": None,
         "thresholds": {}, "tree": None, "anoint": old}
    page = report_html.render(r, None)
    assert "天賦樹（0_4）在 PoB 資料中沒有灌注配方" in page and "PoB 1.0 資料" not in page
