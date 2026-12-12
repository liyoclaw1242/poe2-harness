"""pob-agent CLI. Compact markdown output by default (agent-friendly); --json for raw data."""

from __future__ import annotations

import argparse
import json
import math
import sys
from pathlib import Path

from . import analysis, bridge, checkpoints, decompose, patchdiff, switch, enablers, scan, scenario, sources, thresholds, trade
from .engine import Engine, EngineError

ENV_STAMP = "PoE2 | PoB-PoE2 {ver} | values are PoB calculations, not in-game measurements"


def fmt(v, digits=0):
    if v is None:
        return "-"
    if isinstance(v, str):
        return v
    if abs(v) >= 1e6:
        return f"{v / 1e6:.2f}M"
    if abs(v) >= 1e4:
        return f"{v / 1e3:.1f}k"
    return f"{v:.{digits}f}"


def fpct(v):
    return "-" if v is None else f"{v:+.1f}%"


def emit(args, data, render):
    if args.json:
        json.dump(data, sys.stdout, ensure_ascii=False, indent=1, default=lambda o: o.__dict__)
        sys.stdout.write("\n")
    else:
        render(data)


def load(eng: Engine, ref: str) -> dict:
    info = eng.call("load", **sources.resolve(ref))
    try:
        info["full_dps"] = eng.call("full_dps")
    except EngineError:
        info["full_dps"] = None
    return info


def parse_weights(s: str | None):
    if not s:
        return None
    out = []
    for part in s.split(","):
        stat, _, w = part.partition(":")
        out.append({"stat": stat.strip(), "weightMult": float(w or 1)})
    return out


# ---------------------------------------------------------------------------
# renderers
# ---------------------------------------------------------------------------
def render_summary(info: dict, ver: str):
    s = info["stats"]
    ms = info.get("mainSkill") or {}
    print(f"[{ENV_STAMP.format(ver=ver)}]")
    print(f"## {info.get('ascendancy') or info.get('className')} lv{info.get('level')} — {ms.get('name')}")
    print(f"supports: {', '.join(ms.get('supports') or []) or '-'}")
    raw_ids = [x for x in (ms.get("supports") or []) if x.startswith("Support") and x.endswith("Player")]
    if raw_ids:
        print(f"⚠ PoB shows {', '.join(raw_ids)} by internal id: a meta/granted effect it may not fully model "
              f"(e.g. Hollow Form images, totem/trigger wrappers). Treat DPS as a lower bound.")
    own = any(isinstance(s.get(k), (int, float)) and s[k] > 0 for k in ("CombinedDPS", "FullDPS", "TotalDPS"))
    label = "main skill" if own or not s.get("MinionDPS") else "minion DPS, per minion"
    print(f"DPS {fmt(analysis.dps_of(s))} ({label}; hit {fmt(s.get('TotalDPS'))}) | "
          f"speed {fmt(s.get('Speed'), 2)}/s | crit {fmt(s.get('CritChance'), 1)}% x{fmt(s.get('CritMultiplier'), 2)}")
    fd = info.get("full_dps") or {}
    if fd.get("full") and fd["full"] > 1.05 * analysis.dps_of(s):
        parts = ", ".join(f"{r['name']}{' x' + str(r['count']) if (r.get('count') or 1) > 1 else ''} {fmt(r['dps'])}"
                          for r in sorted(fd.get("skills") or [], key=lambda r: -(r.get("dps") or 0))[:6])
        print(f"Full DPS (author-ticked groups summed) {fmt(fd['full'])}: {parts}")
    for n in info.get("normalized") or []:
        if n.get("skipped"):
            print(f"⚠ {n['skill']} granted by {n['itemSource'].split(':', 2)[-1]} also appears in {n['copies']} plain "
                  f"gem groups; PoB charges Spirit for each copy. Spirit below may be understated.")
        else:
            print(f"note: merged duplicate of item-granted {n['skill']} ({n['itemSource'].split(':', 2)[-1]}) "
                  f"so it is not charged Spirit twice")
    print(f"Life {fmt(s.get('Life'))} | ES {fmt(s.get('EnergyShield'))} | Armour {fmt(s.get('Armour'))} | "
          f"Evasion {fmt(s.get('Evasion'))} | EHP {fmt(s.get('TotalEHP'))} | Spirit {fmt(s.get('SpiritUnreserved'))}/{fmt(s.get('Spirit'))}")
    print("Max hit: " + " / ".join(f"{k[:4]} {fmt(s.get(k + 'MaximumHitTaken'))}"
                                   for k in ("Physical", "Fire", "Cold", "Lightning", "Chaos")))
    print(f"Res: fire {fmt(s.get('FireResist'))} cold {fmt(s.get('ColdResist'))} "
          f"light {fmt(s.get('LightningResist'))} chaos {fmt(s.get('ChaosResist'))}")


def render_audit(a: dict):
    base = a["base"]
    print("## Config audit (去水)")
    print("| kind | config | value | DPS from it | EHP from it |\n|---|---|---|---|---|")
    for i in sorted(a["items"], key=lambda i: (i.kind == "permanent", -(abs(i.dps_delta_pct or 0)))):
        if i.kind == "permanent":
            continue
        label = (i.label or i.var).strip()
        if i.backed_by:
            label += f" (kept true by {i.backed_by})"
        print(f"| {i.kind} | {label} | {i.value} | {fpct(i.dps_delta_pct)} | {fpct(i.ehp_delta_pct)} |")
    b = analysis.dps_of(base)
    rows = [("as configured", base), ("dewatered (unbacked conditions off)" if a.get("backed") else "dewatered (all conditions off)", a["dewatered"]),
            ("ramp start (stacks = 0)", a["ramp_start"]),
            ("vs normal monsters (mapping)", a["mapping"]), ("vs uber pinnacle", a["uber"])]
    print("\n(PoB default enemy = Guardian/Pinnacle boss)")
    print("| scenario | DPS | vs configured | EHP |\n|---|---|---|---|")
    for name, st in rows:
        if st:
            print(f"| {name} | {fmt(analysis.dps_of(st))} | {fpct(analysis.pct(analysis.dps_of(st), b))} | {fmt(st.get('TotalEHP'))} |")
    if a["kept"]:
        print(f"kept on: {', '.join(a['kept'])}")


TIER_LABEL = {"map": "map monsters", "boss": "map boss", "pinnacle": "pinnacle boss", "uber": "uber pinnacle"}


def render_scenarios(sc: dict):
    print("## Scenarios (which enemy the numbers assume)")
    conf = {"None": "map", "Boss": "boss", "Pinnacle": "pinnacle", "Uber": "uber"}.get(sc["configured"], sc["configured"])
    print(f"The build is configured against: {TIER_LABEL.get(conf, conf)}. Every DPS/multiplier elsewhere in "
          "this report uses that enemy unless stated.")
    print("| enemy | DPS | vs configured | EHP | enemy level | ele res* | armour | damage taken |")
    print("|---|---|---|---|---|---|---|---|")
    base = sc["as_configured"]["dps"] or 0
    for t in sc["tiers"]:
        e = t.get("enemy") or {}
        res = f"{e.get('fireResist', 0):.0f}/{e.get('coldResist', 0):.0f}/{e.get('lightningResist', 0):.0f}"
        dt = e.get("damageTakenMore")
        dts = f"x{dt:.2f}" if dt is not None and abs(dt - 1) > 1e-6 else "x1"
        print(f"| {TIER_LABEL[t['name']]} | {fmt(t['dps'])} | {fpct(analysis.pct(t['dps'], base))} | {fmt(t['ehp'])} | "
              f"{e.get('level', '?')} | {res} | {fmt(e.get('armour'))} | {dts} |")
    print("(*fire/cold/lightning after your own curses/exposure; uber pinnacles take 70% less damage in PoB.)")
    if sc["overrides"]:
        print("The author hand-set these enemy values; the table above uses PoB defaults instead:")
        for o in sc["overrides"]:
            print(f"- {(o.get('label') or o['var']).strip()} = {o['value']}")
    dep = scenario.dependent(sc["sources"])
    if dep:
        print("\nPieces whose worth depends on the enemy (leave-one-out multiplier per enemy):")
        print("| piece | map monsters | map boss | pinnacle | uber | worth more vs |\n|---|---|---|---|---|---|")
        mx = lambda v: "∞" if v == scenario.INF else f"x{v:.2f}"
        for r in dep:
            m = r["mult"]
            print(f"| {r['name']} | {mx(m['map'])} | {mx(m['boss'])} | {mx(m['pinnacle'])} | {mx(m['uber'])} | "
                  f"{TIER_LABEL[r['favours']]} |")
        if any(v < 1 for r in dep for v in r["mult"].values()):
            print("x<1 means the piece costs damage against that enemy (removing it raises DPS).")
        print("Typical causes: resistance penetration/inversion and armour-related damage only matter when the "
              "enemy has resistances/armour (bosses); culling, on-kill and count-of-enemies effects favour maps.")
    elif sc["sources"]:
        print("\nNo measured piece changes its multiplier by 15% or more between map monsters and pinnacle bosses.")


def render_enablers(e: dict):
    print("## Enablers (pieces that keep a config condition true)")
    print("alone = remove the piece only (what decompose shows); cond = turn off only the conditions it "
          "guarantees; with = both.")
    if not e["rows"]:
        print("no enabler from the table in this build")
    else:
        print("| piece | alone | cond | with | conditions | confidence |\n|---|---|---|---|---|---|")
        for r in e["rows"]:
            mx = lambda v: "∞" if v == decompose.INF else f"x{v:.2f}"
            conds = ", ".join(r["active"]) or ("credit in gloves" if r["id"] == "way_of_the_stonefist" else "not ticked")
            cond = mx(r["cond"]) if r.get("guards") else "—"
            print(f"| {r['name']} | {mx(r['alone'])} | {cond} | {mx(r['with'])} | {conds} | {r['confidence']} |")
        for r in e["rows"]:
            if r["relies"] and r["note"]:
                print(f"- {r['name']}: {r['note']}")
            elif r.get("guards") and not r["active"]:
                print(f"- {r['name']} is in the build but {', '.join(r['guards'])} is not ticked: "
                      "PoB may understate this build (the author left the condition off).")
    if e["detected"]:
        print("\nPieces whose parsed mods already set a condition PoB also offers as a config box "
              "(the box is redundant for these):")
        for d in e["detected"]:
            tag = " (conditional)" if d.get("conditional") else ""
            print(f"- {d['name']}: {d['condition']} → {', '.join(d['vars'])}{tag}")


def render_ramp(r: dict):
    print(f"## Ramp for {r['skill']} (PoB stack/stage/condition options this skill reads)")
    if not r["summary"]:
        print("no stack-dependent damage found")
    for e in r["summary"]:
        cap = f"caps at {e['cap_value']}" if e["capped"] else "no cap in PoB (check in-game)"
        if not e.get("monotonic", True):
            cap = "cyclic/non-monotonic (timer-like mechanic)"
        print(f"- {e['label'].strip()} [{e['var']}={e['current']}]: {fmt(e['from_dps'])} -> {fmt(e['to_dps'])} "
              f"(x{e['ratio']:.2f}, {cap}) curve {e['curve']}")


def render_scales(r: dict):
    print("## What this build scales with (one standard unit each)")
    print("| probe | DPS | EHP |\n|---|---|---|")
    for row in sorted(r["rows"], key=lambda x: -max(x["dps_pct"], x["ehp_pct"])):
        if abs(row["dps_pct"]) < 0.05 and abs(row["ehp_pct"]) < 0.05:
            continue
        print(f"| {row['probe']} | {fpct(row['dps_pct'])} | {fpct(row['ehp_pct'])} |")


def render_headroom(hr):
    rows, margins = (hr["slots"], hr.get("margins")) if isinstance(hr, dict) else (hr, None)
    print("## Slot headroom (share of stats coming from each item's mods)")
    print("| slot | item | DPS from item | EHP from item | threshold it holds |\n|---|---|---|---|---|")
    for r in sorted(rows, key=lambda r: (r.get("dps_from_item_pct") or 0) + (r.get("ehp_from_item_pct") or 0)):
        if r.get("note"):
            print(f"| {r['slot']} | {r['item']} | {r['note']} | | |")
            continue
        br = r.get("breaks") or []
        ehp = fpct(r["ehp_from_item_pct"])
        if any(b.get("cliff") for b in br):
            ehp += " ⚠"
        print(f"| {r['slot']} | {r['item']} | {fpct(r['dps_from_item_pct'])} | {ehp} | "
              f"{'; '.join(b['text'] for b in br)} |")
    if any(b.get("cliff") for r in rows for b in r.get("breaks") or []):
        print("⚠ = removing the item crosses a cliff. Mind over Matter: the EHP % is mostly the cliff, not the "
              "item's own stats. Spirit / attributes: PoB does not switch off the skill or gem, so the real loss is "
              "larger than the % shown. Replace it only with something that keeps the threshold.")
    if margins and margins["edges"]:
        print("\nThresholds at the edge (current build):")
        for e in margins["edges"]:
            print(f"- {'NOT MET: ' if e['broken'] else ''}{e['text']}")


# ---------------------------------------------------------------------------
# commands
# ---------------------------------------------------------------------------
def cmd_summary(args):
    with Engine(args.verbose) as eng:
        info = load(eng, args.build)
        emit(args, info, lambda d: render_summary(d, eng.version))


def cmd_audit(args):
    with Engine(args.verbose) as eng:
        load(eng, args.build)
        en = enablers.measure(eng)
        a = analysis.audit(eng, keep=set(args.keep or []), backed=enablers.backed_vars(en))
        emit(args, a, render_audit)


def cmd_enablers(args):
    with Engine(args.verbose) as eng:
        load(eng, args.build)
        emit(args, enablers.measure(eng), render_enablers)


def _scenario_with_sources(eng, d=None):
    if d is None:
        d = decompose.decompose(eng, conditions=False)
    items = {i["slot"]: i for i in eng.call("items")["items"]}
    main = next((g for g in eng.call("skills")["groups"] if g["main"]), None)
    sups = [g["name"] for g in (main or {}).get("gems", []) if g["support"] and g["enabled"] and g["name"]]
    return scenario.scenarios(eng, scenario.sources_from_decompose(d, items, supports=sups))


def cmd_scenarios(args):
    with Engine(args.verbose) as eng:
        load(eng, args.build)
        emit(args, _scenario_with_sources(eng), render_scenarios)


def cmd_ramp(args):
    with Engine(args.verbose) as eng:
        load(eng, args.build)
        r = eng.call("ramp")
        r["summary"] = analysis.summarize_ramp(r["ramp"], r["base"])
        emit(args, r, render_ramp)


def cmd_scales(args):
    with Engine(args.verbose) as eng:
        load(eng, args.build)
        emit(args, analysis.elasticity(eng), render_scales)


def cmd_headroom(args):
    with Engine(args.verbose) as eng:
        load(eng, args.build)
        hr = {"slots": trade.slot_headroom(eng, parse_weights(args.weights)), "margins": thresholds.margins(eng)}
        emit(args, hr, render_headroom)


def cmd_diagnose(args):
    """One-shot report: summary + audit + ramp + scaling + slot headroom."""
    with Engine(args.verbose) as eng:
        info = load(eng, args.build)
        en = enablers.measure(eng)
        a = analysis.audit(eng, keep=set(args.keep or []), backed=enablers.backed_vars(en))
        r = eng.call("ramp")
        r["summary"] = analysis.summarize_ramp(r["ramp"], r["base"])
        el = analysis.elasticity(eng)
        hr = {"slots": trade.slot_headroom(eng), "margins": thresholds.margins(eng)}
        sc = _scenario_with_sources(eng)
        data = {"summary": info, "scenarios": sc, "enablers": en, "audit": a, "ramp": r, "scales": el, "headroom": hr}

        def render(_):
            render_summary(info, eng.version)
            print()
            render_scenarios(sc)
            print()
            render_enablers(en)
            print()
            render_audit(a)
            print()
            render_ramp(r)
            print()
            render_scales(el)
            print()
            render_headroom(hr)
        emit(args, data, render)


