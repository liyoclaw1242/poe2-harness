"""Appraiser engine, phase 1: the engine payload (`release.py payload`) and the notices (gates EN4, EN9 and edit 3 in
docs/research/2026-12-03-appraiser-engine.md). Reads vendor/PathOfBuilding-PoE2 at the pin; no network.
"""
import io
import subprocess
import sys
import zipfile
from collections import Counter
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
RELEASE = ROOT / "appraiser" / "release" / "release.py"
POB = ROOT / "vendor" / "PathOfBuilding-PoE2"
PIN = "76a451c47424c483ed5efb1e90d8ce1db524119a"

# files per folder at the pin (src/ by its first sub-folder; files directly in src/ as "src")
COUNTS = {"manifest.xml": 1, "harness": 2, "runtime/lua": 3, "runtime/lua/sha1": 6, "src": 8, "src/Classes": 79,
          "src/Data": 1147, "src/Modules": 30, "src/TreeData": 7}


def release(*args, cwd=None):
    return subprocess.run([sys.executable, "-I", str(RELEASE), *args], capture_output=True, text=True, cwd=cwd)


@pytest.fixture(scope="module")
def payload(tmp_path_factory):
    head = subprocess.run(["git", "-C", str(POB), "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
    assert head == PIN, f"vendor/PathOfBuilding-PoE2 is at {head}, not the pin (the counts below are the pin's)"
    out = tmp_path_factory.mktemp("payload") / "engine"
    r = release("payload", "--pob", str(POB), "--harness", str(ROOT / "harness"), "--out", str(out))
    assert r.returncode == 0, r.stderr
    return out


def files(d: Path) -> list[str]:
    return sorted(p.relative_to(d).as_posix() for p in d.rglob("*") if p.is_file())


def folder(rel: str) -> str:
    parts = rel.split("/")
    if parts[0] == "src":
        return "src" if len(parts) == 2 else "src/" + parts[1]
    if parts[0] == "runtime":
        return "/".join(parts[:-1])
    return parts[0] if len(parts) > 1 else rel


def test_payload_file_list(payload):
    names = files(payload)
    assert Counter(folder(n) for n in names) == COUNTS
    assert not [n for n in names if n.endswith("base64.lua")], "the LGPL base64.lua is never shipped"
    assert not [n for n in names if n.endswith((".png", ".jpg", ".dds", ".zst", ".dds.zst"))], "no tree art"
    assert not [n for n in names if n.startswith("src/Export/")]
    assert not [n for n in names if n.endswith("/tree.json")]
    assert sorted(n for n in names if n.startswith("runtime/")) == [
        "runtime/lua/dkjson.lua", "runtime/lua/sha1/bit32_ops.lua", "runtime/lua/sha1/bit_ops.lua",
        "runtime/lua/sha1/common.lua", "runtime/lua/sha1/init.lua", "runtime/lua/sha1/lua53_ops.lua",
        "runtime/lua/sha1/pure_lua_ops.lua", "runtime/lua/sha2.lua", "runtime/lua/xml.lua"]
    assert {n for n in names if n.startswith("harness/")} == {"harness/pob_headless.lua", "harness/rpc.lua"}
    # every old tree is kept (PassiveTree.lua reads tree.lua)
    assert [n for n in names if n.startswith("src/TreeData/")] == [
        f"src/TreeData/{v}/tree.lua" for v in ("0_1", "0_2", "0_3", "0_4", "0_5", "1_0")] + ["src/TreeData/legion/tree-legion.lua"]
    assert all(n.endswith((".lua", ".txt", ".json")) for n in names if n.startswith("src/"))
    # the payload's harness files are the repository's
    for n in ("pob_headless.lua", "rpc.lua"):
        assert (payload / "harness" / n).read_bytes() == (ROOT / "harness" / "lua" / n).read_bytes()
    # nothing private: no build-machine path in any payload file
    for n in names:
        data = (payload / n).read_bytes()
        for s in (b"/Users/", b"/home/", b"C:\\Users\\"):
            assert s not in data, f"{n} contains {s!r}"


def test_payload_sizes_and_zipped_size(payload):
    names = files(payload)
    unpacked = sum((payload / n).stat().st_size for n in names)
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for n in names:
            z.writestr("engine/" + n, (payload / n).read_bytes())
    zipped = len(buf.getvalue())
    print(f"engine payload: {len(names)} files, {unpacked / 1e6:.1f} MB unpacked, {zipped / 1e6:.2f} MB zipped")
    assert zipped <= 10 * 1000 * 1000, "payload <= 10 MB zipped"


def test_payload_refuses_to_overwrite_another_folder(tmp_path):
    (tmp_path / "keep.txt").write_text("x")
    r = release("payload", "--pob", str(POB), "--harness", str(ROOT / "harness"), "--out", str(tmp_path))
    assert r.returncode != 0 and (tmp_path / "keep.txt").exists()


def test_notices_carry_the_engine_texts(tmp_path):
    out = tmp_path / "NOTICES.txt"
    r = release("notices", "--target", "x86_64-pc-windows-msvc", "--pob", str(POB), "--out", str(out),
                cwd=ROOT / "appraiser")
    assert r.returncode == 0, r.stderr
    text = out.read_text(encoding="utf-8")
    engine = text[text.index("4. Appraiser engine"):]
    rt = POB / "runtime" / "lua"
    luautf8 = (ROOT / "vendor" / "native" / "luautf8" / "LICENSE").read_text(encoding="utf-8").strip()
    for needle in ["LuaJIT -- a Just-In-Time Compiler for Lua", "Mike Pall",
                   luautf8, "Copyright (C) 2010-2013 David Heiko Kolf",
                   "Copyright (c) 2018 Peter Melnichenko", "AUTHOR:  Egor Skriptunoff",
                   "LICENSE: MIT (the same license as Lua itself)", "xml.lua"]:
        assert needle in engine, needle
    # the texts are the files' own, not retyped
    assert "Copyright (C) 2010-2013 David Heiko Kolf" in (rt / "dkjson.lua").read_text(encoding="utf-8")
    # flate2 and mlua through the crate list
    for crate in ("flate2 ", "mlua ", "mlua-sys "):
        assert any(l.startswith(crate) for l in text.splitlines()), crate
