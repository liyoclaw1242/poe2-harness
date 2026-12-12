"""checkup --html: one self-contained HTML page from the check-up dict, in Traditional Chinese.

No number is computed here. The page reads the dict through the helpers the text report and the guide use
(`_do_now_flags`, `_support_diff`, `_merged`, `fx`, `_guide_summary_line`, `_defences`, ...). The full-report tables
whose rows `render_checkup` builds inline (Skills, Supports, Sustain, Spirit, Next passives, Next ascendancy, Gear
affixes, Notes) are captured: `render_checkup` runs with stdout redirected and `cli._table` wrapped, so the page gets
each heading, line and `(head, rows)` as data. `render_checkup` itself is unchanged, so those tables cannot say
anything the text does not.

Language: every fixed text comes from the label table `L` (game terms in it are the official zh-TW client terms listed
in `GLOSSARY` with the poe2db page each was checked on). Names (skills, supports, Spirit skills, passive nodes,
classes and ascendancies, gear bases) print as the official Chinese name from data/names_zh_tw.json (or the guide's
base names) followed by the English name, in one element, so the page stays searchable in English; a name missing
from the tables prints in English only. English phrases from the text report are rendered through Chinese templates
(rules below) with the same numbers and names; a phrase no rule knows passes through in English. PoB configuration
labels, unique names and affix texts stay English.

The page has no script and no network reference (a Content-Security-Policy meta makes the browser enforce it), and
no timestamp: the same dict gives the same bytes. Skill and passive icons are Grinding Gear Games' art decoded from
the local PoB copy (`icons.py`); support gems are coloured pills; gear slots are original line glyphs.
"""
from __future__ import annotations

import contextlib
import html
import io
import json
import os
import re
import sys
import tempfile
from pathlib import Path

from . import cli
from .checkup import penalty_label
from .cli import (DEF_LABELS, NOISE, NOTES, REPORT, RESISTS, fmt, fx, _do_now_flags, _gear_base, _guide_summary_line,
                  _merged, _support_diff)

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
NAMES_FILE = Path(__file__).with_name("data") / "names_zh_tw.json"
X = r"[<>]?x\d+\.\d\d"          # a multiplier as fx() prints it

