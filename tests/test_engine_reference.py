"""Appraiser engine, phase 1: the harness reference the engine is compared against (gates EN1, EN2 in
docs/research/2026-12-03-appraiser-engine.md, edit 8).

The reference is the harness's (stock LuaJIT, POB_HOST unset) `load` -> `checkup_prepare` -> `checkup_groups` ->
`compare_item` results on the sunder example with one ring and one two-handed weapon written here in the game's copy
format (no player's copied item). It is regenerated three times (LuaJIT's string-hash seed varies per process) and
must be identical every time and equal to the committed harness/tests/data/engine_reference.json. The appraiser's
Rust test (appraiser/crates/appraiser-engine/tests/engine.rs) runs the same calls through `appraiser-tray --engine`
and compares with this file. Regenerate after a PoB pin bump with `python3 tests/test_engine_reference.py --write`.
Local only (needs luajit and vendor/PathOfBuilding-PoE2); CI never regenerates it.
"""
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))

from pob_agent.engine import Engine  # noqa: E402

REFERENCE = ROOT / "harness" / "tests" / "data" / "engine_reference.json"
BUILD = "examples/builds/sunder_gemling_pobbin_cbIdNpC1nKDX.code"

# a ring as the game copies it (Ctrl+C), written for this test
RING = """Item Class: Rings
Rarity: Rare
Storm Coil
Ruby Ring
--------
Requires: Level 50
--------
Item Level: 81
--------
+25% to Fire Resistance (implicit)
--------
Adds 9 to 16 Physical Damage to Attacks
+85 to maximum Life
+38% to Cold Resistance
+31% to Lightning Resistance
+24 to Strength"""

# a two-handed mace as the game copies it (Ctrl+C), written for this test: the build holds a one-hander and a focus
TWO_HAND = """Item Class: Two Hand Maces
Rarity: Rare
Doom Crusher
Temple Maul
--------
Quality: +20% (augmented)
Physical Damage: 120-160
Critical Hit Chance: 5.00%
Attacks per Second: 1.20
--------
Requires: Level 60, 120 Str
--------
Item Level: 82
--------
160% increased Physical Damage
Adds 20 to 35 Physical Damage
+3 to Level of all Melee Skills
+40 to Strength"""


# EN5 (edit 4): PoB's formatNumSep (Common.lua:816-830, lua-utf8 reverse/gsub/find/sub) for a fixed list of numbers
# under several separator settings, and lua-utf8's functions on non-ASCII strings. Each probe is Lua run in a booted
# PoB: here through the harness's `eval`, in the engine's test in-process (the engine has no eval).
FORMAT_NUM_SEP = r"""local u = require("lua-utf8")
local nums = { "0", "7", "-7", "999", "1000", "-1000", "12345", "12345.678", "-12345.678", "0.5", "-0.25",
  "999999", "1000000", "-1000000", "1234567.891", "-98765432.125", "123456789012", 1e6, 2^40, -1/3,
  "^71234567", "^xFF00001234.5", "1234 and 5678.25" }
local settings = { { true, ",", "." }, { false, ",", "." }, { true, ".", "," }, { true, "\u{2019}", "." },
  { true, "\u{00A0}", "," }, { true, "", "." } }
local saved = { main.showThousandsSeparators, main.thousandsSeparator, main.decimalSeparator }
local out = {}
for i, st in ipairs(settings) do
  main.showThousandsSeparators, main.thousandsSeparator, main.decimalSeparator = st[1], st[2], st[3]
  local row = {}
  for j, n in ipairs(nums) do row[j] = formatNumSep(n) end
  out[i] = row
end
main.showThousandsSeparators, main.thousandsSeparator, main.decimalSeparator = saved[1], saved[2], saved[3]
return out"""

