"""The synthetic 1_0-tree fixture (examples/builds/synthetic_witch_1_0.xml), made through the engine: no private build.

A level-60 Witch on PoB's newest tree (1_0) with Fireball and two supports, six notables taken nearest first, a rare
wand, rare armour, a rare amulet, two rings and a belt (bases named by display name; PoB 1.0 keys them by id).
Rewrite: `python3 tests/fixture_1_0.py --write` (on the pinned PoB; the file is committed)."""
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))

from pob_agent.engine import Engine  # noqa: E402

PATH = ROOT / "examples" / "builds" / "synthetic_witch_1_0.xml"
ITEMS = [
    "Rarity: RARE\nFixture Wand\nAttuned Wand\nAdds 10 to 20 Fire Damage\n+40 to maximum Mana",
    "Rarity: RARE\nFixture Hood\nTwig Circlet\n+40 to maximum Life\n+20% to Fire Resistance",
    "Rarity: RARE\nFixture Robe\nTattered Robe\n+60 to maximum Life\n+20% to Cold Resistance",
    "Rarity: RARE\nFixture Wraps\nGauze Wraps\n+30 to maximum Life\n+20% to Lightning Resistance",
    "Rarity: RARE\nFixture Sandals\nStraw Sandals\n+30 to maximum Life\n20% increased Movement Speed",
    "Rarity: RARE\nFixture Amulet\nCrimson Amulet\n+30 to Intelligence\n20% increased Spell Damage",
    "Rarity: RARE\nFixture Ring\nIron Ring\n+20% to Fire Resistance\n+20 to maximum Life",
    "Rarity: RARE\nFixture Ring\nLazuli Ring\n+20% to Cold Resistance\n+20 to maximum Mana",
    "Rarity: RARE\nFixture Belt\nRawhide Belt\n+40 to maximum Life\n+20% to Lightning Resistance",
]
SETUP = """
for cid, c in pairs(build.spec.tree.classes) do if c.name == 'Witch' then build.spec:SelectClass(cid) end end
recalc()
local taken = {}
for k = 1, 6 do
  build.spec:BuildAllDependsAndPaths()
  local best
  for id, n in pairs(build.spec.nodes) do
    if n.type == 'Notable' and not n.alloc and not n.ascendancyName and n.path and #n.path > 0 then
      if not best or #n.path < #best.path or (#n.path == #best.path and id < best.id) then best = n end
    end
  end
  build.spec:AllocNode(best)
  taken[#taken + 1] = best.dn
end
build.characterLevelAutoMode = false
build.characterLevel = 60
build.buildFlag = true
recalc()
return { tree = build.spec.treeVersion, notables = taken }
"""


def make(path: Path = PATH) -> dict:
    with Engine() as eng:
        eng.call("new", level=60)
        info = eng.call("eval", code=SETUP)
        assert info["tree"] == "1_0", info
        eng.call("paste_skill", text="Fireball 12/0  1\nControlled Destruction 1/0  1\nFire Attunement 1/0  1\n", main=True)
        for raw in ITEMS:
            eng.call("add_item", raw=raw)
        path.write_text(eng.call("save", xml=True)["xml"], encoding="utf-8")
    return info


if __name__ == "__main__":
    if sys.argv[1:] != ["--write"]:
        raise SystemExit(__doc__)
    print(make())