def cmd_trade_query(args):
    with Engine(args.verbose) as eng:
        load(eng, args.build)
        slots = args.slot or trade.active_slots(eng.call("items"))
        out = []
        for slot in slots:
            # an empty off-hand that no item can go into (two-handed main hand; PoB's own IsItemValidForSlot) gets no
            # link, unless the slot was asked for explicitly
            if not args.slot and slot.startswith("Weapon 2"):
                try:
                    info = eng.call("checkup_gear_slot", slot=slot)
                except EngineError:
                    info = {}
                if info.get("empty") and info.get("blocked"):
                    out.append({"slot": slot, "skipped": "blocked by the two-handed main hand"})
                    continue
            try:
                q = trade.weighted_query(eng, slot, args.league, parse_weights(args.weights),
                                         args.max_price, args.currency, top=args.top, status=args.status)
                out.append({"slot": slot, **q})
            except EngineError as exc:
                out.append({"slot": slot, "error": str(exc).splitlines()[0]})

        def render(rows):
            for q in rows:
                print(f"## {q['slot']}")
                if q.get("skipped"):
                    print("skipped: the two-handed main hand leaves no off-hand to fill\n")
                    continue
                if q.get("error"):
                    print(f"error: {q['error']}")
                    continue
                for w in q["weights"]:
                    print(f"- {w['weight']:.3f}/pt  {w['text']}")
                print(f"open: {q['url']}\n")
        emit(args, out, render)


def cmd_upgrade(args):
    with Engine(args.verbose) as eng:
        load(eng, args.build)
        cands = trade.load_candidates(args.candidates)
        if args.slot:
            for c in cands:
                c["slot"] = c.get("slot") or args.slot
        rows = trade.rank_candidates(eng, cands, parse_weights(args.weights))

        def render(rs):
            print("## Candidates by cost efficiency (score = weighted % gain; per price unit)")
            print("| slot | item | price | DPS | EHP | res change | score | score/price |\n|---|---|---|---|---|---|---|---|")
            for r in rs:
                if r.get("error"):
                    print(f"| {r['slot']} | {r['name']} | {r.get('price')} | error | | | | |")
                    continue
                res = ", ".join(f"{k[:-6]} {v:+.0f}" for k, v in r["res_change"].items()) or "-"
                print(f"| {r['slot']} | {r['name']} | {fmt(r.get('price'), 1)} {r.get('currency') or ''} | "
                      f"{fpct(r['dps_pct'])} | {fpct(r['ehp_pct'])} | {res} | {r['score']:.1f} | "
                      f"{fmt(r.get('score_per_price'), 2)} |")
        emit(args, rows, render)


def render_campaign(r, stage):
    st = scan.STAGES[stage]
    print(f"## Campaign stage {stage}: level {st['level']}, skill tier <= {st['maxSkillTier']}, gem level <= "
          f"{st['gemLevel']}, support tier <= {st['maxSupportTier']} ({st['supports']} supports), "
          f"{st['treePoints']} passive points, no ascendancy")
    print(f"{r['withDamage']} of {r['scanned']} allowed skills deal damage; top {len(r['results'])} taken to the tree step.")
    best = {}
    for x in r["results"]:
        for c in x["classes"]:
            if c.get("error"):
                continue
            best.setdefault(c["class"], []).append((c["dps"], x, c))
    print("\n### Best skills per class start\n| class | 1st | 2nd | 3rd |\n|---|---|---|---|")
    for cls in sorted(best):
        rows = sorted(best[cls], key=lambda t: -t[0])[:3]
        print(f"| {cls} | " + " | ".join(f"{x['skill']} {fmt(d)}" for d, x, _ in rows) + " |")
    print("\n### Setups\n| skill | weapon | gem lv | supports | best class | DPS | notables taken |\n|---|---|---|---|---|---|---|")
    for x in sorted(r["results"], key=lambda x: -max((c.get("dps") or 0) for c in x["classes"])):
        ok = [c for c in x["classes"] if not c.get("error")]
        if not ok:
            continue
        c = max(ok, key=lambda c: c["dps"])
        print(f"| {x['skill']} | {x.get('weaponType') or '-'} | {x['gemLevel']} | "
              f"{', '.join(s['name'] for s in x.get('supports') or [])} | {c['class']} | {fmt(c['dps'])} | "
              f"{', '.join(p['name'] for p in c['picks'])} |")
    print("\nnote: normal monsters (0% resist), plain weapon base, no gear mods, single target DPS only — this ranks "
          "skills against each other; clear speed, defence and gem availability timing are not modelled. "
          "Stage limits are assumptions to calibrate against real campaign exports. Item-granted skills "
          "(e.g. werewolf Shred) have no tier in PoB data and are not included.")


def render_leveling(rows, cls, stage, top, boss=None):
    base = stage.split(",")[0].split("+")[0]
    st = scan.STAGES[base]
    print(f"## Leveling picks for {cls} — stage {base}: level {st['level']}, gems to level {st['gemLevel']} "
          f"(skill tier <= {st['maxSkillTier']}), {st['supports']} supports of tier <= {st['maxSupportTier']}, "
          f"{st['treePoints']} passive points from the {cls} start, "
          + ((f"{st['ascPoints']} ascendancy points" if st.get("ascScored", True)
              else f"ascendancy not scored ({st['ascPoints']} points barely change PoB's numbers; ranked per class)")
             if st.get("ascPoints") else "no ascendancy"))
    if st.get("ascPoints"):
        print("\n> **Experimental.** Strongest generic class skills at this snapshot, ascendancy-blind. Not a build "
              "recommendation: at asc1 the per-ascendancy ranking scored at chance on a reference key, and at asc2 the "
              "check half of the key was not significant. Minions, totems and poison are not modelled. To plan a switch to "
              "a target skill, see the ascendancy checkpoints.")
    print("\n| # | skill | clear (monsters/s) | white packs only | single target DPS | monsters per use | "
          "time per pack | notes |")
    print("|---|---|---|---|---|---|---|---|")
    for i, m in enumerate(rows[:top], 1):
        notes = []
        if m.get("members"):
            notes.append("Contagion spreads the partner's chaos DoT")
        if m.get("off_weapon"):
            notes.append("outside the class's weapon/spell family")
        if m.get("needs_setup"):
            notes.append("needs corpses or a prepared target")
        if m.get("attr_points"):
            notes.append(f"~{m['attr_points']} points of attributes short")
        if m.get("asc_nodes"):
            notes.append("ascendancy: " + ", ".join(m["asc_nodes"]))
        if m.get("stored_uses") and m.get("stored_uses") > 1:
            notes.append(f"{m['stored_uses']:.0f} stored uses per pack")
        sup = m.get("supports")
        if isinstance(sup, dict):
            notes.append("supports: " + "; ".join(f"{k}: {' + '.join(v) or 'none'}" for k, v in sup.items()))
        elif sup is not None:
            notes.append("supports: " + (" + ".join(sup) or "none"))
        mx = m.get("clear_mixed")
        mxs = f"{mx:.2f}" if mx is not None else "—"
        print(f"| {i} | {m['skill']} | {m['clear']:.2f} | {mxs} | {fmt(m['st'])} | {m['targets']:.1f} | "
              f"{m['kill_time']:.2f}s | {'; '.join(notes)} |")
    if boss:
        print("\n### Boss skill (single target)")
        print("\n| # | skill | single target DPS | after factors | notes |\n|---|---|---|---|---|")
        for i, m in enumerate(boss[:min(top, 5)], 1):
            notes = []
            if m.get("off_weapon"):
                notes.append("outside the class's weapon/spell family")
            if m.get("needs_setup"):
                notes.append("needs corpses or a prepared target")
            if m.get("attr_points"):
                notes.append(f"~{m['attr_points']} points of attributes short")
            print(f"| {i} | {m['skill']} | {fmt(m['st'])} | {fmt(m['boss'])} | {'; '.join(notes)} |")
        print("\nboss DPS is measured against a level-matched monster with no boss resistances or armour, so "
              "physical attacks read high next to what a real act boss takes.")
    print("\nclear: monsters per second over a campaign pack mix (60% white, 30% magic at 2.48x life, 10% rare-led "
          "with the rare at 8x life, which the first in-family boss skill below may finish, at least one use per "
          "monster), with 2s walking between packs. "
          "Off-family skills are scaled x0.25.")
    print("\nnote: PoB numbers on a plain weapon base with no gear mods against white monsters of the stage level; "
          "no credit for overkill; a DoT that kills within its duration lets the player move on, its time to kill "
          "overlapping the walk. Backtested against community leveling picks: see "
          "docs/research/2026-11-24-leveling-builds.md §6.")


def cmd_leveling(args):
    """Rank leveling skills for one class at a campaign stage (collects PoB data on first use)."""
    from . import leveling
    st_def = scan.STAGES[args.stage]
    scored = st_def.get("ascPoints") and st_def.get("ascScored", True)
    asc = f"+asc-{args.ascendancy}" if args.ascendancy and scored else ""
    if args.ascendancy and not scored:
        print(f"note: stage {args.stage} is ranked per class; --ascendancy is ignored", file=sys.stderr)
    if scored and not asc:
        raise SystemExit(f"stage {args.stage} spends ascendancy points: pass --ascendancy")
    stages = [args.stage + asc, args.stage + "+clearsup" + asc]
    for st in stages:
        if not leveling.load(st, args.cls):
            print(f"collecting {st} for {args.cls} (first run takes a few minutes)...", file=sys.stderr)
            leveling.collect(st, [args.cls], verbose=args.verbose)
    cfg = {"off_weapon_factor": args.off_weapon}
    rows = leveling.rank(",".join(stages), args.cls, cfg)
    boss = leveling.rank_boss(",".join(stages), args.cls, cfg)
    # same skills on white packs only, for comparison with the campaign-mix ranking
    mixed = {m["skill"]: m["clear"] for m in
             leveling.rank(",".join(stages), args.cls, {**cfg, **leveling.WHITE_ONLY})}
    for m in rows:
        m["clear_mixed"] = mixed.get(m["skill"])

    def plain(ms):
        return [{k: (sorted(v) if isinstance(v, set) else v) for k, v in m.items()} for m in ms[:args.top]]
    emit(args, {"clear": plain(rows), "boss": plain(boss)},
         lambda _: render_leveling(rows, args.cls, ",".join(stages), args.top, boss))


def cmd_campaign(args):
    """Strongest pre-ascendancy skills per class start at a campaign stage."""
    r = scan.run_campaign(lambda: Engine(args.verbose), args.stage, top=args.top, classes=args.classes)
    emit(args, r, lambda r: render_campaign(r, args.stage))


def cmd_scan(args):
    with Engine(args.verbose) as eng:
        results = scan.run_scan(eng, tier=args.tier, skills=args.skills, allow_lineage=args.lineage,
                                progress=args.verbose)
    if args.out:
        Path(args.out).write_text(json.dumps(results, ensure_ascii=False))
    rows = scan.score(results)

    def render(rs):
        print(f"## PoB-only skill scan (tier={args.tier}, {len(rs)} skills with damage on template)")
        print("| # | skill | family | supported DPS | ramp | potential | z(fam) | flags | supports |\n|---|---|---|---|---|---|---|---|---|")
        for r in rs[: args.top]:
            print(f"| {r['rank']} | {r['skill']} | {r['family']} | {fmt(r['supported_dps'])} | x{r['ramp_factor']:.2f} | "
                  f"{fmt(r['potential_dps'])} | {r['z_in_family']:+.2f} | {' '.join(r['flags'])} | {', '.join(r['supports'])} |")
    emit(args, rows, render)


def cmd_export_build(args):
    """Write the in-game Build Planner file (.build) for a build."""
    with Engine(args.verbose) as eng:
        load(eng, args.build)
        res = eng.call("export_build", name=args.name, description=args.description)
    Path(args.out).write_text(res["build"], encoding="utf-8")
    print(f"wrote {args.out} (import in-game: Build Planner)")


def cmd_lift(args):
    """Skill x ascendancy: how much each ascendancy multiplies a skill (8 points spent greedily by PoB)."""
    with Engine(args.verbose) as eng:
        params = dict(scan.TIERS[args.tier])
        res = eng.call("ascendancy_lift", skills=args.skills, points=args.points, **params)["results"]

    def render(rs):
        for r in rs:
            print(f"## {r['skill']} (template DPS {fmt(r.get('baseDPS'))}; supports {', '.join(s['name'] for s in r.get('supports') or [])})")
            print("| ascendancy | lift | DPS after | nodes |\n|---|---|---|---|")
            for a in r.get("ascendancies", [])[: args.top]:
                if a.get("error"):
                    continue
                print(f"| {a['ascendancy']} | x{a['lift']:.2f} | {fmt(a['after'])} | {', '.join(a['nodes'])} |")
    emit(args, res, render)


def render_checkpoints(r):
    st = scan.STAGES[r["stage"]]
    sup = ", ".join(s["name"] for s in r.get("supports") or [])
    print(f"## Ascendancy checkpoints: {r['skill']} ({r['class']}) — level {st['level']}, gem level "
          f"{st['gemLevel']}, supports: {sup or 'none'}")
    print("\n| ascendancy | x DPS at 8 | 2 points | 4 points | 6 points | 8 points |\n|---|---|---|---|---|---|")
    for a in r["ascendancies"]:
        if a.get("error"):
            print(f"| {a['ascendancy']} | error | {a['error'][:60]} | | | |")
            continue
        cells = []
        for s in a["steps"]:
            nodes = ", ".join(s["nodes"]) or "—"
            gain = "no DPS gain" if s["no_gain"] else f"x{s['step_lift']:.2f}"
            cells.append(f"{nodes} ({gain})")
        print(f"| {a['ascendancy']} | x{a['lift']:.2f} | " + " | ".join(cells) + " |")
    print("\nEach step spends two points notable-first on the node that adds most DPS to this skill, on a class "
          "template with no passive tree or gear. \"no DPS gain\": no notable helps this skill there; take it "
          "for defence or utility, which is not scored. Conditions an ascendancy node sustains (e.g. Eldritch "
          "Empowerment's sacrifice) are assumed on. DPS counts a skill's DoT part where it has one (Essence Drain: "
          "the projectile hit plus the drain).")
    print("\nThis is a damage-only order, not the guides' order: guides often take a defensive or utility notable "
          "first. Against 20 frozen guide builds it matched the guide's first notable 6 times (random: 3.6, p 0.13) "
          "and the first two no better than random. Read it as \"what each notable adds to this skill's damage\".")


def cmd_checkpoints(args):
    """Ascendancy checkpoints for one skill: nodes and DPS after each trial, per ascendancy."""
    r = checkpoints.run(args.skill, args.cls, stage=args.stage, ascendancy=args.ascendancy, verbose=args.verbose)
    emit(args, r, render_checkpoints)


def render_switch(r):
    if r.get("error"):
        print(f"{r['skill']}: {r['error']}")
        return
    when = (f"usable from about level {r['playable_from']} ({r['act']})" if r.get("playable_from")
            else "drop level unknown (PoB gives the gem no tier)" if any(g.get("unknown") for g in r["gates"])
            else "not available from campaign gem drops")
    print(f"## Switch readiness: {r['skill']} ({r['class']}) — {when}")
    print("\n| gate | what | from level |\n|---|---|---|")
    for g in r["gates"]:
        print(f"| {g['gate']} | {g['detail']} | {g.get('level') or '—'} |")
    print("\nGates are read from game data: skill tier against poe2wiki's uncut-gem drop table by area level, the "
          "weapon types the skill accepts, the gem's attribute requirement, spirit reservation. Supports and "
          "spirit income are not checked. Against 16 frozen guide builds, no guide switched before this level "
          "and 13 switched in the same act (naive 'Act 1' baseline: 6). Guides switch later when the target "
          "also needs a respec, supports or a weapon with enough damage.")


# ---- survival section (docs/research/2026-11-30-survival-mechanics.md, section g). Templates state which PoB outputs
# are what; no number is compared with a constant and no template judges (G1d).
SV_WHEN = {"always": "always on", "taken": "on damage taken", "button": "on a button",
           "unhit": "only without being hit"}
SV_POOL = {"Life": "Life", "EnergyShield": "Energy Shield", "Ward": "Ward", "Mana": "mana"}


def sv_num(v) -> str:
    """A PoB amount rounded to 0.1, with thousands separators and no trailing ".0" (95.96 -> 96, 95.94 -> 95.9)."""
    s = f"{round(v, 1):,.1f}"
    return s[:-2] if s.endswith(".0") else s


def sv_secs(v) -> str:
    """A recharge delay as PoB has it, to 0.01 s (4 -> 4.0, 3.5714 -> 3.57)."""
    s = f"{v:.2f}"
    return s[:-1] if s.endswith("0") else s


def sv_when(row, sv) -> str:
    if row["when"] == "dealing":
        return f"on dealing damage (main skill, configured enemy: {sv.get('main_skill') or 'none'})"
    return SV_WHEN[row["when"]]


def sv_amount(row) -> str:
    v, unit = row["value"], row["unit"]
    if v is None:
        return "no life flask" if row["key"] == "LifeFlaskRecovery" else "not given by PoB"
    if unit == "/s":
        return f"{sv_num(v)}/s"
    if unit == "recoup":
        return f"{v:g}% of damage taken, over {row.get('seconds') or 8} s"
    if unit == "block":
        bc = row.get("block_chance")
        return f"{sv_num(v)} per block (`BlockChance` {'not given by PoB' if bc is None else format(bc, 'g') + '%'})"
    return f"{sv_num(v)} per {unit}"


