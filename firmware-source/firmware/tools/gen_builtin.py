#!/usr/bin/env python3
"""Generate the built-in emoji catalogue: src/builtin_emoji.cpp + src/builtin_emoji.h.

What goes in is decided by CATEGORIES / EXCLUDE below, applied to the public
emoji database (iamcal/emoji-data: every emoji with its category, subcategory,
order and skin-tone variants). Edit the rules, re-run, rebuild — that's it.

Emoji tiles: 48x48, LVGL I8 (256-colour RGBA palette) + LZ4 — ~1.3 KB each.
Small UI images (star, tab icons): uncompressed RGB565A8.

    pip install pillow lz4
    python tools/gen_builtin.py                          # Twemoji (default)
    python tools/gen_builtin.py --art noto --colors 64   # Android-style Noto art

The art set only changes the pictures: codepoints are Unicode, so every set
sends the same emoji and Windows draws it in its own style.
"""
import argparse
import json
import pathlib
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor

import lz4.block
from PIL import Image

# ---------------------------------------------------------------------------
# Catalogue rules
# ---------------------------------------------------------------------------
HANDS = {"hand-fingers-open", "hand-fingers-partial", "hand-single-finger",
         "hand-fingers-closed", "hands", "hand-prop"}

# (tab name, tab icon, database category, subcategories to include or None = all)
# Each category starts on a fresh page, so a tab always lands on its own content.
CATEGORIES = [
    ("Smileys", "1f600", "Smileys & Emotion", None),
    ("People", "1f44b", "People & Body", HANDS | {"body-parts", "person-gesture", "person-fantasy"}),
    ("Animals", "1f436", "Animals & Nature", None),
    ("Food", "1f355", "Food & Drink", None),
    ("Activities", "26bd", "Activities", None),
    ("Travel", "1f697", "Travel & Places", {"sky & weather", "transport-ground", "transport-air",
                                            "transport-water", "place-geographic", "place-other"}),
    ("Objects", "1f451", "Objects", {"clothing", "music", "musical-instrument", "light & video",
                                      "book-paper", "household"}),
    ("Symbols", "1f536", "Symbols", {"geometric", "keycap", "punctuation", "other-symbol", "zodiac"}),
]

# Kept off a 7-year-old's pad. Matched on the first codepoint, so variants go too.
EXCLUDE = {
    "1f376", "1f377", "1f378", "1f379", "1f37a", "1f37b", "1f942", "1f943", "1f37e",  # alcohol
    "1f6ac",                                                                          # cigarette
    "1f52b", "1f5e1", "2694", "1fa93", "1f4a3", "1f3f9", "1f52a",                     # weapons
    "1f489", "1fa78",                                                                 # syringe, blood
    "26b0", "26b1",                                                                   # coffin, urn
    "1f595",                                                                          # middle finger
    "1f3b0",                                                                          # slot machine
}

# The man/woman versions of person emoji triple the People pages without adding
# anything for pet names and signs; keep the gender-neutral "person" form.
def gendered(seq: str) -> bool:
    p = seq.split("-")
    return "2640" in p or "2642" in p or (len(p) > 1 and p[0] in ("1f468", "1f469"))

NAV_TABS = [("Mouse", "1f5b1"), ("Favourites", "2b50")]  # before the category tabs, in swipe order
TONES = ["1f3fb", "1f3fc", "1f3fd", "1f3fe", "1f3ff"]

# ---------------------------------------------------------------------------
SIZE, STAR, TAB = 48, 20, 24
DB_URL = "https://raw.githubusercontent.com/iamcal/emoji-data/master/emoji.json"
ART_SOURCES = {
    # Twemoji: flat art, compresses best (~1.3 KB/tile). CC-BY 4.0
    "twemoji": "https://raw.githubusercontent.com/jdecked/twemoji/main/assets/72x72/{}.png",
    # Noto 2D (Android): soft shading, ~1.66 KB/tile at 256 colours, ~1.47 KB at 64. Apache 2.0
    "noto": "https://raw.githubusercontent.com/googlefonts/noto-emoji/main/2D/png/72/emoji_u{}.png",
}
CREDITS = {
    "twemoji": "Twemoji, CC-BY 4.0 (https://github.com/jdecked/twemoji)",
    "noto": "Noto Emoji, Apache 2.0 (https://github.com/googlefonts/noto-emoji)",
}
ART, COLORS = "twemoji", 256
ROOT = pathlib.Path(__file__).resolve().parent.parent
CACHE = ROOT / "tools" / ".cache"
OUT_CPP = ROOT / "src" / "builtin_emoji.cpp"
OUT_H = ROOT / "src" / "builtin_emoji.h"


