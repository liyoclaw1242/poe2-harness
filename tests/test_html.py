"""checkup --html (item U): one self-contained page, stdout unchanged, no new numbers, icons decoded at run time.

Builds: the sunder example and synthetic builds only. No game art is stored in the repo: the icon tests build their
BC1/DDS bytes in code, and every page a test writes goes to tmp_path."""
import concurrent.futures
import copy
import html
import json
import re
import struct
import subprocess
import sys
import zlib
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from pob_agent import sources  # noqa: E402
from pob_agent.engine import Engine  # noqa: E402
from test_smoke import BUILD  # noqa: E402
from test_guide import CJK, _guide_fixture, _render, _synth_witch  # noqa: E402

MULT = re.compile(r"(?<![\w.])[<>]?x\d+\.\d\d(?!\d)")
PCT = re.compile(r"[+-]?\d+(?:\.\d+)?%")
DEC = re.compile(r"\d+\.\d+")
ART = "Grinding Gear Games 的美術，從你本機的 Path of Building 擷取"   # the footer line shown when icons are embedded


def _cli_proc(*argv):
    """The CLI in its own process: (stdout, stderr)."""
    out = subprocess.run([sys.executable, "-m", "pob_agent.cli", *argv], cwd=ROOT / "harness", capture_output=True,
                         text=True, timeout=900)
    assert out.returncode == 0, out.stderr
    return out.stdout, out.stderr


def _text(page):
    """Visible text of a page: no style, glyph definitions or footer; × -> x and → -> -> as in the text report."""
    page = re.sub(r"<style>.*?</style>|<svg.*?</svg>|<footer>.*?</footer>|<title>.*?</title>", " ", page, flags=re.S)
    page = re.sub(r"</?(td|th|tr|li|p|div|dt|dd|h[1-3]|header|section|ul|ol|table)\b[^>]*>", " ", page)
    page = html.unescape(re.sub(r"<[^>]+>", "", page))
    return re.sub(r"\s+", " ", page.replace("×", "x").replace("→", "->"))


def _icons(art=False, r=None):
    """The page's icons; r: a check-up result, whose build's tree the node ids belong to (as report_html.write)."""
    from pob_agent.icons import Icons
    return Icons(art=art, tree=(r or {}).get("tree_version"))


@pytest.fixture(scope="module")
def runs(tmp_path_factory):
    """The sunder example through the CLI, text and JSON, with and without --guide, with and without --html (eight
    processes in parallel)."""
    d = tmp_path_factory.mktemp("html")
    jobs = {}
    for guide in (False, True):
        for js in (False, True):
            base = (["--json"] if js else []) + ["checkup", str(BUILD), "--no-spirit"] + (["--guide"] if guide else [])
            key = ("guide" if guide else "plain", "json" if js else "text")
            jobs[key + ("bare",)] = base
            jobs[key + ("html",)] = base + ["--html", str(d / f"{key[0]}_{key[1]}.html")]
    with concurrent.futures.ThreadPoolExecutor(len(jobs)) as pool:
        futs = {k: pool.submit(_cli_proc, *argv) for k, argv in jobs.items()}
        out = {k: f.result() for k, f in futs.items()}
    pages = {p.stem: p.read_text(encoding="utf-8") for p in d.glob("*.html")}
    return out, pages


# --- 1. stdout -----------------------------------------------------------------------------------------------------

def test_html_flag_leaves_stdout_byte_identical(runs):
    out, pages = runs
    for mode in ("plain", "guide"):
        for fmt in ("text", "json"):
            assert out[(mode, fmt, "html")][0] == out[(mode, fmt, "bare")][0], (mode, fmt)
            assert out[(mode, fmt, "html")][1].strip().endswith(f"{mode}_{fmt}.html")
    # --html runs the guide pass for the page only: no `guide` key unless --guide is passed (U-1)
    assert "guide" not in json.loads(out[("plain", "json", "html")][0])
    assert "guide" in json.loads(out[("guide", "json", "html")][0])
    assert set(pages) == {"plain_text", "plain_json", "guide_text", "guide_json"}
    # the page is the same with or without --guide on stdout (it always has the guide pass)
    assert pages["plain_json"] == pages["guide_json"] == pages["plain_text"] == pages["guide_text"]


# --- 2. self-contained ---------------------------------------------------------------------------------------------

def _self_contained(page):
    assert "<script" not in page.lower() and "javascript:" not in page.lower()
    assert ('<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; img-src data:; '
            "style-src 'unsafe-inline'\">") in page
    assert not re.search(r"<[^>]*\ssrc=", page)            # no src attribute on any element
    for href in re.findall(r'href="([^"]*)"', page):
        assert href.startswith("#"), href
    for url in re.findall(r"url\(([^)]*)\)", page):
        assert url.startswith("data:image/png;base64,"), url[:40]
    assert "http:" not in page and "https:" not in page and "@import" not in page


