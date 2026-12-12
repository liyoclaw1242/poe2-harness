"""Play feel (gates FL1-FL11 in docs/research/2026-12-02-play-feel.md): buttons and kept-up states from PoB skill types.

Builds: synthetic builds made here and the sunder example only. The FL8 reference (tests/data/play_feel_reference.json)
was recorded by `python3 tests/test_play_feel.py --record <out.json>` run in a checkout of fc092cd, before the feature;
on PoB 1.0 data it was re-recorded from this tree at cf4774a with the play-feel and anoint sections removed, as the
test removes them (fc092cd cannot run on 1.0 data; docs/research/2026-12-12-pob-1-0-migration.md, Rebaseline).
"""
import concurrent.futures
import html
import json
import re
import subprocess
import sys
from contextlib import contextmanager
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from pob_agent.engine import Engine  # noqa: E402

BUILD = ROOT / "examples" / "builds" / "sunder_gemling_pobbin_cbIdNpC1nKDX.code"
REFERENCE = Path(__file__).resolve().parent / "data" / "play_feel_reference.json"
LEVELING_CACHE = ROOT / "data" / "results" / "leveling_cache"

WITCH = ("for cid, c in pairs(build.spec.tree.classes) do if c.name == 'Witch' then build.spec:SelectClass(cid) end end "
         "build.spec:BuildAllDependsAndPaths() recalc() return true")
LICH = ("for cid, c in pairs(build.spec.tree.classes) do if c.name == 'Witch' then build.spec:SelectClass(cid) "
        "for aid, a in pairs(c.classes) do if a.name == 'Lich' then build.spec:SelectAscendClass(aid) end end end end "
        "build.spec:BuildAllDependsAndPaths() recalc() return build.spec.curAscendClassName")
ETERNAL_LIFE = ("local n for _, node in pairs(build.spec.nodes) do if node.dn == 'Eternal Life' then n = node end end "
                "build.spec:AllocNode(n) build.spec:BuildAllDependsAndPaths() recalc() return n.alloc and true or false")
FL2 = ["Essence Drain 20/0  1\n", "Contagion 20/0  1\n", "Blasphemy 20/0  1\nDespair 20/0  1\n",
       "Skeletal Brute 20/0  1\n", "Pain Offering 20/0  1\n", "Whispers of the Damned 20/0  1\n", "Bonestorm 20/0  1\n"]
SPARK_EXECUTE = ["Spark 20/0  1\nExecute III 1/0  1\n"]
BOW = "Rarity: RARE\nTest Bow\nDualstring Bow"
ZERO_GAIN = {"multiplierCurrentManaPercentage", "SecondsSinceInevitableCrit", "purpleFlameStacks"}
VERDICT_WORDS = re.compile(r"\b(better|worse|recommended|should)\b", re.I)

# PoB's calculated Duration / Cooldown of a group's skill selected as main, the build's selection restored after
SELECTED = ("local keep, g = build.mainSocketGroup, build.skillsTab.socketGroupList[req.group] local mas = g.mainActiveSkill "
            "build.mainSocketGroup = req.group g.mainActiveSkill = req.skill or 1 recalc() local o = build.calcsTab.mainOutput "
            "local r = {duration = o.Duration, cooldown = o.Cooldown} g.mainActiveSkill = mas build.mainSocketGroup = keep "
            "recalc() return r")
SELECTION = ("local r = {main = build.mainSocketGroup, sel = {}} for i, g in ipairs(build.skillsTab.socketGroupList) do "
             "r.sel[#r.sel + 1] = g.mainActiveSkill or 0 end return r")


@contextmanager
def _witch(groups, level=90, cls=WITCH, main=1, items=(), config=None, custom=None):
    """A synthetic build: the class code, one socket group per pasted text, items, configuration."""
    eng = Engine()
    eng.start()
    try:
        eng.call("new", level=level)
        eng.call("eval", code=cls)
        for g in groups:
            eng.call("paste_skill", text=g, main=False)
        for raw in items:
            eng.call("add_item", raw=raw)
        eng.call("set_main", group=main)
        if config or custom:
            eng.call("set_config", **({"values": config} if config else {}), **({"customMods": custom} if custom else {}))
        yield eng
    finally:
        eng.close()


def _feel(eng):
    from pob_agent import checkup
    return checkup.feel(eng)


