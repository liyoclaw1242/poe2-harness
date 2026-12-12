"""Build harness/pob_agent/data/names_zh_tw.json from saved poe2db.tw/tw list pages. Reads local files only (no fetch).

Usage: python3 harness/tools/extract_zh_names.py PAGES_DIR POB_SRC OUT.json [--keep EARLIER.json]

--keep: pairs of an earlier table whose English name PoB still has (any tree version, gem or skill) and the pages no
longer carry (an older tree's notable the current list pages dropped) are kept, so a 0_5 build keeps its names.

PAGES_DIR holds the saved zh-TW list pages (Skill_Gems, Support_Gems, Spirit_Gems, Keystone, Notable,
Ascendancy_class as .html). Each link's slug (URL-decoded, normalised) is matched to a PoB name: gems -> Data/Gems.lua
(or Data/Skills) names, passives -> the node names of every tree version PoB carries (TreeData/<version>/tree.json,
or tree.lua read through luajit as icons.load_tree does; a build keeps its own tree, so a 0_5 build's notables need
names too; the newest tree's spelling wins) and the class-specific option names of a node, classes and ascendancies
-> class link text or tree ascendancy names. A link text without CJK is skipped. Tier guard: a pair whose trailing roman numeral
differs between the English and the Chinese name (a link to another tier) is dropped, so the report shows English only.
"""
import glob
import html
import json
import os
import re
import sys
from urllib.parse import unquote

SOURCE = "https://poe2db.tw/tw/ (gem, passive and ascendancy list pages)"
LICENCE = "CC BY-NC-SA 3.0"
CLASSES = ("Witch", "Sorceress", "Mercenary", "Huntress", "Druid", "Monk", "Ranger", "Warrior", "Duelist")
CJK = re.compile(r"[㐀-鿿]")


def norm(s):
    return re.sub(r"[^a-z0-9]", "", s.lower())


def tier(s):
    """Trailing roman numeral (ASCII or full-width), or None."""
    m = re.search(r"(?<![A-Za-z])([IVX]+|[Ⅰ-Ⅻ])\s*$", s)
    return m.group(1) if m else None


def all_trees(src):
    """Every tree version in GameVersions.lua's treeVersionList that has data, newest first."""
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
    from pob_agent.icons import load_tree
    text = open(os.path.join(src, "GameVersions.lua"), encoding="utf-8").read()
    versions = re.findall(r'"([^"]+)"', re.search(r"treeVersionList\s*=\s*\{([^}]*)\}", text).group(1))
    trees = [t for t in (load_tree(src, v) for v in reversed(versions)) if t]
    if not trees:
        raise SystemExit(f"no passive tree data under {src}/TreeData")
    return trees


def pob_names(src):
    gems, skills, nodes = {}, {}, {}
    text = open(os.path.join(src, "Data", "Gems.lua"), encoding="utf-8").read()
    for m in re.finditer(r'\bname = "([^"]+)"', text):
        gems.setdefault(norm(m.group(1)), m.group(1))
    for f in sorted(glob.glob(os.path.join(src, "Data", "Skills", "*.lua"))):
        for m in re.finditer(r'\bname = "([^"]+)"', open(f, encoding="utf-8").read()):
            skills.setdefault(norm(m.group(1)), m.group(1))
    for tree in all_trees(src):
        for n in tree.get("nodes", {}).values():
            if isinstance(n, dict) and n.get("name"):
                nodes.setdefault(norm(n["name"]), n["name"])
            # class-specific variants of a node (e.g. Raw Power -> Raw Destruction for a Witch)
            for o in ((n.get("options") or {}).values() if isinstance(n, dict) and isinstance(n.get("options"), dict)
                      else []):
                if isinstance(o, dict) and o.get("name"):
                    nodes.setdefault(norm(o["name"]), o["name"])
        for c in tree.get("classes", []):
            for a in c.get("ascendancies", []):
                if a.get("name"):
                    nodes.setdefault(norm(a["name"]), a["name"])
    return gems, skills, nodes


def extract(pages, src, keep=None):
    gems, skills, nodes = pob_names(src)
    link = re.compile(r'<a class="(gem_\w+|gemitem|PassiveSkills|' + "|".join(CLASSES)
                      + r')"[^>]*href="/?(?:tw/)?([^"#?]+)">([^<]+)</a>')
    res, dropped = {"gems": {}, "passives": {}, "classes": {}}, []
    for f in sorted(glob.glob(os.path.join(pages, "*.html"))):
        for cls, slug, zh in link.findall(open(f, encoding="utf-8").read()):
            zh = html.unescape(zh).strip()
            k = norm(unquote(html.unescape(slug)).replace("_", " "))
            if cls in CLASSES:
                en, kind = (cls if k == norm(cls) else nodes.get(k)), "classes"
            elif cls == "PassiveSkills":
                en, kind = nodes.get(k), "passives"
            else:
                en, kind = gems.get(k) or skills.get(k), "gems"
            if not en or not CJK.search(zh):
                continue
            if tier(en) != tier(zh):
                dropped.append((kind, en, zh))
                continue
            res[kind].setdefault(en, zh)
    if keep:
        known = {"gems": set(gems.values()) | set(skills.values()), "passives": set(nodes.values()),
                 "classes": set(CLASSES) | set(nodes.values())}
        for kind in res:
            for en, zh in (keep.get(kind) or {}).items():
                if en in known[kind] and en not in res[kind] and tier(en) == tier(zh):
                    res[kind][en] = zh
    out = {"_source": SOURCE, "_licence": LICENCE}
    out.update({k: dict(sorted(v.items())) for k, v in res.items()})
    return out, sorted(set(dropped))


def main(argv):
    keep = None
    if "--keep" in argv:
        i = argv.index("--keep")
        keep = json.load(open(argv[i + 1], encoding="utf-8"))
        argv = argv[:i] + argv[i + 2:]
    pages, src, dest = argv
    out, dropped = extract(pages, src, keep)
    with open(dest, "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, indent=1)
        f.write("\n")
    print({k: len(out[k]) for k in ("gems", "passives", "classes")}, "tier guard dropped", dropped)


if __name__ == "__main__":
    main(sys.argv[1:])
