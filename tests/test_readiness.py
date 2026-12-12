"""`readiness`: a target build's sources by acquisition, and the gates PoB data can state (facts only).
Gates RD1-RD6 in docs/research/2026-11-30-retro-fixes.md."""
import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from pob_agent import readiness, sources  # noqa: E402
from pob_agent.engine import Engine  # noqa: E402
from test_smoke import BUILD  # noqa: E402
from test_guide import _render  # noqa: E402

BANNED = ("Flags", "should", "not reachable", "WEAPON-GATED", "GEAR-FREE", "switch at", "is ready", "not ready",
          "JEWEL-GATED", "BOSS DROPS", "Cumulative strip", "Product of", "orders of magnitude", "not a regular drop",
          "lineage", "cannot", "must")


@pytest.fixture(scope="module")
def sunder():
    return readiness.run(str(BUILD))


def _text(r):
    from pob_agent import cli
    return _render(cli.render_readiness, r)


def test_sunder_every_source_has_one_registered_class(sunder):
    r = json.loads(json.dumps(sunder))                      # what --json carries
    assert r["sources"] and all(x["mult"] >= 1.05 for x in r["sources"])
    assert all(x["class"] in readiness.CLASSES for x in r["sources"])
    assert not any(x["class"].startswith("unique: boss") or x["class"] == "unique: PoB source line" for x in r["sources"])
    assert not any("unconnected" in x["class"] or x["class"] in ("jewel-gated node", "node allowed by a passive")
                   for x in r["sources"])
    assert not any(g["gate"] in ("unconnected node", "unique source") for g in r["gates"])
    rage = next(x for x in r["sources"] if x["name"].startswith("Rage"))
    assert rage["class"] == "condition with no keeper" and "pieces whose text names it:" in rage["note"]
    armour = next(x for x in r["sources"] if "Armour Broken" in x["name"])
    assert armour["class"] == "enemy-state condition" and armour["note"] == "not scanned"


def test_sunder_text_has_no_verdict(sunder):
    text = _text(sunder)
    for word in BANNED:
        assert word not in text, word
    assert "| weapon (non-unique) | 78 | rare; base needs level 78 |" in text and "### Gates PoB data can state" in text


def test_two_runs_are_identical_and_decompose_is_untouched(sunder):
    from pob_agent import decompose
    assert json.dumps(readiness.run(str(BUILD)), sort_keys=True) == json.dumps(sunder, sort_keys=True)
    with Engine() as eng:
        eng.call("load", **sources.resolve(str(BUILD)))
        before = decompose.decompose(eng)
        eng.call("readiness_facts")
        eng.call("readiness_text_scan", keywords=["Rage"])
        after = decompose.decompose(eng)
    assert json.dumps(before, sort_keys=True, default=str) == json.dumps(after, sort_keys=True, default=str)


# --- synthetic: From Nothing, a unique with a boss source, one no longer obtainable ---------------------------------

