"""Pre-1.0 fixes from the creation→trial-3 retrospective; gates in docs/research/2026-11-30-retro-fixes.md."""
import json
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "harness"))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from pob_agent import sources  # noqa: E402
from pob_agent.engine import Engine  # noqa: E402
from test_smoke import BUILD, _checkup_dict  # noqa: E402
from test_guide import _render  # noqa: E402


# --- R3: wording and workflow ------------------------------------------------------------------------------------

def _bridge_dict(on_path: bool, playable_from=24, unknown=False):
    stage = {"stage": "act1", "level": 12, "bridge": "Spark", "bridge_clear": 2.0, "target_clear": 1.0,
             "gated": playable_from is None or playable_from > 12, "ratio": 0.5, "members": None}
    gates = [{"gate": "skill gem", "detail": "x", "level": None, "blocked": True, "unknown": True}] if unknown else \
        [{"gate": "skill gem", "detail": "x", "level": playable_from}]
    r = {"target": "Shred", "class": "Druid", "free": {"stages": [dict(stage)]},
         "gate": {"playable_from": playable_from, "act": "Act 2" if playable_from else None, "gates": gates}}
    if on_path:
        r["on_path"] = {"stages": [dict(stage, off_path_points=3, respec_gold=900)]}
    return r


def test_bridge_for_a_build_target_drops_switch_when_available():
    from pob_agent import cli
    out = _render(cli.render_bridge, _bridge_dict(on_path=True))
    assert "Switch when the target is available" not in out
    assert "validated on guide targets only" in out and "measure the switch on your own export" in out
    assert "lowest weapon base allow the skill, not when the target build's own gear" in out


def test_bridge_for_a_skill_target_keeps_its_text():
    from pob_agent import cli
    out = _render(cli.render_bridge, _bridge_dict(on_path=False))
    assert "Switch when the target is available: build guides do" in out
    assert "validated on guide targets only" not in out and "lowest weapon base" not in out
    assert "target usable from level 24 (Act 2)" in out and "not available yet" in out


def test_bridge_tier0_target_reads_unknown():
    from pob_agent import cli
    out = _render(cli.render_bridge, _bridge_dict(on_path=False, playable_from=None, unknown=True))
    assert "target usable from an unknown level (PoB gives the gem no tier)" in out
    assert "| unknown |" in out and "not available yet" not in out


def test_skill_md_and_readme_state_the_hypothesis_rule():
    skill = (ROOT / "harness" / "SKILL.md").read_text()
    assert "No switch advice without a measurement on the player's export" in skill
    assert "--status" in skill
    assert "目標配置只是假設" in (ROOT / "README.md").read_text()


# --- R1: switch statements -----------------------------------------------------------------------------------------

def test_switch_tier0_shows_the_gem_level_table_not_item_or_reward():
    from pob_agent import cli, switch
    r = switch.gates("Shred", "Druid")
    text = _render(cli.render_switch, r)
    assert "item or a reward" not in text and "not available from campaign gem drops" not in text
    assert "drop level unknown (PoB gives the gem no tier)" in text
    assert "14→58" in text and "20→90" in text
    assert r["playable_from"] is None                    # unchanged: still no level claimed


def test_switch_weapon_row_names_the_highest_base():
    from pob_agent import switch
    r = switch.gates("Shred", "Druid")
    w = next(g for g in r["gates"] if g["gate"] == "weapon")
    assert "the level is the lowest base, not a base with enough damage" in w["detail"]
    assert "highest base: Maji Talisman (level 79" in w["detail"]
    assert w["level"] == 1                               # playable_from still uses the lowest base


# --- F1: resistances now vs endgame ----------------------------------------------------------------------------------

OLD_THRESHOLD_KEYS = {"mom", "momCapped", "lifeUnreserved", "manaUnreserved", "spiritUnreserved", "spirit", "resists",
                      "attributes"}
PEN = "return {t = type(build.configTab.input.resistancePenalty), v = build.configTab.input.resistancePenalty}"