def test_html_is_one_self_contained_file(runs):
    _, pages = runs
    page = pages["guide_json"]
    _self_contained(page)
    assert "data:image/png;base64," in page          # icons on by default
    assert ART in page        # and the footer says whose art it is (U-6)
    from pob_agent import report_html
    _self_contained(report_html.render(_guide_fixture(), _icons()))


# --- 3. no new numbers (GV4, V-5 parity) ---------------------------------------------------------------------------

NUM = re.compile(r"[+-]?\d+(?:\.\d+)?")


def _items(page, ul_class):
    """The <li> HTML of every <ul class="..."> with exactly that class, in page order."""
    out = []
    for ul in re.findall(rf'<ul class="{ul_class}">(.*?)</ul>', page, re.S):
        out += re.findall(r"<li>(.*?)</li>", ul, re.S)
    return out


def _en_names(fragment):
    return [html.unescape(x) for x in re.findall(r'<span class="en" lang="en">([^<]*)</span>', fragment)]


def _same_numbers(r):
    from pob_agent import cli, report_html
    raw = report_html.render(r, _icons())
    page = _text(raw)
    texts = _render(cli.render_checkup, r) + _render(cli.render_guide, r)
    assert set(MULT.findall(page)) == set(MULT.findall(texts))
    assert set(PCT.findall(page)) <= set(PCT.findall(texts))
    assert set(DEC.findall(page)) <= set(DEC.findall(texts))
    s = cli._do_now_flags(r)
    rows = s["do_rows"]
    assert rows
    # Do now: same count and order, same gain, the English names of each change in its row
    lis = _items(raw, "rows")
    assert len(lis) == len(rows)
    for li, (measure, change, cost, m, watch) in zip(lis, rows):
        t = _text(li)
        assert cli.fx(m) in t, (change, t)
        names = re.sub(r"^(supports: (add |remove )?|passive: |ascendancy: |Spirit: )", "", change)
        for n in re.split(r" \+ | -> ", names):
            if not change.startswith("gem level"):
                assert n.rstrip("*") in _en_names(li), (n, li)
        assert sorted(NUM.findall(t.replace("x", " "))) == sorted(
            NUM.findall((change + " " + cost + " " + cli.fx(m) + " " + (watch if watch != "—" else ""))
                        .replace("x", " "))), (change, t)
    # Flags: same count and order, same numbers, every English name shown is in the English flag
    fl = _items(raw, "flags")
    assert len(fl) == len(s["flags"])
    for li, flag in zip(fl, s["flags"]):
        t = _text(li)
        assert sorted(NUM.findall(t.replace("x", " "))) == sorted(NUM.findall(flag.replace("x", " "))), (flag, t)
        for n in _en_names(li):
            assert n in flag, (n, flag)
    return page


def test_html_carries_the_text_reports_numbers(runs):
    from pob_agent.report_html import L
    out, _ = runs
    _same_numbers(_guide_fixture())
    page = _same_numbers(json.loads(out[("guide", "json", "bare")][0]))
    assert page.index(L["h_do"]) < page.index(L["h_skills"])


# --- 4. Chinese: only label texts and official names (GV1, V-1, V-2, GV2, GV3, GV6) -----------------------------
# Supersedes U's test_html_cjk_only_on_base_names (CJK only on base names) and the page language "en" (V-7).

def _tables():
    from pob_agent import checkup
    from pob_agent.report_html import load_names
    t = load_names()
    t["bases"] = {}
    names = checkup.load_zh()
    return t, lambda en: checkup.zh_name(en, names)


def _guide_bases(r):
    """en -> zh of every base the guide carries (the guide takes them from the base table; test_guide checks that)."""
    out = {}
    gd = r.get("guide") or {}
    for g in gd.get("gear") or []:
        for b in ([g["equipped"]] if g.get("equipped") else []) + (g.get("picks") or []):
            out[b["base"]] = b.get("zh")
    for j in gd.get("jewels") or []:
        if j.get("base"):
            out[j["base"]] = j.get("zh")
    return out


def _gv1(page, r):
    """Every name element pairs its zh with the table's zh of its English name; no other CJK than label texts."""
    from pob_agent.report_html import L, NOTES_ZH
    tables, _ = _tables()
    base_zh = _guide_bases(r).get
    assert '<html lang="zh-Hant">' in page
    rx = re.compile(r'<span class="name" data-kind="(\w+)">(?:<span class="zh" lang="zh-Hant">([^<]*)</span> )?'
                    r'<span class="en" lang="en">([^<]*)</span></span>')
    paired = 0
    for kind, zh, en in rx.findall(page):
        en, zh = html.unescape(en), html.unescape(zh) if zh else None
        want = base_zh(en) if kind == "bases" else tables[kind].get(en)
        assert zh == want, (kind, en, zh, want)
        paired += bool(zh)
    rest = rx.sub(" ", page)
    assert 'class="zh"' not in rest                    # no zh span outside a name element
    rest = re.sub(r"<[^>]+>", " ", re.sub(r"<style>.*?</style>", " ", rest, flags=re.S))
    rest = html.unescape(rest)
    whole, frags = set(), set()
    for v in list(L.values()) + list(NOTES_ZH.values()):
        for part in re.split(r"\{\w+\}|<[^>]+>", v):
            if CJK.search(part):
                whole.add(part.strip())
            frags.update(re.findall(r"[^\x00-\x7f]+", part))
    for f in sorted(whole, key=len, reverse=True) + sorted(frags, key=len, reverse=True):
        rest = rest.replace(f, " ")
    left = CJK.findall(rest)
    assert not left, "".join(left)[:80]
    return paired


