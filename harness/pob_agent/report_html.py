"""checkup --html: one self-contained HTML page from the check-up dict.

No number is computed here. The page reads the dict through the helpers the text report and the guide use
(`_do_now_flags`, `_support_diff`, `_merged`, `fx`, `_base_name`, `_pick_detail`, `_guide_summary_line`, ...). The
full-report tables whose rows `render_checkup` builds inline (Skills, Supports, Sustain, Spirit, Next passives, Next
ascendancy, Gear affixes, Notes) are captured: `render_checkup` runs with stdout redirected and `cli._table` wrapped,
so the page gets each heading, line and `(head, rows)` as data and only decorates known tokens (icons on skill and
node names, multiplier colours, `[key]` note links). `render_checkup` itself is unchanged, so those tables cannot say
anything the text does not.

The page has no script and no network reference (a Content-Security-Policy meta makes the browser enforce it), and
no timestamp: the same dict gives the same bytes. Skill and passive icons are Grinding Gear Games' art decoded from
the local PoB copy (`icons.py`); support gems are coloured pills; gear slots are original line glyphs.
"""
from __future__ import annotations

import contextlib
import html
import io
import os
import re
import sys
import tempfile
from pathlib import Path

from . import cli
from .cli import (NOISE, NOTES, REPORT, RESISTS, fmt, fx, _base_name, _do_now_flags, _gear_base, _guide_summary_line,
                  _merged, _names, _pick_detail, _support_diff)

SENTINEL = "\x00table {}\x00"
GEM = {1: "str", 2: "dex", 3: "int"}
NUMERIC_COLS = {"gem lvl", "value", "pts", "main skill", "per pt", "life", "ES", "ele res", "mana regen", "clear speed",
                "single-target", "tier", "Spirit", "adds", "gain"}
GLYPHS = (("Weapon 1", "weapon"), ("Weapon 2", "offhand"), ("Helmet", "helmet"), ("Body Armour", "body"),
          ("Gloves", "gloves"), ("Boots", "boots"), ("Amulet", "amulet"), ("Ring", "ring"), ("Belt", "belt"),
          ("Jewel", "jewel"))
STACKED = (["check", "now", "verdict"],)
MULT = re.compile(r"((?:&lt;|&gt;)?)(?<![\w.])x(\d+\.\d{2})(?!\d)")
NOTE_REF = re.compile(r"\[(\w+)\]")


def esc(s) -> str:
    return html.escape(str(s), quote=True)


# --- capture of the text renderers ---------------------------------------------------------------------------------

def capture(render, r):
    """Run a text renderer with stdout redirected and `cli._table` wrapped: (sections, tables). sections is a list of
    (heading, lines) in print order; a table is a line holding SENTINEL with its index into tables."""
    tables, orig = [], cli._table

    def grab(head, rows):
        tables.append((list(head), [[str(c) if c not in (None, "") else "—" for c in row] for row in rows]))
        print(SENTINEL.format(len(tables) - 1))

    buf = io.StringIO()
    cli._table = grab
    try:
        with contextlib.redirect_stdout(buf):
            render(r)
    finally:
        cli._table = orig
    sections, cur = [], ("", [])
    for line in buf.getvalue().splitlines():
        if line.startswith("## ") or line.startswith("### "):
            sections.append(cur)
            cur = (line.lstrip("#").strip(), [])
        else:
            cur[1].append(line)
    sections.append(cur)
    return sections, tables


def _table_index(line):
    m = re.fullmatch(SENTINEL.format(r"(\d+)").replace("\x00", "\\x00"), line)
    return int(m.group(1)) if m else None


# --- inline decoration ---------------------------------------------------------------------------------------------

def mult_class(text_num: str, sign: str = "") -> str:
    if sign:
        return "flat"
    v = float(text_num)
    return "up" if v > 1 + REPORT else "down" if v < 1.0 else "flat"


def mult_span(m) -> str:
    """fx(m) as a coloured span (× for x)."""
    s = fx(m)
    if s == "—":
        return '<span class="muted">—</span>'
    cls = "flat" if s[0] in "<>" else ("up" if m > 1 + REPORT else "down" if m < 1.0 else "flat")
    return f'<span class="m {cls}">{esc(s).replace("x", "×", 1)}</span>'