def test_thresholds_at_an_act_penalty_match_pob_and_restore_the_setting():
    with Engine() as eng:
        eng.call("new", level=30)
        plain = eng.call("thresholds")
        assert set(plain) == OLD_THRESHOLD_KEYS                       # no argument: as before
        before = eng.call("eval", code=PEN)
        r = eng.call("thresholds", penalty=-20, label=True)
        assert eng.call("eval", code=PEN) == before                   # nil stays nil
        assert eng.call("thresholds") == plain
        eng.call("set_config", values={"resistancePenalty": -20})
        at20 = eng.call("thresholds")["resists"]
        eng.call("set_config", values={"resistancePenalty": -60})
        at60 = eng.call("thresholds")["resists"]
    assert r["penalty"] == -20
    for e in ("Fire", "Cold", "Lightning"):
        assert r["resists"][e]["value"] == at20[e]["value"]
        assert r["resistsEndgame"][e]["value"] == at60[e]["value"] == plain["resists"][e]["value"]
    assert at20["Fire"]["value"] - at60["Fire"]["value"] == 40
    assert r["resists"]["Chaos"] == plain["resists"]["Chaos"]


def test_checkup_flag_and_row_name_the_penalty(capsys):
    from pob_agent import cli
    cli.render_checkup(_checkup_dict(level=64))
    out = capsys.readouterr().out
    assert "- Resistances below cap at the endgame -60% penalty: Fire -29%." in out
    assert "(endgame -60% penalty)" in out and "endgame -60%:" not in out
    r = _checkup_dict(level=64)
    r["thresholds"]["penalty"] = -20
    r["thresholds"]["resists"]["Fire"] = {"value": 11, "missing": 64}
    r["thresholds"]["resistsEndgame"] = {e: {"value": v} for e, v in
                                         (("Fire", -29), ("Cold", 35), ("Lightning", 35), ("Chaos", 0))}
    cli.render_checkup(r)
    out = capsys.readouterr().out
    assert "- Resistances below cap at the Act 3 -20% penalty: Fire 11%." in out
    assert "(Act 3 -20% penalty); endgame -60%: Fire -29%, Cold 35%, Lightning 35% |" in out


def test_act_option_matches_pob_and_reaches_the_check_up():
    import re
    import pytest
    from pob_agent import checkup, cli
    line = next(ln for ln in (ROOT / "vendor/PathOfBuilding-PoE2/src/Modules/ConfigOptions.lua").read_text().splitlines()
                if 'var = "resistancePenalty"' in ln)
    pob = [int(v) for v in re.findall(r"val=(-?\d+)", line)]
    assert list(checkup.ACT_PENALTY.values()) == pob
    with pytest.raises(SystemExit):
        cli.main(["checkup", str(BUILD), "--act", "7"])
    r = checkup.run(str(BUILD), spirit=False, nxt=False, gear_check=False, act="3")
    assert r["thresholds"]["penalty"] == -20 and set(r["thresholds"]["resistsEndgame"]) == {"Fire", "Cold", "Lightning",
                                                                                          "Chaos"}


def test_act_penalty_wins_over_the_builds_own_and_restores_it():
    with Engine() as eng:
        eng.call("new", level=30)
        eng.call("set_config", values={"resistancePenalty": -30})
        own = eng.call("thresholds", label=True)
        r = eng.call("thresholds", penalty=-20, label=True)
        after = eng.call("eval", code=PEN)
        eng.call("set_config", values={"resistancePenalty": -20})
        at20 = eng.call("thresholds")["resists"]
    assert own["penalty"] == -30 and r["penalty"] == -20 and after["v"] == -30
    assert all(r["resists"][e]["value"] == at20[e]["value"] for e in ("Fire", "Cold", "Lightning"))


def _page(r):
    from pob_agent import report_html
    from test_html import _icons, _text
    from test_guide import _guide_fixture
    g = _guide_fixture()
    g.update({k: r[k] for k in ("thresholds", "minions", "level")})
    return _text(report_html.render(g, _icons()))


