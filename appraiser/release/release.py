#!/usr/bin/env python3
"""Round (s) RL: the release steps that are checks, kept out of the workflow file so they can be
run (and tested) on any machine. Standard library only. Run from anywhere; paths are resolved
from this file's location unless given.

  release.py tag-check --tag appraiser-v0.1.0          VR2: the tag names the workspace version
  release.py notes [--version 0.1.0]                    VR3: the CHANGELOG entry (release notes)
  release.py notices --target T --pob DIR --out FILE    RL4: THIRD-PARTY-NOTICES.txt
  release.py assemble --bin-dir D --data D --engine D --notices F --platform P --exe-suffix S --out-dir O
  release.py check --zip Z --pob-commit SHA [--exe-suffix .exe]   RL3, RL4, RL6
  release.py payload --pob DIR --harness DIR --out DIR  engine payload (appraiser engine phase 1)
  release.py sums --dir O                               RL5: SHA256SUMS.txt beside the zips
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
WORKSPACE = HERE.parent
REPO = WORKSPACE.parent
TAG_PREFIX = "appraiser-v"
EXES = ["appraiser-tray", "appraiser"]
PACK_FILES = ["bases.json", "meta.json", "mods.json", "stats.json", "uniques.json"]
# 0.4.1 R11: the zh -> English unique name table (poe2db, CC BY-NC-SA 3.0), read at run time from
# the zip's data/ folder; it ships from the repository's appraiser/data/ with its NOTICE in
# THIRD-PARTY-NOTICES.txt
ZH_NAMES = "unique_names_zh_tw.json"
ZH_NAMES_SRC = WORKSPACE / "data" / ZH_NAMES
ZH_NAMES_NOTICE = WORKSPACE / "data" / "NOTICE"
DOCS = ["README.txt", "CHANGELOG.md", "LICENSE", "PRIVACY.md", "THIRD-PARTY-NOTICES.txt"]
# RL4/RL6: build-machine paths that must not be in anything shipped
FORBIDDEN = ["D:\\a\\", "C:\\Users\\", "/Users/", "/home/"]
# appraiser engine phase 1 (docs/research/2026-12-03-appraiser-engine.md): the PoB payload at engine/
ENGINE_DIR = "engine/"
# runtime/lua is an allow-list (edit 3): no base64.lua (LGPL; replaced by the engine's MIT module),
# no socket.lua, no lua-profiler.lua
ENGINE_RUNTIME = ("dkjson.lua", "sha1/", "sha2.lua", "xml.lua")
ENGINE_SRC_EXT = (".lua", ".txt", ".json")
ENGINE_HARNESS = ("pob_headless.lua", "rpc.lua")
# a payload is not complete without these
ENGINE_REQUIRED = ["manifest.xml", "harness/pob_headless.lua", "harness/rpc.lua", "src/HeadlessWrapper.lua",
                   "src/Launch.lua", "src/Modules/Common.lua", "runtime/lua/dkjson.lua", "runtime/lua/xml.lua"]
LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|notice|unlicense)([-._].*)?$", re.I)


def fail(msg):
    print(f"release.py: {msg}", file=sys.stderr)
    sys.exit(1)


def workspace_version():
    text = (WORKSPACE / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r'^\[workspace\.package\][^\[]*?^version\s*=\s*"([^"]+)"', text, re.M | re.S)
    if not m:
        fail("no [workspace.package] version in Cargo.toml")
    return m.group(1)


def schema_version():
    text = (WORKSPACE / "crates/appraiser-core/src/pack.rs").read_text(encoding="utf-8")
    m = re.search(r"pub const SCHEMA_VERSION: u32 = (\d+);", text)
    if not m:
        fail("no SCHEMA_VERSION in appraiser-core/src/pack.rs")
    return int(m.group(1))


def engine_rule(rel):
    """None when `rel` (a path inside the payload, `/`-separated) may ship, else the reason it may not."""
    parts = rel.split("/")
    if not rel or rel.startswith("/") or "\\" in rel or ".." in parts or "" in parts:
        return "unsafe path"
    if rel == "manifest.xml":
        return None
    top = parts[0]
    if top == "harness":
        return None if len(parts) == 2 and parts[1] in ENGINE_HARNESS else "not a harness file"
    if top == "runtime":
        if parts[1:2] != ["lua"] or len(parts) < 3:
            return "outside runtime/lua"
        sub = "/".join(parts[2:])
        if not any(sub == a or (a.endswith("/") and sub.startswith(a) and sub.endswith(".lua")) for a in ENGINE_RUNTIME):
            return "runtime/lua file not in the allow-list"
        return None
    if top == "src":
        if len(parts) > 1 and parts[1] == "Export":
            return "src/Export"
        if not rel.endswith(ENGINE_SRC_EXT):
            return "not .lua/.txt/.json (tree art and other assets are left out)"
        # PassiveTree.lua reads tree.lua; the JSON copy is not needed
        if len(parts) == 4 and parts[1] == "TreeData" and parts[3] == "tree.json":
            return "TreeData tree.json"
        return None
    return "outside src/, runtime/lua/, harness/ and manifest.xml"


def payload_files(pob, harness):
    """(source, payload path) for every payload file, sorted by payload path."""
    pob, harness = Path(pob), Path(harness)
    out = [(pob / "manifest.xml", "manifest.xml")]
    for name in ENGINE_HARNESS:
        out.append((harness / "lua" / name, "harness/" + name))
    for root, rel_root in ((pob / "src", "src"), (pob / "runtime" / "lua", "runtime/lua")):
        for p in sorted(root.rglob("*")):
            if p.is_file():
                rel = rel_root + "/" + p.relative_to(root).as_posix()
                if engine_rule(rel) is None:
                    out.append((p, rel))
    return sorted(out, key=lambda t: t[1])


def cmd_payload(a):
    out = Path(a.out)
    files = payload_files(a.pob, a.harness)
    for src, _ in files:
        if not src.is_file():
            fail(f"missing {src}")
    missing = [r for r in ENGINE_REQUIRED if r not in {rel for _, rel in files}]
    if missing:
        fail("payload incomplete: " + ", ".join(missing))
    if out.exists():
        if not (out / "manifest.xml").is_file():
            fail(f"{out} exists and is not a payload; not overwriting")
        shutil.rmtree(out)
    size = 0
    for src, rel in files:
        dst = out / rel
        dst.parent.mkdir(parents=True, exist_ok=True)
        data = src.read_bytes()
        dst.write_bytes(data)
        size += len(data)
    print(f"{out}: {len(files)} files, {size} bytes unpacked")


def expected_entries(version, platform, exe_suffix):
    root = f"appraiser-{version}-{platform}/"
    names = [root + e + exe_suffix for e in EXES]
    names += [root + d for d in DOCS]
    names += [root + "data/" + f for f in PACK_FILES]
    names.append(root + "data/" + ZH_NAMES)
    return root, sorted(names)


# ---------------------------------------------------------------- VR2, VR3


def cmd_tag_check(a):
    want = TAG_PREFIX + workspace_version()
    tag = a.tag.removeprefix("refs/tags/")
    if tag != want:
        fail(f"tag {tag} does not match Cargo.toml (expected {want})")
    print(f"tag {tag} matches Cargo.toml")


def changelog_entry(version):
    text = (WORKSPACE / "CHANGELOG.md").read_text(encoding="utf-8")
    m = re.search(rf"^## {re.escape(version)}\s*$(.*?)(?=^## |\Z)", text, re.M | re.S)
    if not m or not m.group(1).strip():
        fail(f"CHANGELOG.md has no entry for {version}")
    return m.group(1).strip() + "\n"


def cmd_notes(a):
    sys.stdout.write(changelog_entry(a.version or workspace_version()))


# ---------------------------------------------------------------- RL4 notices


def cargo_metadata(target):
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--offline", "--filter-platform", target],
        cwd=WORKSPACE,
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
    ).stdout
    return json.loads(out)


def shipped_packages(meta):
    pkgs = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    members = set(meta["workspace_members"])
    roots = [i for i in members if pkgs[i]["name"] in ("appraiser-app", "appraiser-cli")]
    if len(roots) != 2:
        fail("appraiser-app and appraiser-cli not found in cargo metadata")
    seen, stack = set(), list(roots)
    while stack:
        i = stack.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in nodes[i]["deps"]:
            # normal dependencies only: build scripts and dev-dependencies are not shipped
            if any(k.get("kind") is None for k in d["dep_kinds"]):
                stack.append(d["pkg"])
    return sorted((pkgs[i] for i in seen if i not in members), key=lambda p: (p["name"], p["version"]))


def license_texts(pkg):
    d = Path(pkg["manifest_path"]).parent
    files = []
    if pkg.get("license_file"):
        files.append(d / pkg["license_file"])
    if d.is_dir():
        files += sorted(p for p in d.iterdir() if p.is_file() and LICENSE_FILE.match(p.name))
    out, seen = [], set()
    for f in files:
        if f.resolve() in seen or not f.is_file():
            continue
        seen.add(f.resolve())
        out.append(f.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip() + "\n")
    return out


# a phrase every copy of the licence text contains
LICENSE_MARKERS = {
    "MIT": "Permission is hereby granted, free of charge",
    "MIT-0": "Permission is hereby granted, free of charge",
    "Apache-2.0": "Apache License",
    "BSD-2-Clause": "Redistribution and use in source and binary forms",
    "BSD-3-Clause": "Redistribution and use in source and binary forms",
    "ISC": "Permission to use, copy, modify, and",
    "0BSD": "Permission to use, copy, modify, and",
    "Zlib": "This software is provided 'as-is'",
    "MPL-2.0": "Mozilla Public License",
    "BSL-1.0": "Boost Software License",
    "Unlicense": "This is free and unencumbered software",
    "CC0-1.0": "CC0",
    "Unicode-3.0": "UNICODE",
    "Unicode-DFS-2016": "UNICODE",
}


def lua_block(path, start, end):
    """The lines of `path` from the first containing `start` up to (not including) the next containing `end`."""
    lines = Path(path).read_text(encoding="utf-8").replace("\r\n", "\n").split("\n")
    i = next(n for n, l in enumerate(lines) if start in l)
    j = next(n for n in range(i + 1, len(lines)) if end in lines[n])
    return "\n".join(lines[i:j]).strip()


def engine_notices(pob, meta):
    """Appraiser engine (phase 1): LuaJIT (linked into appraiser-tray; vendored by the luajit-src crate, a
    build dependency the crate list above does not reach), lua-utf8 (compiled in), and the MIT Lua files of
    PoB's runtime that ship in engine/runtime/lua. Returns (title, text) pairs."""
    pob = Path(pob)
    srcs = sorted((p for p in meta["packages"] if p["name"] == "luajit-src"), key=lambda p: p["version"])
    if not srcs:
        fail("luajit-src not in cargo metadata")
    luajit = Path(srcs[-1]["manifest_path"]).parent / "luajit2" / "COPYRIGHT"
    luautf8 = REPO / "vendor" / "native" / "luautf8" / "LICENSE"
    rt = pob / "runtime" / "lua"
    for f in (luajit, luautf8, rt / "dkjson.lua", rt / "sha1" / "init.lua", rt / "sha2.lua"):
        if not f.is_file():
            fail(f"missing {f}")
    return [
        (f"LuaJIT (luajit-src {srcs[-1]['version']}), MIT licence", luajit.read_text(encoding="utf-8").replace("\r\n", "\n").strip()),
        ("lua-utf8 (starwing/luautf8, lutf8lib.c), MIT licence", luautf8.read_text(encoding="utf-8").replace("\r\n", "\n").strip()),
        ("dkjson.lua (engine/runtime/lua), MIT licence", lua_block(rt / "dkjson.lua", "David Kolf's JSON module", "--]==]")),
        ("sha1 (engine/runtime/lua/sha1), MIT licence", lua_block(rt / "sha1" / "init.lua", "MIT LICENSE", "]]")),
        ("sha2.lua (engine/runtime/lua), MIT licence", lua_block(rt / "sha2.lua", "-- sha2.lua", "-- DESCRIPTION:")
         + "\n(the MIT licence text is the one above)"),
        ("xml.lua and the Lua sources in engine/src", "Part of Path of Building Community (PoE2), under its MIT licence (section 1)."),
    ]


