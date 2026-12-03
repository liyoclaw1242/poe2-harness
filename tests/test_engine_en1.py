"""Appraiser engine, phase 1, gate EN1: the harness edits (POB_HOST branches in harness/lua) change nothing for the
harness itself. With POB_HOST unset, the harness's JSON on the sunder example (ready line, the reference's compare
calls, anoint_candidates and feel_skills on the check-up's main group) equals tests/data/engine_en1_snapshot.json,
which was recorded from the harness Lua of the commit before the edits and written only because the edited Lua gave
the same JSON in the same run.

Record again (local only; needs luajit and vendor/PathOfBuilding-PoE2):
    python3 tests/test_engine_en1.py --record <commit whose harness/lua is the baseline>
"""
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import pob_agent.engine as engine_mod  # noqa: E402
from test_engine_reference import BUILD, calls, main_group  # noqa: E402

SNAPSHOT = ROOT / "tests" / "data" / "engine_en1_snapshot.json"

# Appraiser item compare phase 3a (P4, edit 9): the only keys the harness JSON gained since the baseline. The recorder
# removes exactly these from this tree's JSON and requires the rest to equal the baseline's; the test does the same.
ADDITIVE = [
    "calls[cmd=load].result.treeVersion",
    "calls[cmd=load].result.targetVersion",
    "calls[cmd=load].result.latestTreeVersion",
    "calls[cmd=load].result.liveTargetVersion",
    "calls[cmd=checkup_groups].result.useSecondWeaponSet",
    "calls[cmd=checkup_groups].result.groups[*].weaponSet",
]


def without(out: dict, paths: list[str]) -> tuple[dict, list[str]]:
    """A copy of `out` with each path removed, and the paths that were not there (each must be present)."""
    out = json.loads(json.dumps(out))
    missing = []
    for path in paths:
        head, _, rest = path.partition("].")
        cmd = head.removeprefix("calls[cmd=")
        hits = 0
        for call in out["calls"]:
            if call["cmd"] != cmd:
                continue
            parts = rest.split(".")
            nodes = [call]
            for part in parts[:-1]:
                if part.endswith("[*]"):
                    nodes = [x for n in nodes for x in n.get(part[:-3], [])]
                else:
                    nodes = [n[part] for n in nodes if part in n]
            for n in nodes:
                if parts[-1] in n:
                    del n[parts[-1]]
                    hits += 1
        if hits == 0:
            missing.append(path)
    return out, missing


def harness_json(lua_dir: Path) -> dict:
    """The harness's results with rpc.lua from `lua_dir` (POB_HOST unset)."""
    assert "POB_HOST" not in os.environ
    code = (ROOT / BUILD).read_text(encoding="utf-8").strip()
    saved = engine_mod.LUA_DIR
    engine_mod.LUA_DIR = lua_dir
    try:
        with engine_mod.Engine() as eng:
            out = {"ready": {"version": eng.version, "pinnedStats": eng.pinned_stats}, "calls": []}
            group = None
            for c in calls():
                args = dict(c["args"])
                if c["cmd"] == "load":
                    args["code"] = code
                if c.get("group") == "main" and group is not None:
                    args["group"] = group
                res = eng.call(c["cmd"], **args)
                if c["cmd"] == "checkup_groups":
                    group = main_group(res["groups"])
                out["calls"].append({"cmd": c["cmd"], "result": res})
            out["calls"].append({"cmd": "anoint_candidates", "result": eng.call("anoint_candidates", group=group)})
            out["calls"].append({"cmd": "feel_skills",
                                 "result": eng.call("feel_skills", mainGroup=group, sustainGroup=group)})
    finally:
        engine_mod.LUA_DIR = saved
    return out


def test_en1_harness_json_equals_the_pre_edit_snapshot():
    snap = json.loads(SNAPSHOT.read_text(encoding="utf-8"))
    assert snap["additive"] == ADDITIVE and all(p in snap["about"] for p in ADDITIVE)
    # P4: this tree's JSON differs from the baseline's only by the additive keys, each present
    now, missing = without(harness_json(ROOT / "harness" / "lua"), snap["additive"])
    assert missing == [], f"additive keys not in this tree's JSON: {missing}"
    assert [c["cmd"] for c in now["calls"]] == [c["cmd"] for c in snap["outputs"]["calls"]]
    assert now["ready"] == snap["outputs"]["ready"]
    for i, (a, b) in enumerate(zip(now["calls"], snap["outputs"]["calls"])):
        assert a == b, f"calls[{i}] {a['cmd']} differs from the snapshot of {snap['baseline_commit']}"


if __name__ == "__main__":
    if len(sys.argv) != 3 or sys.argv[1] != "--record":
        sys.exit("usage: python3 tests/test_engine_en1.py --record <commit>")
    commit = subprocess.run(["git", "rev-parse", "--short", sys.argv[2]], cwd=ROOT, check=True,
                            capture_output=True, text=True).stdout.strip()
    # two levels below the repository, as harness/lua is: pob_headless.lua finds vendor/native as ../../vendor
    old = ROOT / f".en1-baseline-{os.getpid()}" / "lua"
    old.mkdir(parents=True)
    try:
        for n in ("pob_headless.lua", "rpc.lua"):
            (old / n).write_bytes(subprocess.run(["git", "show", f"{commit}:harness/lua/{n}"], cwd=ROOT, check=True,
                                                 capture_output=True).stdout)
        before = harness_json(old)
    finally:
        shutil.rmtree(old.parent)
    after, missing = without(harness_json(ROOT / "harness" / "lua"), ADDITIVE)
    if missing:
        sys.exit(f"additive keys not in this tree's JSON: {missing}; not written")
    if before != after:
        sys.exit(f"the harness JSON of {commit} and of this tree (without the additive keys) differ; not written")
    SNAPSHOT.write_text(json.dumps({"about": "EN1: harness JSON on the sunder example, recorded from the harness Lua of "
                                             "baseline_commit and equal to this tree's when written, except the "
                                             "additive keys this tree adds (appraiser item compare phase 3a, P4): "
                                             + ", ".join(ADDITIVE) + "; "
                                             "`python3 tests/test_engine_en1.py --record <commit>`",
                                    "baseline_commit": commit, "build": BUILD, "additive": ADDITIVE,
                                    "outputs": before},
                                   indent=1, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote {SNAPSHOT.relative_to(ROOT)} (baseline {commit}, equal to this tree)")