def _group(fl, label):
    return next(g for g in fl["groups"] if g["label"] == label)


def _skill(g, name):
    return next(s for s in g["skills"] if s["name"] == name)


def _write(eng, path):
    path.write_text(eng.call("save", xml=True)["xml"])
    return str(path)


def _fl2_file(path):
    with _witch(FL2) as eng:
        return _write(eng, path)


def _lich_file(path, node=True):
    with _witch(SPARK_EXECUTE, cls=LICH, config={"conditionLowLife": True}) as eng:
        if node:
            assert eng.call("eval", code=ETERNAL_LIFE)
        return _write(eng, path)


def _cli(root, *argv):
    out = subprocess.run([sys.executable, "-m", "pob_agent.cli", *argv], cwd=Path(root) / "harness",
                         capture_output=True, text=True, timeout=1800)
    assert out.returncode == 0, out.stderr
    return out.stdout


# --- FL8 reference: the same helper runs in this tree and in a checkout of fc092cd ----------------------------------

def reference_outputs(tmp: Path, root: Path = ROOT) -> dict:
    """Outputs that must not move: check-up text and JSON on the sunder example and the synthetic builds, decompose and
    readiness on the sunder example, switch, and leveling / bridge when the local leveling cache exists."""
    builds = {"sunder": str(BUILD), "fl2": _fl2_file(tmp / "fl2.xml"), "lich": _lich_file(tmp / "lich.xml")}
    jobs = {}
    for name, b in builds.items():
        jobs[f"checkup:{name}:text"] = ["checkup", b, "--no-spirit"]
        jobs[f"checkup:{name}:json"] = ["--json", "checkup", b, "--no-spirit"]
    jobs["decompose:sunder"] = ["decompose", builds["sunder"]]
    jobs["readiness:sunder"] = ["readiness", builds["sunder"]]
    jobs["switch:shred"] = ["switch", "--skill", "Shred", "--class", "Druid"]
    if LEVELING_CACHE.is_dir():
        jobs["leveling:witch"] = ["leveling", "--class", "Witch"]
        jobs["bridge:spark"] = ["bridge", "--skill", "Spark", "--class", "Witch"]
    with concurrent.futures.ThreadPoolExecutor(6) as pool:
        futs = {k: pool.submit(_cli, root, *argv) for k, argv in jobs.items()}
        return {k: f.result() for k, f in futs.items()}


def _without_feel(key, text):
    # the anoint section (test_anoint.py, AN8) came after this reference was recorded: removed the same way
    if key.startswith("checkup:") and key.endswith(":json"):
        d = json.loads(text)
        d.pop("feel", None)
        d.pop("anoint", None)
        return json.dumps(d, ensure_ascii=False, indent=1) + "\n"     # the CLI's own json.dump settings
    if key.startswith("checkup:"):
        text = re.sub(r"\n### Anoint \(amulet\)\n.*?(?=\n### )", "", text, flags=re.S)
        return re.sub(r"\n### Play feel\n.*?(?=\n### )", "", text, flags=re.S)
    return text


# --- FL1 -------------------------------------------------------------------------------------------------------------

def test_fl1_rpc_fields_order_determinism_and_state_restored():
    groups = FL2 + ["Controlled Destruction 1/0  1\n", "Raise Zombie 20/0  1\n"]
    with _witch(groups) as eng:
        # group 9 disabled; group 8 holds only a support (no active skill)
        eng.call("eval", code="build.skillsTab.socketGroupList[9].enabled = false recalc() return true")
        stats0, sel0 = eng.call("stats"), eng.call("eval", code=SELECTION)
        a = eng.call("feel_skills")
        stats1, sel1 = eng.call("stats"), eng.call("eval", code=SELECTION)
        b = eng.call("feel_skills")
    assert a == b
    assert stats0 == stats1 and sel0 == sel1
    idx = [g["index"] for g in a["groups"]]
    assert idx == sorted(idx) == [1, 2, 3, 4, 5, 6, 7]          # disabled and support-only groups are absent
    for g in a["groups"]:
        assert {"index", "label", "item", "always_on", "skills"} <= set(g)
        order = [s["index"] for s in g["skills"]]
        assert order == sorted(order)
        for s in g["skills"]:
            assert {"name", "needs_key", "decided_by", "kind", "interval", "casts_per_minute", "base_duration",
                    "calc_duration", "base_cooldown", "calc_cooldown", "duration", "cooldown"} <= set(s)
            assert isinstance(s["needs_key"], bool) and s["decided_by"]
    po = _skill(next(g for g in a["groups"] if g["index"] == 5), "Pain Offering")
    assert po["base_duration"] == 6 and po["calc_duration"] > 0