class Page:
    def __init__(self, r, icons):
        self.r, self.icons = r, icons
        self.notes = set()          # keys printed in Notes (linked when cited)

    # ---- tokens
    def inline(self, text: str) -> str:
        """Escape a text line and decorate: `code`, [note] links, multipliers."""
        out = esc(text)
        out = re.sub(r"`([^`]+)`", r"<code>\1</code>", out)

        out = NOTE_REF.sub(lambda m: self.ref(m.group(1)) if m.group(1) in self.notes else m.group(0), out)
        return MULT.sub(lambda m: f'<span class="m {mult_class(m.group(2), m.group(1))}">{m.group(1)}×{m.group(2)}'
                                  '</span>', out)

    def ref(self, key):
        """A [key] note reference, linked when the note is printed in Notes."""
        k = esc(key)
        return f'<a class="ref" href="#n-{k}">[{k}]</a>' if key in self.notes else f"[{k}]"

    def ic(self, cls, extra="", title=""):
        t = f' title="{esc(title)}"' if title else ""
        if cls:
            return f'<span class="ic {extra} {cls}"{t}></span>'.replace("  ", " ")
        return f'<span class="ic {extra} none"{t}></span>'.replace("  ", " ")

    def skill_ic(self, name, extra=""):
        return self.ic(self.icons.skill(name) if self.icons else None, extra)

    def node_ic(self, node_id, asc=False, extra=""):
        cls = self.icons.node(node_id) if self.icons and node_id is not None else None
        return self.ic(cls, ("nd asc " if asc else "nd ") + extra)

    def gem(self, name, cls="", inner=None):
        color = self.icons.gem_color(name.rstrip("*")) if self.icons else None
        c = " ".join(x for x in ("gem", GEM.get(color, ""), cls) if x)
        return f'<span class="{c}">{esc(name) if inner is None else inner}</span>'

    def gems(self, names, cls=""):
        return '<span class="plus"> + </span>'.join(self.gem(n, cls) for n in names)

    def support_change(self, text):
        """`_support_diff` text as pills; the visible text stays the same string (-> drawn as an arrow)."""
        body = text[len("supports: "):]
        if body.startswith("remove "):
            return f'<span class="kind">supports: remove</span> {self.gems(body[7:].split(" + "), "out")}'
        if body.startswith("add "):
            return f'<span class="kind">supports: add</span> {self.gems(body[4:].split(" + "), "in")}'
        out, _, add = body.partition(" -> ")
        return (f'<span class="kind">supports:</span> {self.gems(out.split(" + "), "out")} '
                f'<span class="arrow">→</span> {self.gems(add.split(" + "), "in")}')

    # ---- captured tables
    def table(self, head, rows, deco=None, rowspan=()):
        """A captured table. deco(col, cell, row) may return HTML for a cell; else the cell is inline-decorated."""
        th = "".join(("<th class=\"r\">" if h in NUMERIC_COLS else "<th>") + esc(h) + "</th>" for h in head)
        body, spans = [], {}
        for ci in rowspan:
            i = 0
            while i < len(rows):
                j = i
                while j + 1 < len(rows) and rows[j + 1][ci] == rows[i][ci]:
                    j += 1
                spans[(i, ci)] = j - i + 1
                for k in range(i + 1, j + 1):
                    spans[(k, ci)] = 0
                i = j + 1
        for ri, row in enumerate(rows):
            sep = rowspan and ri and spans.get((ri, rowspan[0]), 1) != 0
            cells = []
            for ci, cell in enumerate(row):
                n = spans.get((ri, ci), 1)
                if n == 0:
                    continue
                inner = deco(ci, cell, row) if deco else None
                if inner is None:
                    inner = self.cell(head[ci] if ci < len(head) else "", cell)
                cls = ["r"] if ci < len(head) and head[ci] in NUMERIC_COLS else []
                if cell == "—":
                    cls.append("muted")
                attrs = (f' class="{" ".join(cls)}"' if cls else "") + (f' rowspan="{n}"' if n > 1 else "")
                cells.append(f"<td{attrs}>{inner}</td>")
            body.append(("<tr class=\"sep\">" if sep else "<tr>") + "".join(cells) + "</tr>")
        stack = ' class="stack"' if head in STACKED else ""     # a phone shows each row as a small card
        return (f'<div class="scroll"><table{stack}><thead><tr>{th}</tr></thead><tbody>' + "".join(body)
                + "</tbody></table></div>")

    def cell(self, col, cell):
        if re.fullmatch(r"[+-]\d+(\.\d+)?(/s)?", cell):
            return f'<span class="num {"pos" if cell[0] == "+" else "neg"}">{esc(cell)}</span>'
        if col == "mana" or col == "verdict":
            return self.state(cell)
        if re.fullmatch(r"-?\d+(\.\d+)?[kM%]?", cell):
            return f'<span class="num">{esc(cell)}</span>'
        return self.inline(cell)

    def state(self, text):
        warn = re.match(r"(low |already low|below cap|over-reserved)", text)
        ok = re.match(r"(sustained|at cap\b|no mana cost)", text)
        if warn or ok:
            head = (warn or ok).group(0)
            return (f'<span class="state {"warn" if warn else "ok"}">{esc(head)}</span>'
                    + self.inline(text[len(head):]))
        return self.inline(text)

    def lines(self, lines, tables, deco=None, rowspan=None):
        """Captured lines -> paragraphs, bullet lists and tables."""
        out, items = [], []

        def flush():
            if items:
                out.append('<ul class="plain">' + "".join(f"<li>{x}</li>" for x in items) + "</ul>")
                items.clear()
        for line in lines:
            ti = _table_index(line)
            if ti is not None:
                flush()
                head, rows = tables[ti]
                out.append(self.table(head, rows, deco, (rowspan or {}).get(head[0], ())))
            elif line.startswith("- "):
                items.append(self.inline(line[2:]))
            elif line.strip():
                flush()
                out.append(f'<p class="small">{self.inline(line)}</p>')
        flush()
        return "".join(out)


# --- the page ------------------------------------------------------------------------------------------------------

def _section(sections, prefix):
    for head, lines in sections:
        if head.startswith(prefix):
            return head, lines
    return None, []


def _glyph(slot):
    for prefix, name in GLYPHS:
        if slot.startswith(prefix):
            return name
    return "body"