def test_html_chinese_is_labels_and_official_names(runs):
    from pob_agent import report_html
    from pob_agent import checkup
    r = _guide_fixture()
    assert _gv1(report_html.render(r, _icons()), r) > 3
    r = json.loads(runs[0][("guide", "json", "bare")][0])
    assert _gv1(runs[1]["guide_json"], r) > 20
    names = checkup.load_zh()
    assert all(zh == checkup.zh_name(en, names) for en, zh in _guide_bases(r).items())


def test_html_labels_are_not_game_names_and_glossary_terms_are_used():
    from pob_agent.report_html import GLOSSARY, L, NOTES_ZH
    tables, _ = _tables()
    from pob_agent import checkup
    zh_values = set().union(*[set(t.values()) for t in tables.values()]) | set(checkup.load_zh().values())
    en_names = set().union(*[set(t) for t in tables.values()])
    for k, v in L.items():
        assert v not in zh_values and v not in en_names, (k, v)
    text = "".join(L.values()) + "".join(NOTES_ZH.values())
    from pob_agent.report_html import OWN
    assert {t for t, pg in GLOSSARY.items() if pg == OWN} == {"單一目標", "召喚上限", "詛咒上限", "價值"}
    for term, page in GLOSSARY.items():
        assert term in text, term                      # every registered term is used
        assert page in (OWN, "Keystone", "Notable", "Ascendancy_class", "Skill_Gems", "Support_Gems", "Spirit_Gems",
                        "Charms", "Jewels", "Amulets")


@pytest.mark.skipif(not __import__("os").environ.get("POE2DB_PAGES"),
                    reason="set POE2DB_PAGES to the folder(s) of saved poe2db.tw/tw pages (local check, not in repo)")
def test_glossary_terms_occur_on_their_source_pages():
    import os
    from pob_agent.report_html import GLOSSARY
    dirs = os.environ["POE2DB_PAGES"].split(os.pathsep)
    from pob_agent.report_html import OWN
    for term, page in GLOSSARY.items():
        if page == OWN:
            continue
        files = [Path(d) / f"{page}.html" for d in dirs if (Path(d) / f"{page}.html").exists()]
        assert files and term in files[0].read_text(encoding="utf-8"), (term, page)


def _gv2(r, page):
    """Every English name of the check-up shown on the page appears as an English name element; with its zh when
    the table has it (checked by _gv1)."""
    from pob_agent import cli
    shown = set(_en_names(page))
    want = {("gems", g["skill"]) for g in r["groups"]}
    for g in r["main"]:
        want |= {("gems", s_["name"]) for s_ in g.get("supports") or []}
        for sc in (g.get("support_checks") or {}).values():
            want |= {("gems", x["name"]) for x in sc.get("best") or []} | {("gems", x) for x in sc.get("current") or []}
    want |= {("gems", o["name"]) for o in (r.get("spirit_options") or [])[:3]}
    nx = r.get("next") or {}
    if nx:
        want |= {("passives", n["name"]) for _, n in cli._next_rows(nx)[0]}
        want |= {("passives", n["name"]) for n in nx.get("ascendancy") or []}
        if nx.get("ascendancyName") not in (None, "None"):
            want.add(("classes", nx["ascendancyName"]))
    for g in (r.get("guide") or {}).get("gear") or []:
        for b in ([g["equipped"]] if g.get("equipped") else []) + (g.get("picks") or []):
            want.add(("bases", b["base"]))
    for j in (r.get("guide") or {}).get("jewels") or []:
        if j.get("base"):
            want.add(("bases", j["base"]))
    missing = sorted(n for _, n in want if n not in shown)
    assert not missing, missing


def test_html_every_name_is_searchable_in_english(runs):
    from pob_agent import report_html
    r = _guide_fixture()
    _gv2(r, report_html.render(r, _icons()))
    r = json.loads(runs[0][("guide", "json", "bare")][0])
    _gv2(r, runs[1]["guide_json"])


def test_name_lookup_is_by_kind():
    # V-2: the same English name is a gem and a passive with different Chinese names
    from pob_agent import report_html
    tables, _ = _tables()
    both = [n for n in ("Deep Freeze", "Apocalypse") if n in tables["gems"] and n in tables["passives"]
            and tables["gems"][n] != tables["passives"][n]]
    assert both
    p = report_html.Page(_guide_fixture(), None)
    for n in both:
        assert tables["gems"][n] in p.name("gems", n) and tables["passives"][n] in p.name("passives", n)
        assert tables["passives"][n] not in p.name("gems", n)
    star = p.name("gems", "Pierce I*")
    assert ">Pierce I</span>" in star and star.endswith('<span class="star">*</span>')
    opt = p.name("passives", "Conduit (valued without its option)")
    assert ">Conduit</span>" in opt