# --- the label table: every fixed Chinese text on the page ---------------------------------------------------------
# Game terms used here (精魂, 能量護盾, 抗性, ...) are in GLOSSARY with the poe2db zh-TW page they occur on verbatim.
L = {
    "eyebrow": "pob-agent · 角色健檢",
    "title_guide": "遊玩指南 — 等級 {level}",
    "title_report": "練功健檢 — 等級 {level}",
    "chip_asc": "昇華 {name} · {used}/{max} 點",
    "chip_gem": "寶石等級上限 <b>{n}</b>",
    "chip_sup": "輔助寶石階級上限 <b>{n}</b>",
    "chip_main": "主技能 {name}",
    "toc_do": "立即可做", "toc_skills": "1 技能", "toc_passives": "2 天賦", "toc_gear": "3 裝備", "toc_jewels": "4 珠寶",
    "toc_sustain": "續航", "toc_notes": "註解",
    "h_do": "摘要 · 立即可做", "h_skills": "技能與輔助", "h_passives": "天賦", "h_gear": "裝備", "h_jewels": "珠寶",
    "h_sustain": "續航與防禦", "h_notes": "註解",
    "intro": "各列只在同一個量測內排序；不同量測之間不可比較 {refs}。每項增益都單獨量測 {alone}。",
    "intro_star": "<code>*</code> {borrow}。",
    "nothing": "沒有任何量測項目讓已檢查的技能提升超過 2%。",
    "measure_value": "{skill} 價值",
    "measure_clear": "{skill} 清圖速度",
    "estimate": "估計",
    "k_sup": "輔助：", "k_sup_add": "輔助：加入", "k_sup_remove": "輔助：移除", "k_gemlvl": "寶石等級",
    "k_passive": "天賦：", "k_asc": "昇華：", "k_spirit": "精魂：",
    "c_swap": "更換寶石", "c_pts": "{n} 點", "c_trial": "下一次昇華試煉，{n} 點", "c_gemlvl": "寶石等級 {n}",
    "c_spirit": "{n} 精魂",
    "w_borrow": "不借用輔助時 {x}",
    "w_clear": "清圖速度 {x}（估計）",
    "w_single": "單一目標 {x}",
    "w_life": "生命 {d}", "w_es": "能量護盾 {d}",
    "w_regen": "魔力回復 {r}",
    "w_hand": "手動施放：{x}，詛咒持續期間不需精魂",
    "w_replaces": "取代 {names}（詛咒上限）",
    "w_elsewhere": "此輔助已插在另一組技能",
    "w_needs": "需要 PoB 設定 {label}",
    "w_at1": "PoB 設定 {label} 為 1 時",
    "sep": "；", "comma": "，", "enum": "、",
    "m_sustained": "可持續", "m_already": "魔力已偏低", "m_low": "{secs}魔力偏低", "m_nocost": "無魔力消耗",
    "m_lifecost": "（生命消耗 {r}）",
    "secs_within": "1 秒內", "secs_after": "{t} 秒後",
    "f_mana_already": "魔力：{skill} 的魔力已偏低。",
    "f_mana": "魔力：{skill} 連續施放{secs}魔力偏低。",
    "f_res": "抗性未達上限（{pen}懲罰）：{list}。",
    "pen_endgame": "終局 {v}%", "pen_act": "第 {a} 章 {v}%", "pen_note": "以{pen}懲罰計算",
    "pen_endgame_line": "終局 -60%：{list}",
    "f_dup": "重複的技能組已在本次健檢停用（請在 PoB 刪除）：{list}。", "dup_item": "{skill} 第 {groups} 組",
    "f_statset": "{skill}：PoB 顯示的是「{label}」這組數值；健檢照升級排名的算法評估這個技能（第 1 組加上最好的持續傷害組），所以數字和 PoB 面板不同；裝備詞綴清單仍依 PoB 選的那組計算。",
    "f_unmet": "屬性需求未達成的裝備（PoB 仍計入其數值，遊戲中要達成需求才生效；「目前」包含這些裝備本身給的屬性）：{list}。",
    "unmet_item": "{slot} {name} 需要{attr} {req}，目前 {have}",
    "attr_Str": "力量", "attr_Dex": "敏捷", "attr_Int": "智慧",
    "f_unspent": "尚有未分配的天賦點：已分配 {a}，光靠等級可得 {b}。",
    "f_gem_above": "{skill} 的寶石等級為 {l}，高於此角色等級的寶石等級上限 {m}（規劃器匯出？）。",
    "f_sup_costs": "{sup} 降低 {skill} 的單一目標 DPS（{x}）。",
    "f_dead": "無效輔助：{sup} 在 {skill} 上（{x}）。",
    "f_spirit_over": "精魂超額保留 {n}。",
    "f_spirit_free": "{n} 精魂未保留，且到此等級沒有精魂技能能提升主技能。",
    "f_setting_asc": "PoB 設定 {label} {state}：{node} 在遊戲中每次使用都會達成；請在 PoB 勾選 — 未勾選時此處 {who} 的數值低了 {x}",
    "f_setting": "PoB 設定 {label} {state}{by}：{who} 價值 {short}",
    "f_setting_by": "（{names} 會用到）",
    "f_setting_spirit": "；同樣會套用它的精魂技能：{list}",
    "f_end": "。",
    "f_more": "另有 +{n} 項 PoB 設定，見「續航與防禦」。",
    "f_jewels": "{n} 個已分配的珠寶插槽沒有珠寶。",
    "state_off": "未勾選", "state_empty": "空白",
    "s_on": "{x}（開啟時）", "s_upto": "最高 {x}（{v} 時）", "s_per": "每 {unit} {pct}{cap}", "s_cap": "（上限 {n}）",
    "s_when_on": "{label} 開啟時 {gain}", "s_when_list": "{label} = {v} 時{gain}", "s_of": "{label} {gain}{with}",
    "s_with": "（需開啟 {labels}）", "s_upto_bare": "最高 {x}",
    "spirit_unit": "{n} 精魂", "spirit_paren": "{name}（{n} 精魂）",
    "dps_full": "PoB Full DPS（主技能 {name}）",
    "h_flags": "警示", "flags_none": "警示：無。", "h_bases": "基底",
    "b_armour": "{slot}：{top}（需求等級 {req}）的基礎防禦高於已裝備的 {eq}：{a} 對 {b}。",
    "b_jewelry": "{slot}：{top} 的固定詞綴符合排名中的詞綴（{affix}）。",
    "no_skill": "PoB 中還沒有任何插槽中的技能造成傷害。",
    "lvl_item": "物品賦予，沒有寶石可升級", "lvl_gem": "寶石等級 {l}（上限 {m}）", "value": "價值",
    "dt_now": "目前", "dt_upgrade": "寶石升級", "dt_boss": "頭目", "dt_both": "頭目與清圖", "dt_clear": "清圖",
    "best_now": "目前的輔助已是找到的最佳組合",
    "unscored": "未估計（清圖模型沒有此技能的數值）",
    "own": "不借用輔助：{x}，使用 {names}",
    "none": "無",
    "h_all_skills": "所有技能", "h_spirit": "精魂",
    "h_supports": "輔助（前 {n} 個技能）",
    "spirit_line": "精魂：使用中 {used}；最佳精魂選項：{best}。",
    "spirit_best": "{name}（{n} 精魂，最高 {x}）",
    "spirit_none": "沒有能提升主技能的選項", "spirit_unchecked": "未檢查（--no-spirit）",
    "h_core": "核心天賦", "h_largest": "佔主技能比例最高", "share": "佔主技能比例",
    "h_idle": "已分配但對主技能無增益", "idle_count": "{n} 個天賦",
    "idle_notables": "核心天賦", "idle_keystones": "關鍵天賦", "idle_sockets": "珠寶插槽", "idle_small": "其他",
    "h_next": "下一步天賦（{n} 點內的核心天賦）",
    "h_asc": "下一次昇華試煉（{name}，已用 {used}/{max} 點）",
    "gear_cover": "中文基底名稱涵蓋所有可裝備物品類型（{x} 除外）；表中沒有的基底顯示英文。",
    "gear_cover_all": "中文基底名稱涵蓋所有可裝備物品類型；表中沒有的基底顯示英文。",
    "gear_dot": "裝備欄的詞綴依 PoB 交易排名（命中 DPS + EHP）；{skill} 在此的價值也計入持續傷害或召喚物部分，因此持續傷害詞綴可能被低估。",
    "gear_order": "詞綴依由佳到次編號 {ref}。",
    "affix_label": "交易詞綴（英文原文，供搜尋）",
    "pick_up": "撿取", "keep": "保留", "other_bases": "同類型其他基底", "same_skill": "賦予相同技能",
    "req": "需求等級 {n}", "implicit_match": "固定詞綴符合排名中的詞綴：{affix}", "equipped": "（已裝備）",
    "no_implicit": "無固定詞綴", "no_defence": "無防禦",
    "unique": "已裝備傳奇：{name}",
    "empty": "空", "blocked": "被雙手主手武器佔用", "not_measured": "未量測（{e}）",
    "no_affix": "沒有量測到能增加加權輸出的詞綴",
    "gear_unchecked": "未檢查裝備。",
    "j_unchecked": "未檢查珠寶插槽（--no-next）。", "j_none": "沒有空的珠寶插槽。",
    "j_no_affix": "沒有珠寶詞綴能提升主技能的價值",
    "j_measured": "在插槽放入此珠寶（平均數值）量測：主技能 {x}",
    "slot_Weapon": "武器 {n}", "slot_Helmet": "頭盔", "slot_Body Armour": "胸甲", "slot_Gloves": "手套", "slot_Boots": "鞋子",
    "slot_Amulet": "項鍊", "slot_Ring": "戒指 {n}", "slot_Belt": "腰帶",
    "el_Fire": "火焰", "el_Cold": "冰冷", "el_Lightning": "閃電", "el_Chaos": "混沌",
    "def_armour": "護甲", "def_evasion": "閃避", "def_energyShield": "能量護盾",
    # captured tables
    "col_skill": "技能", "col_gem lvl": "寶石等級", "col_value": "價值", "col_gem upgrade": "寶石升級",
    "col_supports (what each adds)": "輔助（各自增益）", "col_for": "用途", "col_now": "目前",
    "col_best set found": "找到的最佳組合", "col_clear speed": "清圖速度", "col_single-target": "單一目標",
    "col_without borrowed": "不借用", "col_support": "輔助", "col_adds": "增益", "col_verdict": "判定",
    "col_check": "項目", "col_Spirit skill": "精魂技能", "col_tier": "階級", "col_Spirit": "精魂",
    "col_main skill": "主技能", "col_with a PoB setting": "搭配 PoB 設定", "col_best for": "最適合",
    "col_notable": "核心天賦", "col_pts": "點數", "col_per pt": "每點", "col_life": "生命", "col_ES": "能量護盾",
    "col_ele res": "元素抗性", "col_mana regen": "魔力回復", "col_mana cost": "魔力消耗", "col_mana": "魔力",
    "col_slot": "欄位", "col_look for (best first)": "交易詞綴（由佳到次）",
    "t_at_cap": "已達上限", "t_above_cap": "高於上限 {m}；以插槽中的等級計算",
    "t_upgrade": "{l} → {v}（{x}）",
    "t_both": "清圖 + 頭目", "t_boss": "頭目", "t_clear": "清圖",
    "t_eq_now": "= 目前", "t_scored": "（以 {name} 計分）",
    "t_pack": "{x}（清圖模型 {y}）",
    "t_own": "{x}：{names}", "t_own_clear": "清圖速度 {x}", "t_own_clear_names": "清圖速度 {x}：{names}",
    "t_own_with_clear": "{base}（清圖速度 {x}）",
    "t_costs": "降低單一目標 DPS", "t_no_effect": "在 PoB 中對此技能沒有效果", "t_swap_best": "換掉（見最佳組合）",
    "t_swap": "換掉", "t_no_better": "在階級 <= {n} 內找不到更好的輔助",
    "t_mana_row": "魔力，{skill} 連續施放", "t_res_row": "抗性", "t_spirit_row": "精魂", "t_setting_row": "PoB 設定",
    "t_points_row": "天賦點", "t_jewel_row": "珠寶插槽",
    "t_cost_regen": "消耗 {a}，淨回復 {b}", "t_unreserved": "{n} 未保留",
    "t_setting_now": "{label} {state}", "t_allocated": "已分配 {n}",
    "t_jewel_now": "{n} 個已分配但沒有珠寶：{names}",
    "t_below_by": "低於上限 {list}", "t_over": "超額保留", "t_unchecked": "未檢查（--no-spirit）",
    "t_spirit_below": "下方的精魂技能能提升主技能 {ref}",
    "t_spirit_settings": "沒有精魂技能直接提升；見下方 PoB 設定 {ref}",
    "t_spirit_no": "到此等級沒有精魂技能能提升主技能 {ref}",
    "t_setting_verdict": "{who} 價值 {short}{node}{also} {ref}",
    "t_setting_node": "；{node} 每次使用都會達成", "t_setting_also": "；也由 {list} 套用",
    "t_levels": "到等級 {l} 光靠等級可得 {n}；任務獎勵的天賦點另計",
    "t_jewel_normal": "前期正常；在此放入任何珠寶都會增加屬性",
    "t_main": "主技能", "t_tough": "生命 + 能量護盾", "t_res": "抗性",
    "t_per_pt": "{pct}/點",
    "t_unchanged": "不變", "t_cost_none": "無（目前 {r}）", "t_cost_now": "{a}（目前 {b}）",
    "t_option": "（不含其選項計算）",
    "l_minion": "假設有一個召喚物 {ref}。",
    "l_alternatives": "一個技能只有一組插槽：頭目列與清圖列只能二選一{refs}。",
    "l_sorted": "各組依各自的每點增益排序 {ref}。",
    "l_asc_spent": "昇華點已全部分配。",
    "l_asc_none": "接下來 {n} 點內沒有可分配的核心天賦。",
    "l_next_none": "{n} 點內沒有核心天賦能提升主技能、生命、能量護盾或抗性。",
    "l_no_main": "沒有主技能，因此沒有量測天賦。",
    "l_no_node": "沒有量測到已分配的天賦。",
    "l_nothing_check": "此報告沒有可檢查的項目。",
    "l_unresolved": "技能組 {n}：{names}：PoB 資料中找不到此寶石；未量測",
    "l_unresolved_sup": "；其輔助（{names}）不予評判",
    "l_no_damage": "PoB 中還沒有任何插槽中的技能造成傷害，因此沒有可比較的對象。",
    "l_no_skill_check": "沒有可檢查的技能。",
    "notes_summary": "如何解讀數字",
    "foot_numbers": "所有數字都來自健檢、PoB 的基底資料或第 4 節量測的珠寶。此頁面不發出任何網路請求，也不執行任何腳本。",
    "foot_icons": "技能與天賦圖示是 Grinding Gear Games 的美術，從你本機的 Path of Building 擷取，僅供個人使用；請勿散布此檔案（加上 --no-icons 可產生不含遊戲美術的版本）。裝備欄位圖示為原創線條圖。",
    "foot_names": "繁體中文名稱：Grinding Gear Games 的遊戲內文字，經 poe2db 整理（CC BY-NC-SA 3.0）。",
    # survival section (rendered from r["survival"], not captured)
    "toc_survival": "生存", "h_survival": "生存（PoB 的數值）",
    "sv_hit": "各傷害類型能承受的最大單次擊中（<code>{{Type}}MaximumHitTaken</code>，由小到大）：{list}。",
    "sv_lowest": "最小：{types}，為次小值的 {r}。", "sv_lowest_only": "最小：{types}。",
    "sv_immune": "{type} 免疫", "sv_none": "PoB 未提供",
    "sv_enemy": "PoB 使用的敵人設定：{boss}；敵人穿透（<code>{{Type}}EnemyPen</code>）：{pen}；抗性懲罰：{pen_label}。"
                "這些數字不含機率防禦層（格擋、閃避、偏斜）。",
    "sv_default": "，PoB 預設",
    "sv_col_when": "時機", "sv_col_row": "恢復", "sv_col_key": "PoB 鍵值", "sv_col_amount": "數值", "sv_col_share": "佔該池",
    "sv_w_always": "持續生效", "sv_w_taken": "受到傷害時", "sv_w_button": "按鍵使用", "sv_w_unhit": "只在未被擊中時",
    "sv_w_dealing": "造成傷害時（主技能 {name}，依設定的敵人）",
    "sv_r_LifeRegenRecovery": "生命回復", "sv_r_NetLifeRegen": "淨生命回復",
    "sv_r_EnergyShieldRegenRecovery": "能量護盾回復", "sv_r_NetEnergyShieldRegen": "淨能量護盾回復",
    "sv_r_WardRegenRecovery": "Ward 回復", "sv_r_ManaRegenRecovery": "魔力回復",
    "sv_r_LifeRecoup": "生命補償", "sv_r_EnergyShieldRecoup": "能量護盾補償", "sv_r_ManaRecoup": "魔力補償",
    "sv_r_LifeOnBlock": "格擋時獲得生命", "sv_r_EnergyShieldOnBlock": "格擋時獲得能量護盾",
    "sv_r_LifeLeechRate": "生命偷取速率", "sv_r_EnergyShieldLeechRate": "能量護盾偷取速率",
    "sv_r_LifeOnHitRate": "擊中時獲得生命（每秒）", "sv_r_EnergyShieldOnHitRate": "擊中時獲得能量護盾（每秒）",
    "sv_r_LifeOnKill": "擊殺時獲得生命", "sv_r_EnergyShieldOnKill": "擊殺時獲得能量護盾",
    "sv_r_LifeFlaskRecovery": "生命藥劑每次恢復",
    "sv_r_es_recharge": "能量護盾充能", "sv_r_life_recharge": "生命充能",
    "sv_ps": "每秒 {v}", "sv_recoup": "受到傷害的 {v}%，於 {s} 秒內", "sv_block": "每次格擋 {v}（<code>BlockChance</code> {c}）",
    "sv_kill": "每次擊殺 {v}", "sv_use": "每次使用 {v}", "sv_no_flask": "沒有生命藥劑",
    "sv_share": "{pool}的 {p}%",
    "sv_pool_Life": "生命", "sv_pool_EnergyShield": "能量護盾", "sv_pool_Ward": "Ward ", "sv_pool_Mana": "魔力",
    "sv_rc_on": "最後一次中斷後 {d} 秒開始，之後每秒 {r}；從零到滿 {f} 秒（PoB 不模擬什麼會中斷充能）",
    "sv_rc_life": "最後一次中斷後 {d} 秒開始，之後每秒 {r}（PoB 不模擬什麼會中斷充能）",
    "sv_rc_rate": "每秒 {r}",
    "sv_rc_off": "PoB 中為關閉",
    "sv_st_recharge": "依 PoB 的數值，{pool}（{n}，佔生命 + 能量護盾的 {x}）只靠充能回來：不被中斷 {d} 秒後，每秒 {r}。",
    "sv_st_none": "依 PoB 的數值，{pool}（{n}，佔生命 + 能量護盾的 {x}）沒有任何大於 0 的恢復項目。",
    "sv_st_Life": "生命", "sv_st_Energy Shield": "能量護盾",
    "sv_unmod": "build 中有、但不在 PoB 數值內：",
    "sv_src_config": "自訂詞綴（設定）", "sv_src_gem": "寶石 {name}",
    "sv_skill": "技能 {name}（<code>{id}</code>）",
    "sv_cond": "；PoB 只在勾選 {cond} 時套用",
    "el_Physical": "物理",
    # play feel section (rendered from r["feel"], not captured)
    "toc_feel": "操作手感", "h_feel": "操作手感（按鍵與需維持的狀態）",
    "fl_head": "按鍵：{n}（主技能 {main}、需維持 {keep}、冷卻 {cd}、引導 {ch}、其他 {other}）；常駐：{m} 組；"
               "需維持技能每分鐘施放：{x} 次。",
    "fl_col_group": "技能組", "fl_col_kind": "類型", "fl_col_interval": "間隔", "fl_col_cpm": "每分鐘施放",
    "fl_col_why": "依據",
    "fl_k_main": "主技能", "fl_k_keep up": "需維持", "fl_k_cooldown": "冷卻", "fl_k_channel": "引導", "fl_k_other": "其他",
    "fl_k_always": "常駐",
    "fl_secs": "{s} 秒", "fl_until": "直到被取代", "fl_upto": "最多每 {s} 秒一次",
    "fl_w_main": "健檢的主技能組（價值最高）", "fl_w_channel": "<code>Channel</code>：按住施放",
    "fl_w_invocation": "<code>Invocation</code>：按下以釋放插入的技能", "fl_w_totem": "放置圖騰",
    "fl_w_other": "手動按下：沒有觸發、冷卻或需維持的類型", "fl_w_cooldown": "冷卻 {cd}",
    "fl_w_keep_up_no_cooldown": "{kt}，持續時間 {dur}，無冷卻",
    "fl_w_keep_up_outlasts_cooldown": "{kt}，持續時間 {dur} >= 冷卻 {cd}",
    "fl_w_keep_up_until_replaced": "{kt}，無持續時間也無冷卻",
    "fl_w_cooldown_short_duration": "{kt}，持續時間 {dur} < 冷卻 {cd}",
    "fl_w_cooldown_no_duration": "{kt}，冷卻 {cd}，無持續時間",
    "fl_kt_cd": "<code>Cooldown</code> 與 <code>Duration</code>，無 <code>Damage</code>",
    "fl_w_skill": "{name}：{why}", "fl_w_dodge": "取代閃避翻滾", "fl_w_item": "物品：{name}",
    "fl_states": "需維持的狀態（會改變 {skill} 的 PoB 選項；增益 = {skill} 在掃描最後一點 ÷ 第一點的 DPS）：",
    "fl_states_none": "需維持的狀態：無（沒有 PoB 層數、階段或條件選項會改變 {skill}）。",
    "fl_state": "{label} — {gain}；{kept}",
    "fl_kept_by": "由 {piece} 維持", "fl_not_modelled": "未模擬如何維持",
    "fl_now_on": "開啟", "fl_now_off": "關閉", "fl_first0": "第一點 DPS 為 0，",
    "fl_range": "{a} 到 {b}", "fl_range_check": "關閉 → 開啟", "fl_now": "；目前 {v}", "fl_now_gain": "；目前 {v}：{x}",
    "fl_enemy": "敵人狀態（不是玩家要維持的）：", "fl_enemy_item": "{label} — {gain}",
    "fl_mana": "魔力，{skill} 連續施放：{verdict}。",
    "fl_notes": "操作手感註解：",
    # play feel notes, same order and content as cli.FEEL_NOTES
    "fl_note_0": "數量來自 PoB 的技能類型（<code>Persistent</code>、<code>Triggered</code>、<code>InbuiltTrigger</code>、"
                 "<code>UsedByTotem</code>、<code>UsedByProxy</code>、<code>Channel</code> 等）與 PoB 的觸發欄位；"
                 "移動（閃避翻滾）、走位、施放動作，以及 PoB 沒有標記的觸發都不計入。",
    "fl_note_1": "「其他」按鍵可能只在特定情況使用（額外的傷害技能、手動放置的圖騰、物品賦予的技能）。",
    "fl_note_2": "間隔是 PoB 對此 build 計算的技能持續時間，不考慮提前重新施放。",
    "fl_note_3": "召喚物指令技能（<code>CommandableMinion</code>）與類似 {grim} 的可選主動技能依規則計入。",
    "fl_note_4": "{blink} 取代閃避翻滾：會列出，並標示「取代閃避翻滾」。",
    "fl_note_5": "印記在觸發時消耗，所以印記的間隔是上限。",
    "fl_note_6": "操作手感不計入任何價值、分數或排名。",
    # anoint section (rendered from r["anoint"], not captured); emotion names stay English
    "toc_anoint": "項鍊灌注", "h_anoint": "項鍊灌注（<span lang=\"en\">Instill</span>）",
    "an_none": "未裝備項鍊：每一列都以目前的 build 量測，且需要一條項鍊。",
    "an_slots": "（{n} 個灌注欄位）",
    "an_no_anoint": "項鍊：{name}{slots}；沒有灌注：每一列都以目前的 build 量測。",
    "an_current": "項鍊：{name}；目前的灌注：{cur}；每一列都取代它。",
    "an_current_asis": "項鍊：{name}；目前的灌注：{cur}；每一列都以目前的 build 量測。",
    "an_below": '<span class="muted">（不高於目前）</span>',
    "an_below_note": "標示「不高於目前」的天賦，換上後不會比目前的灌注好。",
    "an_multi": "項鍊：{name}{slots}；灌注：{list}。",
    "an_one": "{name} {x}（{recipe}；等級 {lvl}）",
    "an_unresolved": "{line}（PoB 無法解析為天賦，未量測）",
    "an_free": "有空的灌注欄位：每一列都加在目前的 build 上量測。",
    "an_full": "欄位已滿：每一列都取代倍數最低的灌注 {name}。",
    "an_corrupted": "注意：已汙染：是否仍可灌注？未模擬。",
    "an_also": "{slot}：{name} 也可以灌注；不另外排名，適用同一份清單。",
    "an_col_recipe": "配方", "an_col_level": "等級", "an_col_path": "天賦樹點數",
    "an_potent": "{lvl}，<span lang=\"en\">Potent</span>",
    "an_elsewhere": "（PoB 會把此名稱解析為另一個天賦）",
    "an_no_rows": "沒有可灌注的天賦會增加 {skill}，或生命、能量護盾、抗性。",
    "an_foot": "主技能 = {skill} 的價值；共 {n} 個天賦可以灌注，主技能組依倍數排序，其他組依各自的增益排序。",
    "an_unmeasured": "{n} 個天賦 PoB 無法計算（不排名）：{names}。",
    "an_notes": "灌注註解：",
    "an_refused_no-recipes": "PoB 1.0 資料尚無灌注配方；灌注建議已關閉。",
    "an_refused_no-recipes_tree": "此 build 的天賦樹（{tree}）在 PoB 資料中沒有灌注配方；灌注建議已關閉。",
    # anoint notes, same order and content as cli.ANOINT_NOTES, then cli.ANOINT_ENCHANT_NOTE
    "an_note_0": "每一列都單獨量測：該天賦不需路徑、直接賦予在項鍊上，對比移除將被取代之灌注的 build；各列不可相加。",
    "an_note_1": "不查詢情緒的價格（不連網）。",
    "an_note_2": "配方（三個液態情緒，依 PoB 的順序）來自 PoB 的資料。",
    "an_note_3": "未模擬已汙染或傳奇項鍊是否仍可灌注。",
    "an_note_4": "等級是配方中最高情緒的掉落等級，不是價格；<span lang=\"en\">Potent</span> 情緒會標示。",
    "an_note_5": "PoB 只解析部分屬性的天賦，只量測 PoB 解析的部分。",
    "an_note_6": "有條件的天賦依匯出 build 的設定計算。",
    "an_note_enchant": "此 build 會計算已配置的核心天賦數量，所以每一列都以項鍊上的 <code>Allocates &lt;notable&gt;</code> "
                       "詞綴本身量測（PoB 不把灌注算作已配置的核心天賦）。",
}