def sv_share(row) -> str:
    return f"{100 * row['share']:.1f}% of {SV_POOL[row['pool']]}" if row.get("share") is not None else "—"


def sv_statement(st) -> str:
    share = "—" if st["share"] is None else f"{100 * st['share']:.0f}%"
    head = f"In PoB's numbers, {st['pool']} ({sv_num(st['amount'])}, {share} of life + Energy Shield)"
    if st["form"] == "recharge":
        return f"{head} returns only by recharge: {sv_secs(st['delay'])} s without interruption, then {sv_num(st['rate'])} per second."
    return f"{head} has no recovery row above 0."


def sv_hit_line(sv) -> str:
    vals = "; ".join(f"{h['type']} immune" if h["immune"] else
                     f"{h['type']} {'not given by PoB' if h['value'] is None else sv_num(h['value'])}"
                     for h in sv["max_hit"])
    line = f"Largest single hit taken, by damage type (`{{Type}}MaximumHitTaken`, ascending): {vals}."
    if sv["lowest"]:
        line += f" Lowest: {' / '.join(sv['lowest'])}"
        line += f", {sv['ratio']:.2f} of the next." if sv["ratio"] is not None else "."
    return line


def sv_enemy_line(sv) -> str:
    from .checkup import penalty_label
    e = sv["enemy"]
    pen = ", ".join(f"{t} {'not given by PoB' if v is None else format(v, 'g') + '%'}"
                    for t, v in e["penetration"].items())
    boss = f"{e['label']} {e['value_label'] or e['value']} (`{e['var']}`{', PoB default' if e['default'] else ''})"
    penalty = penalty_label(-60 if e["penalty"] is None else e["penalty"])
    return (f"Enemy setting PoB used: {boss}; enemy penetration (`{{Type}}EnemyPen`) {pen}; resistance penalty "
            f"{penalty}. Chance layers (block, evasion, deflection) are not in these numbers.")


def sv_recharge_rows(sv) -> list:
    rows, rc, lr = [], sv.get("recharge"), sv.get("life_recharge")
    note = " (PoB does not model what interrupts recharge)"
    if rc:
        if rc["on"]:
            rows.append((SV_WHEN["unhit"], "Energy Shield recharge", "EnergyShieldRechargeDelay, EnergyShieldRecharge",
                         f"starts {sv_secs(rc['delay'])} s after the last interruption, then {sv_num(rc['rate'])}/s; "
                         f"full from empty {rc['full']:.1f} s" + note, "—"))
        else:
            rows.append((SV_WHEN["unhit"], "Energy Shield recharge", "EnergyShieldRecharge", "off in PoB", "—"))
    if lr:
        when = (f"starts {sv_secs(lr['delay'])} s after the last interruption, then {sv_num(lr['rate'])}/s" + note
                if lr["delay"] is not None else f"{sv_num(lr['rate'])}/s")
        rows.append((SV_WHEN["unhit"], "life recharge", "EnergyShieldRechargeDelay, LifeRecharge", when, "—"))
    return rows


def sv_unmodelled_line(h) -> str:
    src = {"node": h["name"], "item": h["name"], "gem": f"gem {h['name']}", "config": "custom modifier (config)"}[h["source"]]
    if h["kind"] == "skill":
        return f"- skill {h['name']} (`{h['text']}`) — {src}"
    cond = f"; PoB applies this only with {h['condition']} ticked" if h.get("condition") else ""
    return f"- {h['text']} — {src}{cond}"


def render_survival(sv):
    print("\n### Survival (PoB's numbers)")
    print(sv_hit_line(sv))
    print(sv_enemy_line(sv))
    print()
    rows = [(sv_when(x, sv), x["label"], x["key"], sv_amount(x), sv_share(x)) for x in sv["rows"]]
    _table(("when", "recovery", "PoB key", "amount", "of its pool"), rows + sv_recharge_rows(sv))
    if sv["statements"]:
        print()
        for st in sv["statements"]:
            print(sv_statement(st))
    if sv["unmodelled"]:
        print("\nPresent but not in PoB's numbers:")
        for h in sv["unmodelled"]:
            print(sv_unmodelled_line(h))


def _penalty(r: dict) -> str:
    """The resistance penalty the check-up's resistances use, e.g. 'endgame -60%' (PoB's default)."""
    from .checkup import penalty_label
    v = (r.get("thresholds") or {}).get("penalty")
    return penalty_label(-60 if v is None else v)


# check-up verdict bands: NOISE is the support search's own acceptance threshold (a support must add more than 0.1%),
# REPORT the change the report calls out (2%)
NOISE, REPORT = 0.001, 0.02
# the owner's rule: below this character level the campaign is not over, and chaos resistance is not yet flagged
# (maps start around 65)
CAMPAIGN_END_LEVEL = 65
RESISTS = ("Fire", "Cold", "Lightning", "Chaos")

NOTES = {
    "value": "value = PoB DPS of the skill as the leveling ranking counts it: best hit part + best DoT part. \"main skill "
             "xN\" and \"<skill> value xN\" are multiples of that skill's value.",
    "alone": "Every xN is measured alone against the current character; gains are not additive. A next-passive row "
             "includes its shortest path from the current tree; rows are not additive when paths overlap, and attribute "
             "nodes on a path count as unchosen.",
    "clear": "Clear speed is the leveling ranking's pack model (pack of 6, every projectile and pierce reaching another "
             "monster): an estimate, not a PoB number, and not comparable with single-target DPS.",
    "borrow": "`*` = socketed in another skill now; whether one support gem can sit in two skills is not checked. "
              "\"without borrowed\" is the best set found without such supports.",
    "mana": "Mana is nonstop casting of the main skill only: PoB's mana cost per second against net regeneration; low "
            "mana = {low} of maximum. It ignores other skills, flasks, leech and mana on kill. PoB's cost per second is "
            "cost x cast speed, which overstates a fire-and-forget DoT.",
    "mana_fast": " A drain this fast means the build relies on leech, mana on hit or flasks.",
    "asc": "Conditions an ascendancy notable sustains are assumed on, as in checkpoints. A notable that needs mana (e.g. "
           "Unholy Might while not on low mana) loses that effect once mana runs low.",
    "asc_cost": " A changed mana cost comes from the notable's own text as PoB applies it under the build's configuration "
                "(e.g. a cost that applies \"if you have no Energy Shield\" counts unless PoB's \"Do you always have "
                "Energy Shield?\" option is ticked).",
    "gear": "Ordered by PoB's trade generator: each affix at a mid roll for that slot, ranked by the gain in {dps} + "
            "half-weighted EHP over a blank item (your current item removed); one affix at a time, not additive; mid "
            "roll spans all tiers, not capped by level; only affixes that can drop on the slot's base; Spirit and minion/ally "
            "affixes are not scored. A guide to what "
            "to pick up, not a price check. trade-query builds the search links.",
    "gear_def": " \"defence only\": the build has no DPS in PoB, so only EHP orders that slot.",
    "spirit": "Defensive buffs (e.g. Arctic Armour) and minions' own damage are not scored. A Spirit skill or a build "
              "setting that works through a PoB configuration option is measured with that option on and the rest of the "
              "build as exported: a check on, a list at its best value, a count at 1 and reported per unit (additive); "
              "how many stacks you keep up (the steady state) is not modelled. Blasphemy is measured with one curse at a "
              "time (it reserves Spirit per socketed curse, scaled by its supports; the cost shown is PoB's) and up to 2 "
              "supports on the curse, picked greedily within your free Spirit; a support that only widens area or "
              "duration reads as no gain. A PoB setting is measured on the plain pair, never with its supports.",
    "minion": "PoB counts no minion in your presence although you use {skills} (it only counts minion skills with a "
              "minion limit, e.g. not a sceptre's Skeletal Warrior); this check-up assumes one, so minion-draining "
              "supports such as Minion Pact are valued as in game.",
    "source": "PoB calculations on the imported character, except clear speed. Gem and support availability from drop "
              "tables by area level. `ele res` = elemental res (capped).",
}
NOTE_ORDER = ("value", "alone", "clear", "borrow", "mana", "asc", "gear", "spirit", "minion", "source")


def fx(m):
    """One multiplier format: x + 2 decimals; x1.00 only when PoB sees no effect (within NOISE)."""
    if m is None:
        return "—"
    if round(m, 2) == 1.0:
        if m > 1 + NOISE:
            return "<x1.01"
        if m < 1 - NOISE:
            return ">x0.99"
    return f"x{m:.2f}"


def _rate(v, signed=False):
    if signed:
        return "—" if abs(v) < 0.05 else f"{v:+.1f}/s"
    return f"{v:.1f}/s"


def _delta(v):
    return "—" if abs(v) < 0.5 else f"{v:+.0f}"


def _secs(t):
    return "within 1 s" if t < 1 else f"after {t:.1f} s" if t < 10 else f"after {t:.0f} s"


def _mana_line(m, short=False):
    """Mana sustain of the main skill as a short verdict: `sustained` / `low after N s` / `already low` /
    `no mana cost`. short=False adds the life cost to `no mana cost` (the Sustain table's `now` cell)."""
    if m["state"] == "no_cost":
        life = f" (life cost {m['life_cost_ps']:.0f}/s)" if m.get("life_cost_ps") and not short else ""
        return "no mana cost" + life
    if m["state"] == "sustained":
        return "sustained"
    if m["state"] == "already_low":
        return "already low"
    return "low " + _secs(m["secs_to_low"])


FEEL_NOTES = (
    "Counts come from PoB skill types (`Persistent`, `Triggered`, `InbuiltTrigger`, `UsedByTotem`, `UsedByProxy`, "
    "`Channel`, ...) and PoB's trigger fields; movement (dodge roll), positioning, cast animation and any trigger PoB "
    "does not mark are not counted.",
    "An `other` button may be situational (an extra damage skill, a totem placed by hand, an item-granted skill).",
    "The interval is PoB's calculated duration for the skill on this build and ignores refreshing early.",
    "Minion command skills (`CommandableMinion`) and Grim Feast-style optional actives are counted as the rules state.",
    "Blink replaces dodge roll: it is shown and marked \"replaces dodge roll\".",
    "Marks are consumed on activation, so a mark's interval is an upper bound.",
    "Play feel enters no value, score or ranking.",
)


def _feel_secs(v):
    return f"{v:.1f} s"


def _feel_interval(g):
    v = g.get("interval")
    return _feel_secs(v) if isinstance(v, (int, float)) else v


def _feel_why(g):
    """Why a group is one button of its kind, or always on; from the RPC's reason code and PoB's numbers."""
    if g["always_on"]:
        why = "; ".join(f"{s['name']}: {s['decided_by']}" for s in g["skills"])
    else:
        b = next(s for s in g["skills"] if s["name"] == g["button"] and s.get("kind"))
        kt = "`Cooldown` and `Duration` without `Damage`" if g.get("keep_type") == "Cooldown+Duration" \
            else f"`{g.get('keep_type')}`"
        dur, cd = b.get("duration"), b.get("cooldown")
        why = {
            "main": "the check-up's main group (highest value)",
            "channel": "`Channel`: held down",
            "invocation": "invocation: pressed to release the socketed skills",
            "totem": "places a totem",
            "other": "pressed by hand: no trigger, cooldown or keep-up type",
            "cooldown": f"cooldown {_feel_secs(cd) if cd else '—'}",
            "keep_up_no_cooldown": f"{kt}, duration {_feel_secs(dur) if dur else '—'}, no cooldown",
            "keep_up_outlasts_cooldown": f"{kt}, duration {_feel_secs(dur) if dur else '—'} >= cooldown "
                                         f"{_feel_secs(cd) if cd else '—'}",
            "keep_up_until_replaced": f"{kt}, no duration or cooldown",
            "cooldown_short_duration": f"{kt}, duration {_feel_secs(dur) if dur else '—'} < cooldown "
                                       f"{_feel_secs(cd) if cd else '—'}",
            "cooldown_no_duration": f"{kt}, cooldown {_feel_secs(cd) if cd else '—'}, no duration",
        }[g["reason"]]
        if g["reason"] != "main" and len(g["skills"]) > 1 and b["name"] != g["label"]:
            why = f"{b['name']}: {why}"
    if g.get("replaces_dodge"):
        why += "; replaces dodge roll"
    if g.get("item"):
        why += f"; item: {g['item']}"
    return why


def _feel_value(x, v):
    return ("on" if v else "off") if x["type"] == "check" else f"{v:g}"


def _feel_gain(x):
    """Last ÷ first sweep point with the range it covers, and the gain at the build's own value when it sets one."""
    a, b = x["first"]["value"], x["last"]["value"]
    rng = "off → on" if x["type"] == "check" else f"from {_feel_value(x, a)} to {_feel_value(x, b)}"
    txt = (fx(x["gain"]) if x.get("gain") is not None else "0 DPS at the first point,") + " " + rng
    if x.get("current") is not None:
        txt += f"; now {_feel_value(x, x['current'])}" + (f": {fx(x['gain_now'])}" if x.get("gain_now") is not None else "")
    return txt


def _feel_cell(t):
    return t.replace("|", "\\|") if isinstance(t, str) else t


def render_feel(fl, heading="### Play feel"):
    """The play feel section (gates FL6/FL9): buttons, the table per group, kept-up states, the mana verdict, notes."""
    print(f"\n{heading}")
    c = fl["counts"]
    print(f"Buttons: {fl['buttons']} (main {c['main']}, keep up {c['keep up']}, cooldown {c['cooldown']}, "
          f"channel {c['channel']}, other {c['other']}); always on: {fl['always_on']} groups; "
          f"keep-up casts per minute: {fl['keep_up_cpm']:.1f}.")
    _table(("group", "kind", "interval", "casts/min", "why"),
           [(_feel_cell(g["label"]), "always on" if g["always_on"] else g["kind"],
             "—" if g["always_on"] else _feel_interval(g),
             f"{g['casts_per_minute']:.1f}" if g.get("casts_per_minute") else "—", _feel_cell(_feel_why(g)))
            for g in fl["groups"]])
    skill = fl.get("main_skill") or "the main skill"
    if fl["states"]:
        print(f"\nKept-up states (PoB options that change {skill}; gain = {skill} DPS at the last ÷ first sweep point):")
        for x in fl["states"]:
            kept = f"kept by {x['kept_by']}" if x["kept_by"] else "how it is kept up is not modelled"
            print(f"- {x['label']} — {_feel_gain(x)}; {kept}")
    else:
        print(f"\nKept-up states: none (no PoB stack, stage or condition option changes {skill}).")
    if fl["enemy_states"]:
        print("Enemy state (not something the player keeps up):\n"
              + "\n".join(f"- {x['label']} — {_feel_gain(x)}" for x in fl["enemy_states"]))
    m = fl.get("sustain")
    if m and fl.get("sustain_skill"):
        print(f"Mana, {fl['sustain_skill']} nonstop: {_mana_line(m)}.")
    print("\nPlay feel notes:\n" + "\n".join(f"- {n}" for n in FEEL_NOTES))


def _feel_build_label(b):
    return f"{b['class']} / {b['ascendancy']}" if b.get("ascendancy") else (b.get("class") or "—")


def render_feel_compare(r):
    print("## Play feel (from PoB skill types; no ranking)")
    _table(("#", "class / ascendancy", "main skill", "buttons", "always-on groups", "keep-up casts/min",
            "kept-up states not modelled", "mana"),
           [(i, _feel_build_label(b), b.get("main_skill") or "—", b["buttons"], b["always_on"],
             f"{b['keep_up_cpm']:.1f}", b["not_modelled"],
             f"{b['sustain_skill']}: {_mana_line(b['sustain'])}" if b.get("sustain") and b.get("sustain_skill") else "—")
            for i, b in enumerate(r["builds"], 1)])
    for i, b in enumerate(r["builds"], 1):
        render_feel(b, heading=f"### {i}. {_feel_build_label(b)}: {b.get('main_skill') or 'no main skill'}")


def cmd_feel(args):
    """What each build asks the player to press and to keep up, side by side."""
    from . import checkup
    emit(args, {"builds": [checkup.feel_build(b, verbose=args.verbose) for b in args.builds]}, render_feel_compare)


def _table(head, rows):
    print("| " + " | ".join(head) + " |\n|" + "---|" * len(head))
    for row in rows:
        print("| " + " | ".join(str(c) if c not in (None, "") else "—" for c in row) + " |")


