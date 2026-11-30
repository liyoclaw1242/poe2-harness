"""Target readiness: what a target build's DPS is made of, sorted by how each piece is acquired, and the gates PoB data
can date. Facts only: no verdict, no thresholds, no flags (gates in docs/research/2026-11-30-retro-fixes.md, R2).

Input is one build (the target). Every number is PoB's: `decompose` gives each source's leave-one-out multiplier
(x2.00 = removing it halves DPS); the acquisition class comes from PoB's item, unique-list, tree and gem data.
"""
from __future__ import annotations

import re

from . import decompose as decompose_mod
from . import switch
from .engine import Engine

# the closed set of acquisition classes; every source row gets exactly one
CLASSES = (
    "weapon (non-unique)", "rare/magic gear", "rare jewel",
    "unique: boss drop", "unique: PoB source line", "unique: drop/trade", "unique: not in PoB's unique list",
    "tree node", "jewel-gated node", "node allowed by a passive", "unconnected node, no allowing piece found",
    "ascendancy node", "support", "support with no tier",
    "condition kept by a piece", "condition with no keeper", "enemy-state condition", "skill option (config)",
    "custom modifier (config)",
)
# conditions whose keepers are looked up by a text scan (keyword in node, item or gem text); the rest are not scanned
SCANNED = {"multiplierRage": "Rage", "conditionLowLife": "Low Life", "conditionEnemyShocked": "Shock"}


def _source_text(line: str) -> str:
    """PoB's markup 'Drops from unique{X} in normal{Y}' -> 'Drops from X in Y'."""
    return re.sub(r"\w+\{([^}]*)\}", r"\1", line)


def item_class(it: dict) -> tuple[str, str]:
    """Acquisition class and note of one equipped item (or jewel)."""
    lvl = it.get("reqLevel") or 0
    if it["rarity"] == "UNIQUE":
        if not it.get("inDb"):
            return "unique: not in PoB's unique list", ""
        src = it.get("source")
        if src:
            text = _source_text(src)
            return ("unique: boss drop" if text.startswith("Drops from") else "unique: PoB source line"), text
        if it.get("league"):
            return "unique: drop/trade", f"league tag: {it['league']}; PoB gives no drop source"
        return "unique: drop/trade", "PoB gives no drop source"
    if it.get("socket"):
        return "rare jewel", ""
    if it.get("weapon"):
        return "weapon (non-unique)", f"{it['rarity'].lower()}; base needs level {lvl}"
    return "rare/magic gear", f"base needs level {lvl}" if lvl else ""


def node_class(name: str, facts: dict, items_by_name: dict) -> tuple[str, str]:
    """A passive's class: ascendancy, unconnected (with what allows it), or an ordinary tree node."""
    if name in (facts.get("ascNodes") or []):
        return "ascendancy node", "needs the trial that gives the point"
    u = next((n for n in facts.get("unconnected") or [] if n["name"] == name), None)
    if not u:
        return "tree node", ""
    jewels = [h for h in u["hosts"] if h["kind"] == "jewel"]
    if jewels:
        h = jewels[0]["name"]
        it = items_by_name.get(h)
        hc, hn = item_class(it) if it else ("", "")
        return "jewel-gated node", f"not connected to the tree; allowed by {h}" + (f" ({hc}{': ' + hn if hn else ''})"
                                                                                  if hc else "")
    if u["hosts"]:
        return "node allowed by a passive", f"not connected to the tree; allowed by {u['hosts'][0]['name']}"
    return "unconnected node, no allowing piece found", "not connected to the tree"


def condition_class(s: dict, hits: dict) -> tuple[str, str]:
    if s.get("backed_by"):
        return "condition kept by a piece", f"kept true by {s['backed_by']}"
    kind = s.get("kind")
    if kind == "skill_option":
        cls = "skill option (config)"
    elif kind == "custom_mod":
        cls = "custom modifier (config)"
    elif kind == "enemy_state":
        cls = "enemy-state condition"
    else:
        cls = "condition with no keeper"
    kw = SCANNED.get(s.get("var"))
    if not kw:
        return cls, "not scanned"
    names = list(dict.fromkeys(f"{h['name'].split(',')[0]} ({h['kind']})" for h in hits.get(kw) or []))
    return cls, ("pieces whose text names it: " + "; ".join(names)) if names else "no piece names it"


def classify(d: dict, facts: dict, hits: dict, min_mult: float) -> list[dict]:
    items_by_name = {i["name"]: i for i in facts["items"]}
    items_by_slot = {i["slot"]: i for i in facts["items"]}
    tiers = {g["name"]: g["tier"] for g in facts["gems"] if g["support"]}
    enabler_kind = {r["name"]: r["kind"] for r in (d.get("enablers") or {}).get("rows") or []}
    rows = []
    for s in d["sources"]:
        if s["mult"] < min_mult:
            continue
        layer, lvl, note = s["layer"], None, ""
        if layer in ("gear", "jewel"):
            it = items_by_slot.get(s.get("slot")) or items_by_name.get(s["name"])
            if not it:
                raise ValueError(f"no equipped item matches the {layer} source {s['name']!r}")
            cls, note = item_class(it)
            lvl = it.get("reqLevel") if it and layer == "gear" else None
        elif layer == "ascendancy":
            cls, note = "ascendancy node", "needs the trial that gives the point"
        elif layer in ("notable", "keystone"):
            cls, note = node_class(s["name"], facts, items_by_name)
        elif layer == "support":
            t = tiers.get(s["name"], 0)
            cls, note = ("support with no tier", "PoB gives the gem no tier") if not t else ("support", f"tier {t}")
        elif layer == "enabler":
            name = s["name"].replace(" (with the conditions it keeps)", "")
            if enabler_kind.get(name) == "item":
                it = next((i for i in facts["items"] if i["name"].split(",")[0] == name), None)
                if not it:
                    raise ValueError(f"no equipped item matches the enabler {name!r}")
                cls, note = item_class(it)
            else:
                cls, note = node_class(name, facts, items_by_name)
            note = (note + "; " if note else "") + "with the conditions it keeps"
        elif layer == "condition":
            cls, note = condition_class(s, hits)
        else:
            raise ValueError(f"unclassified layer {layer!r}")
        assert cls in CLASSES, cls
        rows.append({"mult": s["mult"], "name": s["name"], "layer": layer, "class": cls, "wearable_from": lvl,
                     "note": note})
    return rows