# --- FL2 / FL3 / FL4 -------------------------------------------------------------------------------------------------

def test_fl2_synthetic_witch():
    with _witch(FL2) as eng:
        fl = _feel(eng)
        po_out = eng.call("eval", code=SELECTED, group=5)
        sig_out = eng.call("eval", code=SELECTED, group=6)
    assert _group(fl, "Essence Drain")["kind"] == "main"
    assert _group(fl, "Contagion")["kind"] == "other"
    blas = _group(fl, "Blasphemy, Despair")
    despair = _skill(blas, "Despair")
    assert blas["always_on"] and despair["needs_key"] is False and despair["decided_by"] == "triggeredBy"
    sk = _group(fl, "Skeletal Brute")
    assert sk["always_on"] and all(s["decided_by"] == "Persistent" for s in sk["skills"])
    po = _group(fl, "Pain Offering")
    assert po["kind"] == "keep up" and po["interval"] == pytest.approx(po_out["duration"])
    assert po["casts_per_minute"] == pytest.approx(60 / po_out["duration"])
    sig = _group(fl, "Whispers of the Damned")
    want = "keep up" if sig_out["duration"] >= sig_out["cooldown"] else "cooldown"
    assert sig["kind"] == want
    assert _skill(sig, "Whispers of the Damned")["calc_cooldown"] == pytest.approx(sig_out["cooldown"])
    assert _group(fl, "Bonestorm")["kind"] == "channel"
    assert fl["buttons"] == 5 and fl["always_on"] == 2
    assert fl["counts"] == {"main": 1, "keep up": 2, "cooldown": 0, "channel": 1, "other": 1}
    assert fl["keep_up_cpm"] == pytest.approx(po["casts_per_minute"] + sig["casts_per_minute"])


def test_fl2_duration_follows_pob_not_skill_data():
    with _witch(FL2) as eng:
        base = _group(_feel(eng), "Pain Offering")
    with _witch(FL2, custom="50% increased Skill Effect Duration") as eng:
        more = _group(_feel(eng), "Pain Offering")
        out = eng.call("eval", code=SELECTED, group=5)
    assert more["interval"] == pytest.approx(out["duration"])
    assert more["interval"] / base["interval"] == pytest.approx(1.5)
    assert _skill(more, "Pain Offering")["base_duration"] == _skill(base, "Pain Offering")["base_duration"] == 6
    assert more["casts_per_minute"] == pytest.approx(60 / more["interval"])


def _bow_sources():
    with _witch(FL2 + ["Scavenged Plating 20/0  1\n"], items=[BOW]) as eng:
        sources = eng.call("eval", code="local r = {} for _, g in ipairs(build.skillsTab.socketGroupList) do "
                                        "if g.source then r[#r + 1] = g.source end end return r")
        return sources, _feel(eng)


@pytest.mark.xfail(strict=True, reason="PoB 1.0 gives a bow no Default Attack: data.characterMeleeSkills.Bow lists it "
                   "under the off-hand class \"Any\" (Data/CharacterMeleeSkills.lua:22-25), and CalcSetup looks up the "
                   "off-hand's own class, never \"Any\" (Modules/CalcSetup.lua:1915-1916); turns red when upstream fixes it")
def test_fl2_bow_default_attack_group():
    sources, fl = _bow_sources()
    assert "Default Attack" in sources
    assert not any(g["source"] == "Default Attack" for g in fl["groups"])


def test_fl2_bow_thorns_illusion_and_invocation():
    sources, fl = _bow_sources()
    assert "Thorns" in sources    # PoB made the group; it is not a button (the bow's Default Attack: the test above)
    assert fl["buttons"] == 5
    assert not any(g["source"] in ("Thorns", "Default Attack") for g in fl["groups"])
    with _witch(FL2 + ["Lingering Illusion 20/0  1\n"]) as eng:
        fl = _feel(eng)
    assert fl["buttons"] == 5 and fl["always_on"] == 3
    assert _group(fl, "Lingering Illusion")["always_on"]
    assert all(s["name"] for g in fl["groups"] for s in g["skills"])     # PoB's nameless helper is not listed
    with _witch(FL2 + ["Elemental Invocation 20/0  1\nSpark 20/0  1\n"]) as eng:
        fl = _feel(eng)
    assert fl["buttons"] == 6 and fl["always_on"] == 2
    inv = _group(fl, "Elemental Invocation, Spark")
    assert inv["kind"] == "other" and inv["reason"] == "invocation" and not inv["always_on"]
    assert _skill(inv, "Spark")["needs_key"] is False


