"""Skill and passive-tree icons for `checkup --html`, decoded at run time from the local PoB copy.

No art is stored in this repo. The sheets are PoB's zstd-compressed DDS texture arrays (DX10 header, one icon per
array layer, each layer followed by its mip chain; PoB's `applyDDSCoords` treats a bare number in `ddsCoords` as the
1-based layer). Only BC1 and RGBA8 sheets are read; the BC7 frame sheets are not needed.

Lookups (no engine call):
  - skill name -> gem in Data/Gems.lua (`name`) -> its `grantedEffectId` -> that skill's `icon` in Data/Skills/*.lua,
    as Classes/GemTooltip.lua does (gemData.grantedEffect.icon); a name no gem has (an item-granted skill such as a
    wand's Chaos Bolt) falls back to the skill entries of that name, one with a gem colour first; then the icon's
    layer in SkillAssets.lua's ddsCoords, as Classes/Tooltip.lua does;
  - passive node id -> `icon` in the build's tree (TreeData/<version>/tree.json -> layer in the tree's ddsCoords; a
    tree with no tree.json, 1.0 on, is read from its tree.lua through luajit (harness/tools/tree_dump.lua) and its
    icon is a rectangle of the one `skills.webp` sheet (spriteCoords): the sheet is embedded once as it is, no image
    decoding, and each icon is cropped with CSS; a node with no coordinate, the masteries, has no icon).
Support gems have no icon in PoB; `gem_color` gives their colour (1 str, 2 dex, 3 int) for a coloured pill.

zstd: `compression.zstd` (Python 3.14+), else `backports.zstd` or `zstandard`, else a `zstd` binary on PATH. Without
any of them, or when a sheet is missing or its layout check fails, `Icons.error` says why and every lookup returns None
(the page uses placeholders).
"""
from __future__ import annotations

import base64
import json
import re
import shutil
import struct
import subprocess
import zlib
from pathlib import Path

HEADER = 148            # 'DDS ' + 124-byte header + 20-byte DX10 header
DXGI_RGBA8, DXGI_BC1 = 28, 71
MIN_ICON = 48           # the smallest mip at least this wide is embedded (a 128px passive icon -> its 64px mip)
SKILL_FILES = ("act_str", "act_dex", "act_int", "other", "minion", "sup_str", "sup_dex", "sup_int")
SKILL_SHEET = "gem-icons_64_64_BC1.dds.zst"
TREE_SHEETS = ("skills_128_128_BC1.dds.zst", "skills_64_64_BC1.dds.zst")


class IconError(RuntimeError):
    pass


# --- zstd ---------------------------------------------------------------------------------------------------------

def zstd_decompress(data: bytes) -> bytes:
    try:
        from compression import zstd                # Python 3.14+
        return zstd.decompress(data)
    except ImportError:
        pass
    try:
        from backports import zstd                  # pip install backports.zstd (the `icons` extra)
        return zstd.decompress(data)
    except ImportError:
        pass
    try:
        import zstandard
        return zstandard.ZstdDecompressor().decompressobj().decompress(data)
    except ImportError:
        pass
    exe = shutil.which("zstd")
    if exe:
        out = subprocess.run([exe, "-dc"], input=data, capture_output=True)
        if out.returncode == 0:
            return out.stdout
        raise IconError("zstd binary failed")
    raise IconError("no zstd decoder (Python 3.14, backports.zstd, zstandard or a zstd binary)")


# --- BC1 and PNG --------------------------------------------------------------------------------------------------

def _565(c):
    r, g, b = (c >> 11) & 31, (c >> 5) & 63, c & 31
    return (r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2)