# notes, same fields as cli.NOTES (and its optional suffixes)
NOTES_ZH = {
    "value": "價值 = 依練功排名計算的技能 PoB DPS：最佳命中部分 + 最佳持續傷害部分。「主技能 xN」與「<技能> 價值 xN」都是該技能價值的倍數。",
    "alone": "每個 xN 都是對目前角色單獨量測；增益不可相加。下一步天賦的列包含從目前天賦樹出發的最短路徑；路徑重疊時各列不可相加，路徑上的屬性天賦視為未選擇。",
    "clear": "清圖速度是練功排名的怪物群模型（一群 6 隻，每個投射物與穿透都會命中另一隻怪物）：是估計值，不是 PoB 的數字，也不能和單一目標 DPS 比較。",
    "borrow": "<code>*</code> = 目前插在另一個技能上；未檢查同一顆輔助寶石能否同時用於兩個技能。「不借用」是不使用這類輔助時找到的最佳組合。",
    "mana": "魔力只計算持續施放主技能：PoB 的每秒魔力消耗對比淨回復；魔力偏低 = 最大魔力的 {low}。不計其他技能、藥劑、偷取與 mana on kill。PoB 的每秒消耗是消耗 x 施放速度，會高估施放後不管的持續傷害技能。",
    "mana_fast": "消耗這麼快代表此 build 依賴偷取、mana on hit 或藥劑。",
    "asc": "昇華核心天賦維持的條件假設為開啟，與 checkpoints 相同。需要魔力的核心天賦在魔力偏低後會失去該效果。",
    "asc_cost": "魔力消耗的變化來自核心天賦本身的文字，依此 build 的設定由 PoB 套用（例如 \"if you have no Energy Shield\" 的消耗會計入，除非勾選了 PoB 的 \"Do you always have Energy Shield?\" 選項）。",
    "gear": "依 PoB 的交易產生器排序：每個詞綴取該欄位的中間數值，依對空白物品（移除目前物品）的 {dps} + 半權重 EHP 增益排名；一次一個詞綴，不可相加；中間數值涵蓋所有階級，不受等級限制；只列出能出現在該欄位基底上的詞綴；精魂、召喚物與 ally 詞綴不計分。這是撿取指南，不是價格查詢；trade-query 可產生搜尋連結。",
    "gear_def": "「僅防禦」：此 build 在 PoB 中沒有 DPS，該欄位只依 EHP 排序。",
    "spirit": "防禦增益（例如 {arctic}）與召喚物自身傷害不計分。透過 PoB 設定選項生效的精魂技能或 build 設定，以該選項開啟、其餘照匯出的 build 量測：勾選項為開啟，清單取最佳值，數量取 1 並以每單位回報（可相加）；未模擬實際維持的層數。{blasphemy} 一次只量測一個詛咒（每個插入的詛咒保留精魂，依其輔助調整；顯示的消耗是 PoB 的數字），並在剩餘精魂內貪婪挑選最多 2 個輔助；只增加範圍或持續時間的輔助視為沒有增益。PoB 設定一律以單獨的組合量測，不含其輔助。",
    "minion": "雖然你使用 {skills}，PoB 沒有計入你身邊的召喚物（它只計入有召喚上限的召喚技能，例如權杖的 {skeletal} 不算）；此健檢假設有一個，因此吸取召喚物的輔助（如 {pact}）會依遊戲內效果計算。",
    "source": "PoB 對匯入角色的計算，清圖速度除外。寶石與輔助的取得依區域等級的掉落表。<code>ele res</code> = 元素抗性（已達上限時以上限計）。",
}

# Terms in L / NOTES_ZH: an official zh-TW game term maps to the saved poe2db.tw/tw page it occurs on verbatim; OWN marks
# the report's own descriptive terms (no client term of that wording was found on the saved pages).
OWN = "own descriptive term"
GLOSSARY = {
    "單一目標": OWN, "召喚上限": OWN, "詛咒上限": OWN, "價值": OWN,
    "精魂": "Keystone", "能量護盾": "Keystone", "生命": "Keystone", "閃避": "Keystone", "天賦": "Keystone",
    "昇華": "Keystone", "珠寶": "Keystone", "傳奇": "Keystone", "需求": "Keystone", "傷害": "Keystone",
    "召喚物": "Keystone", "持續傷害": "Keystone", "物品": "Keystone", "魔力回復": "Keystone", "天賦樹": "Keystone",
    "關鍵天賦": "Keystone", "雙手": "Keystone", "項鍊": "Keystone",
    "抗性": "Notable", "元素抗性": "Notable", "核心天賦": "Notable", "頭盔": "Notable", "胸甲": "Notable",
    "手套": "Notable", "鞋子": "Notable", "施放速度": "Notable", "投射物": "Notable", "層數": "Notable",
    "魔力": "Ascendancy_class", "護甲": "Ascendancy_class", "火焰": "Ascendancy_class", "閃電": "Ascendancy_class",
    "混沌": "Ascendancy_class", "天賦點": "Ascendancy_class", "昇華點": "Ascendancy_class",
    "昇華試煉": "Ascendancy_class", "輔助寶石": "Ascendancy_class", "技能寶石": "Ascendancy_class",
    "詞綴": "Ascendancy_class", "戒指": "Ascendancy_class", "武器": "Ascendancy_class", "主手": "Ascendancy_class",
    "基底": "Ascendancy_class", "固定詞綴": "Ascendancy_class", "頭目": "Ascendancy_class",
    "冰冷": "Skill_Gems", "寶石": "Skill_Gems", "等級": "Skill_Gems", "詛咒": "Skill_Gems",
    "階級": "Spirit_Gems", "輔助": "Notable", "偷取": "Keystone", "藥劑": "Keystone", "穿透": "Notable",
    "怪物": "Ascendancy_class", "區域等級": "Ascendancy_class", "掉落": "Ascendancy_class", "施放": "Ascendancy_class",
    "命中": "Keystone", "持續時間": "Keystone", "吸取": "Skill_Gems", "最大魔力": "Keystone", "魔力消耗": "Keystone",
    "生命消耗": "Keystone", "屬性": "Skill_Gems", "任務": "Keystone", "範圍": "Support_Gems", "腰帶": "Charms", "珠寶插槽": "Jewels", "寶石等級": "Amulets",
    "生命回復": "Notable", "能量護盾回復": "Notable", "恢復": "Keystone", "補償": "Keystone", "充能": "Keystone", "格擋": "Notable", "擊中": "Notable", "擊殺": "Notable",
    "生命藥劑": "Charms", "免疫": "Keystone", "偏斜": "Keystone", "物理": "Keystone",
}


def esc(s) -> str:
    return html.escape(str(s), quote=True)


def load_names() -> dict:
    """{"gems": {en: zh}, "passives": {...}, "classes": {...}}; empty when the table is absent or unreadable."""
    try:
        d = json.loads(NAMES_FILE.read_text(encoding="utf-8"))
        return {k: dict(d.get(k) or {}) for k in ("gems", "passives", "classes")}
    except (OSError, ValueError):
        return {"gems": {}, "passives": {}, "classes": {}}