def test_fl3_despair_alone_is_keep_up():
    groups = [g if not g.startswith("Blasphemy") else "Despair 20/0  1\n" for g in FL2]
    with _witch(groups) as eng:
        fl = _feel(eng)
    d = _group(fl, "Despair")
    assert d["kind"] == "keep up" and d["keep_type"] == "AppliesCurse"
    assert fl["buttons"] == 6


def test_fl4_convalescence_is_one_cooldown_button():
    with _witch(FL2 + ["Convalescence 20/0  1\n"]) as eng:
        fl = _feel(eng)
    g = _group(fl, "Convalescence")
    assert len(g["skills"]) == 2 and not g["always_on"]
    persistent = [s for s in g["skills"] if not s["needs_key"]]
    cast = [s for s in g["skills"] if s["needs_key"]]
    assert len(persistent) == 1 and persistent[0]["decided_by"] == "Persistent" and len(cast) == 1
    assert cast[0]["duration"] < cast[0]["cooldown"]
    assert g["kind"] == "cooldown"
    assert fl["buttons"] == 6 and fl["counts"]["cooldown"] == 1


# --- FL5 -------------------------------------------------------------------------------------------------------------

def _no_zero_gain(fl):
    for x in fl["states"] + fl["enemy_states"]:
        assert x["var"] not in ZERO_GAIN and x["low"] != x["high"], x


def test_fl5_withered_row_only_when_set():
    from pob_agent import cli
    from test_guide import _render
    # Contagion first (the main group): PoB 1.0's Withered is increased damage over time taken (CalcPerform.lua:917),
    # which Contagion's DoT takes and Essence Drain's (the FL2 main skill) does not in PoB 1.0
    groups = ["Contagion 20/0  1\n"] + FL2 + ["Withering Presence 20/0  1\n"]
    with _witch(groups) as eng:
        unset = _feel(eng)
    with _witch(groups, config={"multiplierWitheredStackCount": 5}) as eng:
        fl = _feel(eng)
        curve = next(r for r in eng.call("ramp")["ramp"] if r["var"] == "multiplierWitheredStackCount")["curve"]
    assert not any(x["var"] == "multiplierWitheredStackCount" for x in unset["states"])
    w = next(x for x in fl["states"] if x["var"] == "multiplierWitheredStackCount")
    assert w["label"] == "# of Withered Stacks" and w["kept_by"] is None
    # the gain is PoB's own curve: last ÷ first sweep point, and the point at the build's value (5)
    first, last, at5 = curve[0], curve[-1], next(c for c in curve if c["value"] == 5)
    assert (w["first"]["value"], w["last"]["value"]) == (first["value"], last["value"]) == (0, 20)
    assert w["gain"] == pytest.approx(last["dps"] / first["dps"]) and w["gain"] > 1
    assert w["gain_now"] == pytest.approx(at5["dps"] / first["dps"]) and 1 < w["gain_now"] < w["gain"]
    text = _render(cli.render_feel, fl)
    assert (f"- # of Withered Stacks — {cli.fx(last['dps'] / first['dps'])} from 0 to 20; now 5: "
            f"{cli.fx(at5['dps'] / first['dps'])}; how it is kept up is not modelled") in text
    assert "gain = Contagion DPS at the last ÷ first sweep point" in text
    _no_zero_gain(unset)
    _no_zero_gain(fl)