FROM_NOTHING = r'''
local spec = build.spec
for cid, c in pairs(spec.tree.classes) do if c.name == 'Witch' then spec:SelectClass(cid) end end
spec:BuildAllDependsAndPaths()
local function equip(name, variant, slotName)
  local u = main.uniqueDB.list[name]
  local raw = {}
  for line in u:BuildRaw():gmatch("[^\n]+") do
    if not line:find("^Source:") and not line:find("^Selected Variant:") then raw[#raw + 1] = line end
  end
  if variant then
    local vidx
    for i, v in ipairs(u.variantList) do if v == variant then vidx = i end end
    table.insert(raw, 3, "Selected Variant: " .. vidx)
  end
  build.itemsTab:CreateDisplayItemFromRaw(table.concat(raw, "\n"))
  local item = build.itemsTab.displayItem
  build.itemsTab:AddDisplayItem(true)
  return item
end
-- the jewel socket with the shortest path from the Witch start, allocated (and so connected)
local sock
for id, n in pairs(spec.nodes) do
  if n.type == "Socket" and not n.ascendancyName and n.path and #n.path > 0 and build.itemsTab.sockets[id]
     and (not sock or #n.path < #sock.path or (#n.path == #sock.path and id < sock.id)) then sock = n end
end
spec:AllocNode(sock) spec:BuildAllDependsAndPaths()
local jewel = equip("From Nothing, Diamond", "Eldritch Battery")
build.itemsTab.sockets[sock.id]:SetSelItemId(jewel.id)
build.itemsTab.slots["Body Armour"]:SetSelItemId(equip("Morior Invictus, Grand Regalia").id)
build.itemsTab.slots["Boots"]:SetSelItemId(equip("Thunderstep, Studded Boots").id)
build.itemsTab:PopulateSlots()
recalc() spec:BuildAllDependsAndPaths()
-- a notable in the keystone's radius with no allocated neighbour: allocatable only through the jewel
local cand
for id, n in pairs(spec.nodes) do
  if n.type == "Notable" and not n.alloc and not n.ascendancyName and #(n.intuitiveLeapLikesAffecting or {}) > 0
     and (function() for _, o in ipairs(n.linked) do if o.alloc then return false end end return true end)()
     and (not cand or id < cand.id) then cand = n end
end
spec:AllocNode(cand) spec:BuildAllDependsAndPaths() recalc()
return { node = cand.dn, alloc = cand.alloc == true, connected = cand.connectedToStart == true }
'''


@pytest.fixture(scope="module")
def from_nothing(tmp_path_factory):
    path = tmp_path_factory.mktemp("rd") / "from_nothing.xml"
    with Engine() as eng:
        eng.call("new", level=90)
        made = eng.call("eval", code=FROM_NOTHING)
        eng.call("paste_skill", text="Essence Drain 10/0  1\n", main=True)
        path.write_text(eng.call("save", xml=True)["xml"])
        facts = eng.call("readiness_facts")
    assert made["alloc"] and not made["connected"], made          # hard: the construction itself must hold
    return made["node"], readiness.run(str(path), min_mult=0.0), facts


def test_jewel_gated_node_names_the_jewel_and_its_source(from_nothing):
    node, r, facts = from_nothing
    gate = next(g for g in r["gates"] if g["gate"] == "unconnected node")
    assert gate["fact"] == f"{node} is not connected to the tree; allowed by From Nothing, Diamond"
    src = [g["fact"] for g in r["gates"] if g["gate"] == "unique source"]
    assert ("From Nothing, Diamond: Drops from The King in the Mists in Crux of Nothingness" in src
            and "Morior Invictus, Grand Regalia: Drops from Arbiter of Ash in The Burning Monolith" in src)
    # the node adds nothing to Essence Drain, so decompose does not list it; classify one source row for it on the
    # build's real PoB facts
    row = readiness.classify({"sources": [{"layer": "notable", "name": node, "mult": 1.1}]}, facts, {}, 1.0)[0]
    assert row["class"] == "jewel-gated node"
    assert row["note"] == ("not connected to the tree; allowed by From Nothing, Diamond (unique: boss drop: Drops from "
                           "The King in the Mists in Crux of Nothingness)")


def test_boss_drop_only_for_drops_from(from_nothing):
    _, r, _ = from_nothing
    by = {x["name"]: x for x in r["sources"] if x["layer"] == "gear"}
    assert by["Morior Invictus, Grand Regalia"]["class"] == "unique: boss drop"
    assert by["Thunderstep, Studded Boots"]["class"] == "unique: PoB source line"
    assert by["Thunderstep, Studded Boots"]["note"] == "No longer obtainable"
    for word in BANNED:
        assert word not in _text(r), word