def test_names_table_keys_coverage_tiers_and_licence():
    # GV3 / V-3: keys are PoB names, coverage >= 95%, no tier mismatch, source and licence recorded
    from pob_agent.engine import POB_SRC
    from pob_agent.icons import load_tree
    d = json.loads((ROOT / "harness" / "pob_agent" / "data" / "names_zh_tw.json").read_text(encoding="utf-8"))
    assert d["_source"].startswith("https://poe2db.tw/tw/") and d["_licence"] == "CC BY-NC-SA 3.0"
    gems_lua = (POB_SRC / "Data" / "Gems.lua").read_text(encoding="utf-8")
    gem_names = set(re.findall(r'\n\t\tname = "([^"]+)"', gems_lua))
    skill_names = set()
    for f in (POB_SRC / "Data" / "Skills").glob("*.lua"):
        skill_names |= set(re.findall(r'\bname = "([^"]+)"', f.read_text(encoding="utf-8")))
    def names_of(tree):
        nodes = {n["name"]: n for n in tree["nodes"].values() if isinstance(n, dict) and n.get("name")}
        options = {o["name"] for n in tree["nodes"].values() if isinstance(n, dict)
                   and isinstance(n.get("options"), dict) for o in n["options"].values()
                   if isinstance(o, dict) and o.get("name")}
        classes = {c["name"] for c in tree["classes"]} | {a["name"] for c in tree["classes"] for a in c["ascendancies"]}
        return nodes, options, classes
    # every tree version a build can be on (tree.json, or tree.lua as PoB loads it): names of the newest and of 0_5
    nodes, options, classes = names_of(load_tree(POB_SRC))
    old_nodes, old_options, old_classes = names_of(load_tree(POB_SRC, "0_5"))
    assert set(d["gems"]) <= gem_names | skill_names
    assert set(d["passives"]) <= set(nodes) | options | classes | set(old_nodes) | old_options | old_classes
    assert set(d["classes"]) <= classes | old_classes
    # names poe2db's zh list pages do not carry yet (tests/data/zh_names_not_upstream.json) are out of the
    # denominators; the list only shrinks: a name that gains a zh name must leave it, and every name is still PoB's
    missing = json.loads((ROOT / "tests" / "data" / "zh_names_not_upstream.json").read_text(encoding="utf-8"))
    notables = {k for k, n in nodes.items() if n.get("isNotable") or n.get("isKeystone")}
    assert set(missing["gems"]) <= gem_names and set(missing["passives"]) <= notables
    assert not set(missing["gems"]) & set(d["gems"]), "now in the table: remove from zh_names_not_upstream.json"
    assert not set(missing["passives"]) & set(d["passives"]), "now in the table: remove from zh_names_not_upstream.json"
    assert len(set(d["gems"]) & gem_names) >= 0.95 * len(gem_names - set(missing["gems"]))
    assert len(set(d["passives"]) & notables) >= 0.95 * len(notables - set(missing["passives"]))
    # a 0_5 build (sunder) keeps a zh name for every notable and keystone of its tree
    old_notables = {k for k, n in old_nodes.items() if n.get("isNotable") or n.get("isKeystone")}
    assert len(set(d["passives"]) & old_notables) >= 0.95 * len(old_notables)
    tier = lambda s: (re.search(r"(?<![A-Za-z])([IVX]+|[Ⅰ-Ⅻ])\s*$", s) or [None, None])[1]
    for kind in ("gems", "passives", "classes"):
        bad = [(en, zh) for en, zh in d[kind].items() if tier(en) != tier(zh)]
        assert not bad, bad


def test_option_nodes_are_indexed_and_keep_their_icon(tmp_path):
    # a class option of a node (Principal Infusion -> Entropy for a Witch) is a passive name of its own: the extractor
    # indexes it, the page looks it up by that name, and its icon is the option's, not the base node's
    import importlib.util
    from pob_agent import report_html
    from pob_agent.engine import POB_SRC
    from pob_agent.icons import Icons
    spec = importlib.util.spec_from_file_location("extract_zh_names", ROOT / "harness" / "tools" / "extract_zh_names.py")
    ex = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(ex)
    pages = tmp_path / "pages"
    pages.mkdir()
    (pages / "Notable.html").write_text('<a class="PassiveSkills" href="Entropy">測試</a>'
                                        '<a class="PassiveSkills" href="Principal_Infusion">測試二</a>', encoding="utf-8")
    out, _ = ex.extract(str(pages), str(POB_SRC))
    assert out["passives"] == {"Entropy": "測試", "Principal Infusion": "測試二"}
    ic = Icons(art=False)
    assert ic.node_key(64046, "Entropy") != ic.node_key(64046) == ic.node_key(64046, "Principal Infusion")
    assert ic.lookup_node(64046, "Entropy") is not None
    p = report_html.Page(_guide_fixture(), None, {"gems": {}, "passives": out["passives"], "classes": {}})
    assert '<span class="zh" lang="zh-Hant">測試</span> <span class="en" lang="en">Entropy</span>' \
        in p.name("passives", "Entropy")
    r = _guide_fixture()
    r["next"]["passives"][0].update(id=64046, name="Entropy")
    art = Icons(art=True)
    page = report_html.render(r, art)
    assert art.node(64046, "Entropy") in page