def render(r: dict, icons=None) -> str:
    """The whole page as a string. icons: an icons.Icons (art or not) or None for placeholders and plain pills."""
    p = Page(r, icons)
    gd = r.get("guide")
    rep, tabs = capture(cli.render_checkup, r)
    p.notes = {m.group(1) for m in (re.match(r"- \[(\w+)\] ", x) for x in _section(rep, "Notes")[1]) if m}
    gsec, gtabs = capture(cli.render_guide, r) if gd is not None else ([], [])
    main, nx = r["main"], r.get("next")
    node_ids = {}
    for n in ((nx or {}).get("passives") or []) + ((r.get("tree") or {}).get("nodes") or []):
        if n.get("id") is not None:
            node_ids.setdefault(n["name"], n["id"])
    asc_ids = {n["name"]: n.get("id") for n in (nx or {}).get("ascendancy") or []}
    skill_names = {g["skill"] for g in r.get("groups") or []} | {g["skill"] for g in main}
    spirit_names = {o["name"] for o in r.get("spirit_options") or []}

    def name_cell(ci, cell, row, col=0):
        if ci != col:
            return None
        if cell in skill_names or cell in spirit_names:
            return f'<span class="nm">{p.skill_ic(cell)}{esc(cell)}</span>'
        return None

    body = []
    add = body.append

    # ---- header
    title = f"{'Play guide' if gd is not None else 'Leveling check-up'} — level {r['level']}"
    chips = []
    name = (nx or {}).get("ascendancyName")
    if name and name != "None":
        chips.append(f'<span class="chip">Ascendancy <b>{esc(name)}</b> · {esc(nx["ascUsed"])}/{esc(nx["ascMax"])} points</span>')
    chips.append(f'<span class="chip">Uncut gems to <b>level {esc(r["gem_max"])}</b></span>')
    chips.append(f'<span class="chip">Supports to <b>tier {esc(r["support_tier"])}</b></span>')
    if main:
        chips.append(f'<span class="chip">Main skill <b>{esc(main[0]["skill"])}</b></span>')
    add(f'<header class="top"><div class="eyebrow">pob-agent · check-up</div><h1>{esc(title)}</h1>'
        f'<div class="chips">{"".join(chips)}</div></header>')
    toc = [("do", "Do now"), ("skills", "1 Skills"), ("passives", "2 Passives"), ("gear", "3 Gear")]
    if gd is not None:
        toc.append(("jewels", "4 Jewels"))
    toc += [("sustain", "Sustain"), ("notes", "Notes")]
    add('<nav class="toc" aria-label="Sections">' + "".join(f'<a href="#{a}">{t}</a>' for a, t in toc) + "</nav>")

    # ---- 5. summary first
    s = _do_now_flags(r)
    add('<section class="sec" id="do"><h2><span class="n">5</span>Summary · Do now</h2>')
    _, do_lines = _section(rep, "Do now")
    intro = []
    for line in do_lines:
        if line.startswith("Flags"):
            break
        if line.strip() and _table_index(line) is None:
            intro.append(line)
    add("".join(f'<p class="muted small">{p.inline(x)}</p>' for x in intro))
    measure_skill = {}
    for g in main:
        measure_skill[f"{g['skill']} value"] = g["skill"]
        measure_skill[f"{g['skill']} clear speed (estimate)"] = g["skill"]
    groups = []
    for row in s["do_rows"]:
        if not groups or groups[-1][0] != row[0]:
            groups.append((row[0], []))
        groups[-1][1].append(row)
    spirit0 = (r.get("spirit_options") or [{}])[0].get("name")
    for measure, rows in groups:
        skill = measure_skill.get(measure)
        est = measure.endswith(" (estimate)")
        label = measure[:-len(" (estimate)")] if est else measure
        top = max(m for _, _, _, m, _ in rows) - 1
        lis = []
        for _, change, cost, m, watch in rows:
            if change.startswith("supports: "):
                icon, what = p.skill_ic(skill), p.support_change(change)
            elif change.startswith("gem level "):
                icon = p.skill_ic(skill)
                what = f'<span class="kind">gem level</span> <b>{esc(change[10:])}</b>'
            elif change.startswith("passive: "):
                nm = change[9:]
                icon, what = p.node_ic(node_ids.get(nm)), f'<span class="kind">passive:</span> <b>{esc(nm)}</b>'
            elif change.startswith("ascendancy: "):
                nm = change[12:]
                icon = p.node_ic(asc_ids.get(nm), asc=True)
                what = f'<span class="kind">ascendancy:</span> <b>{esc(nm)}</b>'
            elif change.startswith("Spirit: "):
                icon = p.skill_ic(spirit0) if spirit0 else p.ic(None)
                what = f'<span class="kind">Spirit:</span> <b>{esc(change[8:])}</b>'
            else:
                icon, what = p.ic(None), esc(change)
            width = 100 * (m - 1) / top if top > 0 else 0
            lis.append(f'<li>{icon}<div class="what">{what}</div><span class="cost">{esc(cost)}</span>'
                       f'<div class="gain">{mult_span(m)}<span class="bar"><i style="width:{width:.0f}%"></i></span>'
                       f'</div>' + (f'<div class="watch">{p.inline(watch)}</div>' if watch != "—" else "") + "</li>")
        tag = '<span class="tag est">estimate</span>' if est else ""
        add(f'<section class="card group{" est" if est else ""}"><header>{p.skill_ic(skill) if skill else ""}'
            f'<span class="t">{esc(label)}</span>{tag}</header><ul class="rows">{"".join(lis)}</ul></section>')
    add("<h3>Flags</h3>")
    if s["flags"]:
        add('<ul class="flags">' + "".join(f"<li>{p.inline(f)}</li>" for f in s["flags"]) + "</ul>")
    else:
        add('<p class="muted">Flags: none.</p>')
    if gd is not None:
        lines = [(g, x) for g, x in ((g, _guide_summary_line(g)) for g in gd.get("gear") or []) if x]
        if lines:
            add('<div id="bases"><h3>Bases</h3><ul class="flags bases">')
            for g, line in lines:
                top = g["picks"][0]
                text = p.inline(line)
                if top.get("zh"):
                    base = esc(top["base"])
                    text = text.replace(base, f'{base} <span class="zh" lang="zh-Hant">{esc(top["zh"])}</span>', 1)
                add(f"<li>{text}</li>")
            add("</ul></div>")
    add("</section>")

    # ---- 1. skills and supports
    add('<section class="sec" id="skills"><h2><span class="n">1</span>Skills and supports</h2>')
    if not main:
        add('<p class="muted">No socketed skill deals damage in PoB yet.</p>')
    cards = []
    for g in main:
        lvl = "item-granted, no gem to level" if g.get("source") else f"gem level {g['level']} (cap {r['gem_max']})"
        sups = "".join(p.gem(x["name"], "dead" if x.get("mult") and x["mult"] <= 1 + NOISE else "",
                             f'{esc(x["name"])} {mult_span(x.get("mult"))}') for x in g.get("supports") or [])
        kv = [("now", sups or '<span class="muted">none</span>')]
        lv = (g.get("levels") or {}).get("rows") or []
        if lv and not g.get("source"):
            kv.append(("gem upgrade", ", ".join(f"{esc(e['level'])} → <span class=\"num\">{esc(fmt(e['value']))}</span> "
                                                f"({mult_span(e['mult'])})" for e in lv)))
        checks = g.get("support_checks") or {}
        boss, clear = checks.get("boss"), checks.get("clear")
        merged = boss and clear and _merged(checks)
        big = lambda m: bool(m and m > 1 + REPORT)
        if boss:
            label = "bosses and clearing" if merged else "bosses"
            if big(boss.get("mult")):
                v = f"{p.support_change(_support_diff(boss))} {mult_span(boss['mult'])}"
                own = boss.get("own")
                if own:
                    v += (f'<div class="muted small">without borrowed: {mult_span(own.get("mult"))} with '
                          f'{esc(_names(own["best"], False))} {p.ref("borrow")}</div>')
            else:
                v = "the current supports are the best set found"
            kv.append((label, v))
        if clear and not merged:
            if clear.get("unscored"):
                v = "not estimated (the pack model has no value for this skill)"
            elif big(clear.get("mult")):
                v = f"{p.support_change(_support_diff(clear))} {mult_span(clear['mult'])}"
                if clear.get("dpsMult") is not None:
                    v += f'<div class="muted small">single-target {mult_span(clear["dpsMult"])}</div>'
            else:
                v = "the current supports are the best set found"
            kv.append(('clearing <span class="tag est">est.</span>', v))
        dl = "".join(f"<dt>{k}</dt><dd>{v}</dd>" for k, v in kv)
        cards.append(f'<section class="card skill"><div class="hd">{p.skill_ic(g["skill"], "lg")}<div>'
                     f'<div class="nm">{esc(g["skill"])}</div><div class="muted small">{esc(lvl)} · value '
                     f'<span class="num">{esc(fmt(g["value"]))}</span></div></div></div><dl class="kv">{dl}</dl>'
                     "</section>")
    if cards:
        add('<div class="two">' + "".join(cards) + "</div>")
    head, lines = _section(rep, "Skills")
    add("<h3>All skills</h3>" + p.lines(lines, tabs, name_cell))
    head, lines = _section(rep, "Supports")
    if head:
        add(f"<h3>{esc(head)}</h3>" + p.lines(lines, tabs, name_cell, {"skill": (0,)}))
    # Spirit: the guide's line, then the report's Spirit table and Blasphemy lines (moved here from Sustain)
    _, sus_lines = _section(rep, "Sustain and defences")
    split = next((i for i, x in enumerate(sus_lines) if _table_index(x) is not None
                  and tabs[_table_index(x)][0][0] == "Spirit skill"), len(sus_lines))
    _, g1 = _section(gsec, "1. Skills")
    spirit_line = [x for x in g1 if x.startswith("Spirit: ")]
    if spirit_line or split < len(sus_lines):
        add("<h3>Spirit</h3>" + "".join(f'<p class="small">{p.inline(x)}</p>' for x in spirit_line)
            + p.lines(sus_lines[split:], tabs, name_cell))
    add("</section>")

    # ---- 2. passives
    add('<section class="sec" id="passives"><h2><span class="n">2</span>Passives</h2>')
    t = r.get("tree")
    _, pl = _section(rep, "Passives allocated")
    if not t:
        add(p.lines(pl, tabs))
    else:
        if gd is not None:
            share = sorted((n for n in t.get("nodes") or [] if n.get("type") in ("Notable", "Keystone")
                            and n["share"] > 0), key=lambda n: (-n["share"], n["name"]))[:8]
            stitle = "Core notables"
        else:
            share = [n for n in t["nodes"] if n["share"] >= 0.001][:5]
            stitle = "Largest share of the main skill"
        left = f'<h3 class="first">{esc(stitle)} <span class="muted small">share of the main skill</span></h3>'
        if share:
            hi = max(n["share"] for n in share)
            left += '<ul class="sharelist card">' + "".join(
                f'<li>{p.node_ic(n.get("id"))}<span class="lbl">{esc(n["name"])}<span class="bar"><i style="width:'
                f'{100 * n["share"] / hi:.0f}%"></i></span></span><span class="num">{100 * n["share"]:.1f}%</span></li>'
                for n in share) + "</ul>"
        else:
            left += '<p class="muted">none allocated</p>'
        idle = [x for x in pl if " add nothing to the main skill: " in x]
        right = '<h3 class="first">Allocated, adding nothing to the main skill</h3>'
        if idle:
            count, _, rest = idle[0].partition(" add nothing to the main skill: ")
            right += f'<div class="card pad"><p class="first"><b>{esc(count)}</b></p><dl class="kv">'
            labels = ("notables", "keystones", "sockets", "small nodes")
            for part in rest.split("; "):
                lab = next((x for x in labels if part.startswith(x + " ")), None) or part.split(" ", 1)[0]
                right += f"<dt>{esc(lab)}</dt><dd>{p.inline(part[len(lab):].strip())}</dd>"
            right += "</dl></div>"
        else:
            right += '<p class="muted">none</p>'
        add(f'<div class="two"><section>{left}</section><section>{right}</section></div>')
        other = [x for x in pl if not x.startswith("Largest share") and x not in idle]
        add(p.lines(other, tabs))

    def node_cell(ci, cell, row, col):
        if ci != col:
            return None
        nm = cell.split(" (valued without its option)")[0]
        if col == 0 and nm in asc_ids:
            return f'<span class="nm">{p.node_ic(asc_ids[nm], asc=True)}{esc(cell)}</span>'
        if nm in node_ids:
            return f'<span class="nm">{p.node_ic(node_ids[nm])}{esc(cell)}</span>'
        return None
    head, lines = _section(rep, "Next passives")
    if head:
        def next_deco(ci, cell, row):
            if ci == 0:
                return f'<span class="tag">{esc(cell)}</span>'
            return node_cell(ci, cell, row, 1)
        add(f"<h3>{esc(head)}</h3>" + p.lines(lines, tabs, next_deco, {"best for": (0,)}))
    head, lines = _section(rep, "Next ascendancy trial")
    if head:
        add(f"<h3>{esc(head)}</h3>" + p.lines(lines, tabs, lambda ci, c, rw: node_cell(ci, c, rw, 0)))
    add("</section>")

    # ---- 3. gear
    add('<section class="sec" id="gear"><h2><span class="n">3</span>Gear</h2>')
    if gd is not None:
        _, g3 = _section(gsec, "3. Gear")
        add("".join(f'<p class="muted small">{p.inline(x)}</p>' for x in g3 if x.strip() and not x.startswith(("- ", "  - "))))
        if "gear" in p.notes:
            add(f'<p class="muted small">Affixes are numbered best first {p.ref("gear")}.</p>')
        rep_gear = {s_["slot"]: s_ for s_ in r.get("gear") or []}
        cards = []
        for g in gd.get("gear") or []:
            slot = g["slot"]
            label = slot + (_gear_base(rep_gear[slot]) if slot in rep_gear else "")
            glyph = f'<svg class="glyph" aria-hidden="true"><use href="#g-{_glyph(slot)}"/></svg>'
            if g.get("blocked"):
                cards.append(f'<section class="card slot blocked"><div class="hd">{glyph}<div><div class="sl">'
                             f'{esc(slot)}</div><div class="base muted">blocked by the two-handed main hand</div></div>'
                             "</div></section>")
                continue
            eq = g.get("equipped")
            if eq:
                base = esc(eq["base"]) + (f'<span class="zh" lang="zh-Hant">{esc(eq["zh"])}</span>' if eq.get("zh") else "")
            else:
                base = '<span class="muted">empty</span>'
            inner = (f'<div class="hd">{glyph}<div><div class="sl">{esc(label)}</div><div class="base">{base}</div>'
                     + (f'<div class="muted small">unique equipped: {esc(g["unique"])}</div>' if g.get("unique") else "")
                     + "</div></div>")
            picks = g.get("picks") or []
            if picks:
                lab = ("same granted skill" if g.get("grantsSkill") else "other bases of this type") \
                    if g.get("rule") == "weapon" else "pick up"
                lis = []
                for pk in picks:
                    tag = ('<span class="tag keep">keep</span>' if pk.get("equipped")
                           else f'<span class="tag">{esc(lab)}</span>')
                    zh = f' <span class="zh" lang="zh-Hant">{esc(pk["zh"])}</span>' if pk.get("zh") else ""
                    lis.append(f'<li>{tag}<span>{esc(pk["base"])}{zh}</span>'
                               f'<span class="d">{p.inline(_pick_detail(g, pk))}</span></li>')
                inner += f'<ul class="picks">{"".join(lis)}</ul>'
            inner += '<div class="lab">affixes to look for</div>'
            if g.get("error"):
                inner += f'<p class="small">not measured ({esc(g["error"])})</p>'
            elif g.get("affixes"):
                inner += '<ol class="affix">' + "".join(f"<li>{esc(a)}</li>" for a in g["affixes"]) + "</ol>"
            else:
                inner += '<p class="small muted">none measured adds to the weighted outputs</p>'
            cards.append(f'<section class="card slot">{inner}</section>')
        add('<div class="gear">' + "".join(cards) + "</div>")
    else:
        head, lines = _section(rep, "Gear: affixes to look for")
        if head:
            add(p.lines(lines, tabs))
        else:
            add('<p class="muted">Gear not checked.</p>')
    add("</section>")

    # ---- 4. jewels (guide only)
    if gd is not None:
        add('<section class="sec" id="jewels"><h2><span class="n">4</span>Jewels</h2>')
        jewels = gd.get("jewels") or []
        if nx is None:
            add('<p class="muted">Jewel sockets not checked (--no-next).</p>')
        elif not jewels:
            add('<p class="muted">No empty jewel socket.</p>')
        cards = []
        glyph = '<svg class="glyph" aria-hidden="true"><use href="#g-jewel"/></svg>'
        for j in jewels:
            hd = f'<div class="hd">{glyph}<div><div class="sl">{esc(j["name"])} · empty</div>'
            if j.get("error"):
                cards.append(f'<section class="card slot">{hd}<div class="base muted">not measured ({esc(j["error"])})'
                             "</div></div></div></section>")
            elif not j.get("base"):
                cards.append(f'<section class="card slot">{hd}<div class="base muted">no jewel affix raises the main '
                             "skill's value</div></div></div></section>")
            else:
                zh = f'<span class="zh" lang="zh-Hant">{esc(j["zh"])}</span>' if j.get("zh") else ""
                cards.append(f'<section class="card slot">{hd}<div class="base">{esc(j["base"])}{zh}</div></div></div>'
                             '<div class="lab">affixes to look for</div><ol class="affix">'
                             + "".join(f"<li>{esc(a)}</li>" for a in j.get("affixes") or []) + "</ol>"
                             f'<p class="small last">Measured with that jewel (mean rolls) in the socket: main skill '
                             f'{mult_span(j.get("mult"))}</p></section>')
        if cards:
            add('<div class="gear">' + "".join(cards) + "</div>")
        add("</section>")

    # ---- sustain and defences
    add('<section class="sec" id="sustain"><h2><span class="n">+</span>Sustain and defences</h2>')
    th = (r.get("thresholds") or {}).get("resists") or {}

    def sustain_deco(ci, cell, row):
        if row[0] == "Resistances" and ci == 1 and th:
            out = []
            for e in RESISTS:
                if e not in th:
                    continue
                v, miss = th[e]["value"], th[e].get("missing") or 0
                full = v + miss
                w = 0.0 if full <= 0 else min(1.0, max(0.0, v / full))
                out.append(f'<span class="res {"warn" if miss > 0 else "ok"}"><span class="rl">{esc(e)} '
                           f'{v:.0f}%</span><span class="bar"><i style="width:{100 * w:.0f}%"></i></span></span>')
            return '<div class="resists">' + "".join(out) + "</div>"
        if row[0].startswith("Mana, ") and ci == 2:
            return p.state(cell)
        return None
    add(p.lines(sus_lines[:split], tabs, sustain_deco))
    add("</section>")

    # ---- notes
    add('<section class="sec" id="notes"><h2><span class="n">i</span>Notes</h2>'
        '<details class="notes" open><summary>How to read the numbers</summary><dl class="notes">')
    _, nl = _section(rep, "Notes")
    for line in nl:
        m = re.match(r"- \[(\w+)\] (.*)", line)
        if m:
            add(f'<dt id="n-{esc(m.group(1))}">[{esc(m.group(1))}]</dt><dd>{p.inline(m.group(2))}</dd>')
    add("</dl></details></section>")

    foot = ["Every number is from the check-up, PoB's base data or the jewel measured in section 4. This page makes "
            "no network request and runs no script."]
    if icons is not None and icons.embedded:
        foot.append("Skill and passive icons are Grinding Gear Games' art, extracted locally from your Path of "
                    "Building copy for personal use; do not redistribute this file (run with --no-icons for a copy "
                    "without game art). Gear glyphs are original drawings.")
    if gd is not None:
        foot.append("Traditional Chinese base names: Grinding Gear Games' in-game text via poe2db (CC BY-NC-SA 3.0).")
    add("<footer>" + "<br>".join(esc(x) for x in foot) + "</footer>")

    css = CSS + ("\n" + icons.css() if icons is not None else "")
    return ("<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n"
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n"
            "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; "
            "style-src 'unsafe-inline'\">\n<meta name=\"referrer\" content=\"no-referrer\">\n"
            f"<title>{esc(title)}</title>\n<style>\n{css}\n</style>\n</head>\n<body>\n{GLYPH_DEFS}\n"
            '<div class="wrap">\n' + "\n".join(body) + "\n</div>\n</body>\n</html>\n")