def test_html_names_the_penalty_in_chinese():
    r = _checkup_dict(level=64)
    page = _page(r)
    assert "抗性未達上限（終局 -60%懲罰）" in page and "以終局 -60%懲罰計算" in page
    assert "below cap at" not in page and "penalty" not in page
    r["thresholds"]["penalty"] = -20
    r["thresholds"]["resistsEndgame"] = {e: {"value": v} for e, v in
                                         (("Fire", -29), ("Cold", 35), ("Lightning", 35), ("Chaos", 0))}
    page = _page(r)
    assert "抗性未達上限（第 3 章 -20%懲罰）" in page and "以第 3 章 -20%懲罰計算；終局 -60%：" in page
    assert "penalty" not in page and "endgame" not in page


# --- F10: duplicated socket groups -----------------------------------------------------------------------------------

GROUPS = "local o = {} for i, g in ipairs(build.skillsTab.socketGroupList) do o[i] = g.enabled ~= false end return o"


def _spirit(eng):
    return eng.call("eval", code="recalc() return {s = build.calcsTab.mainOutput.SpiritUnreserved or 0}")["s"]


def test_checkup_disables_exact_duplicate_groups():
    with Engine() as eng:
        eng.call("new", level=30)
        eng.call("paste_skill", text="Essence Drain 8/0  1\nSwift Affliction I 1/0  1\n", main=True)
        eng.call("paste_skill", text="Withering Presence 8/0  1\n", main=False)
        single = _spirit(eng)
        eng.call("paste_skill", text="Essence Drain 8/0  1\nSwift Affliction I 1/0  1\n", main=False)   # group 3
        eng.call("paste_skill", text="Withering Presence 8/0  1\n", main=False)                         # group 4
        eng.call("paste_skill", text="Withering Presence 7/0  1\n", main=False)                         # differs
        doubled = _spirit(eng)
        # a copy that differs only in a gem's enabled flag: untouched (6)
        eng.call("paste_skill", text="Essence Drain 8/0  1\nSwift Affliction I 1/0  1\n", main=False)
        eng.call("eval", code="build.skillsTab.socketGroupList[6].gemList[2].enabled = false return true")
        prep = eng.call("checkup_prepare")
        enabled = eng.call("eval", code=GROUPS)
        groups = eng.call("checkup_groups")["groups"]
        eng.call("eval", code="build.skillsTab.socketGroupList[5].enabled = false return true")
        after = _spirit(eng)                                # without the differing copy: the single-copy value
    assert doubled < single
    # main ED (1) kept, its copy 3 off; WP: last copy (4) kept; 5, 6 differ
    assert enabled == [True, False, False, True, True, True]
    assert prep["duplicates"] == [{"kept": 1, "disabled": [3], "skill": "Essence Drain"},
                                  {"kept": 4, "disabled": [2], "skill": "Withering Presence"}]
    assert after == single
    assert 3 not in [g["index"] for g in groups]


def _spirits(main_minion: bool, other_minion: bool):
    """Two Ancestral Spirits groups (the one PoB-PoE2 gem with a choice of minion); the first is the main group, or an
    Essence Drain main group comes first. other_minion: the second copy selects a different minion."""
    with Engine() as eng:
        eng.call("new", level=30)
        if not main_minion:
            eng.call("paste_skill", text="Essence Drain 8/0  1\n", main=True)
        eng.call("paste_skill", text="Ancestral Spirits 8/0  1\n", main=main_minion)
        eng.call("paste_skill", text="Ancestral Spirits 8/0  1\n", main=False)
        if other_minion:
            eng.call("eval", code="local l = build.skillsTab.socketGroupList local g = l[#l] "
                                  "g.gemList[1].skillMinion = 'AncestralSpiritHulk' build.skillsTab:ProcessSocketGroup(g) "
                                  "recalc() return true")
        prep = eng.call("checkup_prepare")
        return prep.get("duplicates"), eng.call("eval", code=GROUPS)