def test_html_without_the_names_table_prints_english_names(tmp_path, monkeypatch):
    # GV6
    from pob_agent import report_html
    monkeypatch.setattr(report_html, "NAMES_FILE", tmp_path / "missing.json")
    page = report_html.render(_guide_fixture(), _icons())
    for kind in ("gems", "passives", "classes"):
        assert not re.search(rf'data-kind="{kind}"><span class="zh"', page)
    assert 'data-kind="gems"><span class="en" lang="en">Spark</span>' in page
    _self_contained(page)


# --- 5. escaping ---------------------------------------------------------------------------------------------------

def test_html_escapes_build_strings():
    from pob_agent import report_html
    r = _guide_fixture()
    bad = '<img src=x onerror="alert(1)">'
    r["guide"]["gear"][0]["unique"] = bad
    r["gear"][0]["unique"] = bad
    r["main"][0]["skill"] = "Spark <i>"
    r["config_flags"] = [{"type": "check", "label": "Is <b>on</b>?", "mult": 1.1}]
    page = report_html.render(r, _icons())
    assert "<img" not in page and "<i>" not in page and "<b>on" not in page
    assert "&lt;img src=x onerror=&quot;alert(1)&quot;&gt;" in page and "Spark &lt;i&gt;" in page
    _self_contained(page)


# --- 6. deterministic ----------------------------------------------------------------------------------------------

def test_html_is_deterministic(runs):
    from pob_agent import report_html
    r = json.loads(runs[0][("guide", "json", "bare")][0])
    a = report_html.render(r, _icons(art=True, r=r))
    assert a == report_html.render(r, _icons(art=True, r=r)) == runs[1]["guide_json"]
    assert report_html.render(_guide_fixture(), _icons()) == report_html.render(_guide_fixture(), _icons())


# --- 7. without the guide key --------------------------------------------------------------------------------------

def test_html_without_guide_key_has_no_bases_or_jewel_cards():
    from pob_agent import report_html
    r = _guide_fixture()
    del r["guide"]
    page = report_html.render(r, _icons())
    assert 'id="bases"' not in page and 'id="jewels"' not in page
    assert "練功健檢 — 等級 41" in page and 'data-kind="bases"' not in page
    assert "# to maximum Life" in _text(page)       # the report's Gear table instead of the guide's cards
    _self_contained(page)


# --- 8-10. decoder pieces, bytes built here ------------------------------------------------------------------------

def _bc1_block(c0, c1, idx):
    bits = 0
    for i, v in enumerate(idx):
        bits |= v << (2 * i)
    return struct.pack("<HHI", c0, c1, bits)


def test_bc1_block_decodes_to_known_pixels():
    from pob_agent.icons import bc1_decode
    red, blue = 0xF800, 0x001F
    # c0 > c1: four opaque colours (c0, c1, 2/3 c0 + 1/3 c1, 1/3 c0 + 2/3 c1)
    px = bc1_decode(_bc1_block(red, blue, [0, 1, 2, 3] * 4), 4, 4)
    assert [tuple(px[i * 4:i * 4 + 4]) for i in range(4)] == [(255, 0, 0, 255), (0, 0, 255, 255),
                                                               (170, 0, 85, 255), (85, 0, 170, 255)]
    # c0 <= c1: three colours and transparent black
    px = bc1_decode(_bc1_block(blue, red, [0, 1, 2, 3] * 4), 4, 4)
    assert [tuple(px[i * 4:i * 4 + 4]) for i in range(4)] == [(0, 0, 255, 255), (255, 0, 0, 255),
                                                               (127, 0, 127, 255), (0, 0, 0, 0)]
    # a 2x2 image keeps the top-left texels of the block
    px = bc1_decode(_bc1_block(red, blue, [1, 0, 3, 3, 0, 1, 3, 3] + [3] * 8), 2, 2)
    assert px == bytes([0, 0, 255, 255, 255, 0, 0, 255, 255, 0, 0, 255, 0, 0, 255, 255])


