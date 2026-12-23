// LVGL heap in PSRAM.
// ~1,000 tiles means several thousand LVGL widgets; Arduino's malloc keeps small
// allocations in the S3's ~300 KB internal RAM, which they'd exhaust. The 8 MB PSRAM
// is slower to access but plenty fast for UI objects. Draw buffers are allocated
// separately in internal DMA RAM (main.cpp), so flushing speed is unaffected.
// Selected by LV_USE_STDLIB_MALLOC = LV_STDLIB_CUSTOM in lv_conf.h.
#include <lvgl.h>
#include <string.h>
#include <esp_heap_caps.h>

#define CAPS (MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT)

void lv_mem_init(void) {}
void lv_mem_deinit(void) {}

lv_mem_pool_t lv_mem_add_pool(void *mem, size_t bytes) {
  LV_UNUSED(mem);
  LV_UNUSED(bytes);
  return NULL;
}

void lv_mem_remove_pool(lv_mem_pool_t pool) { LV_UNUSED(pool); }

void *lv_malloc_core(size_t size) { return heap_caps_malloc(size, CAPS); }
void *lv_realloc_core(void *p, size_t new_size) { return heap_caps_realloc(p, new_size, CAPS); }
void lv_free_core(void *p) { heap_caps_free(p); }

void lv_mem_monitor_core(lv_mem_monitor_t *mon) {
  memset(mon, 0, sizeof(*mon));
  mon->total_size = heap_caps_get_total_size(CAPS);
  mon->free_size = heap_caps_get_free_size(CAPS);
  mon->free_biggest_size = heap_caps_get_largest_free_block(CAPS);
  if (mon->total_size) mon->used_pct = 100 - (uint8_t)(mon->free_size * 100 / mon->total_size);
}

lv_result_t lv_mem_test_core(void) { return LV_RESULT_OK; }