def bc1_decode(raw: bytes, w: int, h: int) -> bytes:
    """BC1 blocks -> RGBA8 rows. c0 > c1: four opaque colours; else three colours and transparent black."""
    out = bytearray(w * h * 4)
    bw, bh = (w + 3) // 4, (h + 3) // 4
    for by in range(bh):
        for bx in range(bw):
            c0, c1, bits = struct.unpack_from("<HHI", raw, (by * bw + bx) * 8)
            p0, p1 = _565(c0), _565(c1)
            if c0 > c1:
                pal = (p0 + (255,), p1 + (255,),
                       tuple((2 * a + b) // 3 for a, b in zip(p0, p1)) + (255,),
                       tuple((a + 2 * b) // 3 for a, b in zip(p0, p1)) + (255,))
            else:
                pal = (p0 + (255,), p1 + (255,), tuple((a + b) // 2 for a, b in zip(p0, p1)) + (255,), (0, 0, 0, 0))
            for i in range(16):
                x, y = bx * 4 + (i & 3), by * 4 + (i >> 2)
                if x < w and y < h:
                    o = (y * w + x) * 4
                    out[o:o + 4] = bytes(pal[(bits >> (2 * i)) & 3])
    return bytes(out)


def png(w: int, h: int, rgba: bytes) -> bytes:
    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))
    rows = b"".join(b"\0" + rgba[y * w * 4:(y + 1) * w * 4] for y in range(h))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">2I5B", w, h, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


def data_uri(png_bytes: bytes) -> str:
    return "data:image/png;base64," + base64.b64encode(png_bytes).decode()


# --- DDS texture arrays -------------------------------------------------------------------------------------------

class Sheet:
    """A decompressed DDS texture array (BC1 or RGBA8)."""

    def __init__(self, raw: bytes):
        if len(raw) < HEADER or raw[:4] != b"DDS " or raw[84:88] != b"DX10":
            raise IconError("not a DX10 DDS file")
        self.raw = raw
        self.h, self.w = struct.unpack_from("<2I", raw, 12)
        self.mips = max(1, struct.unpack_from("<I", raw, 28)[0])
        self.fmt = struct.unpack_from("<I", raw, 128)[0]
        self.layers = max(1, struct.unpack_from("<I", raw, 140)[0])
        if self.fmt not in (DXGI_BC1, DXGI_RGBA8):
            raise IconError(f"DXGI format {self.fmt} not decoded")
        self.sizes = [self._size(m) for m in range(self.mips)]
        if HEADER + self.layers * sum(self.sizes) != len(raw):
            raise IconError("layout check failed")

    def _dim(self, m):
        return max(1, self.w >> m), max(1, self.h >> m)

    def _size(self, m):
        w, h = self._dim(m)
        if self.fmt == DXGI_RGBA8:
            return w * h * 4
        return ((w + 3) // 4) * ((h + 3) // 4) * 8

    def rgba(self, layer: int, mip: int = 0):
        """(w, h, RGBA8 bytes) of a 1-based layer at one mip level."""
        if not 1 <= layer <= self.layers or not 0 <= mip < self.mips:
            raise IconError(f"layer {layer} mip {mip} out of range")
        off = HEADER + (layer - 1) * sum(self.sizes) + sum(self.sizes[:mip])
        w, h = self._dim(mip)
        raw = self.raw[off:off + self.sizes[mip]]
        return w, h, (bytes(raw) if self.fmt == DXGI_RGBA8 else bc1_decode(raw, w, h))

    def icon_mip(self) -> int:
        """The smallest mip at least MIN_ICON wide (mip 0 when the sheet is smaller)."""
        best = 0
        for m in range(self.mips):
            if self._dim(m)[0] >= MIN_ICON:
                best = m
        return best


# --- coordinate sources -------------------------------------------------------------------------------------------

def skill_assets(text: str) -> dict:
    """SkillAssets.lua ddsCoords -> {file: {icon key: layer}}; entries given as rectangles (BC7 backgrounds) skipped."""
    out, cur = {}, None
    for line in text.splitlines():
        m = re.match(r'\t\t\["(.+?)"\]=\{', line)
        if m:
            cur = out.setdefault(m.group(1), {})
            continue
        m = re.match(r'\t\t\t(?:\["(.+?)"\]|(\w+))=(\d+),?$', line)
        if m and cur is not None:
            cur[m.group(1) or m.group(2)] = int(m.group(3))
    return out


def gem_index(src: Path) -> dict:
    """Gem name -> [grantedEffectId] from Data/Gems.lua, in file order."""
    p = src / "Data" / "Gems.lua"
    out = {}
    if not p.exists():
        return out
    for block in re.split(r'\n\t\["', p.read_text(encoding="utf-8"))[1:]:
        head = block.split("\n\t}", 1)[0]
        name = re.search(r'\n\t\tname = "(.+?)"', head)
        gid = re.search(r'\n\t\tgrantedEffectId = "(.+?)"', head)
        if name and gid:
            out.setdefault(name.group(1), []).append(gid.group(1))
    return out


def skill_index(src: Path):
    """(skill name -> [(icon or None, colour or None, is support)], skill id -> the same tuple) from
    Data/Skills/*.lua, in file order."""
    out, by_id = {}, {}
    for f in SKILL_FILES:
        p = src / "Data" / "Skills" / f"{f}.lua"
        if not p.exists():
            continue
        for block in re.split(r'\nskills\["', p.read_text(encoding="utf-8"))[1:]:
            sid = block.split('"', 1)[0]
            head = block.split("\n}", 1)[0]
            name = re.search(r'\n\tname = "(.+?)"', head)
            if not name:
                continue
            icon = re.search(r'\n\ticon = "(.+?)"', head)
            color = re.search(r'\n\tcolor = (\d)', head)
            sup = bool(re.search(r'\n\tsupport = true', head))
            row = (icon and icon.group(1), color and int(color.group(1)), sup)
            out.setdefault(name.group(1), []).append(row)
            by_id[sid] = row
    return out, by_id


def tree_version(src: Path) -> str | None:
    p = src / "GameVersions.lua"
    if not p.exists():
        return None
    m = re.search(r"treeVersionList\s*=\s*\{([^}]*)\}", p.read_text(encoding="utf-8"))
    vers = re.findall(r'"([^"]+)"', m.group(1)) if m else []
    return vers[-1] if vers else None


TOOLS = Path(__file__).resolve().parents[1] / "tools"
_TREES: dict = {}


def load_tree(src: Path | str, version: str | None = None) -> dict | None:
    """A passive tree's data as tree.json has it (nodes keyed by id string, classes, ddsCoords or spriteCoords):
    TreeData/<version>/tree.json when present, else tree.lua read by tree_dump.lua the way PoB loads it. version None:
    the latest. None when neither file exists or reading fails. Cached per (src, version)."""
    src = Path(src)
    version = version or tree_version(src)
    if not version:
        return None
    key = (str(src), version)
    if key not in _TREES:
        d = src / "TreeData" / version
        t = None
        try:
            if (d / "tree.json").exists():
                t = json.loads((d / "tree.json").read_text(encoding="utf-8"))
            elif (d / "tree.lua").exists():
                from .engine import find_luajit
                out = subprocess.run([find_luajit(), str(TOOLS / "tree_dump.lua"), str(src), version],
                                     capture_output=True, text=True, encoding="utf-8", check=True).stdout
                t = json.loads(out)
        except (OSError, ValueError, subprocess.CalledProcessError, RuntimeError):
            t = None
        _TREES[key] = t
    return _TREES[key]


def webp_size(raw: bytes) -> tuple[int, int] | None:
    """(width, height) from a WebP file's header (VP8X, VP8L or VP8), or None."""
    if len(raw) < 30 or raw[:4] != b"RIFF" or raw[8:12] != b"WEBP":
        return None
    kind = raw[12:16]
    if kind == b"VP8X":
        return 1 + int.from_bytes(raw[24:27], "little"), 1 + int.from_bytes(raw[27:30], "little")
    if kind == b"VP8L" and raw[20] == 0x2F:
        b = int.from_bytes(raw[21:25], "little")
        return 1 + (b & 0x3FFF), 1 + ((b >> 14) & 0x3FFF)
    if kind == b"VP8 " and raw[23:26] == b"\x9d\x01\x2a":
        w, h = struct.unpack_from("<2H", raw, 26)
        return w & 0x3FFF, h & 0x3FFF
    return None


def _usable(file: str) -> bool:
    return ("_BC1." in file or "_RGBA." in file) and "disabled" not in file


class Icons:
    """Name/id -> CSS class of an embedded icon. art=False keeps the lookups (and gem colours) but embeds nothing."""

    def __init__(self, src: Path | str | None = None, art: bool = True, tree: str | None = None):
        """tree: the build's tree version (node ids are the build's tree's); None: the latest."""
        if src is None:
            from .engine import POB_SRC
            src = POB_SRC
        self.src = Path(src)
        self.art = art
        self.tree = tree
        self._sprites: dict = {}
        self._sprite_sheets: dict = {}
        self.error: str | None = None
        self._skills = self._by_id = self._gems = self._assets = self._nodes = self._tree_dds = None
        self._sheets: dict = {}
        self._css: dict = {}

    # ---- indices (text data only)
    def _load_skills(self):
        if self._skills is None:
            try:
                self._skills, self._by_id = skill_index(self.src)
                self._gems = gem_index(self.src)
                p = self.src / "Data" / "Skills" / "SkillAssets.lua"
                self._assets = skill_assets(p.read_text(encoding="utf-8")) if p.exists() else {}
            except OSError:
                self._skills, self._by_id, self._gems, self._assets = {}, {}, {}, {}

    def _load_tree(self):
        if self._nodes is None:
            self._nodes, self._tree_dds, self._options = {}, {}, {}
            ver = self.tree or tree_version(self.src)
            t = load_tree(self.src, ver)
            if t:
                self.tree_dir = self.src / "TreeData" / ver
                self._nodes = {k: n.get("icon") for k, n in (t.get("nodes") or {}).items() if isinstance(n, dict)}
                # class-specific variants of a node keep their own icon: (node id, option name) -> icon
                self._options = {(k, o["name"]): o.get("icon") for k, n in (t.get("nodes") or {}).items()
                                 if isinstance(n, dict) and isinstance(n.get("options"), dict)
                                 for o in n["options"].values() if isinstance(o, dict) and o.get("name")}
                self._tree_dds = {f: {k: v for k, v in d.items() if isinstance(v, int)}
                                  for f, d in (t.get("ddsCoords") or {}).items() if _usable(f)}
                self._sprites = {f: d for f, d in (t.get("spriteCoords") or {}).items() if f == "skills.webp"}

    def _gem_rows(self, name):
        """The skill entries a gem of this name grants (Data/Gems.lua grantedEffectId), in file order."""
        self._load_skills()
        return [self._by_id[g] for g in self._gems.get(name) or [] if g in self._by_id]

    def gem_color(self, name: str) -> int | None:
        for _, color, _ in self._gem_rows(name) + (self._skills.get(name) or []):
            if color:
                return color
        return None

    def skill_key(self, name: str) -> str | None:
        """The icon path of a skill name: the skill a gem of that name grants, as PoB's gem tooltip uses it; else (no
        gem, e.g. an item-granted skill) a skill entry of that name with a gem colour first (a monster version of the
        same name has none), then the first entry with an icon."""
        for icon, _, _ in self._gem_rows(name):
            if icon:
                return icon
        rows = [x for x in self._skills.get(name) or [] if x[0]]
        rows.sort(key=lambda x: (not x[1], x[2]))
        return rows[0][0] if rows else None

    def lookup_skill(self, name: str):
        """(sheet path relative to the PoB src, 1-based layer) for a skill name, or None."""
        key = self.skill_key(name)
        if not key:
            return None
        files = sorted((f for f in self._assets if _usable(f)), key=lambda f: (f != SKILL_SHEET, f))
        for f in files:
            if key in self._assets[f]:
                return f"Data/Skills/{f}", self._assets[f][key]
        return None

    def node_key(self, node_id, name=None):
        """The icon path of a node; a class option of the node (e.g. a Witch's Raw Destruction on Raw Power) by name
        uses the option's own icon."""
        self._load_tree()
        return self._options.get((str(node_id), name)) or self._nodes.get(str(node_id))

    def lookup_node(self, node_id, name=None):
        """(sheet path relative to the PoB src, 1-based layer) for a passive node id (and option name), or None; a
        sprite-sheet tree gives (sheet path, (x, y, w, h))."""
        key = self.node_key(node_id, name)
        if not key:
            return None
        for f in sorted(self._sprites):
            c = self._sprites[f].get(key)
            if isinstance(c, dict) and all(isinstance(c.get(k), (int, float)) for k in "xywh") and c["w"] and c["h"]:
                rel = self.tree_dir.relative_to(self.src) / f
                return rel.as_posix(), (c["x"], c["y"], c["w"], c["h"])
        files = sorted(self._tree_dds, key=lambda f: (f not in TREE_SHEETS, TREE_SHEETS.index(f) if f in TREE_SHEETS
                                                     else 0, f))
        for f in files:
            if key in self._tree_dds[f]:
                rel = self.tree_dir.relative_to(self.src) / f
                return rel.as_posix(), self._tree_dds[f][key]
        return None

    # ---- art
    def _sheet(self, rel: str) -> Sheet:
        if rel not in self._sheets:
            p = self.src / rel
            if not p.exists():
                raise IconError(f"{p.name} not found in the local PoB copy")
            self._sheets[rel] = Sheet(zstd_decompress(p.read_bytes()))
        return self._sheets[rel]

    def _sprite(self, rel: str, rect) -> str | None:
        """A sprite-sheet icon: the sheet once as a class of its own (the file's bytes, not decoded), each icon a
        class cropping it by percentages, so it scales with the element. Returns both class names."""
        sheet = "i-ts" + re.sub(r"[^0-9a-z]+", "", Path(rel).parent.name.lower())
        if rel not in self._sprite_sheets:
            try:
                raw = (self.src / rel).read_bytes()
            except OSError as exc:
                self.error = f"{Path(rel).name} not found in the local PoB copy" if isinstance(exc, FileNotFoundError) \
                    else (str(exc) or type(exc).__name__)
                return None
            size = webp_size(raw)
            if not size:
                self.error = f"{Path(rel).name}: not a WebP sheet"
                return None
            self._sprite_sheets[rel] = size
            self._css[sheet] = ("background-image:url(data:image/webp;base64,"
                                + base64.b64encode(raw).decode() + ")")
        sw, sh = self._sprite_sheets[rel]
        x, y, w, h = rect
        cls = f"{sheet}-{int(x)}-{int(y)}-{int(w)}-{int(h)}"
        if cls not in self._css:
            def pos(o, size, full):
                return 0.0 if full == size else 100 * o / (full - size)
            self._css[cls] = (f"background-size:{100 * sw / w:.4f}% {100 * sh / h:.4f}%;"
                              f"background-position:{pos(x, w, sw):.4f}% {pos(y, h, sh):.4f}%")
        return f"{sheet} {cls}"

    def _embed(self, hit, prefix: str) -> str | None:
        if not hit or not self.art or self.error:
            return None
        rel, layer = hit
        if isinstance(layer, tuple):
            return self._sprite(rel, layer)
        cls = f"i-{prefix}{re.sub(r'[^0-9a-z]+', '', Path(rel).name.split('.')[0].lower())}-{layer}"
        if cls not in self._css:
            try:
                sheet = self._sheet(rel)
                self._css[cls] = data_uri(png(*sheet.rgba(layer, sheet.icon_mip())))
            except (IconError, OSError, ValueError, struct.error) as exc:
                # one failure stops decoding (one stderr line); icons decoded before it stay embedded
                self.error = str(exc) or type(exc).__name__
                return None
        return cls

    def skill(self, name: str) -> str | None:
        return self._embed(self.lookup_skill(name), "s")

    def node(self, node_id, name=None) -> str | None:
        return self._embed(self.lookup_node(node_id, name), "t") if node_id is not None else None

    def css(self) -> str:
        return "\n".join(f".{c}{{{u}}}" if u.startswith("background-") else f".{c}{{background-image:url({u})}}"
                         for c, u in sorted(self._css.items()))

    @property
    def embedded(self) -> bool:
        return bool(self._css)
