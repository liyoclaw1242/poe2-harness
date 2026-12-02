#!/usr/bin/env python3
"""Round (s) RL: the release steps that are checks, kept out of the workflow file so they can be
run (and tested) on any machine. Standard library only. Run from anywhere; paths are resolved
from this file's location unless given.

  release.py tag-check --tag appraiser-v0.1.0          VR2: the tag names the workspace version
  release.py notes [--version 0.1.0]                    VR3: the CHANGELOG entry (release notes)
  release.py notices --target T --pob DIR --out FILE    RL4: THIRD-PARTY-NOTICES.txt
  release.py assemble --bin-dir D --data D --notices F --platform P --exe-suffix S --out-dir O
  release.py check --zip Z --pob-commit SHA [--exe-suffix .exe]   RL3, RL4, RL6
  release.py sums --dir O                               RL5: SHA256SUMS.txt beside the zips
"""

import argparse
import hashlib
import json
import os
import re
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
DOCS = ["README.txt", "CHANGELOG.md", "LICENSE", "PRIVACY.md", "THIRD-PARTY-NOTICES.txt"]
# RL4/RL6: build-machine paths that must not be in anything shipped
FORBIDDEN = ["D:\\a\\", "C:\\Users\\", "/Users/", "/home/"]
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


def expected_entries(version, platform, exe_suffix):
    root = f"appraiser-{version}-{platform}/"
    names = [root + e + exe_suffix for e in EXES]
    names += [root + d for d in DOCS]
    names += [root + "data/" + f for f in PACK_FILES]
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


def shipped_packages(target):
    out = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked", "--offline", "--filter-platform", target],
        cwd=WORKSPACE,
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
    ).stdout
    meta = json.loads(out)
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


def spdx_ids(expr):
    return sorted(set(re.findall(r"[A-Za-z0-9.\-+]+", (expr or "").replace("WITH", " ").replace("OR", " ").replace("AND", " "))) - {"LLVM-exception"})


def cmd_notices(a):
    pob = Path(a.pob)
    pob_license = next((p for p in sorted(pob.iterdir()) if p.name.lower().startswith("license")), None)
    if pob_license is None:
        fail(f"no LICENSE file in {pob}")
    pkgs = shipped_packages(a.target)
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
        "appraiser ships data generated from Path of Building Community (PoE2) and is built",
        "with the Rust crates listed below. Their licences follow.",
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
        extra = sorted(set(names) - set(want))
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
        for n in names:
            # RL4/RL6: both exes and every text file; the pack is data generated here, checked too
            hits = forbidden_hits(z.read(n))
            if hits:
                errors.append(f"{n}: build-machine path {', '.join(hits)}")
    if errors:
        for e in errors:
            print("FAIL " + e, file=sys.stderr)
        sys.exit(1)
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
    s = sub.add_parser("sums")
    s.add_argument("--dir", required=True)
    s.set_defaults(f=cmd_sums)
    a = p.parse_args()
    a.f(a)


if __name__ == "__main__":
    main()