def write(path, r: dict, icons: bool = True, src=None) -> None:
    """Render and write atomically (temporary name, then rename). stderr: one line if icons fell back, then `wrote`."""
    from .icons import Icons
    ic = Icons(src, art=icons)
    page = render(r, ic)
    if ic.error:
        print(f"icons: {ic.error}; the page uses placeholders", file=sys.stderr)
    path = Path(path)
    fd, tmp = tempfile.mkstemp(prefix=".checkup-", suffix=".html", dir=path.parent if str(path.parent) else ".")
    try:
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            f.write(page)
        mask = os.umask(0)
        os.umask(mask)
        os.chmod(tmp, 0o666 & ~mask)     # mkstemp creates 0600; give the page the usual file mode
        os.replace(tmp, path)
    except BaseException:
        with contextlib.suppress(OSError):
            os.unlink(tmp)
        raise
    print(f"wrote {path}", file=sys.stderr)


# --- static parts: original CSS and line glyphs (MIT, like the code) ----------------------------------------------

GLYPH_DEFS = """<svg width="0" height="0" style="position:absolute" aria-hidden="true">
<symbol id="g-weapon" viewBox="0 0 24 24"><path d="M6 18 17 7M13.5 3.5l7 7-3 3-7-7zM4.5 19.5l1.5-1.5"/></symbol>
<symbol id="g-offhand" viewBox="0 0 24 24"><path d="M12 3l7 3v6c0 5-3.5 8-7 9-3.5-1-7-4-7-9V6z"/></symbol>
<symbol id="g-helmet" viewBox="0 0 24 24"><path d="M5 20v-7a7 7 0 0 1 14 0v7h-4v-5H9v5zM12 6v6"/></symbol>
<symbol id="g-body" viewBox="0 0 24 24"><path d="M8 4l4 2 4-2 4 3-2 4-2-1v10H8V10l-2 1-2-4z"/></symbol>
<symbol id="g-gloves" viewBox="0 0 24 24"><path d="M8 20v-4l-2-3V8a1.5 1.5 0 0 1 3 0V5.5a1.5 1.5 0 0 1 3 0V5a1.5 1.5 0 0 1 3 0v1.5a1.5 1.5 0 0 1 3 0V13l-2 3v4zM9 8v3M12 5.5V11M15 6.5V11"/></symbol>
<symbol id="g-boots" viewBox="0 0 24 24"><path d="M8 4h6v9l5 3v4H8zM8 16h6"/></symbol>
<symbol id="g-amulet" viewBox="0 0 24 24"><path d="M6 3c0 6 3 9 6 10 3-1 6-4 6-10"/><circle cx="12" cy="17" r="3.5"/></symbol>
<symbol id="g-ring" viewBox="0 0 24 24"><circle cx="12" cy="14.5" r="6"/><path d="M12 3l3 3-3 2.5L9 6z"/></symbol>
<symbol id="g-belt" viewBox="0 0 24 24"><path d="M3 9h18v6H3zM9 7.5h6v9H9zM12 10.5v3"/></symbol>
<symbol id="g-jewel" viewBox="0 0 24 24"><path d="M12 3l7 6-7 12L5 9zM5 9h14M9.5 9L12 3l2.5 6L12 21z"/></symbol>
</svg>"""