def test_png_writer_round_trips():
    from pob_agent.icons import data_uri, png
    w, h = 3, 2
    rgba = bytes(range(w * h * 4))
    b = png(w, h, rgba)
    assert b[:8] == bytes([0x89]) + b"PNG\r\n\x1a\n"
    pos, chunks = 8, {}
    while pos < len(b):
        n, tag = struct.unpack_from(">I4s", b, pos)
        data = b[pos + 8:pos + 8 + n]
        assert struct.unpack_from(">I", b, pos + 8 + n)[0] == zlib.crc32(tag + data)
        chunks[tag] = data
        pos += 12 + n
    assert struct.unpack(">2I5B", chunks[b"IHDR"]) == (w, h, 8, 6, 0, 0, 0)
    raw = zlib.decompress(chunks[b"IDAT"])
    assert raw == b"".join(b"\0" + rgba[y * w * 4:(y + 1) * w * 4] for y in range(h))
    assert data_uri(b).startswith("data:image/png;base64,")


def _dds(w, h, mips, layers, fmt, payload):
    head = bytearray(148)
    head[0:4] = b"DD" + b"S "
    struct.pack_into("<I", head, 4, 124)
    struct.pack_into("<2I", head, 12, h, w)
    struct.pack_into("<I", head, 28, mips)
    head[84:88] = b"DX" + b"10"
    struct.pack_into("<5I", head, 128, fmt, 3, 0, layers, 0)
    return bytes(head) + payload


def test_dds_array_slicing():
    from pob_agent.icons import IconError, Sheet
    red, green, blue, white = 0xF800, 0x07E0, 0x001F, 0xFFFF
    solid = lambda c: _bc1_block(c, 0, [0] * 16)
    # two layers of an 8x8 BC1 array, each followed by its 4x4 mip: 4 blocks + 1 block per layer
    layer1 = solid(red) * 4 + solid(green)
    layer2 = solid(blue) * 4 + solid(white)
    sheet = Sheet(_dds(8, 8, 2, 2, 71, layer1 + layer2))
    assert (sheet.w, sheet.h, sheet.layers, sheet.sizes) == (8, 8, 2, [32, 8])
    w, h, px = sheet.rgba(2, 0)
    assert (w, h) == (8, 8) and px[:4] == bytes([0, 0, 255, 255]) and px[-4:] == bytes([0, 0, 255, 255])
    w, h, px = sheet.rgba(1, 1)
    assert (w, h) == (4, 4) and set(px[i:i + 4] for i in range(0, len(px), 4)) == {bytes([0, 255, 0, 255])}
    assert sheet.rgba(2, 1)[2][:4] == bytes([255, 255, 255, 255])
    assert sheet.icon_mip() == 0
    # RGBA8 arrays are copied as they are
    rgba = Sheet(_dds(1, 1, 1, 2, 28, bytes([1, 2, 3, 4, 5, 6, 7, 8])))
    assert rgba.rgba(2) == (1, 1, bytes([5, 6, 7, 8]))
    with pytest.raises(IconError):
        Sheet(_dds(8, 8, 2, 2, 71, layer1))             # truncated: the layout check fails
    with pytest.raises(IconError):
        Sheet(_dds(8, 8, 1, 1, 98, bytes(64)))          # BC7 is not decoded
    with pytest.raises(IconError):
        sheet.rgba(3)


# --- 11-12. lookups against PoB ------------------------------------------------------------------------------------

LUA_LOOKUP = """
local out = { skills = { }, nodes = { } }
for _, nm in ipairs(req.names) do
  -- PoB's gem tooltip: gemData.grantedEffect.icon (Data/Gems.lua name -> grantedEffectId -> skill)
  local gems = { }
  for _, gem in pairs(data.gems) do
    if gem.name == nm and gem.grantedEffect and gem.grantedEffect.icon then
      table.insert(gems, gem.grantedEffect.icon)
    end
  end
  -- no gem of that name (an item-granted skill): the skill entries of that name
  local named = { }
  for _, s in pairs(data.skills) do
    if s.name == nm and s.icon then table.insert(named, { icon = s.icon, color = s.color or 0 }) end
  end
  local files = { }
  for _, icon in ipairs(gems) do
    for file, info in pairs(data.skillAssets.ddsCoords) do
      if type(info[icon]) == "number" then files[icon .. "|" .. file] = info[icon] end
    end
  end
  for _, e in ipairs(named) do
    for file, info in pairs(data.skillAssets.ddsCoords) do
      if type(info[e.icon]) == "number" then files[e.icon .. "|" .. file] = info[e.icon] end
    end
  end
  out.skills[nm] = { gems = gems, named = named, files = files }
end
local tree = build.spec.tree
for _, id in ipairs(req.ids) do
  local n = tree.nodes[id]
  local files, options, icons = { }, { }, { }
  if n and n.icon then table.insert(icons, n.icon) end
  for _, o in pairs(n and n.options or { }) do
    if o.name and rawget(o, "icon") then options[o.name] = o.icon; table.insert(icons, o.icon) end
  end
  for _, icon in ipairs(icons) do
    for file, info in pairs(tree.ddsCoords or { }) do
      if type(info[icon]) == "number" then files[icon .. "|" .. file] = info[icon] end
    end
    for file, info in pairs(tree.spriteCoords or { }) do
      if type(info[icon]) == "table" then files[icon .. "|" .. file] = info[icon] end
    end
  end
  out.nodes[tostring(id)] = { icon = n and n.icon or "", options = options, files = files }
end
out.treeVersion = build.spec.treeVersion
return out
"""
# a minion gem (no skill entry carries its gem name), a gem whose skills also exist under the same name with another
# icon, and an item-granted skill (no gem of that name)
EXTRA_SKILLS = ["Skeletal Brute", "Mace Strike", "Chaos Bolt"]