def _next_rows(nx):
    """Next-passive rows in table order: (best for, node). Same selection and order as the three groups always had;
    a notable picked by two groups is one row in its first group, naming both."""
    rows = nx["passives"]
    dmg = sorted((n for n in rows if n.get("mult") and n["mult"] > 1 + nx["noise"]),
                 key=lambda n: -(n["mult"] - 1) / n["cost"])[:5]
    tough = sorted((n for n in rows if n["life"] + n["es"] > 0), key=lambda n: -(n["life"] + n["es"]) / n["cost"])[:3]
    res = sorted((n for n in rows if n["res"] > 0), key=lambda n: -n["res"] / n["cost"])[:3]
    out, seen = [], {}
    for title, lst in (("main skill", dmg), ("life + ES", tough), ("resistances", res)):
        for n in lst:
            if n["id"] in seen:
                seen[n["id"]][0].append(title)
                continue
            seen[n["id"]] = ([title], n)
            out.append(seen[n["id"]])
    return [(", ".join(t), n) for t, n in out], dmg


def _render_next(nx, cite, after=None):
    """after: printed right after the Next passives table (the anoint section)."""
    def per_pt(n):
        m = n.get("mult")
        return f"+{100 * (m - 1) / n['cost']:.1f}%/pt" if m and m > 1 + nx["noise"] else "—"

    print("\n### Next passives (notables within 7 points)")
    rows, _ = _next_rows(nx)
    if not rows:
        print("No notable within 7 points adds to the main skill or to life, energy shield or resistances.")
    else:
        _table(("best for", "notable", "pts", "main skill", "per pt", "life", "ES", "ele res", "mana regen"),
               [(t, n["name"], n["cost"], fx(n.get("mult")), per_pt(n), _delta(n["life"]), _delta(n["es"]),
                 _delta(n["res"]), _rate(n.get("regen") or 0, signed=True)) for t, n in rows])
        print("\nEach group is sorted by its own gain per point " + cite("alone") + ".")
    if after:
        after()
    name = nx.get("ascendancyName")
    if not name or name == "None":
        return False
    print(f"\n### Next ascendancy trial ({name}, {nx['ascUsed']}/{nx['ascMax']} points spent)")
    if nx["ascUsed"] >= nx["ascMax"]:
        print("All ascendancy points are spent.")
        return False
    if not nx["ascendancy"]:
        print(f"No unallocated notable is reachable with the next {min(2, nx['ascMax'] - nx['ascUsed'])} point(s).")
        return False
    now_m = nx["sustain"]
    now_cost, cost_changed, rows = now_m["cost_ps"], False, []
    for n in sorted(nx["ascendancy"], key=lambda n: (-(n.get("mult") or 0), n["name"])):
        m = n["sustain"]
        cost = "unchanged"
        if m["state"] == "no_cost" and now_m["state"] != "no_cost":
            cost, cost_changed = f"none (now {_rate(now_cost)})", True
        elif m["state"] != "no_cost" and abs(m["cost_ps"] - now_cost) > 0.05:
            cost, cost_changed = f"{_rate(m['cost_ps'])} (now {_rate(now_cost)})", True
        rows.append((n["name"] + (" (valued without its option)" if n.get("multipleChoice") else ""), n["cost"],
                     fx(n.get("mult")), _delta(n["life"]), _delta(n["es"]), _delta(n["res"]),
                     _rate(n.get("regen") or 0, signed=True), cost, _mana_line(m, short=True)))
    _table(("notable", "pts", "main skill", "life", "ES", "ele res", "mana regen", "mana cost", "mana"), rows)
    print("\n" + cite("asc") + " " + cite("mana"))
    return cost_changed


ANOINT_NOTES = (
    "Each row is measured alone: the notable granted on the amulet with no path, against the build without the anoint "
    "it would replace; rows are not additive.",
    "Emotion prices are not looked up (no network).",
    "The recipe (three Liquid Emotions, in PoB's order) is PoB's data.",
    "Whether a corrupted or unique amulet can be instilled is not modelled.",
    "Level is the highest emotion's drop level, not a price; Potent emotions are marked `Potent`.",
    "A notable whose stats PoB parses only in part is measured only for what PoB parses.",
    "Conditional notables follow the export's configuration.",
)
ANOINT_ENCHANT_NOTE = ("This build counts allocated notables, so every row is measured with the amulet's "
                       "`Allocates <notable>` line itself (PoB does not count an anoint as an allocated notable).")
# the RPC's refusal (anoint_candidates `reason` "no-recipes"): the loaded tree has no node with a recipe
ANOINT_NO_RECIPES = "This build's passive tree ({tree}) has no anoint recipes in PoB's data; anoint advice is off."
ANOINT_NO_RECIPES_1_0 = "PoB 1.0 data has no anoint recipes yet; anoint advice is off."


def anoint_refused_line(a) -> str:
    if a.get("reason") != "no-recipes":
        return str(a.get("reason"))
    tree = a.get("treeVersion")
    return ANOINT_NO_RECIPES_1_0 if tree == "1_0" else ANOINT_NO_RECIPES.format(tree=tree)
ANOINT_CORRUPTED = "corrupted: can it still be instilled? not modelled"
ANOINT_ALSO = "can also be instilled; not ranked separately — the same list applies"
ANOINT_RESOLVES_ELSEWHERE = " (its name resolves to another node in PoB)"


def _anoint_recipe(x):
    return " + ".join(e["name"] for e in x.get("recipe") or []) or "—"


def _anoint_level(x):
    lvl = x.get("level")
    if lvl is None:
        return "—"
    return f"{lvl}, Potent" if x.get("potent") else str(lvl)


def _anoint_current(a):
    """The current-anoint line(s) of the section."""
    am = a["amulet"]
    if not am["filled"]:
        return ["No amulet equipped: every row is measured on the build as is and needs an amulet."]
    def one(x):
        if x.get("unresolved"):
            return f"`{x['unresolved']}` (not a notable PoB resolves; not measured)"
        return f"{x['name']} {fx(x.get('mult'))} ({_anoint_recipe(x)}; level {_anoint_level(x)})"
    lines = []
    anoints = a.get("anoints") or []
    slots = f" ({am['slots']} instill slots)" if am["slots"] > 1 else ""
    if not anoints:
        lines.append(f"Amulet: {am['name']}{slots}; no anoint: every row is measured on the build as is.")
    elif len(anoints) == 1 and am["slots"] == 1:
        x = anoints[0]
        tail = "; every row replaces it." if a.get("replaced") else "; every row is measured on the build as is."
        lines.append(f"Amulet: {am['name']}; current anoint: {one(x)}{tail}")
    else:
        lines.append(f"Amulet: {am['name']}{slots}; anoints: " + "; ".join(one(x) for x in anoints) + ".")
        if a.get("free_slot"):
            lines.append("An instill slot is free: every row is measured on top of the build as is.")
        elif a.get("replaced"):
            lines.append(f"Every slot is full: every row replaces the lowest-multiple anoint, {a['replaced']}.")
    if am.get("corrupted"):
        lines.append(f"Note: {ANOINT_CORRUPTED}.")
    return lines


ANOINT_BELOW = " (not above current)"


def _anoint_below(a, x) -> bool:
    """A shown main-skill row that replaces the current anoint without beating it."""
    return bool(a.get("replaced")) and "main skill" in x.get("best_for", []) and x.get("beats_current") is False


def unresolved_lines(r) -> list[str]:
    """One line per socket group whose skill gem PoB did not resolve (never measured, its supports not judged)."""
    out = []
    for u in r.get("unresolved_groups") or []:
        sup = f"; its supports ({', '.join(u['supports'])}) are not judged" if u.get("supports") else ""
        out.append(f"Group {u['index']}: {', '.join(u['names'])}: gem not found in PoB data; not measured{sup}.")
    return out


def render_anoint(a, heading="### Anoint (amulet)"):
    """The anoint section (gates AN6/AN7/AN9/AN12): the current anoint, the shown rows, the unmeasured line, notes."""
    print(f"\n{heading}")
    if a.get("refused"):
        print(anoint_refused_line(a))
        return
    for line in _anoint_current(a):
        print(line)
    for o in a.get("also_instillable") or []:
        print(f"{o['slot']}: {o['name']} {ANOINT_ALSO}.")
    rows = a.get("rows") or []
    skill = a.get("main_skill") or "the main skill"
    if not rows:
        print(f"No anointable notable adds to {skill} or to life, energy shield or resistances.")
    else:
        _table(("best for", "notable", "main skill", "life", "ES", "ele res", "mana regen", "recipe", "level",
                "tree pts"),
               [(", ".join(x["best_for"]), x["name"] + (ANOINT_RESOLVES_ELSEWHERE if x.get("name_unresolved") else ""),
                 fx(x.get("mult")) + (ANOINT_BELOW if _anoint_below(a, x) else ""),
                 _delta(x["life"]), _delta(x["es"]), _delta(x["res"]),
                 _rate(x.get("regen") or 0, signed=True), _anoint_recipe(x), _anoint_level(x),
                 x.get("path") if x.get("path") is not None else "—") for x in rows])
        print(f"\nMain skill = {skill} value; {a['candidates']} notables can be instilled, the main-skill group is "
              "sorted by its multiple, the others by their own gain.")
        if any(_anoint_below(a, x) for x in rows):
            print(f"`{ANOINT_BELOW.strip()}` = this notable does not beat the anoint it would replace.")
    if a.get("unmeasured"):
        print(f"{a['unmeasured']} notables PoB cannot calculate (not ranked): " + ", ".join(a["unmeasured_names"]) + ".")
    notes = list(ANOINT_NOTES) + ([ANOINT_ENCHANT_NOTE] if a.get("mode") == "enchant" else [])
    print("\nAnoint notes:\n" + "\n".join(f"- {n}" for n in notes))


def cmd_anoint(args):
    """Which notable to instill on the amulet, measured on the build's main skill."""
    from . import checkup
    emit(args, checkup.anoint_build(args.build, top=args.top, verbose=args.verbose), render_anoint)


COMPARE_NOTES = (
    "Values are PoB's calculations on the build as exported; each slot is measured alone, the item swapped in "
    "against the build as is.",
    "The main skill is the check-up's (its highest-value socket group).",
    "Conditional modifiers follow the export's configuration.",
    "Only the English client's copy text is read.",
    "A flask or charm is measured as PoB's item tooltip measures it: activated on top of the build as exported, "
    "beside the flasks and charms the export marks active; the equipped ones are named for reference, not replaced.",
    "A jewel is measured in every allocated passive-tree socket and every item jewel socket that takes it, in PoB's "
    "slot order (not ranked); tree sockets are numbered as PoB numbers them.",
    "PoB counts an item's stats even when its requirements are unmet.",
    "Full DPS counts only the skills marked for Full DPS in the export.",
    "A main skill granted by the replaced item reads 0.",
)
COMPARE_RES = {"Fire": "fire", "Cold": "cold", "Lightning": "lightning", "Chaos": "chaos"}
COMPARE_ATTR = {"Str": "Str", "Dex": "Dex", "Int": "Int", "Level": "level"}


def _cfin(v) -> bool:
    """A finite number (the RPC sends infinity and NaN as null; a hand-made dict may hold them as floats)."""
    return isinstance(v, (int, float)) and math.isfinite(v)


def _cdelta(v):
    """_delta for the compare rows: null, infinity or NaN print as —, never raise."""
    return _delta(v) if _cfin(v) else "—"


def _cint(v):
    return f"{v:.0f}" if _cfin(v) else "—"


def _cfx(v):
    return fx(v) if _cfin(v) else "—"


def _compare_equipped(x):
    s = x.get("equipped") or "empty"
    off = x.get("offhand")
    if off:
        s += f"; {off.get('slot')}: {off.get('name')} {off.get('note')}"
    return s


def _compare_res(x):
    """Resistances whose value, over-cap amount or below-max state changes."""
    out = []
    for r in x.get("resists") or []:
        b, a = r.get("before"), r.get("after")
        ob, oa = r.get("overcap_before"), r.get("overcap_after")
        oc = ob != oa
        if b == a and not oc and not r.get("below_max"):
            continue
        s = f"{COMPARE_RES.get(r.get('type'), r.get('type'))} {_cint(b)}→{_cint(a)}%"
        if oc:
            s += f" (over cap {_cint(ob)}→{_cint(oa)})"
        if r.get("below_max"):
            s += f", now below max {_cint(r.get('max_after'))}%"
        out.append(s)
    return "; ".join(out)


def _compare_attrs(x):
    return ", ".join(f"{k.capitalize()} {x[k]['delta']:+.0f}" for k in ("str", "dex", "int")
                     if _cfin((x.get(k) or {}).get("delta")) and abs(x[k]["delta"]) >= 0.5)


def _compare_reqs(x):
    rq = x.get("requirements") or {}
    out = []
    for r in rq.get("own") or []:
        if not r.get("met"):
            who = "character level" if r.get("attr") == "Level" else "after the swap"
            out.append(f"unmet: needs {COMPARE_ATTR.get(r.get('attr'), r.get('attr'))} {_cint(r.get('req'))}, "
                       f"{who} {_cint(r.get('have'))}")
    for r in rq.get("unmet") or []:
        what = f"{r.get('name')} (gem)" if r.get("kind") == "gem" else f"{r.get('slot')}: {r.get('name')}"
        out.append(f"{what} becomes unmet: needs {r.get('attr')} {_cint(r.get('req'))}, "
                   f"after the swap {_cint(r.get('have'))}")
    return "; ".join(out)


def _compare_maxhit(x):
    out = []
    for m in x.get("max_hit") or []:
        t = "phys" if m.get("type") == "Physical" else COMPARE_RES.get(m.get("type"), m.get("type"))
        if m.get("immune_before") or m.get("immune_after"):
            if m.get("immune_before") and m.get("immune_after"):
                continue
            b = "immune" if m.get("immune_before") else (fmt(m["before"]) if _cfin(m.get("before")) else "—")
            a = "immune" if m.get("immune_after") else (fmt(m["after"]) if _cfin(m.get("after")) else "—")
            out.append(f"{t} {b}→{a}")
        elif _cfin(m.get("delta")) and abs(m["delta"]) >= 0.5:
            out.append(f"{t} {m['delta']:+.0f}")
    return ", ".join(out)


def _compare_move(x):
    d = (x.get("movement") or {}).get("delta")
    return "—" if not _cfin(d) or abs(d) < 0.0005 else f"{d * 100:+.1f}%"


def _compare_slot(x):
    """The row's slot: a toggled flask or charm, a jewel socket (tree sockets numbered as PoB numbers them), or the
    slot's name."""
    if x.get("kind") == "toggle":
        return "activate this charm" if x.get("slot") == "Charm" else f"activate this flask ({x.get('slot')})"
    s = x.get("socket") or {}
    if s.get("kind") == "tree":
        return f"jewel socket {s.get('index')}"
    if s.get("kind") == "item":
        return f"{s.get('parent')} socket {s.get('index')}"
    return x.get("slot")


def _compare_equipped_items(x):
    """A toggle row's equipped flasks or charms, named for reference."""
    items = x.get("equipped_items") or []
    if not items:
        return "none equipped"
    return "; ".join(f"{e.get('slot')}: {e.get('name')} ({'active' if e.get('active') else 'not active'})"
                     for e in items)


def _no_change(x) -> bool:
    """Every number the row carries is the same before and after (phase 3b: "no change in the values shown")."""
    pairs = [(x.get("value_before"), x.get("value_after")),
             ((x.get("full_dps") or {}).get("before"), (x.get("full_dps") or {}).get("after")),
             ((x.get("spirit_unreserved") or {}).get("before"), (x.get("spirit_unreserved") or {}).get("after"))]
    pairs += [((x.get(k) or {}).get("before"), (x.get(k) or {}).get("after"))
              for k in ("ehp", "life", "es", "mana", "str", "dex", "int", "spirit", "movement")]
    pairs += [((r.get("before"), r.get("overcap_before"), r.get("missing_before")),
               (r.get("after"), r.get("overcap_after"), r.get("missing_after"))) for r in x.get("resists") or []]
    pairs += [((m.get("before"), m.get("immune_before")), (m.get("after"), m.get("immune_after")))
              for m in x.get("max_hit") or []]
    return all(b == a for b, a in pairs)


def _compare_row_notes(x):
    """The sentences under the tables for one row: the active same item, a full charm limit, nothing changed."""
    out = []
    if x.get("already_active"):
        out.append(f"An item with this name is active in {x['already_active']}.")
    ce = x.get("charms_empty") or {}
    # active charms fill the limit (a limit of 0 counts no charm at all and gets no sentence)
    if ce.get("before") == 0 and any(e.get("active") for e in x.get("equipped_items") or []):
        out.append("The build's charm slots are all in use; PoB counts this charm ahead of the equipped ones.")
    if (x.get("kind") == "toggle" or x.get("socket")) and _no_change(x):
        out.append("No change in the values shown.")
    return out