UTF8 = r"""local u = require("lua-utf8")
local s = "H\u{00E4}rj\u{00E4}silta \u{00F6}l\u{00E7}\u{00FC} \u{6E2C}\u{8A66} Ex\u{00E4}lted Orb"
local function pack(...) return { n = select("#", ...), ... } end
return {
  len = u.len("H\u{00E4}rj\u{00E4}silta"), len_s = u.len(s), bytes = #s,
  reverse = u.reverse(s), reverse2 = u.reverse(u.reverse(s)),
  gsub = pack(u.gsub(s, "\u{00E4}", "a")), gsub_class = pack(u.gsub(s, "%a+", "<%0>")),
  find = pack(u.find(s, "j\u{00E4}")), find_plain = pack(u.find(s, "\u{6E2C}", 1, true)),
  find_neg = pack(u.find(s, "Orb", -5)),
  sub = u.sub(s, 2, 5), sub_neg = u.sub(s, -9), sub_cjk = u.sub(s, 18, 19),
  match = pack(u.match(s, "(%a+)%s+(%S+)")), match_cjk = pack(u.match(s, "\u{6E2C}(.)")),
  next = pack(u.next(s)), next2 = pack(u.next(s, 2)), next_last = pack(u.next(s, #s)),
  upper = u.upper(s), lower = u.lower(s),
}"""

# EN3 (edit 6): Inflate/Deflate as PoB calls them; the compressed bytes are never compared (zlib and flate2 differ),
# only what Inflate gives back: the data, or nil for truncated, garbage, raw deflate and empty input
ZLIB = r"""local x = string.rep("PoB share code \0\1\2\255 ", 300)
local z, g = Deflate(x), Deflate(x, true)
local raw = z:sub(3, #z - 4)
return {
  round_trip = Inflate(z) == x, round_trip_gzip = Inflate(g) == x, gzip_magic = g:sub(1, 2) == "\31\139",
  zlib_header = z:byte(1) == 0x78, empty_stream = Inflate(Deflate("")), empty_stream_gzip = Inflate(Deflate("", true)),
  truncated = Inflate(z:sub(1, #z - 5)) == nil, truncated_half = Inflate(z:sub(1, math.floor(#z / 2))) == nil,
  truncated_gzip = Inflate(g:sub(1, #g - 3)) == nil, header_only = Inflate(z:sub(1, 2)) == nil,
  garbage = Inflate("this is not compressed data at all") == nil, empty = Inflate("") == nil,
  raw_deflate = Inflate(raw) == nil, bad_checksum = Inflate(z:sub(1, #z - 1) .. string.char((z:byte(#z) + 1) % 256)) == nil,
}"""


def calls() -> list[dict]:
    """The requests in order; `load` gets the build's export code from BUILD."""
    return [
        {"cmd": "load", "args": {}},
        {"cmd": "checkup_prepare", "args": {}},
        {"cmd": "checkup_groups", "args": {}},
        {"cmd": "compare_item", "args": {"raw": RING}, "group": "main"},
        {"cmd": "compare_item", "args": {"raw": TWO_HAND}, "group": "main"},
    ]


def main_group(groups: list[dict]) -> int | None:
    """The check-up's main group (checkup.compare_build): the highest value, first on a tie."""
    main = main_skill(groups)
    return main["index"] if main else None


def main_skill(groups: list[dict]) -> dict | None:
    """The main group's index and skill name, as appraiser item compare (phase 2, CP2) names it."""
    ordered = sorted(groups, key=lambda g: -g["value"])
    return {"index": ordered[0]["index"], "skill": ordered[0]["skill"]} if ordered else None