def test_fl5_low_life_kept_by_eternal_life_and_enemy_state_apart():
    from pob_agent import cli
    from test_guide import _render
    with _witch(SPARK_EXECUTE, cls=LICH, config={"conditionLowLife": True}) as eng:
        bare = _feel(eng)
        assert eng.call("eval", code=ETERNAL_LIFE)
        kept = _feel(eng)
    ll = next(x for x in kept["states"] if x["var"] == "conditionLowLife")
    assert ll["kept_by"] == "Eternal Life" and ll["label"] == "Are you always on Low Life?"
    assert next(x for x in bare["states"] if x["var"] == "conditionLowLife")["kept_by"] is None
    for fl in (bare, kept):
        assert not any(x["var"] == "conditionEnemyLowLife" for x in fl["states"])
        assert any(x["var"] == "conditionEnemyLowLife" for x in fl["enemy_states"])
        _no_zero_gain(fl)
    assert kept["not_modelled"] == 0 and bare["not_modelled"] == 1
    text = _render(cli.render_feel, kept)
    assert f"- Are you always on Low Life? — {cli.fx(ll['gain'])} off → on; now on: {cli.fx(ll['gain'])}; kept by Eternal Life" \
        in text
    assert "Enemy state (not something the player keeps up):\n- Is the enemy on Low Life? — " in text
    assert next(x for x in kept["enemy_states"] if x["var"] == "conditionEnemyLowLife")["label"] == "Is the enemy on Low Life?"
    assert "not modelled" in _render(cli.render_feel, bare)


# --- FL6 / FL9: check-up section, JSON, HTML ------------------------------------------------------------------------

@pytest.fixture(scope="module")
def fl2_checkup(tmp_path_factory):
    d = tmp_path_factory.mktemp("feel")
    b = _fl2_file(d / "fl2.xml")
    with concurrent.futures.ThreadPoolExecutor(3) as pool:
        text = pool.submit(_cli, ROOT, "checkup", b, "--no-spirit")
        js = pool.submit(_cli, ROOT, "--json", "checkup", b, "--no-spirit")
        feel = pool.submit(_cli, ROOT, "--json", "feel", b)
        return b, text.result(), json.loads(js.result()), json.loads(feel.result())


def _section(text, head):
    return re.search(rf"\n{re.escape(head)}\n(.*?)(?=\n### |\Z)", text, re.S).group(1)


def test_fl6_checkup_section_after_skills(fl2_checkup):
    from pob_agent import cli
    _, text, r, _ = fl2_checkup
    heads = re.findall(r"^### (.+)$", text, re.M)
    assert heads[heads.index("Skills") + 1] == "Play feel"
    sec = _section(text, "### Play feel").splitlines()
    assert sec[0] == ("Buttons: 5 (main 1, keep up 2, cooldown 0, channel 1, other 1); always on: 2 groups; "
                      f"keep-up casts per minute: {r['feel']['keep_up_cpm']:.1f}.")
    rows = [x for x in sec if x.startswith("| ") and not x.startswith("| group")]
    assert len(rows) == len(r["feel"]["groups"]) == 7
    assert sec[1] == "| group | kind | interval | casts/min | why |"
    assert "| Pain Offering | keep up | " in "\n".join(rows) and "| Blasphemy, Despair | always on |" in "\n".join(rows)
    m = r["next"]["sustain"]
    mana = f"Mana, {r['main'][0]['skill']} nonstop: {cli._mana_line(m)}."
    assert mana in sec
    states = next(i for i, x in enumerate(sec) if x.startswith("Kept-up states"))
    assert rows and sec.index(rows[-1]) < states < sec.index(mana)
    assert r["feel"]["sustain"] == m


def test_fl9_notes_with_the_section(fl2_checkup):
    from pob_agent import cli
    _, text, _, _ = fl2_checkup
    sec = _section(text, "### Play feel")
    for n in cli.FEEL_NOTES:
        assert f"- {n}" in sec
    joined = " ".join(cli.FEEL_NOTES)
    for phrase in ("PoB skill types", "dodge roll", "positioning", "cast animation", "any trigger PoB does not mark",
                   "may be situational", "ignores refreshing early", "`CommandableMinion`", "Grim Feast-style",
                   "replaces dodge roll", "upper bound"):
        assert phrase in joined, phrase
    assert not VERDICT_WORDS.search(sec)


