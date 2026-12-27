// Minimal LVGL 9 config: anything not set here falls back to lv_conf_internal.h defaults
#ifndef LV_CONF_H
#define LV_CONF_H

#define LV_COLOR_FORMAT_DEFAULT LV_COLOR_FORMAT_RGB565  // LVGL 9.6+ (replaces LV_COLOR_DEPTH 16)

// Retain the tested PSRAM allocator; no image cache is needed.
#define LV_USE_STDLIB_MALLOC   LV_STDLIB_CUSTOM
#define LV_USE_STDLIB_STRING   LV_STDLIB_CLIB
#define LV_USE_STDLIB_SPRINTF  LV_STDLIB_CLIB

#define LV_DEF_REFR_PERIOD 50   // no touch or animation; repaint only invalidated areas

#define LV_FONT_MONTSERRAT_14 1
#define LV_FONT_MONTSERRAT_16 1
#define LV_FONT_MONTSERRAT_12 1
#define LV_FONT_MONTSERRAT_20 1
#define LV_FONT_MONTSERRAT_28 1
#define LV_FONT_DEFAULT &lv_font_montserrat_14

#define LV_USE_LOG 0
#define LV_USE_ARC 1
#define LV_USE_CHART 1

// No emoji decoder/cache or compressed tile assets.
#define LV_USE_LZ4             0
#define LV_BIN_DECODER_RAM_LOAD 0
#define LV_CACHE_DEF_SIZE      0

#endif