def _names_ids(r):
    names = sorted({g["skill"] for g in r["groups"]} | {o["name"] for o in r.get("spirit_options") or []})
    nx = r.get("next") or {}
    ids = sorted({n["id"] for n in (r.get("tree") or {}).get("nodes") or [] if n.get("type") in ("Notable", "Keystone")}
                 | {n["id"] for n in nx.get("passives") or []} | {n["id"] for n in nx.get("ascendancy") or []
                                                                   if n.get("id") is not None})
    return names, ids


def _node_names(r):
    nx = r.get("next") or {}
    return {n["id"]: n["name"] for n in ((r.get("tree") or {}).get("nodes") or []) + (nx.get("passives") or [])
            + (nx.get("ascendancy") or []) if n.get("id") is not None}


@pytest.fixture(scope="module")
def witch(tmp_path_factory):
    from pob_agent import checkup
    b = _synth_witch(tmp_path_factory.mktemp("html_witch") / "witch.xml")
    return b, checkup.run(b, spirit=False)


def _lookup_matches_pob(build, r):
    ic = _icons(r=r)
    names, ids = _names_ids(r)
    names = sorted(set(names) | set(EXTRA_SKILLS))
    with Engine() as eng:
        eng.call("load", **sources.resolve(build))
        lua = eng.call("eval", code=LUA_LOOKUP, names=names, ids=ids)
    assert lua["treeVersion"] == r["tree_version"]
    for nm in names:
        hit, key, row = ic.lookup_skill(nm), ic.skill_key(nm), lua["skills"][nm]
        assert hit is not None, nm
        gems = row.get("gems") or []
        if gems:
            assert key in gems, nm               # the gem's granted effect, as PoB's gem tooltip
        else:
            named = row.get("named") or []
            assert key in ([e["icon"] for e in named if e["color"]] or [e["icon"] for e in named]), nm
        assert row["files"][f"{key}|{Path(hit[0]).name}"] == hit[1], nm
    node_names = _node_names(r)
    for i in ids:
        nm = node_names.get(i)
        hit, key = ic.lookup_node(i, nm), ic.node_key(i, nm)
        node = lua["nodes"][str(i)]
        assert hit is not None, i
        assert key == ((node.get("options") or {}).get(nm) or node["icon"]), i   # an option keeps its own icon
        want = node["files"][f"{key}|{Path(hit[0]).name}"]
        # a DDS layer (0_5), or a sprite rectangle {x, y, w, h} of skills.webp (1_0 on)
        assert (tuple(want[k] for k in "xywh") if isinstance(want, dict) else want) == hit[1], i
    return names, ids


def test_icon_lookup_matches_pob(runs, witch):
    sunder = json.loads(runs[0][("plain", "json", "bare")][0])
    for build, r in ((str(BUILD), sunder), witch):
        names, ids = _lookup_matches_pob(build, r)
        assert names and ids


def test_fixture_skills_and_notables_all_get_an_icon(runs, witch):
    sunder = json.loads(runs[0][("plain", "json", "bare")][0])
    for r in (sunder, witch[1]):
        ic = _icons(art=True, r=r)
        names, ids = _names_ids(r)
        names += ["Skeletal Brute"]                  # a minion gem: its skill entry is named "... Minion"
        assert [n for n in names if not ic.skill(n)] == []
        assert [i for i in ids if not ic.node(i)] == []
        assert ic.error is None and ic.embedded and "data:image/png;base64," in ic.css()
        # node icons: DDS layers decoded to PNG on a 0_5 tree; on 1_0 the skills.webp sheet embedded once
        assert ic.css().count("data:image/webp;base64,") == (r["tree_version"] != "0_5")
    # support gems have no art in PoB: a gem colour instead
    assert (ic.gem_color("Pierce I"), ic.lookup_skill("Pierce I")) == (2, None)


# --- 13. fallback, --no-icons and the footer -----------------------------------------------------------------------

def _patched_cli(monkeypatch, capsys, *argv):
    from pob_agent import checkup, cli
    r = _guide_fixture()
    guide = r.pop("guide")
    monkeypatch.setattr(checkup, "run", lambda *a, **k: copy.deepcopy(r))
    monkeypatch.setattr(checkup, "guide", lambda *a, **k: copy.deepcopy(guide))
    cli.main(list(argv))
    return capsys.readouterr()