def _compare_title(r):
    """The item's name; PoB names a rare `<name>, <base>`, so the base is added only when the name lacks it."""
    name, base = r.get("name"), r.get("base")
    return name if not base or (name and str(name).endswith(str(base))) else f"{name} ({base})"


def render_compare(r):
    """The compare command (gates IC5/IC6/IC8): one row per slot, the slots not compared, the notes."""
    if not r.get("parsed"):
        for m in r.get("messages") or []:
            print(m)
        return
    print(f"### Compare: {_compare_title(r)}")
    skill = r.get("main_skill") or "the main skill"
    if r.get("unparsed_lines"):
        print("PoB did not parse: " + "; ".join(f"`{s}`" for s in r["unparsed_lines"]) + " (not counted).")
    rows = r.get("slots") or []
    if rows:
        def main_cell(x):
            return "error: " + str(x["error"]) if x.get("error") else _cfx(x.get("mult"))

        def g(x, k):
            return (x.get(k) or {}).get("delta")
        ok = [x for x in rows if not x.get("error")]
        _table(("slot", "equipped", "main skill", "Full DPS", "EHP", "life", "ES", "mana", "resistances", "attributes",
                "requirements"),
               [(_compare_slot(x), _compare_equipped_items(x) if x.get("kind") == "toggle" else _compare_equipped(x),
                 main_cell(x)) + (("",) * 8 if x.get("error") else (
                   "n/a" if not _cfin((x.get("full_dps") or {}).get("ratio")) else fx(x["full_dps"]["ratio"]),
                   _cdelta(g(x, "ehp")), _cdelta(g(x, "life")), _cdelta(g(x, "es")), _cdelta(g(x, "mana")),
                   _compare_res(x), _compare_attrs(x), _compare_reqs(x)))
                for x in rows])
        if ok:
            print()
            _table(("slot", "max hit taken", "Spirit", "unreserved Spirit", "movement speed"),
                   [(_compare_slot(x), _compare_maxhit(x), _cdelta(g(x, "spirit")),
                     _cint((x.get("spirit_unreserved") or {}).get("after")), _compare_move(x))
                    for x in ok])
        notes = [f"{_compare_slot(x)}: {n}" for x in ok for n in _compare_row_notes(x)]
        if notes:
            print("\n" + "\n".join(notes))
        print(f"\nMain skill = {skill} value multiple (after / before); Full DPS = ratio (n/a when the build's Full DPS "
              "is 0); EHP, life, ES, mana, attributes and max hit taken = after minus before.")
    for s in r.get("skipped") or []:
        print(f"Not compared: {s['slot'] + ': ' if s.get('slot') else ''}{s.get('reason')}.")
    print("\nCompare notes:\n" + "\n".join(f"- {n}" for n in COMPARE_NOTES))


def cmd_compare(args):
    """A copied item (file or stdin) against the build, per slot it can go in."""
    from . import checkup
    raw = sys.stdin.read() if args.item == "-" else Path(args.item).read_text(encoding="utf-8-sig")
    emit(args, checkup.compare_build(args.build, raw, verbose=args.verbose), render_compare)


def _support_diff(sc):
    cur = list(sc.get("current") or [])
    best = [p["name"] for p in sc["best"]]
    star = {p["name"] for p in sc["best"] if p.get("elsewhere")}
    add = " + ".join(n + ("*" if n in star else "") for n in best if n not in cur)
    out = " + ".join(n for n in cur if n not in best)
    if not add:
        return f"supports: remove {out}"
    return f"supports: {out} -> {add}" if out else f"supports: add {add}"


def _merged(checks):
    """Boss and clear recommend the same set (both above or both below the report band): one row."""
    sets = {obj: frozenset(p["name"] for p in sc["best"]) for obj, sc in checks.items()}
    side = lambda sc: bool(sc.get("mult") and sc["mult"] > 1 + REPORT)
    return len(checks) == 2 and len(set(sets.values())) == 1 and len({side(sc) for sc in checks.values()}) == 1


def _names(picks, star=True):
    return " + ".join(p["name"] + ("*" if star and p.get("elsewhere") else "") for p in picks)


GEAR_FEW = 3   # fewer affixes than this on a slot: say why the list is short


def _gear_base(s):
    """Slot label suffix: the equipped base's PoB type (its subtype where the type only repeats the slot), or empty."""
    if s.get("empty"):
        return " (empty)"
    ty, sub = s.get("type"), s.get("subType")
    if ty and not s["slot"].startswith(ty):
        return f" ({ty})"
    return f" ({sub})" if sub else ""


def _setting_gain(c, plain):
    """A configuration-dependent value: a count per unit (additive, against the plain value), else a multiplier."""
    if c["type"] in ("count", "countAllowZero", "integer"):
        cap = f" (max {c['max']})" if c.get("max") else ""
        return f"+{100 * (c['mult'] - c.get('refMult', plain)):.1f}% per {c.get('unit') or 'unit'}{cap}"
    return ("up to " if c["type"] == "list" else "") + fx(c["mult"])


def _setting_when(c):
    if c["type"] in ("count", "countAllowZero", "integer"):
        extra = f" (with {', '.join(chr(39) + w + chr(39) for w in c['with'])} on)" if c.get("with") else ""
        return f" of '{c['label']}'{extra}"
    if c["type"] == "list":
        return f" when '{c['label']}' = {c['value']}"
    return f" when '{c['label']}' is on"


SETTING_FLAGS = 6   # build-level PoB-setting flags printed in Flags; the rest only in Sustain and defences


def _setting_size(c):
    """Gain of a build-level setting at its measured value, for ordering flags."""
    if c["type"] in ("count", "countAllowZero", "integer"):
        return c["mult"] - c.get("refMult", 1.0)
    return c["mult"] - 1.0


def _setting_flag(c, who):
    state = "empty" if c["type"] != "check" else "off"
    by = f" though {', '.join(c['sources'])} uses it" if c.get("sources") else ""
    if c.get("ascendancyNode"):
        text = (f"PoB setting '{c['label']}' is {state}: {c['ascendancyNode']} does it on every use in game; tick it "
                f"in PoB — {who} values here are {fx(c['mult'])} low while it is off")
    else:
        text = f"PoB setting '{c['label']}' is {state}{by}: {who} value {_setting_short(c, 1.0)}"
    if c.get("spirit_sources"):
        text += "; Spirit skills that also apply it: " + ", ".join(
            f"{x['name']} ({x['spirit']:.0f} Spirit)" for x in c["spirit_sources"])
    return text + "."


def _setting_short(c, plain):
    """The gain alone, for rows that already name the setting."""
    tail = "" if c["type"] in ("count", "countAllowZero", "integer") else \
        f" at {c['value']}" if c["type"] == "list" else " when on"
    return _setting_gain(c, plain) + tail


def _setting_watch(c):
    if c["type"] in ("count", "countAllowZero", "integer"):
        return f"at 1 of PoB setting '{c['label']}'"
    return f"needs PoB setting '{c['label']}'"


def _gem_cap(r, g):
    """Highest gem level the check-up offers for this group: the drop cap, and PoB's character-level requirement."""
    return min(r["gem_max"], (g.get("levels") or {}).get("usable") or r["gem_max"])


def _do_now_flags(r):
    """The Do now rows and the Flags, as both the report and the guide print them: value rows + clear rows, the clear
    rows, the flags, the dead supports and the PoB-setting flags in size order."""
    level = r["level"]
    nx, main = r.get("next"), r["main"]
    big = lambda m: bool(m and m > 1 + REPORT)

    # ---- Do now: rows grouped by the measure they are multiples of
    value_groups, clear_rows = [], []
    for i, g in enumerate(main):
        measure = f"{g['skill']} value"
        rows = []
        checks = g.get("support_checks") or {}
        boss, clear = checks.get("boss"), checks.get("clear")
        merged = boss and clear and _merged(checks)
        if boss and big(boss.get("mult")):
            watch = []
            if boss.get("own"):
                watch.append(f"{fx(boss['own'].get('mult'))} without the borrowed support")
            if merged:
                watch.append(f"clear speed {fx(clear.get('mult'))} (estimate)")
            rows.append((measure, _support_diff(boss), "gem swap", boss["mult"], "; ".join(watch) or "—"))
        if clear and not merged and not clear.get("unscored") and big(clear.get("mult")):
            clear_rows.append((f"{g['skill']} clear speed (estimate)", _support_diff(clear), "gem swap", clear["mult"],
                               f"single-target {fx(clear.get('dpsMult'))}"))
        lv = [e for e in ((g.get("levels") or {}).get("rows") or []) if big(e.get("mult"))]
        if lv and not g.get("source"):
            e = max(lv, key=lambda e: e["mult"])
            rows.append((measure, f"gem level {e['level']}", f"uncut gem level {e['level']}", e["mult"], "—"))
        if i == 0 and nx:
            for n in [n for n in _next_rows(nx)[1] if big(n.get("mult"))][:5]:
                watch = ", ".join(f"{k} {_delta(n[v])}" for k, v in (("life", "life"), ("ES", "es")) if n[v] <= -0.5)
                rows.append((measure, f"passive: {n['name']}", f"{n['cost']} pts", n["mult"], watch or "—"))
            name = nx.get("ascendancyName")
            asc = [n for n in nx.get("ascendancy") or [] if big(n.get("mult"))]
            if name and name != "None" and nx["ascUsed"] < nx["ascMax"] and asc:
                n = sorted(asc, key=lambda n: (-n["mult"], n["name"]))[0]
                st = n["sustain"]["state"]
                watch = "—"
                if st not in ("sustained", "no_cost"):
                    regen = _rate(n.get("regen") or 0, signed=True)
                    watch = (f"mana regen {regen}, " if regen != "—" else "") + _mana_line(n["sustain"], short=True)
                rows.append((measure, f"ascendancy: {n['name']}", f"next trial, {n['cost']} pts", n["mult"], watch))
            if r.get("spirit_options"):
                o = r["spirit_options"][0]
                c = max(o.get("config") or [], key=lambda c: c["mult"], default=None)
                bl = o.get("blasphemy") or {}
                sup = (bl.get("supports") or [None])[-1]
                def bl_watch(row_mult, extra=None, elsewhere=False):
                    w = [extra] if extra else []
                    if o.get("hand_mult") is not None and o["hand_mult"] >= row_mult:
                        w.append(f"cast by hand: {fx(o['hand_mult'])} for no Spirit while the curse is up")
                    if bl.get("replaced"):
                        w.append(f"replaces {', '.join(bl['replaced'])} (curse limit)")
                    if elsewhere:
                        w.append("a support already socketed in another group")
                    return "; ".join(w) or "—"
                repl = bl_watch(o["mult"]) if bl else "—"
                # a support set and a PoB setting are never combined in one number
                if sup and sup["mult"] > o["mult"] and sup["mult"] >= (c["mult"] if c else 0) and big(sup["mult"]):
                    names = " + ".join(x["name"] for x in bl["supports"])
                    rows.append((measure, f"Spirit: {o['name']} + {names}", f"{sup['spirit']:.0f} Spirit", sup["mult"],
                                 bl_watch(sup["mult"], elsewhere=any(x.get("elsewhere") for x in bl["supports"]))))
                elif c and c["mult"] > o["mult"] and big(c["mult"]):
                    rows.append((measure, f"Spirit: {o['name']}", f"{o['spirit']:.0f} Spirit", c["mult"],
                                 bl_watch(c["mult"], _setting_watch(c)) if bl else _setting_watch(c)))
                elif o["mult"] > 1.01:
                    rows.append((measure, f"Spirit: {o['name']}", f"{o['spirit']:.0f} Spirit", o["mult"], repl))
        rows.sort(key=lambda x: -x[3])
        value_groups.extend(rows)
    do_rows = value_groups + clear_rows

    # ---- Flags (fixed order, each only when true)
    flags = []
    th = (r.get("thresholds") or {}).get("resists") or {}
    dups = (r.get("minions") or {}).get("duplicates") or []
    if dups:
        flags.append("Duplicate socket groups disabled for this check-up (delete them in PoB): "
                     + ", ".join(f"{d['skill']} group{'s' if len(d['disabled']) > 1 else ''} "
                                 + ", ".join(str(i) for i in d["disabled"]) for d in dups) + ".")
    for g in main:
        if g.get("statSetShown"):
            flags.append(f"{g['skill']}: PoB shows the stat set '{g['statSetShown']}'; the check-up values the skill from "
                         "its stat sets as the leveling ranking does (first set plus the best DoT set), so its numbers "
                         "differ from PoB's panel; the gear affix list still follows PoB's selected set.")
    if nx and main and nx["sustain"]["state"] in ("drains", "already_low"):
        m = nx["sustain"]
        flags.append(f"Mana: {main[0]['skill']} is already at low mana." if m["state"] == "already_low" else
                     f"Mana: {main[0]['skill']} reaches low mana {_secs(m['secs_to_low'])} of nonstop casting.")
    low_res = [e for e in RESISTS if e in th and (th[e].get("missing") or 0) > 0
               and not (e == "Chaos" and level < CAMPAIGN_END_LEVEL)]
    if low_res:
        flags.append(f"Resistances below cap at the {_penalty(r)} penalty: "
                     + ", ".join(f"{e} {th[e]['value']:.0f}%" for e in low_res) + ".")
    unmet = r.get("unmet_requirements") or []
    if unmet:
        flags.append("Gear whose attribute requirement is not met (PoB counts it, the game does not until it is met; "
                     "'have' includes what these items give): "
                     + "; ".join(f"{u['slot']} {u['name']} needs {u['attr']} {u['req']:.0f}, have {u['have']:.0f}"
                                 for u in unmet) + ".")
    t = r.get("tree")
    expected = max(0, level - 1)
    if t and t["allocated"] < expected:
        flags.append(f"Unspent passive points: {t['allocated']} allocated, levels alone give {expected}.")
    for g in main:
        cap = _gem_cap(r, g)
        if not g.get("source") and not (g.get("levels") or {}).get("rows") and g["level"] > cap:
            flags.append(f"{g['skill']} is gem level {g['level']}, above the level-{cap} cap for this "
                         "character level (a planner export?).")
    dead = []
    for g in main:
        checks = g.get("support_checks") or {}
        recommended = {p["name"] for sc in checks.values() for p in sc.get("best") or []}
        scored = [sc for sc in checks.values() if not sc.get("unscored")]
        already = bool(scored) and all(not big(sc.get("mult")) for sc in scored)
        for s in g["supports"]:
            m = s.get("mult")
            if not m or m > 1 + NOISE or s["name"] in recommended:
                continue
            costs = m < 1 - REPORT
            what = "costs single-target DPS" if costs else "no effect on this skill in PoB"
            advice = (f"no better support found at tier <= {r['support_tier']}" if already
                      else "swap it (see best set)" if costs else "swap it")
            dead.append((g["skill"], s["name"], fx(m), f"{what}; {advice}"))
            flags.append(f"{s['name']} costs {g['skill']} single-target DPS ({fx(m)})." if costs
                         else f"Dead support: {s['name']} on {g['skill']} ({fx(m)}).")
    free = r.get("spirit_free")
    who = main[0]["skill"] if main else "the main skill"
    spirit_fed = any(c.get("spirit_sources") for c in r.get("config_flags") or [])
    if free is not None and free < 0:
        flags.append(f"Spirit over-reserved by {-free:.0f}.")
    elif (free and free > 0 and main and r.get("spirit_checked", True) and not r.get("spirit_options")
          and not spirit_fed):
        flags.append(f"{free:.0f} Spirit unreserved and no Spirit skill by this level raises the main skill.")
    setting_flags = sorted(r.get("config_flags") or [], key=lambda c: -_setting_size(c))
    for c in setting_flags[:SETTING_FLAGS]:
        flags.append(_setting_flag(c, who))
    if len(setting_flags) > SETTING_FLAGS:
        flags.append(f"+{len(setting_flags) - SETTING_FLAGS} more PoB settings in Sustain and defences.")
    jewels = (nx or {}).get("jewels") or []
    if jewels:
        flags.append(f"{len(jewels)} allocated jewel socket has no jewel." if len(jewels) == 1 else
                     f"{len(jewels)} allocated jewel sockets have no jewel.")
    return {"do_rows": do_rows, "clear_rows": clear_rows, "flags": flags, "dead": dead,
            "setting_flags": setting_flags}


