"""Reference metrics for the leveling ranking: every answer key, scored on the served ranking.

    python3 tools/reference_report.py [--json out.json] [--perms N]

For each key and stage (never pooled):
  - served metric: leveling.backtest("<stage>,<stage>+clearsup", key=...), the lists the CLI serves;
  - the plain collection alone (amendment 2026-11-29: the as-registered diagnostic of the older numbers);
  - family MRR, random MRR and the permutation p;
  - for the non-development keys, the used/new split: "used" = the label is already a development-key
    (leveling.BACKTEST) label for that class. Each subset is scored on its own, over all of the key's entries (an
    entry with no label in the subset counts 0, as registered) and over the entries that have one; the entry count
    of each subset is printed;
  - labels the model cannot score: never probed for that class, or only off-family by the model's family rule.
    They are listed, never pruned.

Reference keys are informational (research note, 2026-11-29): reported, never used to accept or reject a change.
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from pob_agent import leveling as L  # noqa: E402

DEV = {c: v["clear"] for c, v in L.BACKTEST.items()}


def keys() -> list[tuple[str, str, dict | None, bool]]:
    """(name, stage, key, split): key None = the development key."""
    return [
        ("dev BACKTEST", "act1", None, False),
        ("dev BACKTEST", "pre_asc1", None, False),
        ("SOURCE2", "pre_asc1", L.HELDOUT_SOURCE2, True),
        ("devilcat", "act1", L.devilcat_key("act1"), True),
        ("devilcat", "pre_asc1", L.devilcat_key("pre_asc1"), True),
        ("ASC1", "asc1", L.HELDOUT_ASC1, True),
        ("ASC2", "asc2", L.HELDOUT_ASC2, True),
    ]


def served(stage: str) -> str:
    return f"{stage},{stage}+clearsup"


def _fam(bt: dict, total: int | None = None) -> dict:
    """Family MRR / random MRR of a backtest; with `total`, averaged over that many entries (missing ones = 0)."""
    n = bt["total"]
    f = bt["fam"]
    k = (n / total) if total else 1.0
    return {"n": n, "mrr": f["mrr"] * k, "rand_mrr": f["rand_mrr"] * k, "p": f.get("p_value"),
            "top1": f["top1"], "top3": f["top3"]}


def unscoreable(stage: str, key: dict | None) -> list[tuple[str, str, str]]:
    """(entry, label, reason) for labels with no in-family row in the served ranking."""
    out = []
    for label, exp in (key or L.BACKTEST).items():
        cls = exp.get("class", label)
        if not all(L.load(st, cls) for st in served(stage).split(",")):
            out += [(label, s, "class not collected") for s in exp["clear"]]
            continue
        rows = L.rank(served(stage), cls)
        for s in exp["clear"]:
            mine = [m for m in rows if s in (m.get("members") or [m["skill"]])]
            if not mine:
                out.append((label, s, "not probed"))
            elif all(m.get("off_weapon") for m in mine):
                out.append((label, s, "off-family"))
    return out


def report(perms: int = 20000) -> list[dict]:
    res = []
    for name, stage, key, split in keys():
        bt = L.backtest(served(stage), key=key, perms=perms)
        row = {"key": name, "stage": stage, "served": _fam(bt),
               "plain": _fam(L.backtest(stage, key=key, perms=perms)),
               "unscoreable": unscoreable(stage, key)}
        if split:
            used, new = L.split_key(key, DEV)
            for sub, k in (("used", used), ("new", new)):
                b = L.backtest(served(stage), key=k, perms=perms) if k else None
                row[sub] = {"all": _fam(b, bt["total"]) if b else None, "own": _fam(b) if b else None}
        res.append(row)
    return res


def fmt(x, d=3):
    return "-" if x is None else f"{x:.{d}f}"


def render(res: list[dict]):
    print("## Reference metrics (served ranking: plain + clear-support collections)\n")
    print("| key | stage | entries | served fam MRR (random) | p | top-1 | top-3 | plain collection fam MRR |")
    print("|---|---|---|---|---|---|---|---|")
    for r in res:
        s, p = r["served"], r["plain"]
        print(f"| {r['key']} | {r['stage']} | {s['n']} | {fmt(s['mrr'])} ({fmt(s['rand_mrr'])}) | {fmt(s['p'])} | "
              f"{s['top1']} | {s['top3']} | {fmt(p['mrr'])} |")
    print("\n## Used / new split (used = already a development-key label for that class)\n")
    print("| key | stage | subset | entries | fam MRR over all entries (random) | fam MRR over own entries (random) | p |")
    print("|---|---|---|---|---|---|---|")
    for r in res:
        for sub in ("used", "new"):
            if sub not in r:
                continue
            a, o = r[sub]["all"], r[sub]["own"]
            if not a:
                print(f"| {r['key']} | {r['stage']} | {sub} | 0 | - | - | - |")
                continue
            print(f"| {r['key']} | {r['stage']} | {sub} | {o['n']} of {r['served']['n']} | {fmt(a['mrr'])} "
                  f"({fmt(a['rand_mrr'])}) | {fmt(o['mrr'])} ({fmt(o['rand_mrr'])}) | {fmt(o['p'])} |")
    print("\n## Labels the model cannot score (listed, not pruned)\n")
    for r in res:
        if r["unscoreable"]:
            items = "; ".join(f"{e}: {s} ({why})" for e, s, why in r["unscoreable"])
            print(f"- {r['key']} {r['stage']}: {items}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--json", help="also write the numbers to this file")
    ap.add_argument("--perms", type=int, default=20000)
    args = ap.parse_args()
    res = report(args.perms)
    render(res)
    if args.json:
        Path(args.json).write_text(json.dumps(res, indent=1))


if __name__ == "__main__":
    main()