def strip_name(en: str) -> str:
    """The lookup key of a printed name: no borrowed-support star, no "(valued without its option)"."""
    return en.replace(" (valued without its option)", "").rstrip("*")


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
    def __init__(self, r, icons, names=None):
        self.r, self.icons = r, icons
        self.names = names if names is not None else load_names()
        self.notes = set()          # keys printed in Notes (linked when cited)

    # ---- tokens
    def inline(self, text: str) -> str:
        """Escape an English text and decorate: `code`, [note] links, multipliers."""
        out = esc(text)
        out = re.sub(r"`([^`]+)`", r"<code>\1</code>", out)
        out = NOTE_REF.sub(lambda m: self.ref(m.group(1)) if m.group(1) in self.notes else m.group(0), out)
        return MULT.sub(lambda m: f'<span class="m {mult_class(m.group(2), m.group(1))}">{m.group(1)}×{m.group(2)}'
                                  '</span>', out)

    def ref(self, key):
        """A [key] note reference, linked when the note is printed in Notes."""
        k = esc(key)
        return f'<a class="ref" href="#n-{k}">[{k}]</a>' if key in self.notes else f"[{k}]"

    def refs(self, text):
        """The [key] references found in an English text, as links."""
        return " ".join(self.ref(k) for k in NOTE_REF.findall(text))

    def ic(self, cls, extra="", title=""):
        t = f' title="{esc(title)}"' if title else ""
        if cls:
            return f'<span class="ic {extra} {cls}"{t}></span>'.replace("  ", " ")
        return f'<span class="ic {extra} none"{t}></span>'.replace("  ", " ")

    def skill_ic(self, name, extra=""):
        return self.ic(self.icons.skill(name) if self.icons else None, extra)

    def node_ic(self, node_id, asc=False, extra="", name=None):
        cls = self.icons.node(node_id, name) if self.icons and node_id is not None else None
        return self.ic(cls, ("nd asc " if asc else "nd ") + extra)

    # ---- names: 中文 + English in one element
    def name(self, kind, en, zh=None):
        """kind: gems, passives, classes or bases (zh given by the guide). The star of a borrowed support and
        " (valued without its option)" stay outside the element."""
        key = strip_name(en)
        if kind != "bases":
            zh = self.names.get(kind, {}).get(key)
        inner = (f'<span class="zh" lang="zh-Hant">{esc(zh)}</span> ' if zh else "") + \
            f'<span class="en" lang="en">{esc(key)}</span>'
        tail = ""
        if en.endswith("*"):
            tail = '<span class="star">*</span>'
        if "(valued without its option)" in en:
            tail += L["t_option"]
        return f'<span class="name" data-kind="{kind}">{inner}</span>{tail}'

    def tr_l(self, key, **kw):
        return L[key].format(**kw)

    def gem(self, name, cls="", extra=""):
        color = self.icons.gem_color(strip_name(name)) if self.icons else None
        c = " ".join(x for x in ("gem", GEM.get(color, ""), cls) if x)
        return f'<span class="{c}">{self.name("gems", name)}{extra}</span>'

    def gems(self, names, cls=""):
        return '<span class="plus"> + </span>'.join(self.gem(n, cls) for n in names)

    def name_list(self, kind, text, sep=" + "):
        """`A + B*` (or another separator) as names; "none" -> 無."""
        if text in ("none", "—"):
            return L["none"] if text == "none" else text
        return esc(sep).join(self.name(kind, n) for n in text.split(sep))

    def support_change(self, text):
        """`_support_diff` text as pills (removed -> added)."""
        body = text[len("supports: "):]
        if body.startswith("remove "):
            return f'<span class="kind">{L["k_sup_remove"]}</span> {self.gems(body[7:].split(" + "), "out")}'
        if body.startswith("add "):
            return f'<span class="kind">{L["k_sup_add"]}</span> {self.gems(body[4:].split(" + "), "in")}'
        out, _, add = body.partition(" -> ")
        return (f'<span class="kind">{L["k_sup"]}</span> {self.gems(out.split(" + "), "out")} '
                f'<span class="arrow">→</span> {self.gems(add.split(" + "), "in")}')

    def slot(self, slot):
        """A gear slot name: Chinese label + the English slot (searchable)."""
        m = re.fullmatch(r"(Weapon|Ring) (\d)", slot)
        zh = L.get("slot_" + (m.group(1) if m else slot))
        if not zh:
            return esc(slot)
        return f'{zh.format(n=m.group(2)) if m else zh} <span class="en" lang="en">{esc(slot)}</span>'

    def element(self, e):
        return L.get("el_" + e) or esc(e)

    # ---- English phrases -> Chinese templates (anything unknown passes through in English)
    def secs(self, text):
        if text == "within 1 s":
            return L["secs_within"]
        m = re.fullmatch(r"after (\S+) s", text)
        return L["secs_after"].format(t=esc(m.group(1))) if m else esc(text)

    def mana(self, text):
        """_mana_line text."""
        m = re.fullmatch(r"no mana cost \(life cost (\S+)\)", text)
        if m:
            return f'<span class="state ok">{L["m_nocost"]}</span>{L["m_lifecost"].format(r=esc(m.group(1)))}'
        if text == "no mana cost":
            return f'<span class="state ok">{L["m_nocost"]}</span>'
        if text == "sustained":
            return f'<span class="state ok">{L["m_sustained"]}</span>'
        if text == "already low":
            return f'<span class="state warn">{L["m_already"]}</span>'
        m = re.fullmatch(r"low ((?:within|after) .+ s)", text)
        if m:
            return f'<span class="state warn">{L["m_low"].format(secs=self.secs(m.group(1)))}</span>'
        return self.inline(text)

    def watch(self, text):
        parts = []
        for part in text.split("; "):
            parts.append(self.watch_part(part))
        return L["sep"].join(parts)

    def watch_part(self, t):
        m = re.fullmatch(rf"({X}) without the borrowed support", t)
        if m:
            return L["w_borrow"].format(x=self.inline(m.group(1)))
        m = re.fullmatch(rf"clear speed ({X}) \(estimate\)", t)
        if m:
            return L["w_clear"].format(x=self.inline(m.group(1)))
        m = re.fullmatch(rf"single-target ({X})", t)
        if m:
            return L["w_single"].format(x=self.inline(m.group(1)))
        m = re.fullmatch(rf"cast by hand: ({X}) for no Spirit while the curse is up", t)
        if m:
            return L["w_hand"].format(x=self.inline(m.group(1)))
        m = re.fullmatch(r"replaces (.+) \(curse limit\)", t)
        if m:
            return L["w_replaces"].format(names=self.name_list("gems", m.group(1), ", "))
        if t == "a support already socketed in another group":
            return L["w_elsewhere"]
        m = re.fullmatch(r"needs PoB setting ('.*')", t)
        if m:
            return L["w_needs"].format(label=esc(m.group(1)))
        m = re.fullmatch(r"at 1 of PoB setting ('.*')", t)
        if m:
            return L["w_at1"].format(label=esc(m.group(1)))
        m = re.fullmatch(r"mana regen (\S+), (.+)", t)
        if m:
            return L["w_regen"].format(r=esc(m.group(1))) + L["comma"] + self.mana(m.group(2))
        if re.fullmatch(r"(life|ES) \S+(, (life|ES) \S+)*", t):
            out = []
            for x in t.split(", "):
                k, v = x.split(" ")
                out.append(L["w_life" if k == "life" else "w_es"].format(d=esc(v)))
            return L["comma"].join(out)
        mm = re.fullmatch(r"(?:low |already low|sustained|no mana cost).*", t)
        if mm:
            return self.mana(t)
        return self.inline(t)

    def setting_short(self, t):
        """_setting_short / _setting_gain text."""
        m = re.fullmatch(rf"({X}) when on", t)
        if m:
            return L["s_on"].format(x=self.inline(m.group(1)))
        m = re.fullmatch(rf"up to ({X}) at (.+)", t)
        if m:
            return L["s_upto"].format(x=self.inline(m.group(1)), v=esc(m.group(2)))
        m = re.fullmatch(r"(\+\S+%) per (.+?)( \(max (\d+)\))?", t)
        if m:
            cap = L["s_cap"].format(n=esc(m.group(4))) if m.group(3) else ""
            return L["s_per"].format(unit=esc(m.group(2)), pct=esc(m.group(1)), cap=cap)
        return self.inline(t)

    def setting_gain_when(self, t):
        """`_setting_gain + _setting_when` (Spirit table)."""
        m = re.fullmatch(rf"(?:up to )?({X}) when ('.*') is on", t)
        if m:
            return L["s_when_on"].format(label=esc(m.group(2)), gain=self.inline(m.group(1)))
        m = re.fullmatch(rf"up to ({X}) when ('.*') = (.+)", t)
        if m:
            return L["s_when_list"].format(label=esc(m.group(2)), v=esc(m.group(3)),
                                           gain=L["s_upto_bare"].format(x=self.inline(m.group(1))))
        m = re.fullmatch(r"(\+\S+% per .+?(?: \(max \d+\))?) of ('.*?')(?: \(with (.+) on\))?", t)
        if m:
            w = L["s_with"].format(labels=esc(m.group(3))) if m.group(3) else ""
            return L["s_of"].format(label=esc(m.group(2)), gain=self.setting_short(m.group(1)), **{"with": w})
        return self.inline(t)

    def spirit_list(self, t):
        """`A (30 Spirit), B (20 Spirit)`."""
        out = []
        for part in t.split(", "):
            m = re.fullmatch(r"(.+) \((\d+) Spirit\)", part)
            out.append(L["spirit_paren"].format(name=self.name("gems", m.group(1)), n=m.group(2)) if m
                       else self.inline(part))
        return L["enum"].join(out)

    def flag(self, f):
        m = re.fullmatch(r"Mana: (.+) is already at low mana\.", f)
        if m:
            return L["f_mana_already"].format(skill=self.name("gems", m.group(1)))
        m = re.fullmatch(r"Mana: (.+) reaches low mana ((?:within|after) .+ s) of nonstop casting\.", f)
        if m:
            return L["f_mana"].format(skill=self.name("gems", m.group(1)), secs=self.secs(m.group(2)))
        m = re.fullmatch(r"Duplicate socket groups disabled for this check-up \(delete them in PoB\): (.+)\.", f)
        if m:
            items = []
            for x in re.split(r", (?=[^\d])", m.group(1)):
                mm = re.fullmatch(r"(.+) groups? ([\d, ]+)", x)
                items.append(L["dup_item"].format(skill=self.name("gems", mm.group(1)), groups=esc(mm.group(2)))
                             if mm else esc(x))
            return L["f_dup"].format(list=L["enum"].join(items))
        m = re.fullmatch(r"Resistances below cap at the (.+?) penalty: (.+)\.", f)
        if m:
            items = []
            for x in m.group(2).split(", "):
                e, _, v = x.partition(" ")
                items.append(f"{self.element(e)} {esc(v)}")
            return L["f_res"].format(pen=penalty_zh(m.group(1)), list=L["enum"].join(items))
        m = re.fullmatch(r"(.+): PoB shows the stat set '(.*)'; the check-up values the skill from its stat sets as the "
                         r"leveling ranking does \(first set plus the best DoT set\), so its numbers differ from PoB's "
                         r"panel; the gear affix list still follows PoB's selected set\.", f)
        if m:
            return L["f_statset"].format(skill=self.name("gems", m.group(1)), label=esc(m.group(2)))
        m = re.fullmatch(r"Gear whose attribute requirement is not met \(PoB counts it, the game does not until it is met; "
                         r"'have' includes what these items give\): (.+)\.", f)
        if m:
            items = []
            for x in m.group(1).split("; "):
                mm = re.fullmatch(r"(Weapon \d(?: Swap| Set 3)?|Helmet|Body Armour|Gloves|Boots|Amulet|Ring \d|Belt) (.+) "
                                  r"needs (Str|Dex|Int) (\d+), have (\d+)", x)
                items.append(L["unmet_item"].format(slot=self.slot(mm.group(1)), name=esc(mm.group(2)),
                                                    attr=L["attr_" + mm.group(3)], req=mm.group(4), have=mm.group(5))
                             if mm else esc(x))
            return L["f_unmet"].format(list=L["enum"].join(items))
        m = re.fullmatch(r"Unspent passive points: (\d+) allocated, levels alone give (\d+)\.", f)
        if m:
            return L["f_unspent"].format(a=m.group(1), b=m.group(2))
        m = re.fullmatch(r"(.+) is gem level (\d+), above the level-(\d+) cap for this character level "
                         r"\(a planner export\?\)\.", f)
        if m:
            return L["f_gem_above"].format(skill=self.name("gems", m.group(1)), l=m.group(2), m=m.group(3))
        m = re.fullmatch(rf"(.+) costs (.+) single-target DPS \(({X})\)\.", f)
        if m:
            return L["f_sup_costs"].format(sup=self.name("gems", m.group(1)), skill=self.name("gems", m.group(2)),
                                           x=self.inline(m.group(3)))
        m = re.fullmatch(rf"Dead support: (.+) on (.+) \(({X})\)\.", f)
        if m:
            return L["f_dead"].format(sup=self.name("gems", m.group(1)), skill=self.name("gems", m.group(2)),
                                      x=self.inline(m.group(3)))
        m = re.fullmatch(r"Spirit over-reserved by (\d+)\.", f)
        if m:
            return L["f_spirit_over"].format(n=m.group(1))
        m = re.fullmatch(r"(\d+) Spirit unreserved and no Spirit skill by this level raises the main skill\.", f)
        if m:
            return L["f_spirit_free"].format(n=m.group(1))
        m = re.fullmatch(rf"PoB setting ('.*') is (off|empty): (.+) does it on every use in game; tick it in PoB — "
                         rf"(.+) values here are ({X}) low while it is off(?:; Spirit skills that also apply it: (.+))?\.",
                         f)
        if m:
            text = L["f_setting_asc"].format(label=esc(m.group(1)), state=L["state_" + m.group(2)],
                                             node=self.name("passives", m.group(3)), who=self.who(m.group(4)),
                                             x=self.inline(m.group(5)))
            if m.group(6):
                text += L["f_setting_spirit"].format(list=self.spirit_list(m.group(6)))
            return text + L["f_end"]
        m = re.fullmatch(r"PoB setting ('.*') is (off|empty)(?: though (.+) uses it)?: (.+?) value (.+?)"
                         r"(?:; Spirit skills that also apply it: (.+))?\.", f)
        if m:
            by = L["f_setting_by"].format(names=self.name_list("gems", m.group(3), ", ")) if m.group(3) else ""
            text = L["f_setting"].format(label=esc(m.group(1)), state=L["state_" + m.group(2)], by=by,
                                         who=self.who(m.group(4)), short=self.setting_short(m.group(5)))
            if m.group(6):
                text += L["f_setting_spirit"].format(list=self.spirit_list(m.group(6)))
            return text + L["f_end"]
        m = re.fullmatch(r"\+(\d+) more PoB settings in Sustain and defences\.", f)
        if m:
            return L["f_more"].format(n=m.group(1))
        m = re.fullmatch(r"(\d+) allocated jewel sockets? (?:has|have) no jewel\.", f)
        if m:
            return L["f_jewels"].format(n=m.group(1))
        return self.inline(f)

    def who(self, t):
        if t in ("the main skill", "the build's"):
            return L["t_main"]
        return self.name("gems", t)

    # ---- captured tables
    def table(self, head, rows, deco=None, rowspan=()):
        """A captured table. deco(col, cell, row) may return HTML for a cell; else the cell goes through `cell`."""
        th = "".join(("<th class=\"r\">" if h in NUMERIC_COLS else "<th>") + (L.get("col_" + h) or esc(h)) + "</th>"
                     for h in head)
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
                    inner = self.cell(head[ci] if ci < len(head) else "", cell, row)
                cls = ["r"] if ci < len(head) and head[ci] in NUMERIC_COLS else []
                if cell == "—":
                    cls.append("muted")
                attrs = (f' class="{" ".join(cls)}"' if cls else "") + (f' rowspan="{n}"' if n > 1 else "")
                cells.append(f"<td{attrs}>{inner}</td>")
            body.append(("<tr class=\"sep\">" if sep else "<tr>") + "".join(cells) + "</tr>")
        stack = ' class="stack"' if head in STACKED else ""     # a phone shows each row as a small card
        return (f'<div class="scroll"><table{stack}><thead><tr>{th}</tr></thead><tbody>' + "".join(body)
                + "</tbody></table></div>")

    def cell(self, col, cell, row=()):
        if cell == "—":
            return cell
        if re.fullmatch(r"[+-]\d+(\.\d+)?(/s)?", cell):
            return f'<span class="num {"pos" if cell[0] == "+" else "neg"}">{esc(cell)}</span>'
        if re.fullmatch(r"-?\d+(\.\d+)?[kM%]?", cell):
            return f'<span class="num">{esc(cell)}</span>'
        fn = CELL_RULES.get(col)
        return fn(self, cell, row) if fn else self.phrase(cell)

    def phrase(self, t):
        """A phrase of a captured cell or line through the generic rules; English when no rule matches."""
        for rx, fn in PHRASE_RULES:
            m = re.fullmatch(rx, t)
            if m:
                return fn(self, m)
        return self.inline(t)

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
                items.append(self.phrase(line[2:]))
            elif line.strip():
                flush()
                out.append(f'<p class="small">{self.phrase(line)}</p>')
        flush()
        return "".join(out)


def penalty_zh(label: str) -> str:
    """'endgame -60%' / 'Act 3 -20%' (checkup.penalty_label) in zh-TW; anything else unchanged."""
    m = re.fullmatch(r"endgame (-?\d+)%", label)
    if m:
        return L["pen_endgame"].format(v=m.group(1))
    m = re.fullmatch(r"Act (\d) (-?\d+)%", label)
    if m:
        return L["pen_act"].format(a=m.group(1), v=m.group(2))
    return label


# ---- cell rules by column, and phrase rules for lines and other cells

def _c_upgrade(p, cell, row):
    if cell == "at cap":
        return L["t_at_cap"]
    if cell == "item-granted, no gem to level":
        return L["lvl_item"]
    m = re.fullmatch(r"above cap (\d+); valued at the socketed level", cell)
    if m:
        return L["t_above_cap"].format(m=m.group(1))
    out = []
    for part in cell.split(", "):
        m = re.fullmatch(rf"(\d+) -> (\S+) \(({X})\)", part)
        out.append(L["t_upgrade"].format(l=m.group(1), v=f'<span class="num">{esc(m.group(2))}</span>',
                                         x=p.inline(m.group(3))) if m else p.inline(part))
    return ", ".join(out)


def _c_supports_each(p, cell, row):
    if cell == "none":
        return L["none"]
    out = []
    for part in re.findall(rf"(.+?) ({X})(?:, |$)", cell):
        out.append(p.gem(part[0], "dead" if part[1] in ("x1.00",) else "", " " + p.inline(part[1])))
    return "".join(out) if out else p.inline(cell)