def spdx_ids(expr):
    return sorted(set(re.findall(r"[A-Za-z0-9.\-+]+", (expr or "").replace("WITH", " ").replace("OR", " ").replace("AND", " "))) - {"LLVM-exception"})


def cmd_notices(a):
    pob = Path(a.pob)
    pob_license = next((p for p in sorted(pob.iterdir()) if p.name.lower().startswith("license")), None)
    if pob_license is None:
        fail(f"no LICENSE file in {pob}")
    meta = cargo_metadata(a.target)
    pkgs = shipped_packages(meta)
    # distinct license texts, each with the crates that ship it
    texts = {}
    without = []
    for p in pkgs:
        ts = license_texts(p)
        if not ts:
            without.append(p)
        for t in ts:
            texts.setdefault(t, []).append(f"{p['name']} {p['version']}")
    # a crate that ships no file is covered by a text of its licence taken from another crate
    # a text covers an identifier only when it is recognisably that licence's text; an identifier
    # with no recogniser is covered by a crate whose expression names it alone
    covered = {}
    for t, users in texts.items():
        for p in pkgs:
            if f"{p['name']} {p['version']}" in users:
                ids = spdx_ids(p.get("license"))
                for i in ids:
                    probe = LICENSE_MARKERS.get(i)
                    if (probe and probe.lower() in t.lower()) or (probe is None and len(ids) == 1):
                        covered.setdefault(i, t)
    lines = [
        "THIRD-PARTY NOTICES",
        "===================",
        "",
        "appraiser ships data generated from Path of Building Community (PoE2), a table of",
        "Traditional Chinese unique item names from poe2db.tw (section 5), and is built with the",
        "Rust crates listed below. Their licences follow.",
        "",
        "1. Path of Building Community (PathOfBuilding-PoE2), MIT licence",
        "-----------------------------------------------------------------",
        "",
        pob_license.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip(),
        "",
        "2. Rust crates (name, version, licence)",
        "---------------------------------------",
        "",
    ]
    for p in pkgs:
        lines.append(f"{p['name']} {p['version']}: {p.get('license') or 'see licence file'}")
    lines += ["", "3. Licence texts", "----------------", ""]
    for t, users in sorted(texts.items(), key=lambda kv: kv[1][0]):
        lines.append("Used by: " + ", ".join(users))
        lines.append("")
        lines.append(t.rstrip())
        lines.append("")
        lines.append("-" * 72)
        lines.append("")
    missing = []
    for p in without:
        ids = spdx_ids(p.get("license"))
        got = [i for i in ids if i in covered]
        if not got:
            missing.append(f"{p['name']} {p['version']} ({p.get('license')})")
        else:
            lines.append(f"{p['name']} {p['version']} ships no licence file; its licence {p.get('license')} is the text above for: {', '.join(got)}")
    if missing:
        fail("no licence text for: " + "; ".join(missing))
    lines += ["", "4. Appraiser engine (Path of Building run inside appraiser-tray, engine/ folder)",
              "-------------------------------------------------------------------------------", ""]
    for title, text in engine_notices(a.pob, meta):
        lines += [title, "", text, "", "-" * 72, ""]
    lines += ["5. Data source: poe2db.tw (data/" + ZH_NAMES + ")",
              "-" * 51, "",
              ZH_NAMES_NOTICE.read_text(encoding="utf-8").replace("\r\n", "\n").strip(), ""]
    # every crate's licence has a full text: all identifiers of an AND expression, at least one
    # alternative of an OR expression (the one the crate is used under)
    ids = sorted({i for p in pkgs for i in spdx_ids(p.get("license"))})
    absent = []
    for p in pkgs:
        expr = p.get("license") or ""
        pids = spdx_ids(expr)
        need_all = " AND " in expr and " OR " not in expr
        ok = all(i in covered for i in pids) if need_all else any(i in covered for i in pids)
        if pids and not ok:
            absent.append(f"{p['name']} {p['version']} ({expr})")
    if absent:
        fail("no full licence text for: " + "; ".join(absent))
    Path(a.out).write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(pkgs)} crates, {len(texts)} distinct licence texts, identifiers: {', '.join(ids)}")