def test_fl9_blink_marked_and_item_group_named():
    wand = "Rarity: RARE\nTest Wand\nWithered Wand\nImplicits: 1\nGrants Skill: Level 10 Chaos Bolt"
    with _witch(FL2 + ["Blink 20/0  1\n", "Grim Feast 20/0  1\n", "Dark Effigy 20/0  1\n"], items=[wand]) as eng:
        fl = _feel(eng)
    effigy = _group(fl, "Dark Effigy")
    assert effigy["kind"] == "other" and effigy["reason"] == "totem"
    assert _skill(effigy, "Vile Effusion")["decided_by"] in ("UsedByTotem", "UsedByProxy")
    blink = _group(fl, "Blink")
    assert blink.get("replaces_dodge") and blink["kind"] == "cooldown"
    assert _group(fl, "Grim Feast")["kind"] == "cooldown"
    bolt = next(g for g in fl["groups"] if g["item"])
    assert bolt["item"] == "Test Wand, Withered Wand" and bolt["kind"] == "other"
    from pob_agent import cli
    from test_guide import _render
    text = _render(cli.render_feel, fl)
    assert "replaces dodge roll" in text and "item: Test Wand, Withered Wand" in text
    assert "| Dark Effigy | other | — | — | places a totem |" in text


def _visible(fragment):
    return html.unescape(re.sub(r"\s+", " ", re.sub(r"<[^>]+>", " ", fragment)))


def test_fl6_html_section_is_zh(fl2_checkup):
    from pob_agent import report_html
    from test_html import _gv1
    from test_guide import CJK
    _, text, r, _ = fl2_checkup
    page = report_html.render(r, None)
    assert _gv1(page, r) > 0
    sec = re.search(r'<section class="sec" id="feel">.*?</section>', page, re.S).group(0)
    assert '<a href="#feel">' in page
    # no English sentence: drop name elements, English spans and code, then no two English words in a row
    rest = re.sub(r'<span class="name"[^>]*>(?:<span[^>]*>[^<]*</span> ?)+</span>', " ", sec)
    rest = re.sub(r'<span lang="en">[^<]*</span>|<code>[^<]*</code>', " ", rest)
    rest = _visible(rest)
    assert not re.search(r"[A-Za-z]{2,} [A-Za-z]{2,}", rest), rest
    assert CJK.search(rest)
    for name in ("Essence Drain", "Pain Offering", "Whispers of the Damned", "Bonestorm", "Contagion", "Despair"):
        assert f'<span class="en" lang="en">{name}</span>' in sec, name
    # the same numbers as the text section
    dec = set(re.findall(r"\d+\.\d+", _visible(sec)))
    assert dec <= set(re.findall(r"\d+\.\d+", _section(text, "### Play feel"))), dec


def test_fl6_json_gains_only_feel(fl2_checkup):
    _, _, r, _ = fl2_checkup
    assert [k for k in r if k != "anoint"][-1] == "feel"     # the anoint key (AN6) is appended after it
    assert {"groups", "buttons", "counts", "always_on", "keep_up_cpm", "states", "enemy_states", "sustain"} <= set(r["feel"])


# --- FL7 -------------------------------------------------------------------------------------------------------------

def test_fl7_feel_command_compares_builds(fl2_checkup, tmp_path):
    from pob_agent import cli
    b, _, r, one = fl2_checkup
    lich = _lich_file(tmp_path / "lich.xml")
    text = _cli(ROOT, "feel", b, lich)
    js = json.loads(_cli(ROOT, "--json", "feel", b, lich))
    assert [x["buttons"] for x in js["builds"]] == [5, 1]
    lines = text.splitlines()
    assert lines[1] == ("| # | class / ascendancy | main skill | buttons | always-on groups | keep-up casts/min | "
                        "kept-up states not modelled | mana |")
    rows = [x for x in lines[3:5]]
    for i, (row, x) in enumerate(zip(rows, js["builds"]), 1):
        want = (f"| {i} | {cli._feel_build_label(x)} | {x['main_skill']} | {x['buttons']} | {x['always_on']} | "
                f"{x['keep_up_cpm']:.1f} | {x['not_modelled']} | {x['main_skill']}: {cli._mana_line(x['sustain'])} |")
        assert row == want
    assert js["builds"][1]["class"] == "Witch" and js["builds"][1]["ascendancy"] == "Lich"
    assert "| 2 | Witch / Lich | Spark | 1 | 0 |" in text
    assert "### 1. Witch: Essence Drain" in text and "### 2. Witch / Lich: Spark" in text
    assert text.count("Buttons: ") == 2 and "kept by Eternal Life" in text
    assert not VERDICT_WORDS.search(text)
    # the mana verdict is the check-up's, and the detail is the check-up section's
    assert one["builds"][0]["sustain"] == r["next"]["sustain"]
    assert one["builds"][0]["groups"] == r["feel"]["groups"]
    assert js["builds"][0]["groups"] == r["feel"]["groups"]