def _c_for(p, cell, row):
    return {"clearing + bosses": L["t_both"], "bosses": L["t_boss"], "clearing": L["t_clear"]}.get(cell) or esc(cell)


def _c_now(p, cell, row):
    if row and row[0].startswith("Mana, "):
        m = re.fullmatch(r"cost (\S+), net regen (\S+)", cell)
        if m:
            return L["t_cost_regen"].format(a=esc(m.group(1)), b=esc(m.group(2)))
        return p.mana(cell)
    if row and row[0] == "Spirit":
        m = re.fullmatch(r"(\d+) unreserved", cell)
        return L["t_unreserved"].format(n=m.group(1)) if m else p.inline(cell)
    if row and row[0] == "PoB setting":
        m = re.fullmatch(r"('.*') (off|empty)", cell)
        return L["t_setting_now"].format(label=esc(m.group(1)), state=L["state_" + m.group(2)]) if m else p.inline(cell)
    if row and row[0] == "Passive points":
        m = re.fullmatch(r"(\d+) allocated", cell)
        return L["t_allocated"].format(n=m.group(1)) if m else p.inline(cell)
    if row and row[0] == "Jewel sockets":
        m = re.fullmatch(r"(\d+) allocated without a jewel: (.+)", cell)
        return L["t_jewel_now"].format(n=m.group(1), names=p.name_list("passives", m.group(2), ", ")) if m \
            else p.inline(cell)
    return p.name_list("gems", cell) if row and len(row) == 7 else p.phrase(cell)


def _c_best(p, cell, row):
    if cell.startswith("not estimated"):
        return L["unscored"]
    m = re.fullmatch(r"(= now|.+?)(?: \(scored as (.+)\))?", cell)
    head = L["t_eq_now"] if m.group(1) == "= now" else p.name_list("gems", m.group(1))
    return head + (L["t_scored"].format(name=p.name_list("gems", m.group(2))) if m.group(2) else "")


def _c_single(p, cell, row):
    m = re.fullmatch(rf"({X}) \(pack model ({X})\)", cell)
    return L["t_pack"].format(x=p.inline(m.group(1)), y=p.inline(m.group(2))) if m else p.inline(cell)


def _c_without(p, cell, row):
    out = []
    for part in cell.split("; "):
        m = re.fullmatch(rf"({X}): (.+?)(?: \(clear speed ({X})\))?", part)
        if m:
            t = L["t_own"].format(x=p.inline(m.group(1)), names=p.name_list("gems", m.group(2)))
            if m.group(3):
                t = L["t_own_with_clear"].format(base=t, x=p.inline(m.group(3)))
            out.append(t)
            continue
        m = re.fullmatch(rf"clear speed ({X})(?:: (.+))?", part)
        if m:
            out.append(L["t_own_clear_names"].format(x=p.inline(m.group(1)), names=p.name_list("gems", m.group(2)))
                       if m.group(2) else L["t_own_clear"].format(x=p.inline(m.group(1))))
            continue
        out.append(p.inline(part))
    return L["sep"].join(out)


def _c_verdict(p, cell, row):
    head = row[0] if row else ""
    if head.startswith("Mana, "):
        refs = p.refs(cell)
        return p.mana(NOTE_REF.sub("", cell).strip()) + (" " + refs if refs else "")
    if head == "Resistances":
        if cell == "at cap":
            return f'<span class="state ok">{L["t_at_cap"]}</span>'
        m = re.fullmatch(r"below cap by (.+)", cell)
        if m:
            items = []
            for x in m.group(1).split(", "):
                e, _, v = x.rpartition(" ")
                items.append(f"{p.element(e)} {esc(v)}" if e else esc(v))
            return f'<span class="state warn">{L["t_below_by"].format(list=", ".join(items))}</span>'
    if head == "Spirit":
        ref = p.refs(cell)
        for en, key in (("over-reserved", "t_over"), ("not checked (--no-spirit)", "t_unchecked")):
            if cell == en:
                return f'<span class="state warn">{L[key]}</span>'
        for en, key in (("Spirit skills below raise the main skill", "t_spirit_below"),
                        ("no Spirit skill raises it directly; see PoB settings below", "t_spirit_settings"),
                        ("no Spirit skill by this level raises the main skill", "t_spirit_no")):
            if cell.startswith(en):
                return L[key].format(ref=ref)
    if head == "PoB setting":
        m = re.fullmatch(r"(.+?) value (.+?)(; (.+) does it on every use)?(; also applied by (.+))? (\[spirit\])", cell)
        if m:
            return L["t_setting_verdict"].format(
                who=p.who(m.group(1)), short=p.setting_short(m.group(2)),
                node=L["t_setting_node"].format(node=p.name("passives", m.group(4))) if m.group(3) else "",
                also=L["t_setting_also"].format(list=p.spirit_list(m.group(6))) if m.group(5) else "",
                ref=p.ref("spirit"))
    if head == "Passive points":
        m = re.fullmatch(r"levels alone give (\d+) by level (\d+); quest points come on top", cell)
        if m:
            return L["t_levels"].format(n=m.group(1), l=m.group(2))
    if head == "Jewel sockets" and cell == "normal early on; any jewel there adds stats":
        return L["t_jewel_normal"]
    # dead-support table
    parts = cell.split("; ")
    known = {"costs single-target DPS": L["t_costs"], "no effect on this skill in PoB": L["t_no_effect"],
             "swap it (see best set)": L["t_swap_best"], "swap it": L["t_swap"]}
    out = []
    for x in parts:
        m = re.fullmatch(r"no better support found at tier <= (\d+)", x)
        out.append(known.get(x) or (L["t_no_better"].format(n=m.group(1)) if m else p.inline(x)))
    return L["sep"].join(out)


def _c_check(p, cell, row):
    m = re.fullmatch(r"Mana, (.+) nonstop", cell)
    if m:
        return L["t_mana_row"].format(skill=p.name("gems", m.group(1)))
    return {"Resistances": L["t_res_row"], "Spirit": L["t_spirit_row"], "PoB setting": L["t_setting_row"],
            "Passive points": L["t_points_row"], "Jewel sockets": L["t_jewel_row"]}.get(cell) or esc(cell)


def _c_best_for(p, cell, row):
    m = {"main skill": L["t_main"], "life + ES": L["t_tough"], "resistances": L["t_res"]}
    return '<span class="tag">' + L["enum"].join(m.get(x) or esc(x) for x in cell.split(", ")) + "</span>"


def _c_per_pt(p, cell, row):
    m = re.fullmatch(r"(\+\S+%)/pt", cell)
    return L["t_per_pt"].format(pct=esc(m.group(1))) if m else p.inline(cell)


def _c_mana_cost(p, cell, row):
    if cell == "unchanged":
        return L["t_unchanged"]
    m = re.fullmatch(r"none \(now (\S+)\)", cell)
    if m:
        return L["t_cost_none"].format(r=esc(m.group(1)))
    m = re.fullmatch(r"(\S+) \(now (\S+)\)", cell)
    return L["t_cost_now"].format(a=esc(m.group(1)), b=esc(m.group(2))) if m else p.inline(cell)


def _c_with_setting(p, cell, row):
    return L["sep"].join(p.setting_gain_when(x) for x in cell.split("; "))


def _c_main_skill(p, cell, row):
    return p.inline(cell)


CELL_RULES = {
    "gem upgrade": _c_upgrade, "supports (what each adds)": _c_supports_each, "for": _c_for, "now": _c_now,
    "best set found": _c_best, "support": lambda p, c, r: p.gem(c),
    "Spirit skill": lambda p, c, r: p.name("gems", c), "notable": lambda p, c, r: p.name("passives", c), "single-target": _c_single, "without borrowed": _c_without, "verdict": _c_verdict,
    "check": _c_check, "best for": _c_best_for, "per pt": _c_per_pt, "mana cost": _c_mana_cost,
    "mana": lambda p, c, r: p.mana(c), "with a PoB setting": _c_with_setting, "main skill": _c_main_skill,
    "clear speed": _c_main_skill,
}


def _alternatives(p, m):
    return L["l_alternatives"].format(refs=(" " + p.refs(m.group(0))) if p.refs(m.group(0)) else "")


PHRASE_RULES = [
    (r"One minion assumed \[minion\]\.", lambda p, m: L["l_minion"].format(ref=p.ref("minion"))),
    (r"One skill has one set of sockets: its bosses row and its clearing row are alternatives(?: \[\w+\])*\.",
     _alternatives),
    (r"Each group is sorted by its own gain per point \[alone\]\.", lambda p, m: L["l_sorted"].format(ref=p.ref("alone"))),
    (r"All ascendancy points are spent\.", lambda p, m: L["l_asc_spent"]),
    (r"No unallocated notable is reachable with the next (\d+) point\(s\)\.",
     lambda p, m: L["l_asc_none"].format(n=m.group(1))),
    (r"No notable within (\d+) points adds to the main skill or to life, energy shield or resistances\.",
     lambda p, m: L["l_next_none"].format(n=m.group(1))),
    (r"No main skill, so no passive is measured\.", lambda p, m: L["l_no_main"]),
    (r"No allocated node is measured\.", lambda p, m: L["l_no_node"]),
    (r"Nothing to check in this report\.", lambda p, m: L["l_nothing_check"]),
    (r"No socketed skill deals damage in PoB yet, so there is nothing to compare\.", lambda p, m: L["l_no_damage"]),
    (r"No skill to check\.", lambda p, m: L["l_no_skill_check"]),
    (r"Group (\d+): (.+): gem not found in PoB data; not measured(?:; its supports \((.+)\) are not judged)?\.",
     lambda p, m: L["l_unresolved"].format(n=esc(m.group(1)), names=f'<span lang="en">{esc(m.group(2))}</span>')
     + (L["l_unresolved_sup"].format(names=p.name_list("gems", m.group(3), ", ")) if m.group(3) else "") + "。"),
    (r"(\[\w+\] ?)+", lambda p, m: p.refs(m.group(0))),
]


def _note(p, key, text):
    """A captured note line through NOTES_ZH: the English note's fields (and optional suffixes) are re-used."""
    suffix = {"mana": "mana_fast", "asc": "asc_cost", "gear": "gear_def"}.get(key)
    base = NOTES.get(key)
    zh = NOTES_ZH.get(key)
    if not base or not zh:
        return p.inline(text)
    rx = re.escape(base)
    for f in re.findall(r"\{(\w+)\}", base):
        rx = rx.replace(re.escape("{" + f + "}"), f"(?P<{f}>.+?)")
    if suffix:
        rx += f"(?P<_suffix>{re.escape(NOTES[suffix])})?"
    m = re.fullmatch(rx, text)
    if not m:
        return p.inline(text)
    fields = {k: v for k, v in m.groupdict().items() if k != "_suffix"}
    if "dps" in fields:
        fields["dps"] = _dps_basis(p, fields["dps"])
    if "skills" in fields:
        fields["skills"] = p.name_list("gems", fields["skills"], ", ")
    if "low" in fields:
        fields["low"] = esc(fields["low"])
    # game names inside a note: official names from the gem table (English when missing)
    fields.update(arctic=p.name("gems", "Arctic Armour"), blasphemy=p.name("gems", "Blasphemy"),
                  skeletal=p.name("gems", "Skeletal Warrior"), pact=p.name("gems", "Minion Pact"))
    return zh.format(**fields) + (NOTES_ZH[suffix] if m.groupdict().get("_suffix") else "")


def _dps_basis(p, t):
    m = re.fullmatch(r"PoB's Full DPS \(main skill (.+)\)", t)
    if m:
        return L["dps_full"].format(name=p.name("gems", m.group(1)))
    m = re.fullmatch(r"(.+) DPS", t)
    if m and m.group(1) != "PoB's Full":
        return p.name("gems", m.group(1)) + " DPS"
    return esc(t)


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


def _defences(p, b):
    d = b.get("defences") or {}
    parts = [f"{d[k]:g} {L.get('def_' + k) or esc(label)}" for k, label in DEF_LABELS if d.get(k)]
    return " + ".join(parts) or L["no_defence"]


def _pick_detail(p, g, pk):
    """cli._pick_detail in Chinese (implicit and affix texts stay English)."""
    req = L["req"].format(n=pk["reqLevel"])
    if g.get("rule") == "armour":
        return f"{req}{L['comma']}{_defences(p, pk)}"
    if g.get("rule") == "jewelry":
        return (f"{req}{L['comma']}{L['implicit_match'].format(affix=esc(pk['affix']))}"
                + (L["equipped"] if pk.get("equipped") else ""))
    return f"{req}{L['comma']}" + (esc("; ".join(pk.get("implicits") or [])) or L["no_implicit"])


