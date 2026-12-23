#pragma once
#include <lvgl.h>
#include <stdint.h>

// Multi-page stream deck: Windows stores the configurations; CDC stores one
// RGB565 image + a small SDP3 touch-zone manifest per page in PSRAM.
// LVGL owns one stable display canvas. Tab switches copy from the cached page
// into that canvas, so CDC replacements can never free a displayed pointer.
namespace streamdeck {
using ButtonCallback = void (*)(uint8_t pageId, uint16_t buttonId, bool longPress);
void begin(lv_obj_t *screen, int barHeight, ButtonCallback cb);
void poll();
void setVisible(bool visible);
int pageCount();
uint8_t pageIdAt(int index);
const char *pageNameAt(int index);
uint8_t pageNavStyleAt(int index);
const uint8_t *pageNavIconAt(int index);
uint8_t selectedPage();
bool selectPage(uint8_t id); // local tab switch; no USB transfer
// Phone-style finger following on the Stream Deck content only.
// dragSwipe is called from the main LVGL loop (never from a USB callback).
bool swipeVisualAvailable();
void dragSwipe(int dx);
bool settleSwipe(int direction); // false if no visual animation; 0 = spring back
void tickSwipe();
int takeCompletedSwipe(); // returns direction only after visual settle completes
void setButtonStatus(uint8_t pageId, uint16_t buttonId, uint8_t state, const char *tag);
void clearButtonStatuses(); // host disappeared - never display stale recording status
// Stage 8.3: dynamic per-button RGB565 overlays in PSRAM, never modify the
// canonical cached page image. All calls run on the Arduino/LVGL loop thread.
enum class PatchResult : uint8_t { Ok, Invalid, NoMemory };
PatchResult setImagePatch(uint8_t pageId, uint16_t buttonId,
                          uint16_t x, uint16_t y, uint16_t w, uint16_t h,
                          const uint8_t *pixels, uint32_t bytes);
PatchResult clearImagePatch(uint8_t pageId, uint16_t buttonId);

// Returns true for a local macro even if its asset is temporarily unavailable.
uint16_t holdButtonAt(int x, int y); // deck-local coordinates, 0 when no hold macro
bool localMacro(uint8_t page, uint16_t button, const uint8_t *&data, uint32_t &length);
bool ready();
uint32_t listRevision(); // changes when top-bar tabs need rebuilding
}