def render_checkup(r):
    level = r["level"]
    nx, main, groups = r.get("next"), r["main"], r["groups"]
    used = set()

    def cite(key):
        used.add(key)
        return f"[{key}]"

    big = lambda m: bool(m and m > 1 + REPORT)
    print(f"## Leveling check-up — level {level}")
    print(f"Caps by this level: uncut gems to level {r['gem_max']}, supports to tier {r['support_tier']}.")

    s = _do_now_flags(r)
    do_rows, clear_rows, flags, dead = s["do_rows"], s["clear_rows"], s["flags"], s["dead"]
    setting_flags, stars = s["setting_flags"], False
    print("\n### Do now")
    if do_rows:
        _table(("measure", "change", "cost", "gain", "watch"), [(a, b, c, fx(d), e) for a, b, c, d, e in do_rows])
        stars = any("*" in x[1] for x in do_rows)
        line = ("\nRows are ranked inside one measure only; measures are not comparable with each other " + cite("value")
                + (" " + cite("clear") if clear_rows or any("clear speed" in x[4] for x in do_rows) else "") + ". "
                + "Each gain is measured alone " + cite("alone") + ".")
        if stars:
            line += " `*` " + cite("borrow") + "."
        print(line)
    else:
        print("Nothing measured adds more than 2% to a checked skill.")

    th = (r.get("thresholds") or {}).get("resists") or {}
    t = r.get("tree")
    expected = max(0, level - 1)
    free = r.get("spirit_free")
    who = main[0]["skill"] if main else "the main skill"
    spirit_fed = any(c.get("spirit_sources") for c in r.get("config_flags") or [])
    jewels = (nx or {}).get("jewels") or []
    if flags:
        print("\nFlags:\n" + "\n".join(f"- {f}" for f in flags))
    else:
        print("\nFlags: none.")

    # ---- Skills
    print("\n### Skills")
    if not groups:
        print("No socketed skill deals damage in PoB yet, so there is nothing to compare.")
    else:
        rows = []
        main_idx = {g.get("index") for g in main} - {None}
        for g in groups:
            is_main = any(g is m for m in main) or g.get("index") in main_idx
            if not is_main:
                up = "—"
            elif g.get("source"):
                up = "item-granted, no gem to level"
            elif (g.get("levels") or {}).get("rows"):
                up = ", ".join(f"{e['level']} -> {fmt(e['value'])} ({fx(e['mult'])})" for e in g["levels"]["rows"])
            elif g["level"] > _gem_cap(r, g):
                up = f"above cap {_gem_cap(r, g)}; valued at the socketed level"
            else:
                up = "at cap"
            sup = ", ".join(f"{s['name']} {fx(s.get('mult'))}" for s in g["supports"]) or "none"
            rows.append((g["skill"], g["level"], fmt(g["value"]), up, sup))
        _table(("skill", "gem lvl", "value", "gem upgrade", "supports (what each adds)"), rows)
    for line in unresolved_lines(r):
        print("\n" + line)
    if (r.get("minions") or {}).get("assumedOne"):
        print("\nOne minion assumed " + cite("minion") + ".")
    if r.get("feel"):
        render_feel(r["feel"])

    # ---- Supports
    print(f"\n### Supports (top {len(main)} skills)")
    if not main:
        print("No skill to check.")
    else:
        rows, star_any = [], False
        for g in main:
            checks = g.get("support_checks") or {}
            boss, clear = checks.get("boss"), checks.get("clear")
            if boss and clear and _merged(checks):
                cur = " + ".join(boss.get("current") or []) or "none"
                if big(boss.get("mult")):
                    st = fx(boss["mult"])
                    if clear.get("dpsMult") and fx(clear["dpsMult"]) != st:
                        st += f" (pack model {fx(clear['dpsMult'])})"
                    own, cown = boss.get("own"), clear.get("own")
                    wo = f"{fx(own.get('mult'))}: {_names(own['best'], False)}" if own else ""
                    if cown:   # the clear set without borrowed supports: its clear speed, and its names when they differ
                        same = own and {p["name"] for p in own["best"]} == {p["name"] for p in cown["best"]}
                        cs = f"clear speed {fx(cown.get('mult'))}" + ("" if same else f": {_names(cown['best'], False)}")
                        wo = f"{wo} ({cs})" if same else "; ".join(x for x in (wo, cs) if x)
                    rows.append((g["skill"], "clearing + bosses", cur, _names(boss["best"]), fx(clear.get("mult")), st,
                                 wo or "—"))
                    star_any |= any(p.get("elsewhere") for p in boss["best"])
                else:
                    pair = f" (scored as {clear['pair']})" if clear.get("pair") else ""
                    rows.append((g["skill"], "clearing + bosses", cur, "= now" + pair, "—", "—", "—"))
                continue
            if boss:
                cur = " + ".join(boss.get("current") or []) or "none"
                if big(boss.get("mult")):
                    own = boss.get("own")
                    rows.append((g["skill"], "bosses", cur, _names(boss["best"]), "—", fx(boss["mult"]),
                                 f"{fx(own.get('mult'))}: {_names(own['best'], False)}" if own else "—"))
                    star_any |= any(p.get("elsewhere") for p in boss["best"])
                else:
                    rows.append((g["skill"], "bosses", cur, "= now", "—", "—", "—"))
            if clear:
                cur = " + ".join(clear.get("current") or []) or "none"
                pair = f" (scored as {clear['pair']})" if clear.get("pair") else ""
                if clear.get("unscored"):
                    rows.append((g["skill"], "clearing", cur, "not estimated (the pack model has no value for this skill)",
                                 "—", "—", "—"))
                elif big(clear.get("mult")):
                    own = clear.get("own")
                    rows.append((g["skill"], "clearing", cur, _names(clear["best"]) + pair, fx(clear["mult"]),
                                 fx(clear.get("dpsMult")),
                                 f"{fx(own.get('mult'))}: {_names(own['best'], False)}" if own else "—"))
                    star_any |= any(p.get("elsewhere") for p in clear["best"])
                else:
                    rows.append((g["skill"], "clearing", cur, "= now" + pair, "—", "—", "—"))
        _table(("skill", "for", "now", "best set found", "clear speed", "single-target", "without borrowed"), rows)
        has_clear = any(x[1] != "bosses" and x[4] != "—" for x in rows)
        line = "\nOne skill has one set of sockets: its bosses row and its clearing row are alternatives"
        cites = ([cite("clear")] if has_clear else []) + ([cite("borrow")] if star_any else [])
        print(line + (" " + " ".join(cites) if cites else "") + ".")
        if dead:
            print()
            _table(("skill", "support", "adds", "verdict"), dead)

    # ---- Sustain and defences
    print("\n### Sustain and defences")
    rows = []
    if nx and main:
        m = nx["sustain"]
        if m["state"] == "no_cost":
            rows.append((f"Mana, {main[0]['skill']} nonstop", _mana_line(m), "—"))
        else:
            rows.append((f"Mana, {main[0]['skill']} nonstop", f"cost {_rate(m['cost_ps'])}, net regen {_rate(m['net'])}",
                         _mana_line(m, short=True) + " " + cite("mana")))
    if th:
        els = [e for e in RESISTS if e in th]
        miss = [e for e in els if (th[e].get("missing") or 0) > 0]
        if miss and len(miss) == len(els):
            verdict = "below cap by " + ", ".join(f"{th[e]['missing']:.0f}" for e in els)
        elif miss:
            verdict = "below cap by " + ", ".join(f"{e} {th[e]['missing']:.0f}" for e in miss)
        else:
            verdict = "at cap"
        cell = ", ".join(f"{e} {th[e]['value']:.0f}%" for e in els) + f" ({_penalty(r)} penalty)"
        end = (r.get("thresholds") or {}).get("resistsEndgame")
        if end:
            cell += "; endgame -60%: " + ", ".join(f"{e} {end[e]['value']:.0f}%" for e in els
                                                    if e in end and e != "Chaos")
        rows.append(("Resistances", cell, verdict))
    if free is not None:
        if free < 0:
            verdict = "over-reserved"
        elif not r.get("spirit_checked", True):
            verdict = "not checked (--no-spirit)"
        elif free == 0 or not main:
            verdict = "—"
        elif r.get("spirit_options"):
            verdict = "Spirit skills below raise the main skill " + cite("spirit")
        elif spirit_fed:
            verdict = "no Spirit skill raises it directly; see PoB settings below " + cite("spirit")
        else:
            verdict = "no Spirit skill by this level raises the main skill " + cite("spirit")
        rows.append(("Spirit", f"{free:.0f} unreserved", verdict))
    for c in setting_flags:
        also = (f"; also applied by {', '.join(x['name'] + ' (' + format(x['spirit'], '.0f') + ' Spirit)' for x in c['spirit_sources'])}"
                if c.get("spirit_sources") else "")
        node = f"; {c['ascendancyNode']} does it on every use" if c.get("ascendancyNode") else ""
        rows.append(("PoB setting", f"'{c['label']}' {'off' if c['type'] == 'check' else 'empty'}",
                     f"{who} value {_setting_short(c, 1.0)}{node}{also} " + cite("spirit")))
    if t:
        rows.append(("Passive points", f"{t['allocated']} allocated",
                     f"levels alone give {expected} by level {level}; quest points come on top"))
    if jewels:
        rows.append(("Jewel sockets", f"{len(jewels)} allocated without a jewel: " + ", ".join(j["name"] for j in jewels),
                     "normal early on; any jewel there adds stats"))
    if rows:
        _table(("check", "now", "verdict"), rows)
    else:
        print("Nothing to check in this report.")
    if r.get("spirit_options"):
        print()
        _table(("Spirit skill", "tier", "Spirit", "main skill", "with a PoB setting"),
               [(o["name"], o["tier"], f"{o['spirit']:.0f}", fx(o["mult"]),
                 "; ".join(f"{_setting_gain(c, o['mult'])}{_setting_when(c)}" for c in o.get("config") or []) or "—")
                for o in r["spirit_options"][:3]])
        lines = []
        for o in r["spirit_options"][:3]:
            bl = o.get("blasphemy")
            if not bl:
                continue
            parts = []
            if bl["supports"]:
                parts.append("with " + "; then ".join(
                    f"{x['name']}{' (already socketed in another group)' if x.get('elsewhere') else ''} "
                    f"{fx(x['mult'])}, {x['spirit']:.0f} Spirit ({x['spirit_left']:.0f} left)" for x in bl["supports"]))
            if o.get("hand_mult") is not None:
                parts.append(f"cast by hand instead: {fx(o['hand_mult'])} for no Spirit while the curse is up "
                             f"(Blasphemy keeps it up permanently, at less curse effect)")
            if bl.get("replaced"):
                parts.append(f"replaces {', '.join(bl['replaced'])} (curse limit)")
            lines.append(f"- {o['name']} ({o['spirit']:.0f} Spirit, {fx(o['mult'])}): " + "; ".join(parts) + ".")
        tg = r.get("spirit_together")
        if tg:
            def fit(left, what):
                return (f"{what} and {tg['other']} ({tg['other_spirit']:.0f}) fit together, {left:.0f} Spirit left"
                        if left >= 0 else f"{what} and {tg['other']} ({tg['other_spirit']:.0f}) do not fit together "
                        f"({-left:.0f} Spirit short)")
            b = next(o for o in r["spirit_options"] if o["name"] == tg["blasphemy"])
            txt = fit(tg["plain"], f"{b['name']} ({b['spirit']:.0f})")
            if "supports" in tg:
                sup = b["blasphemy"]["supports"]
                names = " + ".join(x["name"] for x in sup)
                txt += ("; with " + names + f" ({sup[-1]['spirit']:.0f}) "
                        + (f"they fit too, {tg['supports']:.0f} left" if tg["supports"] >= 0 else "they do not"))
            lines.append("- " + txt + ". Measured in PoB with both socketed; no combined multiplier is computed.")
        if r.get("blasphemy_skipped"):
            lines.append(f"- Blasphemy not checked: {r['blasphemy_skipped']}.")
        if lines:
            print()
            print("\n".join(lines))
        if any(o.get("config") or o.get("blasphemy") for o in r["spirit_options"][:3]):
            print("\n" + cite("spirit"))
    elif r.get("blasphemy_skipped"):
        print(f"\nBlasphemy not checked: {r['blasphemy_skipped']}.")

    if r.get("survival"):
        render_survival(r["survival"])

    # ---- Passives allocated
    print("\n### Passives allocated")
    if not t:
        print("No main skill, so no passive is measured.")
    else:
        idle = [n for n in t["nodes"] if abs(n["share"]) < 0.001]
        top = [n for n in t["nodes"] if n["share"] >= 0.001][:5]
        if top:
            print("Largest share of the main skill: " + ", ".join(f"{n['name']} {100 * n['share']:.1f}%" for n in top))
        if idle:
            label = {"Notable": "notables", "Keystone": "keystones", "Socket": "sockets", "Normal": "small nodes"}
            order = ["Notable", "Keystone", "Socket", "Normal"]
            types = sorted({n.get("type") or "Normal" for n in idle},
                           key=lambda x: (order.index(x) if x in order else len(order), x))
            parts = []
            for ty in types:
                counts = {}
                for n in idle:
                    if (n.get("type") or "Normal") == ty:
                        counts[n["name"]] = counts.get(n["name"], 0) + 1
                names = sorted(counts, key=lambda k: (-counts[k], k))
                parts.append(label.get(ty, ty.lower() + "s") + " "
                             + ", ".join(k + (f" x{counts[k]}" if counts[k] > 1 else "") for k in names))
            print(f"{len(idle)} nodes add nothing to the main skill: " + "; ".join(parts))
        if not top and not idle:
            print("No allocated node is measured.")

    ano = (lambda: render_anoint(r["anoint"])) if r.get("anoint") else None
    cost_changed = _render_next(nx, cite, ano) if nx else False
    if ano and not nx:
        ano()

    # ---- Gear
    gear = r.get("gear")
    if gear is not None:
        print("\n### Gear: affixes to look for")
        rows, def_only = [], False
        who = main[0]["skill"] if main else "the build's"
        for s in gear:
            cell = s["slot"] + _gear_base(s)
            if s.get("unique"):
                cell += f" (unique equipped: {s['unique']})"
            if s.get("defenceOnly"):
                cell += " (defence only)"
                def_only = True
            if s.get("blocked"):
                look = "blocked by the two-handed main hand"
            elif s.get("error"):
                look = f"not measured ({s['error']})"
            else:
                look = ("; ".join(m["text"] for m in s["mods"]) if s.get("mods")
                        else "No affix measured adds to the weighted outputs in this slot.")
                if len(s.get("mods") or []) < GEAR_FEW:
                    look += f" (few affixes on this base move {who} DPS or EHP; Spirit and minion/ally affixes are not scored)"
            rows.append((cell, look))
        if rows:
            _table(("slot", "look for (best first)"), rows)
            print("\n" + cite("gear"))
        else:
            print("No equipment slot to measure.")
    else:
        def_only = False

    # ---- Notes: each caveat once, only those the report cites (plus [value] and [source])
    print("\n### Notes")
    used |= {"value", "source"}
    for key in NOTE_ORDER:
        if key not in used:
            continue
        text = NOTES[key]
        if key == "mana":
            m = (nx or {}).get("sustain") or {}
            text = text.format(low=f"{100 * (m.get('low') or 0.35):.0f}%")
            if m.get("state") == "drains" and m.get("secs_to_low", 99) < 5:
                text += NOTES["mana_fast"]
        elif key == "asc" and cost_changed:
            text += NOTES["asc_cost"]
        elif key == "gear":
            basis = {s.get("dpsBasis") for s in gear if s.get("dpsBasis")}
            skill = main[0]["skill"] if main else None
            text = text.format(dps="PoB's Full DPS" + (f" (main skill {skill})" if skill else "") if basis == {"full"}
                               else f"{skill} DPS" if skill else "DPS")
            if def_only:
                text += NOTES["gear_def"]
        elif key == "minion":
            text = text.format(skills=", ".join((r.get("minions") or {}).get("minionSkills") or []))
        print(f"- [{key}] {text}")


DEF_LABELS = (("armour", "armour"), ("evasion", "evasion"), ("energyShield", "ES"), ("ward", "ward"))


def _base_name(b):
    """`English (中文)`, or English alone when the table has no name for the base."""
    return f"{b['base']} ({b['zh']})" if b.get("zh") else b["base"]


def _defences(b):
    d = b.get("defences") or {}
    return " + ".join(f"{d[k]:g} {label}" for k, label in DEF_LABELS if d.get(k)) or "no defence"