def render(r: dict, icons=None, names=None) -> str:
    """The whole page as a string. icons: an icons.Icons (art or not) or None for placeholders and plain pills.
    names: the zh name tables (default: data/names_zh_tw.json; {} -> English names only)."""
    p = Page(r, icons, names)
    gd = r.get("guide")
    rep, tabs = capture(cli.render_checkup, r)
    p.notes = {m.group(1) for m in (re.match(r"- \[(\w+)\] ", x) for x in _section(rep, "Notes")[1]) if m}
    main, nx = r["main"], r.get("next")
    node_ids = {}
    for n in ((nx or {}).get("passives") or []) + ((r.get("tree") or {}).get("nodes") or []):
        if n.get("id") is not None:
            node_ids.setdefault(n["name"], n["id"])
    asc_ids = {n["name"]: n.get("id") for n in (nx or {}).get("ascendancy") or []}
    skill_names = {g["skill"] for g in r.get("groups") or []} | {g["skill"] for g in main}
    spirit_names = {o["name"] for o in r.get("spirit_options") or []}
    big = lambda m: bool(m and m > 1 + REPORT)

    def name_cell(ci, cell, row, col=0):
        if ci != col:
            return None
        if cell in skill_names or cell in spirit_names:
            return f'<span class="nm">{p.skill_ic(cell)}{p.name("gems", cell)}</span>'
        return None

    body = []
    add = body.append

    # ---- header
    title = L["title_guide" if gd is not None else "title_report"].format(level=esc(r["level"]))
    chips = []
    asc_name = (nx or {}).get("ascendancyName")
    if asc_name and asc_name != "None":
        chips.append('<span class="chip">' + L["chip_asc"].format(
            name=f"<b>{p.name('classes', asc_name)}</b>", used=esc(nx["ascUsed"]), max=esc(nx["ascMax"])) + "</span>")
    chips.append('<span class="chip">' + L["chip_gem"].format(n=esc(r["gem_max"])) + "</span>")
    chips.append('<span class="chip">' + L["chip_sup"].format(n=esc(r["support_tier"])) + "</span>")
    if main:
        chips.append('<span class="chip">' + L["chip_main"].format(name=f"<b>{p.name('gems', main[0]['skill'])}</b>")
                     + "</span>")
    add(f'<header class="top"><div class="eyebrow">{L["eyebrow"]}</div><h1>{title}</h1>'
        f'<div class="chips">{"".join(chips)}</div></header>')
    toc = [("do", "toc_do"), ("skills", "toc_skills")] + ([("feel", "toc_feel")] if r.get("feel") else []) + \
        [("passives", "toc_passives")] + ([("anoint", "toc_anoint")] if r.get("anoint") else []) + [("gear", "toc_gear")]
    if gd is not None:
        toc.append(("jewels", "toc_jewels"))
    toc += [("sustain", "toc_sustain")] + ([("survival", "toc_survival")] if r.get("survival") else []) + [("notes", "toc_notes")]
    add('<nav class="toc" aria-label="Sections">' + "".join(f'<a href="#{a}">{L[t]}</a>' for a, t in toc) + "</nav>")

    # ---- 5. summary first
    s = _do_now_flags(r)
    add(f'<section class="sec" id="do"><h2><span class="n">5</span>{L["h_do"]}</h2>')
    _, do_lines = _section(rep, "Do now")
    for line in do_lines:
        if line.startswith("Flags"):
            break
        if line.startswith("Rows are ranked"):
            refs = [k for k in NOTE_REF.findall(line)]
            txt = L["intro"].format(refs=" ".join(p.ref(k) for k in refs if k in ("value", "clear")),
                                    alone=p.ref("alone"))
            if "borrow" in refs:
                txt += " " + L["intro_star"].format(borrow=p.ref("borrow"))
            add(f'<p class="muted small">{txt}</p>')
        elif line.startswith("Nothing measured adds more than 2%"):
            add(f'<p class="muted small">{L["nothing"]}</p>')
        elif line.strip() and _table_index(line) is None:
            add(f'<p class="muted small">{p.inline(line)}</p>')
    measure_skill = {}
    for g in main:
        measure_skill[f"{g['skill']} value"] = (g["skill"], False)
        measure_skill[f"{g['skill']} clear speed (estimate)"] = (g["skill"], True)
    groups = []
    for row in s["do_rows"]:
        if not groups or groups[-1][0] != row[0]:
            groups.append((row[0], []))
        groups[-1][1].append(row)
    spirit0 = (r.get("spirit_options") or [{}])[0].get("name")
    for measure, rows in groups:
        skill, est = measure_skill.get(measure, (None, measure.endswith(" (estimate)")))
        label = (L["measure_clear" if est else "measure_value"].format(skill=p.name("gems", skill)) if skill
                 else p.inline(measure))
        top = max(m for _, _, _, m, _ in rows) - 1
        lis = []
        for _, change, cost, m, watch in rows:
            if change.startswith("supports: "):
                icon, what = p.skill_ic(skill), p.support_change(change)
            elif change.startswith("gem level "):
                icon = p.skill_ic(skill)
                what = f'<span class="kind">{L["k_gemlvl"]}</span> <b>{esc(change[10:])}</b>'
            elif change.startswith("passive: "):
                nm = change[9:]
                icon = p.node_ic(node_ids.get(nm), name=nm)
                what = f'<span class="kind">{L["k_passive"]}</span> <b>{p.name("passives", nm)}</b>'
            elif change.startswith("ascendancy: "):
                nm = change[12:]
                icon = p.node_ic(asc_ids.get(nm), asc=True, name=nm)
                what = f'<span class="kind">{L["k_asc"]}</span> <b>{p.name("passives", nm)}</b>'
            elif change.startswith("Spirit: "):
                icon = p.skill_ic(spirit0) if spirit0 else p.ic(None)
                first, *sups = change[8:].split(" + ")
                what = (f'<span class="kind">{L["k_spirit"]}</span> <b>{p.name("gems", first)}</b>'
                        + ("".join('<span class="plus"> + </span>' + p.gem(x) for x in sups)))
            else:
                icon, what = p.ic(None), p.inline(change)
            if cost == "gem swap":
                c = L["c_swap"]
            elif re.fullmatch(r"\d+ pts", cost):
                c = L["c_pts"].format(n=cost.split()[0])
            elif re.fullmatch(r"next trial, \d+ pts", cost):
                c = L["c_trial"].format(n=cost.split()[2])
            elif re.fullmatch(r"uncut gem level \d+", cost):
                c = L["c_gemlvl"].format(n=cost.split()[-1])
            elif re.fullmatch(r"\d+ Spirit", cost):
                c = L["c_spirit"].format(n=cost.split()[0])
            else:
                c = p.inline(cost)
            width = 100 * (m - 1) / top if top > 0 else 0
            lis.append(f'<li>{icon}<div class="what">{what}</div><span class="cost">{c}</span>'
                       f'<div class="gain">{mult_span(m)}<span class="bar"><i style="width:{width:.0f}%"></i></span>'
                       f'</div>' + (f'<div class="watch">{p.watch(watch)}</div>' if watch != "—" else "") + "</li>")
        tag = f'<span class="tag est">{L["estimate"]}</span>' if est else ""
        add(f'<section class="card group{" est" if est else ""}"><header>{p.skill_ic(skill) if skill else ""}'
            f'<span class="t">{label}</span>{tag}</header><ul class="rows">{"".join(lis)}</ul></section>')
    add(f"<h3>{L['h_flags']}</h3>")
    if s["flags"]:
        add('<ul class="flags">' + "".join(f"<li>{p.flag(f)}</li>" for f in s["flags"]) + "</ul>")
    else:
        add(f'<p class="muted">{L["flags_none"]}</p>')
    if gd is not None:
        lines = [g for g in gd.get("gear") or [] if _guide_summary_line(g)]
        if lines:
            add(f'<div id="bases"><h3>{L["h_bases"]}</h3><ul class="flags bases">')
            for g in lines:
                top, eq = g["picks"][0], g.get("equipped")
                if g["rule"] == "armour":
                    text = L["b_armour"].format(
                        slot=p.slot(g["slot"]), top=p.name("bases", top["base"], top.get("zh")),
                        req=esc(top["reqLevel"]), eq=p.name("bases", eq["base"], eq.get("zh")),
                        a=f"{top['value']:g}", b=f"{sum((eq.get('defences') or {}).values()):g}")
                else:
                    text = L["b_jewelry"].format(slot=p.slot(g["slot"]), top=p.name("bases", top["base"], top.get("zh")),
                                                 affix=esc(top["affix"]))
                add(f"<li>{text}</li>")
            add("</ul></div>")
    add("</section>")

    # ---- 1. skills and supports
    add(f'<section class="sec" id="skills"><h2><span class="n">1</span>{L["h_skills"]}</h2>')
    if not main:
        add(f'<p class="muted">{L["no_skill"]}</p>')
    cards = []
    for g in main:
        lvl = L["lvl_item"] if g.get("source") else L["lvl_gem"].format(l=esc(g["level"]), m=esc(r["gem_max"]))
        sups = "".join(p.gem(x["name"], "dead" if x.get("mult") and x["mult"] <= 1 + NOISE else "",
                             " " + mult_span(x.get("mult"))) for x in g.get("supports") or [])
        kv = [(L["dt_now"], sups or f'<span class="muted">{L["none"]}</span>')]
        lv = (g.get("levels") or {}).get("rows") or []
        if lv and not g.get("source"):
            kv.append((L["dt_upgrade"], ", ".join(
                L["t_upgrade"].format(l=esc(e["level"]), v=f'<span class="num">{esc(fmt(e["value"]))}</span>',
                                      x=mult_span(e["mult"])) for e in lv)))
        checks = g.get("support_checks") or {}
        boss, clear = checks.get("boss"), checks.get("clear")
        merged = boss and clear and _merged(checks)
        if boss:
            label = L["dt_both"] if merged else L["dt_boss"]
            if big(boss.get("mult")):
                v = f"{p.support_change(_support_diff(boss))} {mult_span(boss['mult'])}"
                own = boss.get("own")
                if own:
                    v += ('<div class="muted small">' + L["own"].format(
                        x=mult_span(own.get("mult")),
                        names=esc(" + ").join(p.name("gems", x["name"]) for x in own["best"]))
                        + f" {p.ref('borrow')}</div>")
            else:
                v = L["best_now"]
            kv.append((label, v))
        if clear and not merged:
            if clear.get("unscored"):
                v = L["unscored"]
            elif big(clear.get("mult")):
                v = f"{p.support_change(_support_diff(clear))} {mult_span(clear['mult'])}"
                if clear.get("dpsMult") is not None:
                    v += '<div class="muted small">' + L["w_single"].format(x=mult_span(clear["dpsMult"])) + "</div>"
            else:
                v = L["best_now"]
            kv.append((f'{L["dt_clear"]} <span class="tag est">{L["estimate"]}</span>', v))
        dl = "".join(f"<dt>{k}</dt><dd>{v}</dd>" for k, v in kv)
        cards.append(f'<section class="card skill"><div class="hd">{p.skill_ic(g["skill"], "lg")}<div>'
                     f'<div class="nm">{p.name("gems", g["skill"])}</div><div class="muted small">{lvl} · '
                     f'{L["value"]} <span class="num">{esc(fmt(g["value"]))}</span></div></div></div>'
                     f'<dl class="kv">{dl}</dl></section>')
    if cards:
        add('<div class="two">' + "".join(cards) + "</div>")
    head, lines = _section(rep, "Skills")
    add(f"<h3>{L['h_all_skills']}</h3>" + p.lines(lines, tabs, name_cell))
    head, lines = _section(rep, "Supports")
    if head:
        m = re.fullmatch(r"Supports \(top (\d+) skills\)", head)
        h = L["h_supports"].format(n=m.group(1)) if m else esc(head)
        add(f"<h3>{h}</h3>" + p.lines(lines, tabs, name_cell, {"skill": (0,)}))
    # Spirit: the guide's line, then the report's Spirit table and Blasphemy lines (moved here from Sustain)
    _, sus_lines = _section(rep, "Sustain and defences")
    split = next((i for i, x in enumerate(sus_lines) if _table_index(x) is not None
                  and tabs[_table_index(x)][0][0] == "Spirit skill"), len(sus_lines))
    spirit_html = ""
    if gd is not None:
        used = gd.get("spirit_in_use") or []
        if not r.get("spirit_checked", True):
            best = L["spirit_unchecked"]
        elif r.get("spirit_options"):
            from .checkup import best_mult
            o = r["spirit_options"][0]
            best = L["spirit_best"].format(name=p.name("gems", o["name"]), n=f"{o['spirit']:.0f}",
                                           x=mult_span(best_mult(o)))
        else:
            best = L["spirit_none"]
        spirit_html = '<p class="small">' + L["spirit_line"].format(
            used=L["enum"].join(p.name("gems", x) for x in used) if used else L["none"], best=best) + "</p>"
    if spirit_html or split < len(sus_lines):
        add(f"<h3>{L['h_spirit']}</h3>" + spirit_html + p.lines(sus_lines[split:], tabs, name_cell))
    add("</section>")

    if r.get("feel"):
        add(render_feel(p, r["feel"]))

    # ---- 2. passives
    add(f'<section class="sec" id="passives"><h2><span class="n">2</span>{L["h_passives"]}</h2>')
    t = r.get("tree")
    _, pl = _section(rep, "Passives allocated")
    if not t:
        add(p.lines(pl, tabs))
    else:
        if gd is not None:
            share = sorted((n for n in t.get("nodes") or [] if n.get("type") in ("Notable", "Keystone")
                            and n["share"] > 0), key=lambda n: (-n["share"], n["name"]))[:8]
            stitle = L["h_core"]
        else:
            share = [n for n in t["nodes"] if n["share"] >= 0.001][:5]
            stitle = L["h_largest"]
        left = f'<h3 class="first">{stitle} <span class="muted small">{L["share"]}</span></h3>'
        if share:
            hi = max(n["share"] for n in share)
            left += '<ul class="sharelist card">' + "".join(
                f'<li>{p.node_ic(n.get("id"), name=n["name"])}<span class="lbl">{p.name("passives", n["name"])}<span class="bar">'
                f'<i style="width:{100 * n["share"] / hi:.0f}%"></i></span></span>'
                f'<span class="num">{100 * n["share"]:.1f}%</span></li>' for n in share) + "</ul>"
        else:
            left += f'<p class="muted">{L["none"]}</p>'
        idle = [x for x in pl if " add nothing to the main skill: " in x]
        right = f'<h3 class="first">{L["h_idle"]}</h3>'
        if idle:
            count, _, rest = idle[0].partition(" add nothing to the main skill: ")
            right += (f'<div class="card pad"><p class="first"><b>{L["idle_count"].format(n=esc(count.split()[0]))}'
                      '</b></p><dl class="kv">')
            labels = {"notables": "idle_notables", "keystones": "idle_keystones", "sockets": "idle_sockets",
                      "small nodes": "idle_small"}
            for part in rest.split("; "):
                lab = next((x for x in labels if part.startswith(x + " ")), None)
                if lab is None:
                    right += f"<dt>{esc(part.split(' ', 1)[0])}</dt><dd>{p.inline(part.split(' ', 1)[-1])}</dd>"
                    continue
                items = []
                for x in part[len(lab) + 1:].split(", "):
                    mm = re.fullmatch(r"(.+?)( x\d+)?", x)
                    items.append(p.name("passives", mm.group(1)) + esc(mm.group(2) or ""))
                right += f"<dt>{L[labels[lab]]}</dt><dd>{', '.join(items)}</dd>"
            right += "</dl></div>"
        else:
            right += f'<p class="muted">{L["none"]}</p>'
        add(f'<div class="two"><section>{left}</section><section>{right}</section></div>')
        other = [x for x in pl if not x.startswith("Largest share") and x not in idle]
        add(p.lines(other, tabs))

    def node_cell(ci, cell, row, col):
        if ci != col:
            return None
        nm = strip_name(cell)
        if col == 0 and nm in asc_ids:
            return f'<span class="nm">{p.node_ic(asc_ids[nm], asc=True, name=nm)}{p.name("passives", cell)}</span>'
        return f'<span class="nm">{p.node_ic(node_ids.get(nm), name=nm)}{p.name("passives", cell)}</span>'
    head, lines = _section(rep, "Next passives")
    if head:
        m = re.fullmatch(r"Next passives \(notables within (\d+) points\)", head)
        h = L["h_next"].format(n=m.group(1)) if m else esc(head)
        add(f"<h3>{h}</h3>" + p.lines(lines, tabs, lambda ci, c, rw: node_cell(ci, c, rw, 1), {"best for": (0,)}))
    head, lines = _section(rep, "Next ascendancy trial")
    if head:
        m = re.fullmatch(r"Next ascendancy trial \((.+), (\d+)/(\d+) points spent\)", head)
        h = (L["h_asc"].format(name=p.name("classes", m.group(1)), used=m.group(2), max=m.group(3)) if m
             else esc(head))
        add(f"<h3>{h}</h3>" + p.lines(lines, tabs, lambda ci, c, rw: node_cell(ci, c, rw, 0)))
    add("</section>")

    if r.get("anoint"):
        add(render_anoint(p, r["anoint"]))

    # ---- 3. gear
    add(f'<section class="sec" id="gear"><h2><span class="n">3</span>{L["h_gear"]}</h2>')
    if gd is not None:
        uncovered = gd.get("zh_uncovered") or []
        add('<p class="muted small">' + (L["gear_cover"].format(x=esc(", ".join(uncovered))) if uncovered
                                          else L["gear_cover_all"]) + "</p>")
        v, dps = gd.get("value"), gd.get("mainDps")
        if v is not None and dps is not None and abs(v - dps) > 1e-6 * max(1.0, abs(v)) and main:
            add('<p class="muted small">' + L["gear_dot"].format(skill=p.name("gems", main[0]["skill"])) + "</p>")
        if "gear" in p.notes:
            add('<p class="muted small">' + L["gear_order"].format(ref=p.ref("gear")) + "</p>")
        rep_gear = {s_["slot"]: s_ for s_ in r.get("gear") or []}
        cards = []
        for g in gd.get("gear") or []:
            slot = g["slot"]
            label = p.slot(slot) + esc(_gear_base(rep_gear[slot]) if slot in rep_gear else "")
            glyph = f'<svg class="glyph" aria-hidden="true"><use href="#g-{_glyph(slot)}"/></svg>'
            if g.get("blocked"):
                cards.append(f'<section class="card slot blocked"><div class="hd">{glyph}<div><div class="sl">'
                             f'{p.slot(slot)}</div><div class="base muted">{L["blocked"]}</div></div></div></section>')
                continue
            eq = g.get("equipped")
            base = p.name("bases", eq["base"], eq.get("zh")) if eq else f'<span class="muted">{L["empty"]}</span>'
            inner = (f'<div class="hd">{glyph}<div><div class="sl">{label}</div><div class="base">{base}</div>'
                     + (f'<div class="muted small">{L["unique"].format(name=esc(g["unique"]))}</div>'
                        if g.get("unique") else "") + "</div></div>")
            picks = g.get("picks") or []
            if picks:
                lab = L[("same_skill" if g.get("grantsSkill") else "other_bases") if g.get("rule") == "weapon"
                        else "pick_up"]
                lis = []
                for pk in picks:
                    tag = (f'<span class="tag keep">{L["keep"]}</span>' if pk.get("equipped")
                           else f'<span class="tag">{lab}</span>')
                    lis.append(f'<li>{tag}<span>{p.name("bases", pk["base"], pk.get("zh"))}</span>'
                               f'<span class="d">{_pick_detail(p, g, pk)}</span></li>')
                inner += f'<ul class="picks">{"".join(lis)}</ul>'
            inner += f'<div class="lab">{L["affix_label"]}</div>'
            if g.get("error"):
                inner += f'<p class="small">{L["not_measured"].format(e=esc(g["error"]))}</p>'
            elif g.get("affixes"):
                inner += ('<ol class="affix" lang="en">' + "".join(f"<li>{esc(a)}</li>" for a in g["affixes"])
                          + "</ol>")
            else:
                inner += f'<p class="small muted">{L["no_affix"]}</p>'
            cards.append(f'<section class="card slot">{inner}</section>')
        add('<div class="gear">' + "".join(cards) + "</div>")
    else:
        head, lines = _section(rep, "Gear: affixes to look for")
        if head:
            add(p.lines(lines, tabs))
        else:
            add(f'<p class="muted">{L["gear_unchecked"]}</p>')
    add("</section>")

    # ---- 4. jewels (guide only)
    if gd is not None:
        add(f'<section class="sec" id="jewels"><h2><span class="n">4</span>{L["h_jewels"]}</h2>')
        jewels = gd.get("jewels") or []
        if nx is None:
            add(f'<p class="muted">{L["j_unchecked"]}</p>')
        elif not jewels:
            add(f'<p class="muted">{L["j_none"]}</p>')
        cards = []
        glyph = '<svg class="glyph" aria-hidden="true"><use href="#g-jewel"/></svg>'
        for j in jewels:
            hd = f'<div class="hd">{glyph}<div><div class="sl">{p.name("passives", j["name"])} · {L["empty"]}</div>'
            if j.get("error"):
                cards.append(f'<section class="card slot">{hd}<div class="base muted">'
                             f'{L["not_measured"].format(e=esc(j["error"]))}</div></div></div></section>')
            elif not j.get("base"):
                cards.append(f'<section class="card slot">{hd}<div class="base muted">{L["j_no_affix"]}</div></div>'
                             "</div></section>")
            else:
                cards.append(f'<section class="card slot">{hd}<div class="base">{p.name("bases", j["base"], j.get("zh"))}'
                             f'</div></div></div><div class="lab">{L["affix_label"]}</div><ol class="affix" lang="en">'
                             + "".join(f"<li>{esc(a)}</li>" for a in j.get("affixes") or []) + "</ol>"
                             f'<p class="small last">{L["j_measured"].format(x=mult_span(j.get("mult")))}</p></section>')
        if cards:
            add('<div class="gear">' + "".join(cards) + "</div>")
        add("</section>")

    # ---- sustain and defences
    add(f'<section class="sec" id="sustain"><h2><span class="n">+</span>{L["h_sustain"]}</h2>')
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
                out.append(f'<span class="res {"warn" if miss > 0 else "ok"}"><span class="rl">{p.element(e)} '
                           f'{v:.0f}%</span><span class="bar"><i style="width:{100 * w:.0f}%"></i></span></span>')
            t = r.get("thresholds") or {}
            note = L["pen_note"].format(pen=penalty_zh(penalty_label(-60 if t.get("penalty") is None
                                                                      else t["penalty"])))
            end = t.get("resistsEndgame")
            if end:
                note += "；" + L["pen_endgame_line"].format(list="、".join(
                    f"{p.element(e)} {end[e]['value']:.0f}%" for e in RESISTS if e in end and e != "Chaos"))
            return ('<div class="resists">' + "".join(out) + "</div>"
                    + f'<p class="small last">{esc(note)}</p>')
        return None
    add(p.lines(sus_lines[:split], tabs, sustain_deco))
    add("</section>")

    if r.get("survival"):
        add(render_survival(p, r["survival"]))

    # ---- notes
    add(f'<section class="sec" id="notes"><h2><span class="n">i</span>{L["h_notes"]}</h2>'
        f'<details class="notes" open><summary>{L["notes_summary"]}</summary><dl class="notes">')
    _, nl = _section(rep, "Notes")
    for line in nl:
        m = re.match(r"- \[(\w+)\] (.*)", line)
        if m:
            add(f'<dt id="n-{esc(m.group(1))}">[{esc(m.group(1))}]</dt><dd>{_note(p, m.group(1), m.group(2))}</dd>')
    add("</dl></details></section>")

    foot = [L["foot_numbers"]]
    if icons is not None and icons.embedded:
        foot.append(L["foot_icons"])
    foot.append(L["foot_names"])
    add("<footer>" + "<br>".join(foot) + "</footer>")

    css = CSS + ("\n" + icons.css() if icons is not None else "")
    return ("<!doctype html>\n<html lang=\"zh-Hant\">\n<head>\n<meta charset=\"utf-8\">\n"
            "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n"
            "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; "
            "style-src 'unsafe-inline'\">\n<meta name=\"referrer\" content=\"no-referrer\">\n"
            f"<title>{re.sub(r'<[^>]+>', '', title)}</title>\n<style>\n{css}\n</style>\n</head>\n<body>\n{GLYPH_DEFS}\n"
            '<div class="wrap">\n' + "\n".join(body) + "\n</div>\n</body>\n</html>\n")


