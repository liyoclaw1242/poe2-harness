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
ART = "art, extracted locally from your Path of Building copy"   # the footer line shown when icons are embedded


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


def _icons(art=False):
    from pob_agent.icons import Icons
    return Icons(art=art)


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


# --- 3. no new numbers ---------------------------------------------------------------------------------------------

def _same_numbers(r):
    from pob_agent import cli, report_html
    page = _text(report_html.render(r, _icons()))
    texts = _render(cli.render_checkup, r) + _render(cli.render_guide, r)
    assert set(MULT.findall(page)) == set(MULT.findall(texts))
    assert set(PCT.findall(page)) <= set(PCT.findall(texts))
    assert set(DEC.findall(page)) <= set(DEC.findall(texts))
    rows = cli._do_now_flags(r)["do_rows"]
    assert rows
    for measure, change, cost, m, watch in rows:
        for part in (measure.replace(" (estimate)", ""), change, cost, cli.fx(m)) + ((watch,) if watch != "—" else ()):
            assert part in page, part
    for flag in cli._do_now_flags(r)["flags"]:
        assert flag in page, flag
    return page


def test_html_carries_the_text_reports_numbers(runs):
    out, _ = runs
    _same_numbers(_guide_fixture())
    page = _same_numbers(json.loads(out[("guide", "json", "bare")][0]))
    assert "Summary · Do now" in page and page.index("Summary · Do now") < page.index("Skills and supports")


# --- 4. Chinese only on base names ---------------------------------------------------------------------------------

def _cjk_ok(page):
    spans = [m.span() for m in re.finditer(r'<span class="zh" lang="zh-Hant">[^<]*</span>', page)]
    zones = []
    for sec in ("gear", "jewels"):
        m = re.search(rf'<section class="sec" id="{sec}">.*?(?=<section class="sec"|</div>\n</body>)', page, re.S)
        if m:
            zones.append(m.span())
    m = re.search(r'<div id="bases">.*?</div>', page, re.S)
    if m:
        zones.append(m.span())
    hits = [m.start() for m in CJK.finditer(page)]
    assert hits
    for i in hits:
        assert any(a <= i < b for a, b in spans), page[i - 80:i + 20]
        assert any(a <= i < b for a, b in zones), page[i - 80:i + 20]


def test_html_cjk_only_on_base_names(runs):
    from pob_agent import report_html
    page = report_html.render(_guide_fixture(), _icons())
    _cjk_ok(page)
    assert '<div id="bases">' in page and "生鏽巨盔" in page.split('<div id="bases">', 1)[1].split("</div>", 1)[0]
    _cjk_ok(runs[1]["guide_json"])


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
    a = report_html.render(r, _icons(art=True))
    assert a == report_html.render(r, _icons(art=True)) == runs[1]["guide_json"]
    assert report_html.render(_guide_fixture(), _icons()) == report_html.render(_guide_fixture(), _icons())


# --- 7. without the guide key --------------------------------------------------------------------------------------

def test_html_without_guide_key_has_no_bases_or_jewel_cards():
    from pob_agent import report_html
    r = _guide_fixture()
    del r["guide"]
    page = report_html.render(r, _icons())
    assert 'id="bases"' not in page and 'id="jewels"' not in page and 'class="zh"' not in page
    assert not CJK.search(page) and "Leveling check-up — level 41" in page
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
  local files = { }
  if n and n.icon then
    for file, info in pairs(tree.ddsCoords or { }) do
      if type(info[n.icon]) == "number" then files[file] = info[n.icon] end
    end
  end
  out.nodes[tostring(id)] = { icon = n and n.icon or "", files = files }
end
out.treeVersion = build.spec.treeVersion
return out
"""
# a minion gem (no skill entry carries its gem name), a gem whose skills also exist under the same name with another
# icon, and an item-granted skill (no gem of that name)
EXTRA_SKILLS = ["Skeletal Warrior", "Mace Strike", "Chaos Bolt"]


def _names_ids(r):
    names = sorted({g["skill"] for g in r["groups"]} | {o["name"] for o in r.get("spirit_options") or []})
    nx = r.get("next") or {}
    ids = sorted({n["id"] for n in (r.get("tree") or {}).get("nodes") or [] if n.get("type") in ("Notable", "Keystone")}
                 | {n["id"] for n in nx.get("passives") or []} | {n["id"] for n in nx.get("ascendancy") or []
                                                                   if n.get("id") is not None})
    return names, ids


@pytest.fixture(scope="module")
def witch(tmp_path_factory):
    from pob_agent import checkup
    b = _synth_witch(tmp_path_factory.mktemp("html_witch") / "witch.xml")
    return b, checkup.run(b, spirit=False)


def _lookup_matches_pob(build, r):
    ic = _icons()
    names, ids = _names_ids(r)
    names = sorted(set(names) | set(EXTRA_SKILLS))
    with Engine() as eng:
        eng.call("load", **sources.resolve(build))
        lua = eng.call("eval", code=LUA_LOOKUP, names=names, ids=ids)
    assert lua["treeVersion"] == "0_5"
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
    for i in ids:
        hit = ic.lookup_node(i)
        node = lua["nodes"][str(i)]
        assert hit is not None, i
        assert ic._nodes.get(str(i)) == node["icon"], i
        assert node["files"][Path(hit[0]).name] == hit[1], i
    return names, ids


def test_icon_lookup_matches_pob(runs, witch):
    sunder = json.loads(runs[0][("plain", "json", "bare")][0])
    for build, r in ((str(BUILD), sunder), witch):
        names, ids = _lookup_matches_pob(build, r)
        assert names and ids


def test_fixture_skills_and_notables_all_get_an_icon(runs, witch):
    sunder = json.loads(runs[0][("plain", "json", "bare")][0])
    for r in (sunder, witch[1]):
        ic = _icons(art=True)
        names, ids = _names_ids(r)
        names += ["Skeletal Warrior"]                # a minion gem: its skill entry is named "... Minion"
        assert [n for n in names if not ic.skill(n)] == []
        assert [i for i in ids if not ic.node(i)] == []
        assert ic.error is None and ic.embedded and "data:image/png;base64," in ic.css()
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
        assert "Summary · Do now" in page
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