def test_html_falls_back_without_zstd_or_sheets(tmp_path, monkeypatch, capsys):
    from pob_agent import icons

    def broken(data):
        raise icons.IconError("no zstd decoder (test)")
    for fmt in ([], ["--json"]):
        bare = _patched_cli(monkeypatch, capsys, *fmt, "checkup", "x")
        assert bare.err == ""
        monkeypatch.setattr(icons, "zstd_decompress", broken)
        out = tmp_path / "fallback.html"
        res = _patched_cli(monkeypatch, capsys, *fmt, "checkup", "x", "--html", str(out))
        monkeypatch.undo()
        assert res.out == bare.out
        assert res.err.splitlines() == ["icons: no zstd decoder (test); the page uses placeholders", f"wrote {out}"]
        page = out.read_text(encoding="utf-8")
        assert "data:image" not in page and 'class="ic none"' in page and ART not in page
        assert "摘要 · 立即可做" in page
    # a missing sheet (a synthetic PoB tree with the text data and no art): same fallback, one error
    src = tmp_path / "pob"
    (src / "Data" / "Skills").mkdir(parents=True)
    (src / "Data" / "Skills" / "act_int.lua").write_text(
        'local skills = {}\nskills["SparkPlayer"] = {\n\tname = "Spark",\n\ticon = "Art/Spark.dds",\n\tcolor = 3,\n}\n')
    (src / "Data" / "Skills" / "SkillAssets.lua").write_text(
        'return {\n\tddsCoords={\n\t\t["gem-icons_64_64_BC1.dds.zst"]={\n\t\t\t["Art/Spark.dds"]=5\n\t\t}\n\t}\n}\n')
    ic = icons.Icons(src, art=True)
    assert ic.lookup_skill("Spark") == ("Data/Skills/gem-icons_64_64_BC1.dds.zst", 5) and ic.gem_color("Spark") == 3
    assert ic.skill("Spark") is None and ic.css() == "" and "not found" in ic.error


def test_html_stdout_comes_before_the_guide_pass(tmp_path, monkeypatch, capsys):
    # --html without --guide: stdout is printed before the guide pass runs, so a failing guide pass cannot change it
    from pob_agent import checkup, cli
    from pob_agent.engine import EngineError
    for fmt in ([], ["--json"]):
        bare = _patched_cli(monkeypatch, capsys, *fmt, "checkup", "x")

        def boom(*a, **k):
            raise EngineError("guide pass failed (test)")
        r = _guide_fixture()
        r.pop("guide")
        monkeypatch.setattr(checkup, "run", lambda *a, **k: copy.deepcopy(r))
        monkeypatch.setattr(checkup, "guide", boom)
        out = tmp_path / "never.html"
        rc = cli.main([*fmt, "checkup", "x", "--html", str(out)])
        res = capsys.readouterr()
        monkeypatch.undo()
        assert res.out == bare.out
        assert rc == 2 and "guide pass failed (test)" in res.err and not out.exists()


def test_html_no_icons_has_no_game_art_and_icons_carry_the_footer(tmp_path, monkeypatch, capsys):
    out = tmp_path / "plain.html"
    res = _patched_cli(monkeypatch, capsys, "checkup", "x", "--html", str(out), "--no-icons")
    assert res.err.splitlines() == [f"wrote {out}"]
    page = out.read_text(encoding="utf-8")
    assert "data:image" not in page and ART not in page
    assert 'class="gem dex' in page                  # gem colours are text data, kept without art
    out2 = tmp_path / "icons.html"
    _patched_cli(monkeypatch, capsys, "checkup", "x", "--html", str(out2))
    page = out2.read_text(encoding="utf-8")
    assert "data:image/png;base64," in page and ART in page
    assert not list(tmp_path.glob(".checkup-*"))    # the temporary file was renamed


# --- repo gates: no art, no new dependency -------------------------------------------------------------------------

def test_repo_has_no_game_art():
    files = subprocess.run(["git", "ls-files", "--cached", "--others", "--exclude-standard"], cwd=ROOT,
                           capture_output=True, text=True, check=True).stdout.splitlines()
    exts = tuple("." + e for e in ("png", "dds", "zst", "webp", "jpg", "jpeg", "gif"))
    needles = {"base64 PNG": ("iVBOR" + "w0KGgo").encode(), "PNG": bytes([0x89]) + b"PNG\r\n",
               "DDS": b"DD" + b"S " + bytes([124, 0, 0, 0]), "zstd": bytes([0x28, 0xB5, 0x2F, 0xFD])}
    for f in files:
        if f.startswith("vendor"):
            continue
        assert not f.lower().endswith(exts), f
        p = ROOT / f
        if not p.is_file():
            continue
        data = p.read_bytes()
        for what, needle in needles.items():
            assert needle not in data, (f, what)


def test_pyproject_gains_only_the_icons_extra():
    import tomllib
    proj = tomllib.loads((ROOT / "pyproject.toml").read_text())["project"]
    assert proj["dependencies"] == []
    assert list(proj["optional-dependencies"]) == ["icons"]
    assert all("zstd" in x and "3.14" in x for x in proj["optional-dependencies"]["icons"])