def render_feel(p, fl) -> str:
    """The play feel section from r["feel"] (the dict the text section prints), in zh-TW; PoB type names, PoB
    configuration labels and item names stay English."""
    c = fl["counts"]
    out = [f'<section class="sec" id="feel"><h2><span class="n">+</span>{L["h_feel"]}</h2>',
           '<p class="small">' + L["fl_head"].format(n=esc(fl["buttons"]), main=esc(c["main"]), keep=esc(c["keep up"]),
                                                     cd=esc(c["cooldown"]), ch=esc(c["channel"]), other=esc(c["other"]),
                                                     m=esc(fl["always_on"]), x=f"{fl['keep_up_cpm']:.1f}") + "</p>"]

    def secs(v):
        return L["fl_secs"].format(s=esc(f"{v:.1f}")) if v else '<span class="muted">—</span>'

    def interval(g):
        v = g.get("interval")
        if g["always_on"] or v is None:
            return '<span class="muted">—</span>'
        if isinstance(v, (int, float)):
            return secs(v)
        if v == "until replaced":
            return L["fl_until"]
        b = next(s for s in g["skills"] if s["name"] == g["button"] and s.get("kind"))
        return L["fl_upto"].format(s=esc(f"{b['cooldown']:.1f}"))

    def label(g):
        return L["enum"].join(p.name("gems", x) for x in g["label"].split(", "))

    def why(g):
        if g["always_on"]:
            w = L["sep"].join(L["fl_w_skill"].format(name=p.name("gems", s["name"]), why=f"<code>{esc(s['decided_by'])}</code>")
                              for s in g["skills"])
        else:
            b = next(s for s in g["skills"] if s["name"] == g["button"] and s.get("kind"))
            kt = L["fl_kt_cd"] if g.get("keep_type") == "Cooldown+Duration" else f"<code>{esc(g.get('keep_type'))}</code>"
            w = L["fl_w_" + g["reason"]].format(kt=kt, dur=secs(b.get("duration")), cd=secs(b.get("cooldown")))
            if g["reason"] != "main" and len(g["skills"]) > 1 and b["name"] != g["label"]:
                w = L["fl_w_skill"].format(name=p.name("gems", b["name"]), why=w)
        if g.get("replaces_dodge"):
            w += L["sep"] + L["fl_w_dodge"]
        if g.get("item"):
            w += L["sep"] + L["fl_w_item"].format(name=f'<span lang="en">{esc(g["item"])}</span>')
        return w
    rows = [(label(g), L["fl_k_always"] if g["always_on"] else L["fl_k_" + g["kind"]], interval(g),
             f'<span class="num">{g["casts_per_minute"]:.1f}</span>' if g.get("casts_per_minute")
             else '<span class="muted">—</span>', why(g)) for g in fl["groups"]]
    head = "".join(f"<th>{L['fl_col_' + c]}</th>" for c in ("group", "kind", "interval", "cpm", "why"))
    out.append(f'<div class="scroll"><table><thead><tr>{head}</tr></thead><tbody>'
               + "".join("<tr>" + "".join(f"<td>{c}</td>" for c in row) + "</tr>" for row in rows)
               + "</tbody></table></div>")

    def value(x, v):
        return (L["fl_now_on"] if v else L["fl_now_off"]) if x["type"] == "check" else esc(f"{v:g}")

    def gain(x):
        """Same parts as cli._feel_gain: last ÷ first sweep point, its range, the gain at the build's own value."""
        rng = (L["fl_range_check"] if x["type"] == "check"
               else L["fl_range"].format(a=value(x, x["first"]["value"]), b=value(x, x["last"]["value"])))
        txt = (mult_span(x["gain"]) if x.get("gain") is not None else L["fl_first0"]) + " " + rng
        if x.get("current") is not None:
            v = value(x, x["current"])
            txt += (L["fl_now_gain"].format(v=v, x=mult_span(x["gain_now"])) if x.get("gain_now") is not None
                    else L["fl_now"].format(v=v))
        return txt

    def piece(n):
        return p.name("passives", n) if n in p.names.get("passives", {}) else f'<span lang="en">{esc(n)}</span>'
    skill = p.name("gems", fl["main_skill"]) if fl.get("main_skill") else L["t_main"]
    if fl["states"]:
        out.append(f'<p class="small">{L["fl_states"].format(skill=skill)}</p><ul class="plain">' + "".join(
            "<li>" + L["fl_state"].format(label=f'<span lang="en">{esc(x["label"])}</span>', gain=gain(x), kept=L["fl_kept_by"].format(piece=piece(x["kept_by"]))
                                          if x["kept_by"] else L["fl_not_modelled"]) + "</li>"
            for x in fl["states"]) + "</ul>")
    else:
        out.append(f'<p class="small">{L["fl_states_none"].format(skill=skill)}</p>')
    if fl["enemy_states"]:
        out.append(f'<p class="small">{L["fl_enemy"]}</p><ul class="plain">' + "".join(
            "<li>" + L["fl_enemy_item"].format(label=f'<span lang="en">{esc(x["label"])}</span>', gain=gain(x)) + "</li>"
            for x in fl["enemy_states"]) + "</ul>")
    m = fl.get("sustain")
    if m and fl.get("sustain_skill"):
        out.append('<p class="small">' + L["fl_mana"].format(skill=p.name("gems", fl["sustain_skill"]),
                                                             verdict=p.mana(cli._mana_line(m))) + "</p>")
    out.append(f'<p class="small">{L["fl_notes"]}</p><ul class="plain">'
               + "".join("<li>" + L[f"fl_note_{i}"].format(grim=p.name("gems", "Grim Feast"), blink=p.name("gems", "Blink"))
                         + "</li>" for i in range(len(cli.FEEL_NOTES))) + "</ul></section>")
    return "".join(out)