def test_minion_groups_match_unless_the_selected_minion_differs():
    dups, enabled = _spirits(main_minion=False, other_minion=False)
    assert dups == [{"kept": 3, "disabled": [2], "skill": "Ancestral Spirits"}] and enabled == [True, False, True]
    dups, enabled = _spirits(main_minion=False, other_minion=True)
    assert dups is None and enabled == [True, True, True]
    # a main minion group and its copy: PoB fills skillMinionCalcs on the main one only, which must not matter
    dups, enabled = _spirits(main_minion=True, other_minion=False)
    assert dups == [{"kept": 1, "disabled": [2], "skill": "Ancestral Spirits"}] and enabled == [True, False]


def test_item_granted_group_is_untouched():
    # PoB folds a pasted copy of an item's skill into the item's group, so the item group is checked on its own
    q = "local o = {} for i, g in ipairs(build.skillsTab.socketGroupList) do o[i] = {g.source or '', g.enabled ~= false} end return o"
    with Engine() as eng:
        eng.call("new", level=30)
        eng.call("add_item", raw="Rarity: RARE\nT\nWithered Wand\nImplicits: 1\nGrants Skill: Level 10 Chaos Bolt")
        eng.call("load", xml=eng.call("save", xml=True)["xml"])
        before = eng.call("eval", code=q)
        prep = eng.call("checkup_prepare")
        after = eng.call("eval", code=q)
    assert before == after and before[0][0].startswith("Item:") and before[0][1] is True
    assert "duplicates" not in prep


def test_no_duplicates_no_field():
    with Engine() as eng:
        eng.call("load", **sources.resolve(str(BUILD)))
        prep = eng.call("checkup_prepare")
    assert "duplicates" not in prep


def test_duplicate_flag_text_and_html(capsys):
    from pob_agent import cli
    r = _checkup_dict(level=64)
    r["minions"] = {"duplicates": [{"kept": 12, "disabled": [3], "skill": "Essence Drain"},
                                   {"kept": 15, "disabled": [2, 7], "skill": "Withering Presence"}]}
    cli.render_checkup(r)
    out = capsys.readouterr().out
    assert ("- Duplicate socket groups disabled for this check-up (delete them in PoB): Essence Drain group 3, "
            "Withering Presence groups 2, 7.") in out
    page = _page(r)
    assert "重複的技能組已在本次健檢停用（請在 PoB 刪除）" in page and "第 2, 7 組" in page
    assert "Duplicate socket groups" not in page


def test_only_checkup_calls_checkup_prepare():
    hits = [p.name for p in (ROOT / "harness" / "pob_agent").glob("*.py") if "checkup_prepare" in p.read_text()]
    assert hits == ["checkup.py"]


# --- T1: trade links default to Instant Buyout -----------------------------------------------------------------------

def _trade(*extra):
    p = subprocess.run([sys.executable, "-m", "pob_agent.cli", "--json", "trade-query", str(BUILD), "--league",
                        "Standard", "--slot", "Ring 1", *extra], capture_output=True, text=True, cwd=ROOT,
                       env={"PYTHONPATH": str(ROOT / "harness"), "PATH": "/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin",
                            **{k: os.environ[k] for k in ("POB_SRC", "POB_LUAJIT") if k in os.environ}},
                       check=True)
    return json.loads(p.stdout)[0]


def test_trade_query_defaults_to_instant_buyout():
    from pob_agent import trade
    d, a = _trade(), _trade("--status", "available")
    status = lambda q: q["query"].get("query", q["query"])["status"]["option"]
    assert status(d) == "securable" and status(a) == "available"
    assert d["weights"] == a["weights"]
    with Engine() as eng:
        eng.call("load", **sources.resolve(str(BUILD)))
        rpc_default = trade.weighted_query(eng, "Ring 1", "Standard")      # RPC with no status: available
    # the links are gzip-compressed with a timestamp, and filters of equal weight come in Lua's table order, so compare
    # the queries they carry with each filter group sorted
    assert norm(rpc_default["query"]) == norm(a["query"])
    assert norm(d["query"], status=False) == norm(a["query"], status=False)


def norm(q, status=True):
    q = json.loads(json.dumps(q))
    body = q.get("query", q)
    for g in body.get("stats") or []:
        g["filters"] = sorted(g["filters"], key=lambda f: json.dumps(f, sort_keys=True))
    if not status:
        body.pop("status", None)
    return q
