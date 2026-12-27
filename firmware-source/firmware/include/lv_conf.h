// Minimal LVGL 9 config: anything not set here falls back to lv_conf_internal.h defaults
#ifndef LV_CONF_H
#define LV_CONF_H

#define LV_COLOR_FORMAT_DEFAULT LV_COLOR_FORMAT_RGB565  // LVGL 9.6+ (replaces LV_COLOR_DEPTH 16)

// LVGL's heap lives in PSRAM (src/lv_mem_psram.c): ~1,000 tiles of widgets won't fit internal RAM
#define LV_USE_STDLIB_MALLOC   LV_STDLIB_CUSTOM
#define LV_USE_STDLIB_STRING   LV_STDLIB_CLIB
#define LV_USE_STDLIB_SPRINTF  LV_STDLIB_CLIB

#define LV_DEF_REFR_PERIOD 16   // ~60 fps redraw/indev polling; GT911 handles it fine

#define LV_FONT_MONTSERRAT_14 1
#define LV_FONT_MONTSERRAT_16 1
#define LV_FONT_MONTSERRAT_12 1
#define LV_FONT_MONTSERRAT_20 1
#define LV_FONT_MONTSERRAT_28 1
#define LV_FONT_DEFAULT &lv_font_montserrat_14

#define LV_USE_LOG 0
#define LV_USE_ARC 1
#define LV_USE_CHART 1

// ---- Emoji tiles: I8 palette + LZ4 (see tools/gen_builtin.py) ----
#define LV_USE_LZ4             1  // uses LVGL's bundled LZ4 decoder
#define LV_BIN_DECODER_RAM_LOAD 1  // required for compressed images
// Decoded tiles are ~9 KB each (ARGB8888), ~300 KB a page. 3 MB holds the current
// page, two either side (the firmware prefetches them) and Favourites with headroom,
// so swipes and quick back-and-forth never wait on LZ4. Lands in PSRAM (8 MB fitted).
#define LV_CACHE_DEF_SIZE      (3 * 1024 * 1024)

// Uncomment to overlay FPS/CPU on screen while tuning draw speed
// #define LV_USE_SYSMON          1
// #define LV_USE_PERF_MONITOR    1

#endif