def render_anoint(p, a) -> str:
    """The anoint section from r["anoint"] (the dict the text section prints), in zh-TW; notable names as "中文 English",
    emotion and item names in English."""
    out = [f'<section class="sec" id="anoint"><h2><span class="n">+</span>{L["h_anoint"]}</h2>']
    if a.get("refused"):
        if a.get("reason") != "no-recipes":
            msg = esc(a.get("reason"))
        elif a.get("treeVersion") == "1_0":
            msg = L["an_refused_no-recipes"]
        else:
            msg = L["an_refused_no-recipes_tree"].format(tree=esc(a.get("treeVersion")))
        return "".join(out) + f'<p class="small">{msg}</p></section>'
    am = a["amulet"]

    def en(t):
        return f'<span lang="en">{esc(t)}</span>'

    def recipe(x):
        return " + ".join(en(e["name"]) for e in x.get("recipe") or []) or '<span class="muted">—</span>'

    def level(x):
        lvl = x.get("level")
        if lvl is None:
            return '<span class="muted">—</span>'
        return L["an_potent"].format(lvl=esc(lvl)) if x.get("potent") else esc(lvl)

    def one(x):
        if x.get("unresolved"):
            return L["an_unresolved"].format(line=f"<code>{esc(x['unresolved'])}</code>")
        return L["an_one"].format(name=p.name("passives", x["name"]), x=mult_span(x.get("mult")), recipe=recipe(x),
                                  lvl=level(x))
    lines = []
    anoints = a.get("anoints") or []
    if not am["filled"]:
        lines.append(L["an_none"])
    else:
        name = en(am["name"])
        slots = L["an_slots"].format(n=esc(am["slots"])) if am["slots"] > 1 else ""
        if not anoints:
            lines.append(L["an_no_anoint"].format(name=name, slots=slots))
        elif len(anoints) == 1 and am["slots"] == 1:
            lines.append(L["an_current" if a.get("replaced") else "an_current_asis"].format(name=name, cur=one(anoints[0])))
        else:
            lines.append(L["an_multi"].format(name=name, slots=slots, list=L["sep"].join(one(x) for x in anoints)))
            if a.get("free_slot"):
                lines.append(L["an_free"])
            elif a.get("replaced"):
                lines.append(L["an_full"].format(name=p.name("passives", a["replaced"])))
        if am.get("corrupted"):
            lines.append(L["an_corrupted"])
    for o in a.get("also_instillable") or []:
        lines.append(L["an_also"].format(slot=p.slot(o["slot"]), name=en(o["name"])))
    out += [f'<p class="small">{x}</p>' for x in lines]
    rows = a.get("rows") or []
    skill = p.name("gems", a["main_skill"]) if a.get("main_skill") else L["t_main"]
    if not rows:
        out.append(f'<p class="small">{L["an_no_rows"].format(skill=skill)}</p>')
    else:
        best = {"main skill": L["t_main"], "life + ES": L["t_tough"], "resistances": L["t_res"]}
        head = [L["col_best for"], L["col_notable"], L["col_main skill"], L["col_life"], L["col_ES"], L["col_ele res"],
                L["col_mana regen"], L["an_col_recipe"], L["an_col_level"], L["an_col_path"]]
        num = lambda t: f'<span class="num">{esc(t)}</span>' if t != "—" else '<span class="muted">—</span>'
        body = []
        for x in rows:
            nm = (f'<span class="nm">{p.node_ic(x.get("id"), name=x["name"])}{p.name("passives", x["name"])}</span>'
                  + (L["an_elsewhere"] if x.get("name_unresolved") else ""))
            cells = ['<span class="tag">' + L["enum"].join(best.get(b) or esc(b) for b in x["best_for"]) + "</span>", nm,
                     mult_span(x.get("mult")) + (L["an_below"] if cli._anoint_below(a, x) else ""),
                     num(cli._delta(x["life"])), num(cli._delta(x["es"])),
                     num(cli._delta(x["res"])), num(cli._rate(x.get("regen") or 0, signed=True)), recipe(x), level(x),
                     num(str(x["path"]) if x.get("path") is not None else "—")]
            body.append("<tr>" + "".join(f"<td>{c}</td>" for c in cells) + "</tr>")
        out.append('<div class="scroll"><table><thead><tr>' + "".join(f"<th>{h}</th>" for h in head) + "</tr></thead><tbody>"
                   + "".join(body) + "</tbody></table></div>")
        out.append(f'<p class="muted small">{L["an_foot"].format(skill=skill, n=esc(a["candidates"]))}</p>')
        if any(cli._anoint_below(a, x) for x in rows):
            out.append(f'<p class="muted small">{L["an_below_note"]}</p>')
    if a.get("unmeasured"):
        out.append('<p class="muted small">' + L["an_unmeasured"].format(
            n=esc(a["unmeasured"]), names=L["enum"].join(p.name("passives", n) for n in a["unmeasured_names"])) + "</p>")
    keys = [f"an_note_{i}" for i in range(len(cli.ANOINT_NOTES))] + (["an_note_enchant"] if a.get("mode") == "enchant" else [])
    out.append(f'<p class="small">{L["an_notes"]}</p><ul class="plain">' + "".join(f"<li>{L[k]}</li>" for k in keys)
               + "</ul></section>")
    return "".join(out)


def _sv_num(v) -> str:
    return esc(cli.sv_num(v))


def render_survival(p, sv) -> str:
    """The survival section from r["survival"] (the dict the text section prints), in zh-TW; PoB keys, PoB
    configuration labels and the build's own lines stay English."""
    from .checkup import penalty_label
    out = [f'<section class="sec" id="survival"><h2><span class="n">+</span>{L["h_survival"]}</h2>']
    vals = L["enum"].join(L["sv_immune"].format(type=p.element(h["type"])) if h["immune"] else
                          f"{p.element(h['type'])} {L['sv_none'] if h['value'] is None else _sv_num(h['value'])}"
                          for h in sv["max_hit"])
    line = L["sv_hit"].format(list=vals)
    if sv["lowest"]:
        types = L["enum"].join(p.element(t) for t in sv["lowest"])
        line += (L["sv_lowest"].format(types=types, r=f"{sv['ratio']:.2f}") if sv["ratio"] is not None
                 else L["sv_lowest_only"].format(types=types))
    out.append(f'<p class="small">{line}</p>')
    e = sv["enemy"]
    pen = L["enum"].join(f"{p.element(t)} {L['sv_none'] if v is None else esc(format(v, 'g')) + '%'}"
                         for t, v in e["penetration"].items())
    boss = (f'<span lang="en">{esc(e["label"])} {esc(e["value_label"] or e["value"])}</span>'
            f'（<code>{esc(e["var"])}</code>{L["sv_default"] if e["default"] else ""}）')
    out.append('<p class="small">' + L["sv_enemy"].format(
        boss=boss, pen=pen, pen_label=esc(penalty_zh(penalty_label(-60 if e["penalty"] is None else e["penalty"]))))
        + "</p>")

    def amount(x):
        v, unit = x["value"], x["unit"]
        if v is None:
            return L["sv_no_flask"] if x["key"] == "LifeFlaskRecovery" else L["sv_none"]
        if unit == "/s":
            return L["sv_ps"].format(v=_sv_num(v))
        if unit == "recoup":
            return L["sv_recoup"].format(v=esc(format(v, "g")), s=esc(x.get("seconds") or 8))
        if unit == "block":
            bc = x.get("block_chance")
            return L["sv_block"].format(v=_sv_num(v), c=L["sv_none"] if bc is None else esc(format(bc, "g")) + "%")
        return L["sv_" + unit].format(v=_sv_num(v))

    def share(x):
        if x.get("share") is None:
            return '<span class="muted">—</span>'
        return L["sv_share"].format(pool=L["sv_pool_" + x["pool"]], p=f"{100 * x['share']:.1f}")

    def when(w):
        if w == "dealing":
            ms = sv.get("main_skill")
            return L["sv_w_dealing"].format(name=p.name("gems", ms) if ms else L["none"])
        return L["sv_w_" + w]
    rows = [(when(x["when"]), L["sv_r_" + x["key"]], f'<code>{esc(x["key"])}</code>', amount(x), share(x))
            for x in sv["rows"]]
    rc, lr = sv.get("recharge"), sv.get("life_recharge")
    if rc:
        if rc["on"]:
            rows.append((L["sv_w_unhit"], L["sv_r_es_recharge"],
                         "<code>EnergyShieldRechargeDelay</code>, <code>EnergyShieldRecharge</code>",
                         L["sv_rc_on"].format(d=esc(cli.sv_secs(rc["delay"])), r=_sv_num(rc["rate"]),
                                              f=f"{rc['full']:.1f}"), '<span class="muted">—</span>'))
        else:
            rows.append((L["sv_w_unhit"], L["sv_r_es_recharge"], "<code>EnergyShieldRecharge</code>", L["sv_rc_off"],
                         '<span class="muted">—</span>'))
    if lr:
        txt = (L["sv_rc_life"].format(d=esc(cli.sv_secs(lr["delay"])), r=_sv_num(lr["rate"]))
               if lr["delay"] is not None else L["sv_rc_rate"].format(r=_sv_num(lr["rate"])))
        rows.append((L["sv_w_unhit"], L["sv_r_life_recharge"], "<code>EnergyShieldRechargeDelay</code>, "
                     "<code>LifeRecharge</code>", txt, '<span class="muted">—</span>'))
    head = "".join(f"<th>{L['sv_col_' + c]}</th>" for c in ("when", "row", "key", "amount", "share"))
    out.append(f'<div class="scroll"><table><thead><tr>{head}</tr></thead><tbody>'
               + "".join("<tr>" + "".join(f"<td>{c}</td>" for c in row) + "</tr>" for row in rows)
               + "</tbody></table></div>")
    for st in sv["statements"]:
        x = "—" if st["share"] is None else f"{100 * st['share']:.0f}%"
        kw = dict(pool=L["sv_st_" + st["pool"]], n=_sv_num(st["amount"]), x=x)
        txt = (L["sv_st_recharge"].format(d=esc(cli.sv_secs(st["delay"])), r=_sv_num(st["rate"]), **kw)
               if st["form"] == "recharge" else L["sv_st_none"].format(**kw))
        out.append(f'<p class="small">{txt}</p>')
    if sv["unmodelled"]:
        items = []
        for h in sv["unmodelled"]:
            src = {"node": lambda: p.name("passives", h["name"]), "item": lambda: f'<span lang="en">{esc(h["name"])}</span>',
                   "gem": lambda: L["sv_src_gem"].format(name=p.name("gems", h["name"])),
                   "config": lambda: L["sv_src_config"]}[h["source"]]()
            if h["kind"] == "skill":
                items.append(L["sv_skill"].format(name=p.name("gems", h["name"]), id=esc(h["text"])) + f"（{src}）")
            else:
                cond = L["sv_cond"].format(cond=f'<span lang="en">{esc(h["condition"])}</span>') if h.get("condition") else ""
                items.append(f'<span lang="en">{esc(h["text"])}</span>（{src}）{cond}')
        out.append(f'<p class="small">{L["sv_unmod"]}</p><ul class="plain">'
                   + "".join(f"<li>{x}</li>" for x in items) + "</ul>")
    out.append("</section>")
    return "".join(out)


def write(path, r: dict, icons: bool = True, src=None) -> None:
    """Render and write atomically (temporary name, then rename). stderr: one line if icons fell back, then `wrote`."""
    from .icons import Icons
    ic = Icons(src, art=icons, tree=r.get("tree_version"))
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
.zh{font-family:"PingFang TC","Noto Sans TC","Microsoft JhengHei",sans-serif;font-weight:600}
.name .en{font-size:.82em;color:var(--muted);font-weight:500;white-space:nowrap}
.gem .name .zh{font-weight:600}
.slot .base .name .en,.sl .en{display:inline}
.sl .en{font-size:.9em}
.star{color:var(--accent);font-weight:650}
.wrap{word-break:normal;line-break:strict}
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
.watch::before{content:"注意";font:600 10px/1 ui-monospace,monospace;letter-spacing:.06em;text-transform:uppercase;border:1px solid currentColor;border-radius:3px;padding:2px 4px;flex:none}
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
th,td{text-align:left;padding:8px 12px;border-top:1px solid var(--line);vertical-align:middle;overflow-wrap:normal;word-break:keep-all}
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