def _pick_detail(g, p):
    if g.get("rule") == "armour":
        return f"req {p['reqLevel']}, {_defences(p)}"
    if g.get("rule") == "jewelry":
        return (f"req {p['reqLevel']}, implicit matches a ranked affix: {p['affix']}"
                + (" (equipped)" if p.get("equipped") else ""))
    return f"req {p['reqLevel']}, " + ("; ".join(p.get("implicits") or []) or "no implicit")


def _guide_summary_line(g):
    """One Summary line per slot: an armour slot whose top base has more base defence than the equipped one, or a
    jewelry slot whose first listed base is not the equipped one (neutral: its implicit matches a ranked affix). An
    empty armour slot gets none (its bases are per defence type, not ranked)."""
    picks, eq = g.get("picks") or [], g.get("equipped")
    if not picks or g.get("rule") not in ("armour", "jewelry"):
        return None
    top = picks[0]
    if g["rule"] == "armour":
        if not eq:
            return None
        return (f"{g['slot']}: {top['base']} (req {top['reqLevel']}) has more base defence than the equipped "
                f"{eq['base']}: {top['value']:g} vs {sum((eq.get('defences') or {}).values()):g}.")
    if top.get("equipped"):
        return None
    return f"{g['slot']}: {top['base']}'s implicit matches a ranked affix ({top['affix']})."


def render_guide(r):
    """checkup --guide: five sections from the check-up dict and its `guide` key. English text; Chinese only after
    base names in sections 3 and 4. No multiplier is computed here."""
    level, main, nx, gd = r["level"], r["main"], r.get("next"), r.get("guide") or {}
    big = lambda m: bool(m and m > 1 + REPORT)
    print(f"## Play guide — level {level}")
    print(f"Caps by this level: uncut gems to level {r['gem_max']}, supports to tier {r['support_tier']}.")

    # ---- 1. skills and supports
    print("\n### 1. Skills and supports")
    if not main:
        print("No socketed skill deals damage in PoB yet.")
    for g in main:
        lvl = "item-granted, no gem to level" if g.get("source") else f"gem level {g['level']} (cap {r['gem_max']})"
        sup = ", ".join(s["name"] for s in g.get("supports") or []) or "none"
        print(f"- {g['skill']}: {lvl}; supports now: {sup}")
        checks = g.get("support_checks") or {}
        boss, clear = checks.get("boss"), checks.get("clear")
        merged = boss and clear and _merged(checks)
        if boss:
            label = "bosses and clearing" if merged else "bosses"
            print(f"  - {label}: " + (f"{_support_diff(boss)} ({fx(boss['mult'])})" if big(boss.get("mult"))
                                      else "the current supports are the best set found"))
        if clear and not merged:
            if clear.get("unscored"):
                print("  - clearing: not estimated (the pack model has no value for this skill)")
            else:
                print("  - clearing (estimate): " + (f"{_support_diff(clear)} ({fx(clear['mult'])})"
                                                     if big(clear.get("mult")) else
                                                     "the current supports are the best set found"))
    used = gd.get("spirit_in_use") or []
    if not r.get("spirit_checked", True):
        best = "not checked (--no-spirit)"
    elif r.get("spirit_options"):
        o = r["spirit_options"][0]
        from .checkup import best_mult
        best = f"{o['name']} ({o['spirit']:.0f} Spirit, up to {fx(best_mult(o))})"
    else:
        best = "none raises the main skill"
    print(f"\nSpirit: in use {', '.join(used) if used else 'none'}; best Spirit option: {best}.")

    # ---- 2. passives
    print("\n### 2. Passives")
    t = r.get("tree")
    if not t:
        print("No main skill, so no passive is measured.")
    else:
        core = sorted((n for n in t.get("nodes") or [] if n.get("type") in ("Notable", "Keystone") and n["share"] > 0),
                      key=lambda n: (-n["share"], n["name"]))[:8]
        print("Core notables: " + (", ".join(f"{n['name']} {100 * n['share']:.1f}%" for n in core) or "none allocated")
              + ".")
    if nx:
        rows, _ = _next_rows(nx)
        print("\nNext:")
        if not rows:
            print("- No notable within 7 points adds to the main skill or to life, energy shield or resistances.")
        for title, n in rows:
            gains = [f"main skill {fx(n['mult'])}"] if n.get("mult") and n["mult"] > 1 + nx["noise"] else []
            gains += [f"{k} {_delta(n[v])}" for k, v in (("life", "life"), ("ES", "es"), ("ele res", "res"))
                      if _delta(n[v]) != "—"]
            print(f"- {n['name']} ({n['cost']} pts), best for {title}: {', '.join(gains) or '—'}")
        name = nx.get("ascendancyName")
        if name and name != "None":
            head = f"\nNext ascendancy trial ({name}, {nx['ascUsed']}/{nx['ascMax']} points spent): "
            if nx["ascUsed"] >= nx["ascMax"]:
                print(head + "all points spent.")
            elif not nx.get("ascendancy"):
                print(head + f"no unallocated notable within the next {min(2, nx['ascMax'] - nx['ascUsed'])} point(s).")
            else:
                print(head + ", ".join(f"{n['name']} ({n['cost']} pts, {fx(n.get('mult'))})"
                                       for n in sorted(nx["ascendancy"], key=lambda n: (-(n.get("mult") or 0), n["name"])))
                      + ".")

    # ---- 3. gear
    print("\n### 3. Gear")
    uncovered = gd.get("zh_uncovered") or []
    print("Chinese base names cover every equippable item type"
          + (f" except {', '.join(uncovered)} (not covered)" if uncovered else "")
          + "; a base missing from the table prints in English.")
    v, dps = gd.get("value"), gd.get("mainDps")
    if v is not None and dps is not None and abs(v - dps) > 1e-6 * max(1.0, abs(v)):
        print(f"The slot affixes are PoB's trade ranking on hit DPS + EHP; {main[0]['skill']}'s value here also "
              "counts its DoT or minion part, so DoT affixes may be under-rated.")
    for g in gd.get("gear") or []:
        if g.get("blocked"):
            print(f"- {g['slot']}: blocked by the two-handed main hand")
            continue
        eq = g.get("equipped")
        line = f"- {g['slot']}: " + (_base_name(eq) if eq else "empty")
        if g.get("unique"):
            line += f" — unique equipped: {g['unique']}"
        print(line)
        label = ("same granted skill" if g.get("grantsSkill") else "other bases of this type") \
            if g.get("rule") == "weapon" else "pick up"
        for p in g.get("picks") or []:
            print(f"  - {'keep' if p.get('equipped') else label}: {_base_name(p)} — {_pick_detail(g, p)}")
        if g.get("error"):
            print(f"  - affixes: not measured ({g['error']})")
        elif g.get("affixes"):
            print("  - affixes: " + "; ".join(g["affixes"]))
        else:
            print("  - affixes: none measured adds to the weighted outputs")

    # ---- 4. jewels
    print("\n### 4. Jewels")
    jewels = gd.get("jewels") or []
    if nx is None:
        print("Jewel sockets not checked (--no-next).")
    elif not jewels:
        print("No empty jewel socket.")
    for j in jewels:
        if j.get("error"):
            print(f"- {j['name']}: not measured ({j['error']})")
        elif not j.get("base"):
            print(f"- {j['name']}: no jewel affix raises the main skill's value")
        else:
            print(f"- {j['name']}: {_base_name(j)}")
            print("  - affixes: " + "; ".join(j["affixes"]))
            print(f"  - measured with that jewel (mean rolls) in the socket: main skill {fx(j['mult'])}")

    # ---- 5. summary
    print("\n### 5. Summary")
    s = _do_now_flags(r)
    print("Do now:")
    if s["do_rows"]:
        _table(("measure", "change", "cost", "gain", "watch"), [(a, b, c, fx(d), e) for a, b, c, d, e in s["do_rows"]])
    else:
        print("Nothing measured adds more than 2% to a checked skill.")
    if s["flags"]:
        print("\nFlags:\n" + "\n".join(f"- {f}" for f in s["flags"]))
    else:
        print("\nFlags: none.")
    lines = [x for x in (_guide_summary_line(g) for g in gd.get("gear") or []) if x]
    if lines:
        print("\nBases:\n" + "\n".join(f"- {x}" for x in lines))
    print("\nEvery number is from the check-up, PoB's base data or the jewel measured in section 4; run `checkup` "
          "without --guide for the full report and its notes.")


def cmd_checkup(args):
    """What to change on a leveling character, measured on its own build."""
    from . import checkup
    r = checkup.run(args.build, top=args.top, spirit=not args.no_spirit, verbose=args.verbose, nxt=not args.no_next,
                    gear_check=not args.no_gear, act=args.act, anoint_top=args.anoint_top)
    if args.guide:
        r["guide"] = checkup.guide(args.build, r, verbose=args.verbose)
        emit(args, r, render_guide)
    else:
        # stdout first: --html only adds the guide pass and the page after it, so stdout cannot depend on them
        emit(args, r, render_checkup)
    if args.html:
        from . import report_html
        sys.stdout.flush()
        guide = r["guide"] if args.guide else checkup.guide(args.build, r, verbose=args.verbose)
        report_html.write(args.html, dict(r, guide=guide), icons=not args.no_icons)


def render_readiness(r):
    print(f"## Target readiness: {r['skill']} — {r['ascendancy'] or r['class']} (level {r['level']}), "
          f"panel DPS {fmt(r['base_dps'])}")
    print("\nFrom the build file alone, with PoB data. Facts only: what each piece is worth (leave-one-out, x2.00 = "
          "removing it halves DPS) and how it is acquired; no judgement of when the build becomes playable.")
    print(f"\n### Sources at x{r['min_mult']:.2f} or more, by acquisition\n")
    print("| mult | piece | layer | acquisition | wearable from | note |\n|---|---|---|---|---|---|")
    for x in r["sources"]:
        m = "inf" if x["mult"] == float("inf") else f"x{x['mult']:.2f}"
        print(f"| {m} | {x['name']} | {x['layer']} | {x['class']} | {x['wearable_from'] or ''} | {x['note']} |")
    if r.get("unmeasured"):
        print("\nNot measured (no blank of the base): " + ", ".join(f"{u['slot']} ({u['item']})" for u in r["unmeasured"]))
    print("\n### Gates PoB data can state\n")
    print("| gate | fact |\n|---|---|")
    for g in r["gates"]:
        print(f"| {g['gate']} | {g['fact']} |")
    print("\nDrop sources are PoB's own Source lines; PoB has none for most uniques and no prices. Conditions are "
          "scanned for keepers only for Rage, Low Life and Shock (others read \"not scanned\"). To decide a switch, "
          "measure your own export at the time (SKILL.md rule 5).")


def cmd_readiness(args):
    """What a target build's DPS is made of, by how each piece is acquired, and the gates PoB data can state."""
    from . import readiness
    emit(args, readiness.run(args.build, min_mult=args.min, verbose=args.verbose), render_readiness)


def cmd_switch(args):
    """Switch-readiness checklist: when a target skill becomes usable and what gates it."""
    emit(args, switch.gates(args.skill, args.cls), render_switch)


def render_bridge(r):
    g = r["gate"]
    unknown = any(x.get("unknown") for x in g.get("gates") or [])
    when = (f"level {g['playable_from']} ({g['act']})" if g.get("playable_from")
            else "an unknown level (PoB gives the gem no tier)" if unknown else "not from campaign drops")
    print(f"## {r['target']} ({r['class']}): target vs bridge per stage — target usable from {when}")
    if r.get("on_path") and g.get("playable_from"):
        print(f"\nLevel {g['playable_from']} is when the gem and the lowest weapon base allow the skill, not when the "
              "target build's own gear and passives are within reach.")
    for label, block in (("free tree", r["free"]), ("target build's tree (no respec)", r.get("on_path"))):
        if not block:
            continue
        print(f"\n### Bridge on the {label}")
        print("\n| stage | level | best bridge | bridge clear | target clear | target / bridge | respec to target |"
              "\n|---|---|---|---|---|---|---|")
        for s in block["stages"]:
            if s.get("missing"):
                print(f"| {s['stage']} | {s['level']} | (not collected) | | | | |")
                continue
            tc = f"{s['target_clear']:.2f}" if s.get("target_clear") is not None else "—"
            ratio = ("unknown" if s["gated"] and unknown else "not available yet" if s["gated"]
                     else f"x{s['ratio']:.2f}" if s.get("ratio") else "—")
            gold = (f"{s['off_path_points']} pts, {s['respec_gold']:,} gold" if s.get("off_path_points") is not None
                    else "—")
            print(f"| {s['stage']} | {s['level']} | {s['bridge']} | {s['bridge_clear']:.2f} | {tc} | {ratio} | {gold} |")
    if r.get("on_path"):
        rule = ("The rule \"switch when the target is available\" was validated on guide targets only (40/44 stage "
                "calls); for a ladder or planner build it is not advice: measure the switch on your own export first. ")
    else:
        rule = ("Switch when the target is available: build guides do, even where "
                "this ratio is below 1 (matched 40/44 stage calls vs 14/44 when also requiring ratio >= 1). ")
    print("\nclear: monsters per second (see `leveling`). target / bridge > 1: the target already clears faster "
          "than the best leveling skill at that stage. " + rule + "Both are probed the same way, so shared model errors "
          "partly cancel; minions, totems and poison are still not modelled. respec: passive points the "
          "free-tree bridge spends on notables outside the target build, times PoB's refund price at that level.")


def cmd_bridge(args):
    """Target skill vs the best leveling skill per stage, on the free tree and the target build's tree."""
    from . import leveling
    target, cls, nodes = args.skill, args.cls, None
    if args.build:
        with Engine(args.verbose) as eng:
            load(eng, args.build)
            t = eng.call("tree_nodes")
        cls = cls or t["className"]
        target = target or (t.get("mainSkill") or {}).get("name")
        nodes = t["notables"]
    if not target or not cls:
        raise SystemExit("pass --skill and --class, or --build")
    stages = args.stages.split(",")
    sfx = [""] + ([f"+{leveling.register_target(nodes)}"] if nodes else [])
    for st in stages:
        for x in sfx:
            for v in (st + x, st + "+clearsup" + x):
                if not leveling.load(v, cls):
                    print(f"collecting {v} for {cls} (about 8 minutes)...", file=sys.stderr)
                    leveling.collect(v, [cls], verbose=args.verbose)
    emit(args, bridge.plan(target, cls, nodes, stages), render_bridge)


def render_gate_diff(r):
    print(f"## Gate changes: PoB {r['old_version']} -> {r['new_version']} ({len(r['changes'])} skills)")
    if not r["changes"]:
        print("\nno gate changed")
        return
    print("\n| skill | change | detail |\n|---|---|---|")
    for c in r["changes"]:
        if c["change"] == "changed":
            parts = [f"{k}: {a} -> {b}" for k, (a, b) in c["fields"].items()]
            if c.get("level"):
                parts.append(f"usable from ~level {c['level'][0]} -> {c['level'][1]}")
            detail = "; ".join(parts)
        else:
            detail = str(c.get("new") or c.get("old"))
        print(f"| {c['skill']} | {c['change']} | {detail} |")


def cmd_gate_diff(args):
    """Switch-readiness gates that moved between two PoB-PoE2 checkouts (patch diff)."""
    from .engine import POB_SRC
    skills = args.skills.split(",") if args.skills else None
    emit(args, patchdiff.gate_diff(args.old, args.new or POB_SRC, skills), render_gate_diff)


def cmd_profile_batch(args):
    """Load many builds; record ascendancy, main skill, DPS/EHP, dewatered ratio, ramp."""
    files = sorted(Path(args.dir).glob("*.code")) + sorted(Path(args.dir).glob("*.xml"))
    meta = {}
    mf = Path(args.dir) / "manifest.json"
    if mf.exists():
        meta = {m["file"]: m for m in json.loads(mf.read_text())}
    out = []
    with Engine(args.verbose) as eng:
        for f in files:
            row = {"file": f.name, "title": meta.get(f.name, {}).get("title")}
            try:
                info = load(eng, str(f))
                ms = info.get("mainSkill") or {}
                row.update({"ascendancy": info.get("ascendancy"), "class": info.get("className"),
                            "level": info.get("level"), "main_skill": ms.get("name"),
                            "supports": ms.get("supports"), "dps": analysis.dps_of(info["stats"]),
                            "ehp": info["stats"].get("TotalEHP")})
                if args.deep:
                    a = analysis.audit(eng)
                    row["dewatered_dps"] = analysis.dps_of(a["dewatered"] or {})
                    row["conditional"] = [{"var": i.var, "kind": i.kind, "dps_pct": i.dps_delta_pct}
                                          for i in a["items"] if i.kind != "permanent"]
                    r = eng.call("ramp")
                    row["ramp"] = [{k: e[k] for k in ("var", "label", "ratio", "capped", "cap_value", "current")}
                                   for e in analysis.summarize_ramp(r["ramp"], r["base"])]
            except Exception as exc:  # keep going on bad pastes
                row["error"] = str(exc).splitlines()[0][:200]
            out.append(row)
            if args.verbose:
                print(f"{f.name}: {row.get('ascendancy')} {row.get('main_skill')} {row.get('error') or ''}", file=sys.stderr)
    Path(args.out).write_text(json.dumps(out, ensure_ascii=False, indent=1))
    ok = [r for r in out if not r.get("error")]
    print(f"profiled {len(ok)}/{len(out)} builds -> {args.out}")