def generate() -> dict:
    code = (ROOT / BUILD).read_text(encoding="utf-8").strip()
    out = []
    with Engine() as eng:
        ready = {"version": eng.version, "pinnedStats": eng.pinned_stats}
        group = main = None
        for c in calls():
            args = dict(c["args"])
            if c["cmd"] == "load":
                args["code"] = code
            if c.get("group") == "main" and group is not None:
                args["group"] = group
            res = eng.call(c["cmd"], **args)
            if c["cmd"] == "checkup_groups":
                main = main_skill(res["groups"])
                group = main["index"] if main else None
            out.append({"cmd": c["cmd"], "args": c["args"], **({"group": "main"} if c.get("group") else {}),
                        "result": res})
        luajit = eng.call("eval", code="return jit.version")
        probes = {name: {"code": code, "result": eng.call("eval", code=code)}
                  for name, code in (("format_num_sep", FORMAT_NUM_SEP), ("utf8", UTF8), ("zlib", ZLIB))}
    return {"about": "harness reference for the appraiser engine (EN2); regenerate with "
                     "`python3 tests/test_engine_reference.py --write`",
            "build": BUILD, "luajit": luajit, "ready": ready, "calls": out, "probes": probes,
            # appraiser item compare phase 2, CP2: the main skill the panel names (index and skill)
            "main": main}


def comparable(ref: dict) -> dict:
    """What must be equal across runs and to the committed file: everything except the LuaJIT version string."""
    return {k: v for k, v in ref.items() if k != "luajit"}


def test_reference_is_stable_and_committed():
    runs = [generate() for _ in range(3)]
    print("harness LuaJIT:", runs[0]["luajit"])
    first = json.dumps(comparable(runs[0]), sort_keys=True)
    for i, r in enumerate(runs[1:], 2):
        assert json.dumps(comparable(r), sort_keys=True) == first, f"run {i} differs from run 1"
    committed = json.loads(REFERENCE.read_text(encoding="utf-8"))
    print("committed reference LuaJIT:", committed.get("luajit"))
    assert comparable(committed) == comparable(runs[0])


def test_reference_shape():
    ref = json.loads(REFERENCE.read_text(encoding="utf-8"))
    assert ref["ready"]["pinnedStats"] == 1
    assert [c["cmd"] for c in ref["calls"]] == [c["cmd"] for c in calls()]
    ring, two = ref["calls"][3]["result"], ref["calls"][4]["result"]
    assert ring["parsed"] and [s["slot"] for s in ring["slots"]] == ["Ring 1", "Ring 2"]
    assert two["parsed"] and two["slots"] and two["slots"][0]["slot"] == "Weapon 1"
    # PoB drops the focus for a two-hander in Weapon 1 (IC4); the reference keeps that row
    assert two["slots"][0].get("offhand", {}).get("slot") == "Weapon 2"
    assert all("error" not in s for s in ring["slots"] + two["slots"])
    assert ref["calls"][3]["args"]["raw"] == RING and ref["calls"][4]["args"]["raw"] == TWO_HAND
    assert ref["probes"]["utf8"]["result"]["len"] == 10
    z = ref["probes"]["zlib"]["result"]
    assert z.pop("empty_stream") == "" and z.pop("empty_stream_gzip") == "" and all(z.values()), z
    fmt = ref["probes"]["format_num_sep"]["result"]
    assert fmt[0][12] == "1,000,000" and fmt[1][12] == "1000000"


def test_main_skill_equals_compare_build():
    """CP2 (appraiser item compare, phase 2): the committed main group is checkup.compare_build's main skill, and the
    first among the highest value of the reference's checkup_groups."""
    from pob_agent import checkup
    ref = json.loads(REFERENCE.read_text(encoding="utf-8"))
    assert ref["main"] == {"index": 6, "skill": "Sunder"}
    groups = ref["calls"][2]["result"]["groups"]
    assert main_skill(groups) == ref["main"]
    res = checkup.compare_build(str(ROOT / BUILD), RING)
    assert res["main_skill"] == ref["main"]["skill"]


if __name__ == "__main__":
    if "--write" not in sys.argv:
        sys.exit("usage: python3 tests/test_engine_reference.py --write")
    refs = [generate() for _ in range(3)]
    if len({json.dumps(comparable(r), sort_keys=True) for r in refs}) != 1:
        sys.exit("the three harness runs differ; not written")
    REFERENCE.parent.mkdir(parents=True, exist_ok=True)
    REFERENCE.write_text(json.dumps(refs[0], indent=1, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote {REFERENCE.relative_to(ROOT)} (LuaJIT {refs[0]['luajit']})")
