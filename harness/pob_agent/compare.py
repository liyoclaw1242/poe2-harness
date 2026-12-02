"""`compare`: a copied item against the player's build (gates IC1-IC10 in docs/research/2026-12-03-item-compare.md).

checkup.compare_build loads the build and prepares it as the check-up prepares it, its highest-value group as the
main skill (as `anoint` does); the RPC `compare_item` measures every slot the item can go in alone on a fresh PoB
misc calculator and restores the build's state."""
from __future__ import annotations

import re

UNREADABLE = "PoB could not read this item."
ENGLISH_ONLY = "Only the English client's copy text is supported."
# CJK ideographs, kana, Hangul and full-width forms: a non-English client's copy text
CJK = re.compile(r"[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uac00-\ud7af\uff00-\uffef]")


def messages(raw: str, res: dict) -> list[str]:
    """The sentences printed instead of rows when PoB found no base in the text."""
    if res.get("parsed"):
        return []
    return [UNREADABLE] + ([ENGLISH_ONLY] if CJK.search(raw or "") else [])


def compare_on(eng, raw: str, group: int | None, main_skill: str | None) -> dict:
    """compare_item on the loaded build, with the main skill's name and the unreadable-input sentences."""
    res = eng.call("compare_item", raw=raw, **({"group": group} if group else {}))
    res["main_skill"] = main_skill
    res["messages"] = messages(raw, res)
    return res