def load_db():
    CACHE.mkdir(parents=True, exist_ok=True)
    path = CACHE / "emoji.json"
    if not path.exists():
        urllib.request.urlretrieve(DB_URL, path)
    return json.loads(path.read_text())


def select(db):
    """-> [(name, icon, [(seq, tone_seqs or None)])]"""
    cats = []
    for name, icon, cat, subs in CATEGORIES:
        rows = [e for e in db if e["category"] == cat and (subs is None or e["subcategory"] in subs)
                and e.get("has_img_twitter")]
        rows.sort(key=lambda e: e["sort_order"])
        items = []
        for e in rows:
            seq = e["unified"].lower()
            if seq.split("-")[0] in EXCLUDE or gendered(seq):
                continue
            items.append((seq, tone_variants(seq, e.get("skin_variations") or {})))
        cats.append((name, icon, items))
    return cats


def tone_variants(seq, sv):
    """Firmware applies a tone by inserting the modifier after the first codepoint
    (dropping an FE0F there). Only offer tones where that gives exactly the
    database's sequence, so what the tile shows is what gets sent."""
    if not sv:
        return None
    parts = seq.split("-")
    rest = parts[2:] if len(parts) > 1 and parts[1] == "fe0f" else parts[1:]
    out = []
    for tone in TONES:
        v = sv.get(tone.upper())
        expected = "-".join([parts[0], tone] + rest)
        if not v or v["unified"].lower() != expected:
            return None
        out.append(expected)
    return out


def art_names(seq):
    """Candidate filenames: art sets disagree on where FE0F appears."""
    parts = seq.split("-")
    full, bare = parts, [p for p in parts if p != "fe0f"]
    if ART == "noto":
        return ["_".join(bare)]
    # Twemoji also drops leading zeros (00ae -> ae.png)
    strip = [p.lstrip("0") or "0" for p in bare]
    return list(dict.fromkeys(["-".join(full), "-".join(bare), "-".join(strip)]))


def download(url, path, tries=4):
    """True if fetched. A 404 means the art set lacks it; anything else (rate limits,
    resets under 16 parallel requests) is transient and worth retrying."""
    import time
    for attempt in range(tries):
        try:
            tmp = path.with_suffix(".part")
            urllib.request.urlretrieve(url, tmp)
            tmp.replace(path)  # never leave a half-written PNG in the cache
            return True
        except urllib.error.HTTPError as e:
            # GitHub's raw CDN answers some throttled requests with 404 too, so only
            # believe a 404 once it repeats
            if e.code == 404 and attempt >= 1:
                return False
        except (urllib.error.URLError, ConnectionError, TimeoutError):
            pass
        time.sleep(1 + attempt * 2)
    return False


