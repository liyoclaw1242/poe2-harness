"""Build appraiser/data/unique_names_zh_tw.json from a saved copy of poe2db.tw/tw/Unique_item. Reads local files only
(no fetch).

Usage: python3 appraiser/tools/extract_zh_unique_names.py SAVED.html PACK_DIR OUT.json [--intl-items ITEMS.json]

SAVED.html is the zh-TW unique list page as saved from the site. Each unique there is a link whose slug is the English
name and whose two spans are the zh name and the zh base:

    <a class="UniqueItem" ... href="/tw/Andvarius"><span class="uniqueName">貪慾之記</span>
    <span class="uniqueTypeLine">金光戒指</span></a>

PACK_DIR is an appraiser data pack (its uniques.json). The slug (URL-decoded, `_` as a space) is matched to a pack
unique name after normalising both (lower case, letters and digits only: slugs drop apostrophes and commas), and the
pack's spelling is stored as `en_name`. A slug no pack unique matches is kept with its own spelling and reported; at
run time such an entry is harmless (the app uses a name hit only when the pack holds that unique). Two entries with
the same (zh_name, zh_base) and different English names are both dropped and reported.

--intl-items: the international realm's cached `data/items` list (the appraiser cache's data/intl/items.json, or the
site's answer), for a second coverage count in the report only.
"""
import html
import json
import re
import sys
from urllib.parse import unquote

SOURCE = "https://poe2db.tw/tw/Unique_item"
FETCHED = "2026-12-13"
LICENCE = "CC BY-NC-SA 3.0"
LINK = re.compile(r'<a class="UniqueItem"[^>]*href="/?(?:tw/)?([^"#?]+)">\s*<span class="uniqueName">([^<]*)</span>'
                  r'\s*<span class="uniqueTypeLine">([^<]*)</span>\s*</a>')


def norm(s):
    return re.sub(r"[^a-z0-9]", "", s.lower())


def slug_name(slug):
    return unquote(html.unescape(slug)).replace("_", " ").strip()


def pack_names(pack_dir):
    uniques = json.load(open(f"{pack_dir}/uniques.json", encoding="utf-8"))
    names = {}
    for u in uniques:
        k = norm(u["name"])
        if k in names and names[k] != u["name"]:
            raise SystemExit(f"pack names collide when normalised: {names[k]!r} / {u['name']!r}")
        names[k] = u["name"]
    return names


def intl_unique_names(path):
    d = json.load(open(path, encoding="utf-8"))
    d = d.get("response", d)
    return {e["name"] for g in d["result"] for e in g["entries"] if e.get("flags", {}).get("unique") and e.get("name")}


def extract(page, pack_dir):
    names = pack_names(pack_dir)
    links = LINK.findall(open(page, encoding="utf-8").read())
    seen, by_pair = set(), {}
    for slug, zh, base in links:
        zh, base = html.unescape(zh).strip(), html.unescape(base).strip()
        en_slug = slug_name(slug)
        en = names.get(norm(en_slug), en_slug)
        if (zh, base, en) in seen:
            continue
        seen.add((zh, base, en))
        by_pair.setdefault((zh, base), []).append(en)
    entries, dropped = [], []
    for (zh, base), ens in by_pair.items():
        if len(set(ens)) > 1:
            dropped.append((zh, base, sorted(set(ens))))
            continue
        entries.append({"zh_name": zh, "zh_base": base, "en_name": ens[0]})
    entries.sort(key=lambda e: (e["en_name"], e["zh_name"], e["zh_base"]))
    in_pack = set(names.values())
    report = {
        "links": len(links),
        "entries": len(entries),
        "dropped": sorted(dropped),
        "not_in_pack": sorted({e["en_name"] for e in entries if e["en_name"] not in in_pack}),
        "pack_uniques": len(in_pack),
        "pack_covered": len(in_pack & {e["en_name"] for e in entries}),
        "pack_missing": sorted(in_pack - {e["en_name"] for e in entries}),
        "resolving_entries": sum(1 for e in entries if e["en_name"] in in_pack),
    }
    out = {"source": SOURCE, "fetched": FETCHED, "licence": LICENCE, "entries": entries}
    return out, report


def main(argv):
    intl = None
    if "--intl-items" in argv:
        i = argv.index("--intl-items")
        intl = argv[i + 1]
        argv = argv[:i] + argv[i + 2:]
    page, pack_dir, dest = argv
    out, r = extract(page, pack_dir)
    with open(dest, "w", encoding="utf-8", newline="\n") as f:
        json.dump(out, f, ensure_ascii=False, indent=1)
        f.write("\n")
    print(f"{r['links']} links, {r['entries']} entries written ({r['resolving_entries']} name a pack unique)")
    print(f"pack uniques covered: {r['pack_covered']} of {r['pack_uniques']}; missing {len(r['pack_missing'])}:",
          r["pack_missing"])
    print(f"entries not in the pack ({len(r['not_in_pack'])}):", r["not_in_pack"])
    print(f"dropped as ambiguous ({len(r['dropped'])}):", r["dropped"])
    if intl:
        names = intl_unique_names(intl)
        have = {norm(e["en_name"]) for e in out["entries"]}
        missing = sorted(n for n in names if norm(n) not in have)
        print(f"intl trade unique names covered: {len(names) - len(missing)} of {len(names)}; missing {len(missing)}:",
              missing)


if __name__ == "__main__":
    main(sys.argv[1:])