def test_fl6_fl7_main_is_the_check_ups_main_group(tmp_path):
    """Exported with Skeletal Brute selected: the check-up still analyses Essence Drain (its highest-value group), and
    the play feel's `main`, the compare table's main skill and its mana cell all name it."""
    from pob_agent import cli
    with _witch(FL2, main=4) as eng:
        assert eng.call("stats")["mainSocketGroup"] == 4
        b = _write(eng, tmp_path / "selected.xml")
    r = json.loads(_cli(ROOT, "--json", "checkup", b, "--no-spirit", "--no-gear"))
    assert r["main"][0]["skill"] == "Essence Drain"
    js = json.loads(_cli(ROOT, "--json", "feel", b))["builds"][0]
    text = _cli(ROOT, "feel", b)
    for fl in (r["feel"], js):
        mains = [g for g in fl["groups"] if g.get("kind") == "main"]
        assert [g["label"] for g in mains] == ["Essence Drain"]
        assert _group(fl, "Skeletal Brute")["always_on"] and fl["counts"]["main"] == 1
        assert fl["main_skill"] == fl["sustain_skill"] == "Essence Drain"
    assert js["sustain"] == r["next"]["sustain"]
    row = text.splitlines()[3]
    assert row.startswith("| 1 | Witch | Essence Drain | 5 | 2 |")
    assert row.endswith(f"| Essence Drain: {cli._mana_line(js['sustain'])} |")


def test_feel_text_table_strips_colour_codes_and_escapes_pipes():
    from pob_agent import cli
    from test_guide import _render
    with _witch(FL2) as eng:
        eng.call("eval", code="build.skillsTab.socketGroupList[2].label = '^1Spread|^xFF0000Ctg' "
                              "build.skillsTab.socketGroupList[2].displayLabel = nil recalc() return true")
        fl = _feel(eng)
    g = next(g for g in fl["groups"] if g["index"] == 2)
    assert g["label"] == "Spread|Ctg"
    assert "| Spread\\|Ctg | other |" in _render(cli.render_feel, fl)


# --- FL8 -------------------------------------------------------------------------------------------------------------

def test_fl8_no_served_number_moves(tmp_path):
    ref = json.loads(REFERENCE.read_text(encoding="utf-8"))
    assert ref["commit"] == "cf4774a"            # re-recorded on PoB 1.0 data (was fc092cd, before the feature)
    now = reference_outputs(tmp_path)
    keys = [k for k in ref["outputs"] if k in now]
    assert {k for k in ref["outputs"] if not k.startswith(("leveling:", "bridge:"))} <= set(keys)
    for k in keys:
        assert "### Play feel" not in ref["outputs"][k] and '"feel"' not in ref["outputs"][k]
        assert _without_feel(k, now[k]) == ref["outputs"][k], k
    for name in ("sunder", "fl2", "lich"):
        assert "\n### Play feel\n" in now[f"checkup:{name}:text"] and "feel" in json.loads(now[f"checkup:{name}:json"])


# --- FL11 ------------------------------------------------------------------------------------------------------------

def test_fl11_skill_md_and_readme():
    skill = (ROOT / "harness" / "SKILL.md").read_text(encoding="utf-8")
    assert "pob-agent feel <build> [<build> ...]" in skill
    readme = (ROOT / "README.md").read_text(encoding="utf-8")
    sec = readme.split("## HTML 報告：`checkup --html`")[1].split("\n## ")[0]
    assert sum("feel <build>" in x for x in sec.splitlines()) == 1


if __name__ == "__main__":
    # python3 tests/test_play_feel.py --record OUT.json: the FL8 reference of the tree this file sits in
    import tempfile
    if sys.argv[1:2] != ["--record"] or len(sys.argv) != 3:
        raise SystemExit("usage: test_play_feel.py --record OUT.json")
    with tempfile.TemporaryDirectory() as d:
        commit = subprocess.run(["git", "rev-parse", "--short=7", "HEAD"], cwd=ROOT, capture_output=True,
                                text=True).stdout.strip()
        Path(sys.argv[2]).write_text(json.dumps({"commit": commit, "outputs": reference_outputs(Path(d))},
                                                ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
