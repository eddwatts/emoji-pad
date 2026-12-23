#!/usr/bin/env python3
"""Check src/builtin_emoji.cpp: decode every tile back out of the C source and compare it
with the art for the codepoint stored at the same index. Catches pictures landing on the
wrong emoji (a tile that shows one emoji but sends another). Run after gen_builtin.py.
Also writes tools/.cache/verify_sheet.png: tab icons + the first tiles of each category."""
import pathlib, re, sys
import lz4.block
from PIL import Image, ImageChops, ImageStat

sys.path.insert(0, str(pathlib.Path(__file__).parent))
import gen_builtin as g

ROOT = pathlib.Path(__file__).resolve().parent.parent
src = (ROOT / "src" / "builtin_emoji.cpp").read_text()
art = re.search(r"--art (\w+) --colors (\d+)", src)
g.ART, g.COLORS = art.group(1), int(art.group(2))

arrays = {m.group(1): bytes(int(x, 16) for x in m.group(2).split(","))
          for m in re.finditer(r"static const uint8_t (\w+)\[\] = \{([^}]*)\};", src)}
seqs = ["-".join(f"{int(c, 16):x}" for c in m.group(1).split(",")[:int(m.group(2))])
        for m in re.finditer(r"\{\{([^}]*)\}, (\d+)\},", src.split("BUILTIN_EMOJI[BUILTIN_COUNT] = {")[1].split("};")[0])]

def decode_i8(blob):
    raw = lz4.block.decompress(blob[12:], uncompressed_size=int.from_bytes(blob[8:12], "little"))
    pal, idx = raw[:1024], raw[1024:]
    img = Image.new("RGBA", (48, 48))
    img.putdata([(pal[i * 4 + 2], pal[i * 4 + 1], pal[i * 4], pal[i * 4 + 3]) for i in idx])
    return img

def decode_565a8(blob, n):
    img = Image.new("RGBA", (n, n))
    px = []
    for i in range(n * n):
        v = blob[2 * i] | blob[2 * i + 1] << 8
        px.append((((v >> 11) & 31) << 3, ((v >> 5) & 63) << 2, (v & 31) << 3, blob[n * n * 2 + i]))
    img.putdata(px)
    return img

def diff(a, b):
    bg = Image.new("RGBA", a.size, (28, 32, 48, 255))
    x, y = bg.copy(), bg.copy()
    x.alpha_composite(a); y.alpha_composite(b)
    return sum(ImageStat.Stat(ImageChops.difference(x.convert("RGB"), y.convert("RGB"))).mean) / 3

bad = []
for i, seq in enumerate(seqs):
    got = decode_i8(arrays[f"img_{i}"])
    want = g.fetch(seq).resize((48, 48), Image.LANCZOS)
    d = diff(got, want)
    if d > 6:  # quantisation noise is ~1-2; a wrong emoji is 20+
        bad.append((i, seq, round(d, 1)))

# Tab icons: Mouse, Favourites, then each category's icon
tab_icons = [icon for _, icon in g.NAV_TABS] + [icon for _, icon, _, _ in g.CATEGORIES]
for t, icon in enumerate(tab_icons):
    d = diff(decode_565a8(arrays[f"tab_{t}"], 24), g.fetch(icon).resize((24, 24), Image.LANCZOS))
    if d > 6:
        bad.append((f"tab_{t}", icon, round(d, 1)))

sheet = Image.new("RGBA", (10 * 52, 2 * 52), (28, 32, 48, 255))
for t in range(len(tab_icons)):
    im = decode_565a8(arrays[f"tab_{t}"], 24).resize((48, 48), Image.NEAREST)
    sheet.alpha_composite(im, (t * 52 + 2, 2))
firsts = [int(m.group(1)) for m in re.finditer(r'\{"\w+", (\d+), \d+\}', src)]
for k, i in enumerate(firsts[:10]):
    sheet.alpha_composite(decode_i8(arrays[f"img_{i}"]), (k * 52 + 2, 54))
sheet.convert("RGB").save(ROOT / "tools" / ".cache" / "verify_sheet.png")

print(f"checked {len(seqs)} tiles + {len(tab_icons)} tab icons: {len(bad)} mismatches")
for b in bad[:20]:
    print("  MISMATCH", b)
sys.exit(1 if bad else 0)