CSS = """:root{
  --bg:#f5f1e8; --surface:#fffdf8; --surface2:#efe9db; --line:#d9cfbb; --ink:#241f18; --muted:#6b6252;
  --accent:#8a5a0b; --good:#2a7434; --warn:#9c5600; --warn-bg:#fbefd6; --bad:#b03a2a;
  --str:#c24a36; --dex:#3f8f3a; --int:#3b6fc4; --ring:#b58a2c; --asc:#a8432f; --bar:#c79a3a;
  --shadow:0 1px 2px rgba(60,45,20,.08);
}
@media (prefers-color-scheme: dark){
  :root{
    --bg:#13110e; --surface:#1c1915; --surface2:#26221c; --line:#3a332a; --ink:#ebe3d4; --muted:#a2988a;
    --accent:#dcae52; --good:#84cc7c; --warn:#eaa646; --warn-bg:#2e2412; --bad:#e67864;
    --str:#e0705a; --dex:#79c266; --int:#6f9ee6; --ring:#c9a04a; --asc:#cf5d47; --bar:#b98f3c;
    --shadow:none;
  }
}
*{box-sizing:border-box}
html{-webkit-text-size-adjust:100%}
body{margin:0;background:var(--bg);color:var(--ink);
  font:15px/1.5 system-ui,-apple-system,"Segoe UI","PingFang TC","Noto Sans TC","Microsoft JhengHei",sans-serif}
.wrap{max-width:1000px;margin:0 auto;padding:0 16px 64px;overflow-wrap:anywhere}
h1,h2,h3{font-family:"Iowan Old Style","Palatino Linotype",Palatino,Georgia,"PingFang TC","Noto Serif TC",serif;
  font-weight:600;letter-spacing:.01em;text-wrap:balance;margin:0}
h1{font-size:28px;line-height:1.15}
h2{font-size:21px;display:flex;align-items:baseline;gap:10px;padding-bottom:8px;border-bottom:1px solid var(--line);margin:40px 0 14px}
h2 .n{font:600 12px/1 ui-monospace,SFMono-Regular,Menlo,monospace;color:var(--accent);border:1px solid var(--line);
  border-radius:4px;padding:4px 6px;transform:translateY(-3px)}
h3{font-size:15px;font-family:inherit;font-weight:650;margin:22px 0 8px}
h3.first,p.first{margin-top:0}
p{margin:8px 0}
p.last{margin-bottom:0}
a{color:var(--accent)}
code{font:13px ui-monospace,SFMono-Regular,Menlo,monospace}
.muted{color:var(--muted)}
.small{font-size:13px}
header.top{padding:26px 0 6px}
.eyebrow{font:600 12px/1 ui-monospace,SFMono-Regular,Menlo,monospace;letter-spacing:.08em;text-transform:uppercase;color:var(--muted);margin-bottom:8px}
.chips{display:flex;flex-wrap:wrap;gap:6px;margin-top:12px}
.chip{display:inline-flex;align-items:center;gap:6px;border:1px solid var(--line);background:var(--surface);border-radius:999px;
  padding:3px 10px;font-size:13px;white-space:nowrap}
.chip b{font-weight:650}
nav.toc{position:sticky;top:0;z-index:5;background:var(--bg);border-bottom:1px solid var(--line);margin:14px -16px 0;padding:8px 16px;
  display:flex;gap:6px;overflow-x:auto;scrollbar-width:none}
nav.toc a{flex:none;text-decoration:none;color:var(--ink);font-size:13px;padding:5px 10px;border-radius:6px;background:var(--surface2)}
nav.toc a:hover{color:var(--accent)}
.sec{scroll-margin-top:48px}
.m{font:650 14px/1 ui-monospace,SFMono-Regular,Menlo,monospace;font-variant-numeric:tabular-nums;white-space:nowrap}
.m.up{color:var(--good)} .m.flat{color:var(--muted);font-weight:500} .m.down{color:var(--bad)}
.num{font-variant-numeric:tabular-nums;font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:13.5px;white-space:nowrap}
.pos{color:var(--good)} .neg{color:var(--bad)}
.tag{display:inline-block;font:600 10.5px/1 ui-monospace,SFMono-Regular,Menlo,monospace;letter-spacing:.06em;text-transform:uppercase;
  color:var(--muted);border:1px solid var(--line);border-radius:4px;padding:3px 5px;vertical-align:1px;white-space:nowrap}
.tag.est{color:var(--warn);border-color:var(--warn);border-style:dashed}
.tag.keep{color:var(--good);border-color:var(--good)}
.ref{font:500 11px/1 ui-monospace,SFMono-Regular,Menlo,monospace;text-decoration:none;border-bottom:1px dotted currentColor;white-space:nowrap}
.ic{flex:none;display:inline-block;width:36px;height:36px;border-radius:6px;border:1px solid var(--line);
  background:var(--surface2) center/cover no-repeat;vertical-align:middle}
.ic.lg{width:52px;height:52px;border-radius:8px}
.ic.nd{border-radius:50%;border:2px solid var(--ring);box-shadow:0 0 0 1px var(--bg) inset}
.ic.asc{border-color:var(--asc)}
.ic.none{background-image:repeating-linear-gradient(135deg,transparent 0 4px,var(--line) 4px 5px)}
.glyph{flex:none;width:36px;height:36px;border-radius:6px;border:1px solid var(--line);background:var(--surface2);padding:6px;
  fill:none;stroke:var(--muted);stroke-width:1.6;stroke-linecap:round;stroke-linejoin:round}
.gem{display:inline-flex;align-items:center;gap:5px;border:1px solid var(--line);border-radius:999px;padding:2px 9px 2px 7px;
  background:var(--surface);font-size:13px;white-space:nowrap;margin:2px 0}
.gem::before{content:"";width:9px;height:9px;border-radius:50%;background:var(--muted)}
.gem.str::before{background:var(--str)} .gem.dex::before{background:var(--dex)} .gem.int::before{background:var(--int)}
.gem.out{text-decoration:line-through;color:var(--muted);border-style:dashed}
.gem.in{border-color:var(--good)}
.gem.dead{border-color:var(--warn);border-style:dashed}
.plus{color:var(--muted);font-size:12px}
.arrow{color:var(--muted);margin:0 2px}
.kind{color:var(--muted);font-size:12.5px;margin-right:2px}
.zh{font-family:"PingFang TC","Noto Sans TC","Microsoft JhengHei",sans-serif;font-weight:600;white-space:nowrap}
.card{background:var(--surface);border:1px solid var(--line);border-radius:10px;box-shadow:var(--shadow)}
.card.pad{padding:12px 14px;font-size:14px}
.group{margin:0 0 14px}
.group>header{display:flex;align-items:center;gap:10px;padding:10px 14px;border-bottom:1px solid var(--line)}
.group>header .t{font-weight:650}
.group.est{border-style:dashed}
ul.rows{list-style:none;margin:0;padding:0}
ul.rows>li{display:grid;grid-template-columns:36px minmax(0,1fr) auto 128px;gap:4px 12px;align-items:center;padding:10px 14px;border-top:1px solid var(--line)}
ul.rows>li:first-child{border-top:0}
.watch{grid-column:2/-1;font-size:13px;color:var(--warn);display:flex;gap:6px;align-items:baseline}
.watch::before{content:"watch";font:600 10px/1 ui-monospace,monospace;letter-spacing:.06em;text-transform:uppercase;border:1px solid currentColor;border-radius:3px;padding:2px 4px;flex:none}
.cost{font-size:13px;color:var(--muted);text-align:right}
.gain{display:flex;flex-direction:column;gap:5px;align-items:flex-end}
.bar{display:block;width:100%;height:5px;border-radius:3px;background:var(--surface2);overflow:hidden}
.bar i{display:block;height:100%;background:var(--bar);border-radius:3px}
.flags{list-style:none;margin:0;padding:0}
.flags li{border-left:3px solid var(--warn);background:var(--warn-bg);padding:9px 12px;margin:0 0 6px;border-radius:0 8px 8px 0;font-size:14px}
.flags.bases li{border-left-color:var(--accent);background:var(--surface)}
ul.plain{margin:8px 0;padding-left:20px;font-size:14px}
.two{display:grid;grid-template-columns:1fr 1fr;gap:14px}
.skill{padding:14px}
.skill .hd{display:flex;gap:12px;align-items:center;margin-bottom:10px}
.skill .hd .nm{font-weight:650;font-size:17px}
.kv{display:grid;grid-template-columns:auto 1fr;gap:6px 12px;font-size:14px;margin:0}
.kv dt{color:var(--muted);white-space:nowrap}
.kv dd{margin:0;min-width:0}
.sharelist{list-style:none;margin:0;padding:8px 14px}
.sharelist li{display:grid;grid-template-columns:28px minmax(0,1fr) 56px;gap:10px;align-items:center;padding:5px 0}
.sharelist .ic{width:28px;height:28px}
.sharelist .lbl{display:flex;flex-direction:column;gap:4px;min-width:0}
.sharelist .num{text-align:right}
.scroll{overflow-x:auto;border:1px solid var(--line);border-radius:10px;background:var(--surface);margin:8px 0}
table{border-collapse:collapse;width:100%;font-size:14px}
th,td{text-align:left;padding:8px 12px;border-top:1px solid var(--line);vertical-align:middle;overflow-wrap:normal}
thead th{border-top:0;font:600 11px/1.2 ui-monospace,SFMono-Regular,Menlo,monospace;letter-spacing:.06em;text-transform:uppercase;color:var(--muted);white-space:nowrap;background:var(--surface2)}
td.r,th.r{text-align:right}
tr.sep td{border-top:2px solid var(--line)}
td .ic{width:26px;height:26px;margin-right:8px}
.nm{white-space:nowrap}
.state{font-weight:650}
.state.ok{color:var(--good)} .state.warn{color:var(--warn)}
.resists{display:grid;grid-template-columns:repeat(auto-fill,minmax(110px,1fr));gap:6px 12px;min-width:220px}
.res{display:flex;flex-direction:column;gap:4px}
.res .rl{font-weight:650;white-space:nowrap}
.res.warn .rl{color:var(--warn)} .res.ok .rl{color:var(--good)}
.res.warn .bar i{background:var(--warn)} .res.ok .bar i{background:var(--good)}
.gear{display:grid;grid-template-columns:1fr 1fr;gap:12px;align-items:start}
.slot{padding:12px 14px}
.slot .hd{display:flex;gap:12px;align-items:center}
.slot .sl{font:600 11px/1.3 ui-monospace,SFMono-Regular,Menlo,monospace;letter-spacing:.06em;text-transform:uppercase;color:var(--muted);margin-bottom:5px}
.slot .base{font-weight:650;line-height:1.25}
.slot .base .zh{display:block;font-size:17px;color:var(--accent)}
.slot.blocked{opacity:.6;border-style:dashed}
.picks{list-style:none;margin:10px 0 0;padding:0;border-top:1px solid var(--line)}
.picks li{display:grid;grid-template-columns:auto minmax(0,1fr);gap:2px 10px;padding:8px 0;border-bottom:1px solid var(--line);font-size:14px;align-items:baseline}
.picks .d{grid-column:2;color:var(--muted);font-size:13px}
ol.affix{margin:10px 0 0;padding:0;list-style:none;counter-reset:a;display:flex;flex-wrap:wrap;gap:5px}
ol.affix li{counter-increment:a;font-size:12.5px;border:1px solid var(--line);border-radius:6px;padding:3px 8px 3px 6px;background:var(--surface2)}
ol.affix li::before{content:counter(a);font:600 10.5px/1 ui-monospace,monospace;color:var(--accent);margin-right:6px}
.lab{font:600 11px/1 ui-monospace,SFMono-Regular,Menlo,monospace;letter-spacing:.06em;text-transform:uppercase;color:var(--muted);margin-top:12px}
details.notes{margin-top:8px}
details.notes summary{cursor:pointer;font-weight:650;padding:8px 0}
dl.notes{margin:0;font-size:13.5px}
dl.notes dt{font:600 12px/1.6 ui-monospace,SFMono-Regular,Menlo,monospace;color:var(--accent);margin-top:10px}
dl.notes dd{margin:0;color:var(--muted)}
footer{margin-top:40px;padding-top:14px;border-top:1px solid var(--line);font-size:12.5px;color:var(--muted)}
@media (max-width:720px){
  h1{font-size:23px} h2{font-size:19px}
  .two,.gear{grid-template-columns:1fr}
  ul.rows>li{grid-template-columns:36px minmax(0,1fr) auto;row-gap:6px}
  ul.rows>li .cost{grid-column:2;text-align:left}
  ul.rows>li .gain{grid-column:3;grid-row:1/3;width:84px}
  .watch{grid-column:1/-1}
  th,td{padding:7px 10px}
  table.stack thead{display:none}
  table.stack tr{display:block;border-top:1px solid var(--line);padding:6px 0}
  table.stack tr:first-child{border-top:0}
  table.stack td{display:block;border:0;padding:2px 12px;text-align:left}
  table.stack td:first-child{font-weight:650}
}
@media print{nav.toc{position:static} .card,.scroll{break-inside:avoid}}"""