def test_node_class_on_fabricated_facts():
    facts = {"asc": [], "unconnected": [
        {"name": "A", "hosts": [{"kind": "jewel", "name": "J, Diamond"}]},
        {"name": "B", "hosts": [{"kind": "node", "name": "Some Keystone"}]},
        {"name": "C", "hosts": []}]}
    items = {"J, Diamond": {"rarity": "UNIQUE", "inDb": True, "source": "Drops from unique{X}", "socket": 1}}
    assert readiness.node_class("A", facts, items) == (
        "jewel-gated node", "not connected to the tree; allowed by J, Diamond (unique: boss drop: Drops from X)")
    assert readiness.node_class("B", facts, items) == (
        "node allowed by a passive", "not connected to the tree; allowed by Some Keystone")
    assert readiness.node_class("C", facts, items) == (
        "unconnected node, no allowing piece found", "not connected to the tree")
    assert readiness.node_class("D", facts, items) == ("tree node", "")
    small = dict(facts, ascNodes=["Small Asc Node"])                # an ascendancy node that is not a notable
    assert readiness.node_class("Small Asc Node", small, items)[0] == "ascendancy node"
    assert readiness.item_class({"rarity": "MAGIC", "weapon": True, "reqLevel": 30}) == (
        "weapon (non-unique)", "magic; base needs level 30")
    with pytest.raises(ValueError):
        readiness.classify({"sources": [{"layer": "gear", "name": "Missing", "slot": "Gloves", "mult": 1.2}]},
                           {"items": [], "gems": [], "asc": [], "ascNodes": [], "unconnected": []}, {}, 1.0)
    assert readiness.item_class({"rarity": "UNIQUE", "inDb": False}) == ("unique: not in PoB's unique list", "")


# --- the main skill's gem ------------------------------------------------------------------------------------------

# an ascendancy notable allocated, and the group of the skill it grants (PoB 1.0 makes it, source "Tree:<id>") main
ASC_SKILL = """
for cid, c in pairs(build.spec.tree.classes) do if c.name == req.cls then build.spec:SelectClass(cid)
  for aid, a in pairs(c.classes) do if a.name == req.asc then build.spec:SelectAscendClass(aid) end end end end
build.spec:BuildAllDependsAndPaths()
local n for _, node in pairs(build.spec.nodes) do if node.dn == req.node then n = node end end
build.spec:AllocNode(n) build.spec:BuildAllDependsAndPaths() recalc()
for i, g in ipairs(build.skillsTab.socketGroupList) do if g.source == 'Tree:' .. n.id then build.mainSocketGroup = i end end
recalc() return true"""


def _skill_gate(text, tmp_path, cls="Witch", asc=None):
    """text: a gem group pasted as main; asc: (ascendancy, notable) whose granted skill is the main group instead."""
    path = tmp_path / "skill.xml"
    with Engine() as eng:
        eng.call("new", level=60)
        if asc:
            assert eng.call("eval", code=ASC_SKILL, cls=cls, asc=asc[0], node=asc[1])
        else:
            eng.call("eval", code=f"for cid, c in pairs(build.spec.tree.classes) do if c.name == '{cls}' then "
                                  "build.spec:SelectClass(cid) end end return true")
            eng.call("paste_skill", text=text, main=True)
        path.write_text(eng.call("save", xml=True)["xml"])
    r = readiness.run(str(path))
    return next(g["fact"] for g in r["gates"] if g["gate"] == "skill gem")


def test_tier0_skill_prints_unknown_and_the_level_table(tmp_path):
    # a Druid shapeshift gem with no drop tier in PoB 1.0 (Shred, used before, is now only Wolf Shred, not a gem)
    fact = _skill_gate("Rend 14/0  1\n", tmp_path, "Druid")
    assert "Rend level 14 needs character level 58" in fact
    assert "when it drops is unknown from PoB data" in fact and "14→58" in fact and "20→90" in fact


def test_tier0_skill_granted_by_a_notable_names_it(tmp_path):
    # PoB 1.0: Supporting Fire is no gem; the Tactician notable grants it as a tree skill
    fact = _skill_gate(None, tmp_path, "Mercenary", asc=("Tactician", "Unleash Hell!"))
    assert "Unleash Hell!" in fact and "unknown from PoB data" not in fact


def test_skill_md_lists_readiness():
    assert "pob-agent readiness <target build>" in (ROOT / "harness" / "SKILL.md").read_text()