def gates(facts: dict, rows: list[dict], skill_facts: dict | None) -> list[dict]:
    out = []
    lv = sorted(((i["reqLevel"], i["name"]) for i in facts["items"] if (i["reqLevel"] or 0) > 0), key=lambda x: (-x[0], x[1]))
    if lv:
        out.append({"gate": "gear level", "fact": f"highest item requirement {lv[0][0]} ({lv[0][1]})"
                    + ("; " + ", ".join(f"{n.split(',')[0]} {l}" for l, n in lv[1:6]) if len(lv) > 1 else "")})
    w = next((i for i in facts["items"] if i.get("weapon") and i["slot"].startswith("Weapon 1")), None) or \
        next((i for i in facts["items"] if i.get("weapon")), None)
    if w:
        wr = next((r for r in rows if r["layer"] == "gear" and r["name"] == w["name"]), None)
        out.append({"gate": "weapon", "fact": f"{w['name']} ({w['rarity'].lower()})"
                    + (f", x{wr['mult']:.2f} in the sources table" if wr else "")
                    + f"; needs level {w['reqLevel']}, Str {w['reqStr']} / Dex {w['reqDex']} / Int {w['reqInt']}"})
    skill = next((g for g in facts["gems"] if not g["support"]), None)
    if skill and skill_facts and not skill_facts.get("error"):
        sg = switch.gates(skill["name"], facts["out"]["class"] or "", skill_facts)
        lvl = next((x for x in skill_facts.get("levels") or [] if x["level"] == skill["level"]), None)
        head = f"{skill['name']} level {skill['level']}" + (f" needs character level {lvl['charLevel']}" if lvl else "")
        row = next((g for g in sg["gates"] if g["gate"] in ("skill gem", "granted")), None)
        if skill["tier"] >= 1:
            table = ", ".join(f"{x['level']}→{x['charLevel']}" for x in switch.gem_level_table(skill_facts))
            fact = f"{head}; PoB tier {skill['tier']}; character level each gem level needs (gem→character): {table}"
        else:
            fact = f"{head}; {row['detail']}" if row else head
        out.append({"gate": "skill gem", "fact": fact})
    for n in facts.get("unconnected") or []:
        hosts = ", ".join(h["name"] for h in n["hosts"]) or "no allowing piece found"
        out.append({"gate": "unconnected node", "fact": f"{n['name']} is not connected to the tree; allowed by {hosts}"})
    for i in facts["items"]:
        if i["rarity"] == "UNIQUE" and i.get("source"):
            out.append({"gate": "unique source", "fact": f"{i['name']}: {_source_text(i['source'])}"})
        elif i["rarity"] == "UNIQUE" and i.get("league"):
            out.append({"gate": "unique league tag", "fact": f"{i['name']}: {i['league']}"})
    o = facts["out"]
    out.append({"gate": "attributes", "fact": f"Str {o.get('Str') or 0:.0f}/{o.get('ReqStr') or 0:.0f}, Dex "
                f"{o.get('Dex') or 0:.0f}/{o.get('ReqDex') or 0:.0f}, Int {o.get('Int') or 0:.0f}/{o.get('ReqInt') or 0:.0f}"
                " (have/required)"})
    if facts.get("ascPoints"):
        out.append({"gate": "ascendancy", "fact": f"{facts['ascPoints']} points"
                    + (": " + ", ".join(facts["asc"]) if facts.get("asc") else "")})
    notier = sorted({g["name"] for g in facts["gems"] if g["support"] and not g["tier"]})
    if notier:
        out.append({"gate": "supports with no tier", "fact": ", ".join(notier)})
    return out


def run(build: str, min_mult: float = 1.05, verbose: bool = False) -> dict:
    from . import sources
    with Engine(verbose) as eng:
        eng.call("load", **sources.resolve(build))
        facts = eng.call("readiness_facts")
        d = decompose_mod.decompose(eng, min_mult=min_mult)
        hits = eng.call("readiness_text_scan", keywords=sorted(set(SCANNED.values())))
        skill = next((g for g in facts["gems"] if not g["support"]), None)
        skill_facts = eng.call("skill_gates", skills=[skill["name"]])["results"][0] if skill else None
    rows = classify(d, facts, hits, min_mult)
    o = facts["out"]
    return {"skill": skill and skill["name"], "class": o.get("class"), "ascendancy": o.get("ascendancy"),
            "level": o.get("level"), "base_dps": d.get("base_dps"), "min_mult": min_mult, "sources": rows,
            "gates": gates(facts, rows, skill_facts), "unmeasured": d.get("unmeasured") or []}