# ---------------------------------------------------------------- RL4 assemble


def cmd_assemble(a):
    version = workspace_version()
    root, _ = expected_entries(version, a.platform, a.exe_suffix)
    out = Path(a.out_dir)
    out.mkdir(parents=True, exist_ok=True)
    zpath = out / f"appraiser-{version}-{a.platform}.zip"
    sources = []
    for e in EXES:
        sources.append((Path(a.bin_dir) / (e + a.exe_suffix), root + e + a.exe_suffix))
    docs = {
        "README.txt": HERE / "README.txt",
        "CHANGELOG.md": WORKSPACE / "CHANGELOG.md",
        "LICENSE": REPO / "LICENSE",
        "PRIVACY.md": WORKSPACE / "PRIVACY.md",
        "THIRD-PARTY-NOTICES.txt": Path(a.notices),
    }
    for name in DOCS:
        sources.append((docs[name], root + name))
    for f in PACK_FILES:
        sources.append((Path(a.data) / f, root + "data/" + f))
    sources.append((ZH_NAMES_SRC, root + "data/" + ZH_NAMES))
    engine = Path(a.engine)
    for p in sorted(engine.rglob("*")):
        if p.is_file():
            rel = p.relative_to(engine).as_posix()
            why = engine_rule(rel)
            if why:
                fail(f"engine payload: {rel}: {why}")
            sources.append((p, root + ENGINE_DIR + rel))
    for src, _ in sources:
        if not src.is_file():
            fail(f"missing {src}")
    if zpath.exists():
        zpath.unlink()
    with zipfile.ZipFile(zpath, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for src, name in sources:
            info = zipfile.ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            z.writestr(info, src.read_bytes())
    print(zpath)


# ---------------------------------------------------------------- RL3, RL4, RL6 check


def forbidden_hits(data):
    hits = []
    for s in FORBIDDEN:
        for enc in ("utf-8", "utf-16-le"):
            needle = s.encode(enc)
            # case-insensitive for the Windows forms
            hay = data.lower() if s[1:3] == ":\\" else data
            if (needle.lower() if s[1:3] == ":\\" else needle) in hay:
                hits.append(f"{s!r} ({enc})")
    return hits


def cmd_check(a):
    zpath = Path(a.zip)
    m = re.fullmatch(r"appraiser-(\d+\.\d+\.\d+)-([a-z0-9-]+)\.zip", zpath.name)
    if not m:
        fail(f"unexpected zip name {zpath.name}")
    version, platform = m.group(1), m.group(2)
    if version != workspace_version():
        fail(f"zip version {version} is not Cargo.toml's {workspace_version()}")
    root, want = expected_entries(version, platform, a.exe_suffix)
    errors = []
    with zipfile.ZipFile(zpath) as z:
        names = sorted(z.namelist())
        print(f"{zpath.name}:")
        for i in z.infolist():
            print(f"  {i.file_size:>10}  {i.filename}")
        engine = [n for n in names if n.startswith(root + ENGINE_DIR)]
        for n in engine:
            why = engine_rule(n[len(root + ENGINE_DIR):])
            if why:
                errors.append(f"engine entry {n}: {why}")
        absent_engine = [r for r in ENGINE_REQUIRED if root + ENGINE_DIR + r not in engine]
        if absent_engine:
            errors.append("missing engine entries: " + ", ".join(absent_engine))
        extra = sorted(set(names) - set(want) - set(engine))
        absent = sorted(set(want) - set(names))
        if extra:
            errors.append("unexpected entries: " + ", ".join(extra))
        if absent:
            errors.append("missing entries: " + ", ".join(absent))
        if len(names) != len(set(names)):
            errors.append("duplicate entries")
        for n in names:
            if n.startswith("/") or ".." in n.split("/") or "\\" in n:
                errors.append(f"unsafe entry name {n}")
        if root + "data/meta.json" in names:
            meta = json.loads(z.read(root + "data/meta.json"))
            if meta.get("pob_commit") != a.pob_commit:
                errors.append(f"meta.json pob_commit {meta.get('pob_commit')} is not the pin {a.pob_commit}")
            if meta.get("schema_version") != schema_version():
                errors.append(f"meta.json schema_version {meta.get('schema_version')} is not SCHEMA_VERSION {schema_version()}")
        if root + "data/" + ZH_NAMES in names:
            t = json.loads(z.read(root + "data/" + ZH_NAMES))
            if not (t.get("source") and t.get("licence") and t.get("entries")):
                errors.append(f"data/{ZH_NAMES}: no source, licence or entries")
        for n in names:
            # RL4/RL6: both exes and every text file; the pack is data generated here, checked too
            hits = forbidden_hits(z.read(n))
            if hits:
                errors.append(f"{n}: build-machine path {', '.join(hits)}")
    if errors:
        for e in errors:
            print("FAIL " + e, file=sys.stderr)
        sys.exit(1)
    print(f"engine: {len(engine)} entries")
    print(f"ok: {len(names)} entries, meta pinned to {a.pob_commit[:12]}, schema {schema_version()}, no build-machine paths")


# ---------------------------------------------------------------- RL5


def cmd_sums(a):
    d = Path(a.dir)
    zips = sorted(d.glob("appraiser-*.zip"))
    if not zips:
        fail(f"no zip in {d}")
    lines = [f"{hashlib.sha256(z.read_bytes()).hexdigest()}  {z.name}" for z in zips]
    (d / "SHA256SUMS.txt").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    print("\n".join(lines))


def main():
    # the notes are Traditional Chinese; a Windows pipe would otherwise use the ANSI code page
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    sys.stderr.reconfigure(encoding="utf-8")
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    s = sub.add_parser("tag-check")
    s.add_argument("--tag", required=True)
    s.set_defaults(f=cmd_tag_check)
    s = sub.add_parser("notes")
    s.add_argument("--version")
    s.set_defaults(f=cmd_notes)
    s = sub.add_parser("notices")
    s.add_argument("--target", required=True)
    s.add_argument("--pob", required=True)
    s.add_argument("--out", required=True)
    s.set_defaults(f=cmd_notices)
    s = sub.add_parser("assemble")
    s.add_argument("--bin-dir", required=True)
    s.add_argument("--data", required=True)
    s.add_argument("--engine", required=True, help="the payload folder from `payload`")
    s.add_argument("--notices", required=True)
    s.add_argument("--platform", required=True)
    s.add_argument("--exe-suffix", default="")
    s.add_argument("--out-dir", required=True)
    s.set_defaults(f=cmd_assemble)
    s = sub.add_parser("check")
    s.add_argument("--zip", required=True)
    s.add_argument("--pob-commit", required=True)
    s.add_argument("--exe-suffix", default="")
    s.set_defaults(f=cmd_check)
    s = sub.add_parser("payload")
    s.add_argument("--pob", required=True, help="PathOfBuilding-PoE2 at the pin")
    s.add_argument("--harness", required=True, help="the repository's harness/ folder")
    s.add_argument("--out", required=True)
    s.set_defaults(f=cmd_payload)
    s = sub.add_parser("sums")
    s.add_argument("--dir", required=True)
    s.set_defaults(f=cmd_sums)
    a = p.parse_args()
    a.f(a)


if __name__ == "__main__":
    main()