def fetch(seq):
    cache = CACHE / ART
    cache.mkdir(parents=True, exist_ok=True)
    for name in art_names(seq):
        path = cache / f"{name}.png"
        if not path.exists() and not download(ART_SOURCES[ART].format(name), path):
            continue
        img = Image.open(path).convert("RGBA")
        w, h = img.size
        if w != h:  # some Noto PNGs are wider than tall: centre on a square so scaling doesn't squash
            m = max(w, h)
            sq = Image.new("RGBA", (m, m))
            sq.paste(img, ((m - w) // 2, (m - h) // 2))
            img = sq
        return img
    return None


def to_rgb565a8(img, size):
    img = img.resize((size, size), Image.LANCZOS)
    px = img.tobytes()
    rgb, alpha = bytearray(), bytearray()
    for i in range(0, len(px), 4):
        r, g, b, a = px[i:i + 4]
        v = ((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3) if a else 0
        rgb += v.to_bytes(2, "little")  # LVGL expects native (LE) RGB565
        alpha.append(a)
    return bytes(rgb + alpha)


def to_i8_lz4(img, size=SIZE):
    """LVGL compressed-image payload: 12-byte header + LZ4 block of (palette + indices)."""
    img = img.resize((size, size), Image.LANCZOS)
    q = img.quantize(COLORS, method=Image.Quantize.FASTOCTREE)  # keeps per-colour alpha
    pal = (q.getpalette("RGBA") or [])[:1024]
    pal += [0] * (1024 - len(pal))
    raw = bytearray()
    for i in range(256):
        r, g, b, a = pal[i * 4:i * 4 + 4]
        raw += bytes((b, g, r, a))  # lv_color32_t is BGRA in memory
    raw += q.tobytes()
    comp = lz4.block.compress(bytes(raw), store_size=False)
    LZ4 = 2  # LV_IMAGE_COMPRESS_LZ4
    return LZ4.to_bytes(4, "little") + len(comp).to_bytes(4, "little") + len(raw).to_bytes(4, "little") + comp


def c_array(name, data):
    return f"static const uint8_t {name}[] = {{{','.join(f'0x{b:02x}' for b in data)}}};"


def star_image():
    from PIL import ImageDraw
    import math
    k, n = 4, STAR * 4
    img = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    pts = []
    for i in range(10):
        r = (n / 2 - 1.5 * k) * (1 if i % 2 == 0 else 0.45)
        a = -math.pi / 2 + i * math.pi / 5
        pts.append((n / 2 + r * math.cos(a), n / 2 + r * math.sin(a)))
    ImageDraw.Draw(img).polygon(pts, fill=(255, 200, 61, 255), outline=(15, 17, 23, 255), width=2 * k)
    return img.resize((STAR, STAR), Image.LANCZOS)


def main():
    global ART, COLORS
    ap = argparse.ArgumentParser()
    ap.add_argument("--art", choices=ART_SOURCES, default="twemoji")
    ap.add_argument("--colors", type=int, default=256, help="palette size per tile (I8 max 256)")
    args = ap.parse_args()
    ART, COLORS = args.art, max(2, min(256, args.colors))

    cats = select(load_db())

    # Download everything up front in parallel (~1,400 small PNGs the first time; cached after)
    wanted = {seq for _, _, items in cats for seq, tones in items for seq in [seq] + (tones or [])}
    wanted |= {icon for _, icon, _ in cats} | {icon for _, icon in NAV_TABS}
    # One ordered list for both sides of the zip: pairing a set's iteration order with
    # sorted() results is how every picture once landed on the wrong codepoint
    ordered = sorted(wanted)
    with ThreadPoolExecutor(6) as pool:  # gentle on GitHub's raw CDN
        images = dict(zip(ordered, pool.map(fetch, ordered)))

    # Drop anything the art set doesn't have (e.g. very new emoji)
    missing = []
    final = []
    for name, icon, items in cats:
        keep = []
        for seq, tones in items:
            if images.get(seq) is None:
                missing.append(seq)
                continue
            if tones and any(images.get(t) is None for t in tones):
                tones = None
            keep.append((seq, tones))
        final.append((name, icon, keep))

    emoji = [(seq, tones) for _, _, items in final for seq, tones in items]
    max_seq = max(len(seq.split("-")) for seq, _ in emoji)
    tone_rows = [i for i, (_, tones) in enumerate(emoji) if tones]

    lines = [
        f"// GENERATED by tools/gen_builtin.py --art {ART} --colors {COLORS} - do not edit.",
        f"// Emoji artwork: {CREDITS[ART]}",
        "// Emoji data: iamcal/emoji-data (MIT)",
        "#include <string.h>",
        '#include "builtin_emoji.h"',
        "",
    ]
    total = 0
    img_len = []
    for i, (seq, _) in enumerate(emoji):
        data = to_i8_lz4(images[seq])
        img_len.append(len(data))
        total += len(data)
        lines.append(c_array(f"img_{i}", data))
    lines.append("static const uint8_t *const IMG_DATA[BUILTIN_COUNT] = {" + ",".join(f"img_{i}" for i in range(len(emoji))) + "};")
    lines.append("static const uint16_t IMG_LEN[BUILTIN_COUNT] = {" + ",".join(map(str, img_len)) + "};")

    lines.append("const BuiltinEmoji BUILTIN_EMOJI[BUILTIN_COUNT] = {")
    for seq, _ in emoji:
        cps = [int(c, 16) for c in seq.split("-")]
        padded = cps + [0] * (max_seq - len(cps))
        lines.append("  {{" + ",".join(f"0x{c:X}" for c in padded) + f"}}, {len(cps)}}},")
    lines += ["};", ""]

    lines.append("const BuiltinCategory BUILTIN_CATS[BUILTIN_CAT_COUNT] = {")
    first = 0
    for name, icon, items in final:
        lines.append(f'  {{"{name}", {first}, {len(items)}}},')
        first += len(items)
    lines += ["};", ""]

    tab_icons = [icon for _, icon in NAV_TABS] + [icon for _, icon, _ in final]
    for t, icon in enumerate(tab_icons):
        lines.append(c_array(f"tab_{t}", to_rgb565a8(images[icon], TAB)))
    lines.append("static const uint8_t *const TAB_DATA[BUILTIN_TAB_COUNT] = {" + ",".join(f"tab_{t}" for t in range(len(tab_icons))) + "};")
    lines.append(c_array("star_data", to_rgb565a8(star_image(), STAR)))

    tone_len = []
    for r, i in enumerate(tone_rows):
        tone_len.append([])
        for t, tseq in enumerate(emoji[i][1]):
            data = to_i8_lz4(images[tseq])
            tone_len[r].append(len(data))
            total += len(data)
            lines.append(c_array(f"tone_{r}_{t}", data))
    lines.append("static const uint8_t *const TONE_DATA[][5] = {" +
                 ",".join("{" + ",".join(f"tone_{r}_{t}" for t in range(5)) + "}" for r in range(len(tone_rows))) + "};")
    lines.append("static const uint16_t TONE_LEN[][5] = {" +
                 ",".join("{" + ",".join(map(str, row)) + "}" for row in tone_len) + "};")
    row_of = {i: r for r, i in enumerate(tone_rows)}
    lines.append("const int16_t BUILTIN_TONE_ROW[BUILTIN_COUNT] = {" + ",".join(str(row_of.get(i, -1)) for i in range(len(emoji))) + "};")

    lines += [
        "",
        "lv_image_dsc_t BUILTIN_IMG[BUILTIN_COUNT];",
        "lv_image_dsc_t TONE_IMG[BUILTIN_TONE_ROWS][5];",
        "lv_image_dsc_t TAB_IMG[BUILTIN_TAB_COUNT];",
        "lv_image_dsc_t STAR_IMG;",
        "",
        "static void fill(lv_image_dsc_t &d, const uint8_t *data, uint32_t size) {",
        "  memset(&d, 0, sizeof(d));",
        "  d.header.magic = LV_IMAGE_HEADER_MAGIC;",
        "  d.header.cf = LV_COLOR_FORMAT_RGB565A8;",
        "  d.header.w = size;",
        "  d.header.h = size;",
        "  d.header.stride = size * 2;  // stride of the RGB565 plane",
        "  d.data_size = size * size * 3;",
        "  d.data = data;",
        "}",
        "",
        "// I8 + LZ4: LVGL's bin decoder reads the 12-byte compression header at the start of data",
        "static void fill_lz4(lv_image_dsc_t &d, const uint8_t *data, uint32_t len, uint32_t size) {",
        "  memset(&d, 0, sizeof(d));",
        "  d.header.magic = LV_IMAGE_HEADER_MAGIC;",
        "  d.header.cf = LV_COLOR_FORMAT_I8;",
        "  d.header.flags = LV_IMAGE_FLAGS_COMPRESSED;",
        "  d.header.w = size;",
        "  d.header.h = size;",
        "  d.header.stride = size;  // 1 byte per pixel",
        "  d.data_size = len;",
        "  d.data = data;",
        "}",
        "",
        "void builtin_emoji_init() {",
        f"  for (int i = 0; i < BUILTIN_COUNT; i++) fill_lz4(BUILTIN_IMG[i], IMG_DATA[i], IMG_LEN[i], {SIZE});",
        "  for (int r = 0; r < BUILTIN_TONE_ROWS; r++)",
        f"    for (int t = 0; t < 5; t++) fill_lz4(TONE_IMG[r][t], TONE_DATA[r][t], TONE_LEN[r][t], {SIZE});",
        f"  for (int t = 0; t < BUILTIN_TAB_COUNT; t++) fill(TAB_IMG[t], TAB_DATA[t], {TAB});",
        f"  fill(STAR_IMG, star_data, {STAR});",
        "}",
        "",
    ]
    OUT_CPP.write_text("\n".join(lines))

    OUT_H.write_text(f"""// GENERATED by tools/gen_builtin.py - do not edit (counts follow the catalogue rules there).
#pragma once
#include <lvgl.h>

#define BUILTIN_COUNT      {len(emoji)}
#define BUILTIN_CAT_COUNT  {len(final)}
#define BUILTIN_TONE_ROWS  {max(1, len(tone_rows))}
#define BUILTIN_MAX_SEQ    {max_seq}   // longest codepoint sequence (ZWJ emoji)
#define BUILTIN_NAV_TABS   {len(NAV_TABS)}   // Mouse, Favourites — before the category tabs
#define BUILTIN_TAB_COUNT  (BUILTIN_NAV_TABS + BUILTIN_CAT_COUNT)

struct BuiltinEmoji {{
  uint32_t cp[BUILTIN_MAX_SEQ];
  uint8_t len;
}};

struct BuiltinCategory {{
  const char *name;
  uint16_t first;   // index of the first emoji in the category
  uint16_t count;
}};

extern const BuiltinEmoji BUILTIN_EMOJI[BUILTIN_COUNT];
extern const BuiltinCategory BUILTIN_CATS[BUILTIN_CAT_COUNT];
extern lv_image_dsc_t BUILTIN_IMG[BUILTIN_COUNT];
extern lv_image_dsc_t TAB_IMG[BUILTIN_TAB_COUNT];  // 24px tab icons: Mouse, Favourites, then categories
extern lv_image_dsc_t STAR_IMG;  // 20x20 badge marking catalogue tiles that are on Favourites

// Skin tones: row in TONE_IMG for emoji that accept a modifier, -1 otherwise.
// TONE_IMG[row][0..4] = light .. dark (U+1F3FB..U+1F3FF)
extern const int16_t BUILTIN_TONE_ROW[BUILTIN_COUNT];
extern lv_image_dsc_t TONE_IMG[BUILTIN_TONE_ROWS][5];

// LVGL image headers can't be portably const-initialised from C++, so fill at boot
void builtin_emoji_init();
""")

    n = len(emoji) + 5 * len(tone_rows)
    print(f"{len(emoji)} emoji in {len(final)} categories, {len(tone_rows)} with skin tones "
          f"({n} images, {total / 1024:.0f} KB, {total / n:.0f} B/tile, {ART}/{COLORS} colours)")
    for name, _, items in final:
        print(f"  {name:10} {len(items):4}")
    if missing:
        print(f"skipped {len(missing)} not in the {ART} set: {' '.join(missing[:12])}{' ...' if len(missing) > 12 else ''}")


if __name__ == "__main__":
    main()
    # Always verify: decodes every tile and checks it shows the emoji its codepoint sends
    import subprocess
    import sys
    sys.exit(subprocess.call([sys.executable, str(pathlib.Path(__file__).parent / "verify_builtin.py")]))