def cmd_backtest(args):
    results = json.loads(Path(args.scan).read_text())
    rows = scan.score(results)
    profiles = json.loads(Path(args.profiles).read_text())
    observed = [p["main_skill"] for p in profiles if p.get("main_skill")]
    bt = scan.backtest(rows, observed, top_n=args.top)
    emit(args, bt, lambda d: print(json.dumps(d, ensure_ascii=False, indent=1)))


def cmd_decompose(args):
    """Where the main skill's DPS comes from: each support, ascendancy node, notable, item, condition."""
    with Engine(args.verbose) as eng:
        info = load(eng, args.build)
        d = decompose.decompose(eng)
        cfg = {v["var"]: v["value"] for v in eng.call("config")["values"]}
        d["enemy"] = TIER_LABEL.get({"None": "map", "Boss": "boss", "Pinnacle": "pinnacle", "Uber": "uber"}
                                    .get(cfg.get("enemyIsBoss", "Pinnacle"), "pinnacle"))
        pairs = None
        if args.synergy:
            items = {i["slot"]: i for i in eng.call("items")["items"]}
            cands = []
            for s in d["sources"]:
                if s["mult"] == decompose.INF or s["mult"] < 1.05:
                    continue
                if s["layer"] in ("notable", "keystone", "ascendancy"):
                    cands.append({"kind": "node", "name": s["name"]})
                elif s["layer"] == "gear" and s.get("slot") in items and items[s["slot"]].get("base"):
                    cands.append({"kind": "slot", "name": s["name"], "slot": s["slot"],
                                  "raw": trade.blank_item(items[s["slot"]]["raw"], items[s["slot"]]["base"])})
                elif s["layer"] == "support":
                    cands.append({"kind": "support", "name": s["name"]})
                if len(cands) >= 10:
                    break
            pairs = [p for p in eng.call("synergy", sources=cands)["pairs"]
                     if p["synergy"] == "inf" or p["synergy"] >= 1.1]
            pairs.sort(key=lambda p: -(1e9 if p["synergy"] == "inf" else p["synergy"]))
        d["synergy"] = pairs
        if args.scenarios:
            d["scenarios"] = _scenario_with_sources(eng, d)

    def render(d):
        ms = (info.get("mainSkill") or {}).get("name")
        print(f"[{ENV_STAMP.format(ver=eng.version)}]")
        print(f"## {ms} — {info.get('ascendancy') or info.get('className')} — DPS {fmt(d['base_dps'])}")
        print("Leave-one-out: x2.00 = removing it halves DPS. "
              f"Enemy: {d.get('enemy', 'pinnacle boss')} (see `scenarios` for map monsters).\n")
        print("layers: " + ", ".join(f"{k} {'∞' if v == decompose.INF else f'x{v:.2f}'}" for k, v in d["layers"].items()))
        print("\n| layer | source | mult |\n|---|---|---|")
        for s in d["sources"][: args.top]:
            m = "∞ (required)" if s["mult"] == decompose.INF else f"x{s['mult']:.2f}"
            name = s["name"]
            if s.get("backed_by"):
                name += f" — kept true by {s['backed_by']}"
            if s["layer"] == "enabler" and s.get("alone") is not None:
                a = "∞" if s["alone"] == decompose.INF else f"x{s['alone']:.2f}"
                name += f" (alone {a})"
            print(f"| {s['layer']} | {name} | {m} |")
        if d.get("unmeasured"):
            print("\nnot measured (PoB could not build a blank of the base): "
                  + ", ".join(f"{u['slot']} ({u['item']})" for u in d["unmeasured"]))
        if d.get("synergy"):
            print("\n### Engines (pairs worth more together than apart)\n| A | B | together | synergy |\n|---|---|---|---|")
            for p in d["synergy"][:10]:
                j = p["joint"] if p["joint"] == "inf" else f"x{p['joint']:.2f}"
                sy = p["synergy"] if p["synergy"] == "inf" else f"x{p['synergy']:.2f}"
                print(f"| {p['a']} | {p['b']} | {j} | {sy} |")
        if d.get("scenarios"):
            print()
            render_scenarios(d["scenarios"])
    emit(args, d, render)


def cmd_build_up(args):
    """Construct one skill greedily with PoB: supports -> ascendancy -> passive tree, showing each multiplier."""
    with Engine(args.verbose) as eng:
        params = dict(scan.TIERS[args.tier])
        r = eng.call("build_up", skill=args.skill, ascendancy=args.ascendancy, treePoints=args.tree_points,
                     allowLineage=not args.no_lineage, **params)

    def render(r):
        print(f"## {r['skill']} / {r.get('ascendancy') or 'no ascendancy'} — template {args.tier}")
        print(f"bare gem {fmt(r['bareDPS'])} -> final {fmt(r['finalDPS'])} "
              f"(x{(r['finalDPS'] / r['bareDPS']) if r['bareDPS'] else 0:.1f})")
        print("layers: " + ", ".join(f"{k} x{v:.2f}" for k, v in (r.get("layers") or {}).items() if v))
        print("\n| step | layer | pick | mult |\n|---|---|---|---|")
        for i, s in enumerate(r["steps"], 1):
            cost = f" ({s['cost']} pts)" if s.get("cost") else ""
            print(f"| {i} | {s['layer']} | {s['name']}{cost} | x{(s.get('mult') or 0):.2f} |")
        if r.get("uniques"):
            print("\nuniques that raise this skill (vs empty slot on the template):")
            for sl in r["uniques"]:
                if sl["uniques"]:
                    print(f"- {sl['slot']}: " + ", ".join(f"{u['name']} x{u['mult']:.2f}" for u in sl["uniques"]))
        caps = [x for x in analysis.summarize_ramp(r.get("ramp") or [], r.get("finalDPS") or 0) if x.get("capped")] \
            if r.get("ramp") else []
        if caps:
            print("\nramp (not in the numbers above): " + ", ".join(f"{c['label'] or c['var']} x{c['ratio']:.2f}" for c in caps))
        print("\nnote: greedy, one pick at a time on a template character — it cannot find cross-layer engines "
              "(keystone + unique + node) whose pieces are weak alone; compare with `decompose --synergy` on real builds.")
    emit(args, r, render)


def main(argv=None):
    ap = argparse.ArgumentParser(prog="pob-agent", description=__doc__)
    ap.add_argument("--json", action="store_true", help="raw JSON output")
    ap.add_argument("--verbose", action="store_true", help="show PoB engine output")
    sub = ap.add_subparsers(dest="cmd", required=True)

    def build_cmd(name, fn, help_):
        p = sub.add_parser(name, help=help_)
        p.add_argument("build", help="file (.code/.xml), share code, pobb.in or poe.ninja/poe2/pob link")
        p.set_defaults(fn=fn)
        return p

    build_cmd("summary", cmd_summary, "key stats of a build")
    p = build_cmd("diagnose", cmd_diagnose, "one-shot: summary + audit + ramp + scaling + slot headroom")
    p.add_argument("--keep", nargs="*", help="config vars to keep on when dewatering")
    p = build_cmd("audit", cmd_audit, "attribute DPS/EHP to config conditions; dewatered and boss scenarios")
    p.add_argument("--keep", nargs="*")
    build_cmd("enablers", cmd_enablers, "pieces that keep a config condition true, and what they really carry")
    build_cmd("scenarios", cmd_scenarios, "the build vs map monsters / bosses / ubers, and enemy-dependent pieces")
    build_cmd("ramp", cmd_ramp, "stack/stage/condition curves for the main skill")
    build_cmd("scales", cmd_scales, "stat elasticity: what one unit of each stat is worth")
    p = build_cmd("headroom", cmd_headroom, "how much each equipped item contributes")
    p.add_argument("--weights")
    p = build_cmd("trade-query", cmd_trade_query, "PoB-weighted trade2 search links per slot")
    p.add_argument("--slot", nargs="*")
    p.add_argument("--league", required=True)
    p.add_argument("--weights", help="e.g. FullDPS:1,TotalEHP:0.5")
    p.add_argument("--max-price", type=float)
    p.add_argument("--currency", help="exalted|divine|chaos (trade2 price option)")
    p.add_argument("--top", type=int, default=12)
    p.add_argument("--status", choices=trade.STATUSES, default="securable",
                   help="trade2 listing status (default securable = Instant Buyout)")
    p = build_cmd("upgrade", cmd_upgrade, "rank candidate items by PoB gain per price (CP值)")
    p.add_argument("--candidates", required=True, help="JSON list or text file of items with price:/slot: headers")
    p.add_argument("--slot")
    p.add_argument("--weights")

    p = build_cmd("decompose", cmd_decompose, "multiplier stack: what each support/node/item/condition is worth")
    p.add_argument("--synergy", action="store_true", help="also test pairs of the top sources for engines")
    p.add_argument("--scenarios", action="store_true", help="also measure the top sources vs map monsters and bosses")
    p.add_argument("--top", type=int, default=25)
    p = sub.add_parser("build-up", help="construct one skill greedily with PoB and show each multiplier")
    p.add_argument("skill")
    p.add_argument("--ascendancy")
    p.add_argument("--tier", choices=list(scan.TIERS), default="mid")
    p.add_argument("--tree-points", type=int, default=40)
    p.add_argument("--no-lineage", action="store_true")
    p.set_defaults(fn=cmd_build_up)

    p = sub.add_parser("scan", help="PoB-only skill strength scan on a standardised character")
    p.add_argument("--tier", choices=list(scan.TIERS), default="mid")
    p.add_argument("--skills", nargs="*")
    p.add_argument("--lineage", action="store_true", help="allow lineage (unique) supports")
    p.add_argument("--top", type=int, default=40)
    p.add_argument("--out", help="save raw scan results (JSON)")
    p.set_defaults(fn=cmd_scan)

    p = sub.add_parser("leveling", help="rank leveling skills for a class (backtested pre-ascendancy; asc1/asc2 experimental, per class)")
    p.add_argument("--class", dest="cls", required=True)
    p.add_argument("--stage", choices=list(scan.STAGES), default="pre_asc1")
    p.add_argument("--top", type=int, default=12)
    p.add_argument("--off-weapon", type=float, default=0.25, help="score factor for skills outside the class family")
    p.add_argument("--ascendancy", help="ignored for leveling ranking (asc1/asc2 are ranked per class)")
    p.set_defaults(fn=cmd_leveling)
    p = sub.add_parser("checkpoints", help="ascendancy checkpoints: nodes and DPS after each trial for one skill")
    p.add_argument("--skill", required=True)
    p.add_argument("--class", dest="cls", required=True)
    p.add_argument("--ascendancy", help="only this ascendancy")
    p.add_argument("--stage", choices=list(scan.STAGES), default="asc2", help="character the skill is measured on")
    p.set_defaults(fn=cmd_checkpoints)
    p = sub.add_parser("checkup", help="leveling character check-up: supports, gem levels, Spirit, passives")
    p.add_argument("build", help="file (.code/.xml), share code, pobb.in link")
    p.add_argument("--top", type=int, default=2, help="main skills to examine")
    p.add_argument("--no-spirit", action="store_true", help="skip the Spirit skill sweep (slow)")
    p.add_argument("--no-next", action="store_true", help="skip next passives / next ascendancy trial / mana sustain")
    p.add_argument("--no-gear", action="store_true", help="skip the affixes-to-look-for sweep per equipment slot")
    p.add_argument("--act", choices=["1", "2", "3", "4", "5", "6", "endgame"],
                   help="resistances at this act's penalty (PoB's list: Act 1 0%% .. Act 6 -50%%, endgame -60%%), "
                        "with the endgame ones beside; default: the build's own setting (PoB: -60%%)")
    p.add_argument("--guide", action="store_true",
                   help="print a five-section play guide (skills, passives, gear bases with zh-TW names, jewels, "
                        "summary) instead of the report; with --json, adds a `guide` key")
    p.add_argument("--html", metavar="PATH",
                   help="also write a self-contained HTML page (summary first, then skills, passives, gear, jewels); "
                        "runs the guide pass; stdout is unchanged")
    p.add_argument("--no-icons", action="store_true",
                   help="with --html: no skill or passive icons (Grinding Gear Games' art) in the page, e.g. to share it")
    p.add_argument("--anoint-top", type=int, default=8, help="main-skill rows in the Anoint (amulet) section")
    p.set_defaults(fn=cmd_checkup)
    p = build_cmd("anoint", cmd_anoint, "amulet anoint (Instill): every anointable notable measured alone on the build")
    p.add_argument("--top", type=int, default=15, help="main-skill rows (default 15)")
    p.add_argument("--json", action="store_true", default=argparse.SUPPRESS, help="raw JSON output")
    p = build_cmd("compare", cmd_compare, "a copied item (game Ctrl+C text) against the build, per slot it can go in")
    p.add_argument("item", nargs="?", default="-", help="file with the item's copy text, or - for stdin (default)")
    p.add_argument("--json", action="store_true", default=argparse.SUPPRESS, help="raw JSON output")
    p = sub.add_parser("feel", help="play feel: buttons, kept-up states and mana per build, side by side (no ranking)")
    p.add_argument("builds", nargs="+", help="files (.code/.xml), share codes or pobb.in links")
    p.set_defaults(fn=cmd_feel)
    p = build_cmd("readiness", cmd_readiness, "target build: each source by how it is acquired, and dated gates (facts only)")
    p.add_argument("--min", type=float, default=1.05, help="smallest multiplier listed (default 1.05)")
    p = sub.add_parser("switch", help="switch readiness: when a target skill becomes usable and what gates it")
    p.add_argument("--skill", required=True)
    p.add_argument("--class", dest="cls", required=True)
    p.set_defaults(fn=cmd_switch)
    p = sub.add_parser("bridge", help="target skill vs the best leveling skill per stage, with respec cost")
    p.add_argument("--skill", help="target skill (default: the build's main skill)")
    p.add_argument("--class", dest="cls")
    p.add_argument("--build", help="target build (PoB code, file or URL): its notables limit the bridge's tree")
    p.add_argument("--stages", default="act1,pre_asc1", help="comma list of stages (asc1, asc2 also available)")
    p.set_defaults(fn=cmd_bridge)
    p = sub.add_parser("gate-diff", help="patch diff: switch-readiness gates that moved between two PoB checkouts")
    p.add_argument("--old", required=True, help="src/ of the older PoB-PoE2 checkout")
    p.add_argument("--new", help="src/ of the newer checkout (default: the vendored one)")
    p.add_argument("--skills", help="comma list (default: every active skill)")
    p.set_defaults(fn=cmd_gate_diff)
    p = sub.add_parser("campaign", help="strongest pre-ascendancy skills per class start at a campaign stage")
    p.add_argument("--stage", choices=list(scan.STAGES), default="pre_asc1")
    p.add_argument("--top", type=int, default=15, help="skills taken to the per-class tree step")
    p.add_argument("--classes", nargs="*")
    p.set_defaults(fn=cmd_campaign)
    p = build_cmd("export-build", cmd_export_build, "write the in-game Build Planner .build file")
    p.add_argument("--out", required=True)
    p.add_argument("--name")
    p.add_argument("--description")

    p = sub.add_parser("lift", help="skill x ascendancy multiplier (PoB-only)")
    p.add_argument("skills", nargs="+")
    p.add_argument("--tier", choices=list(scan.TIERS), default="mid")
    p.add_argument("--points", type=int, default=8)
    p.add_argument("--top", type=int, default=10)
    p.set_defaults(fn=cmd_lift)

    p = sub.add_parser("profile-batch", help="profile a directory of builds")
    p.add_argument("dir")
    p.add_argument("--out", required=True)
    p.add_argument("--deep", action="store_true", help="also run audit and ramp per build")
    p.set_defaults(fn=cmd_profile_batch)

    p = sub.add_parser("backtest", help="compare a saved scan with observed main skills")
    p.add_argument("--scan", required=True)
    p.add_argument("--profiles", required=True)
    p.add_argument("--top", type=int, default=30)
    p.set_defaults(fn=cmd_backtest)

    args = ap.parse_args(argv)
    try:
        args.fn(args)
    except EngineError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
