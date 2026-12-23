#include "streamdeck.h"
#include "deck_protocol.h"
#include "macro_vm.h"
#include "cdc_assets.h"
#include <Arduino.h>
#include <esp_heap_caps.h>
#include <string.h>
#include <initializer_list>

namespace streamdeck {
namespace {
struct Page {
  deck_proto::Manifest manifest{};
  uint32_t manifestCrc = 0;
  bool ready = false;
};
static Page pages[deck_proto::MAX_PAGES];
static uint8_t pageIds[deck_proto::MAX_PAGES] = {};
static uint8_t navStyles[deck_proto::MAX_PAGES] = {};
// Navigation artwork lives in PSRAM, not scarce internal DRAM.
static uint8_t (*navPixels)[deck_proto::NAV_ICON_BYTES] = nullptr;
static deck_proto::Index *indexScratch = nullptr;
static int count = 0;
static uint32_t indexCrc = 0, revision = 0;
static uint32_t nextScanMs = 0;
static uint8_t activePageId = 0;
static uint32_t visibleManifestCrc = 0;
static bool loaded = false;
static bool waitingForIndex = true;
static lv_obj_t *root = nullptr, *canvas = nullptr, *hitLayer = nullptr, *hint = nullptr;
static uint8_t *canvasPixels = nullptr;
// One adjacent page is rendered in PSRAM for finger-following transitions.
// No frame-sized buffers are allocated in internal DRAM.
static lv_obj_t *neighbourCanvas = nullptr;
static uint8_t *neighbourPixels = nullptr;
static int neighbourIndex = -1;
static int swipeOffset = 0;
static bool swipeAnimating = false;
static uint32_t swipeAnimStart = 0;
static int swipeAnimFrom = 0, swipeAnimTo = 0;
static int swipeCompletedDirection = 0;
static int swipeCommitDirection = 0;
constexpr uint32_t SWIPE_SETTLE_MS = 170;

static ButtonCallback onButton = nullptr;

struct LiveState { uint8_t pageId = 0, state = 0; uint16_t buttonId = 0; char tag[15] = {}; };
static LiveState live[deck_proto::MAX_PAGES * deck_proto::MAX_BUTTONS] = {};
static lv_obj_t *badges[deck_proto::MAX_BUTTONS] = {};
static lv_obj_t *badgeText[deck_proto::MAX_BUTTONS] = {};
static uint16_t renderedIds[deck_proto::MAX_BUTTONS] = {};
static int renderedCount = 0;

// A bounded pool of overlays: replacing one button frees its previous image.
// 64 overlays and 1 MiB is a deliberate limit to avoid PSRAM exhaustion.
constexpr int MAX_PATCHES = 64;
constexpr uint32_t MAX_PATCH_MEMORY = 1024 * 1024;
struct Patch {
  uint8_t page = 0;
  uint16_t button = 0, x = 0, y = 0, w = 0, h = 0;
  uint8_t *pixels = nullptr;
  uint32_t bytes = 0;
};
static Patch patches[MAX_PATCHES];
static uint32_t patchMemory = 0;
static Patch *findPatch(uint8_t page, uint16_t button) {
  for (auto &p : patches) if (p.pixels && p.page == page && p.button == button) return &p;
  return nullptr;
}
static const deck_proto::Button *findButton(uint8_t page, uint16_t id) {
  for (int i=0; i<count; ++i)
    if (pageIds[i] == page && pages[i].ready)
      for (int j=0; j<pages[i].manifest.count; ++j)
        if (pages[i].manifest.buttons[j].id == id) return &pages[i].manifest.buttons[j];
  return nullptr;
}
static void clearPagePatches(uint8_t page) {
  for (auto &p : patches) if (p.pixels && p.page == page) {
    patchMemory -= p.bytes;
    heap_caps_free(p.pixels);
    p = Patch{};
  }
}
static void overlayForPage(uint8_t page) {
  if (!canvasPixels) return;
  // Paint in manifest button order so overlapping zones are deterministic.
  for (int i=0; i<count; ++i) if (pageIds[i] == page) {
    const auto &m=pages[i].manifest;
    for (int j=0; j<m.count; ++j) {
      const auto &b=m.buttons[j];
      Patch *p=findPatch(page,b.id);
      if (p && p->x==b.x && p->y==b.y && p->w==b.w && p->h==b.h)
        deck_proto::blit565(canvasPixels,deck_proto::WIDTH,deck_proto::HEIGHT,
                            p->pixels,p->w,p->h,p->x,p->y);
    }
  }
}
static void redrawPatchArea(uint8_t page, uint16_t button) {
  if (activePageId != page || !loaded || !canvasPixels || !canvas) return;
  const auto *b=findButton(page,button);
  if (!b) return;
  for (int i=0;i<count;++i) if (pageIds[i]==page) {
    cdc_assets::AssetView base{};
    if (!cdc_assets::getAsset(pages[i].manifest.backgroundId,base) ||
        base.length != deck_proto::IMAGE_BYTES) return;
    // Restore the old rectangle from the immutable source, then reapply every
    // overlay (including partially overlapping neighbours). No LVGL object churn.
    for (uint32_t row=0;row<b->h;++row) {
      size_t offset=((size_t)(b->y+row)*deck_proto::WIDTH+b->x)*2;
      memcpy(canvasPixels+offset,base.data+offset,(size_t)b->w*2);
    }
    overlayForPage(page);
    lv_obj_invalidate(canvas);
    return;
  }
}


static int findPage(uint8_t id);
// Read the page's immutable RGB565 artwork into the second PSRAM canvas.
// Flat SDP3 pages contain captions and button artwork in their background.
// Dynamic plugin images are copied over it, matching the active canvas.
static bool renderNeighbour(int index) {
  if (index < 0 || index >= count || !neighbourPixels || !pages[index].ready) return false;
  const auto &m = pages[index].manifest;
  cdc_assets::AssetView image{};
  if (!cdc_assets::getAsset(m.backgroundId, image) ||
      image.length != deck_proto::IMAGE_BYTES || image.crc != m.backgroundCrc) return false;
  memcpy(neighbourPixels, image.data, deck_proto::IMAGE_BYTES);
  if (!m.flat) {
    for (int i=0; i<m.count; ++i) {
      const auto &b=m.buttons[i];
      cdc_assets::AssetView icon{};
      if (!cdc_assets::getAsset(b.assetId, icon) || icon.crc != b.crc ||
          icon.length != (uint32_t)b.w*b.h*2 ||
          !deck_proto::blit565(neighbourPixels,deck_proto::WIDTH,deck_proto::HEIGHT,
                               icon.data,b.w,b.h,b.x,b.y)) return false;
    }
  }
  for (int i=0; i<m.count; ++i) {
    const auto &b=m.buttons[i];
    Patch *patch=findPatch(m.pageId,b.id);
    if (patch && patch->x == b.x && patch->y == b.y && patch->w == b.w && patch->h == b.h)
      deck_proto::blit565(neighbourPixels,deck_proto::WIDTH,deck_proto::HEIGHT,
                          patch->pixels,patch->w,patch->h,patch->x,patch->y);
  }
  lv_obj_invalidate(neighbourCanvas);
  return true;
}
static void placeSwipe(int offset) {
  swipeOffset = offset;
  // Never move the top navigation. Keep the hit regions attached to their art;
  // short-click events are independently suppressed by the touch handler.
  lv_obj_set_x(canvas, offset);
  lv_obj_set_x(hitLayer, offset);
  if (neighbourCanvas && neighbourIndex >= 0) {
    lv_obj_set_x(neighbourCanvas, offset + (neighbourIndex > findPage(activePageId) ? deck_proto::WIDTH : -deck_proto::WIDTH));
    lv_obj_remove_flag(neighbourCanvas, LV_OBJ_FLAG_HIDDEN);
  }
}
static void clearSwipeVisual() {
  swipeAnimating = false;
  swipeOffset = 0;
  neighbourIndex = -1;
  if (canvas) lv_obj_set_x(canvas, 0);
  if (hitLayer) lv_obj_set_x(hitLayer, 0);
  if (neighbourCanvas) lv_obj_add_flag(neighbourCanvas, LV_OBJ_FLAG_HIDDEN);
}
static LiveState *findLive(uint8_t pageId, uint16_t buttonId) {
  for (auto &entry : live)
    if (entry.pageId == pageId && entry.buttonId == buttonId) return &entry;
  return nullptr;
}
static void drawBadge(int i, uint8_t state, const char *tag) {
  if (i < 0 || i >= renderedCount || !badges[i] || !badgeText[i]) return;
  lv_obj_t *badge = badges[i], *label = badgeText[i];
  lv_obj_set_style_border_width(badge, state ? 2 : 0, 0);
  uint32_t color = state == 1 ? 0x42DC86 : state == 3 ? 0x9CA3AF : 0x475569;
  if (state == 1 && (strcmp(tag, "REC") == 0 || strcmp(tag, "LIVE") == 0 || strcmp(tag, "MUTED") == 0))
    color = 0xFF5151;
  lv_obj_set_style_border_color(badge, lv_color_hex(color), 0);
  lv_label_set_text(label, tag);
  lv_obj_set_hidden(label, !tag[0]);
  lv_obj_set_style_bg_opa(label, tag[0] ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
  lv_obj_set_style_bg_color(label, lv_color_hex(0x172438), 0);
  lv_obj_set_style_text_color(label, lv_color_hex(color), 0);
}


// One gesture, one callback, after release. Long press is an override only.
static bool buttonLongPress = false;
static void buttonClick(lv_event_t *e) {
  const auto code=lv_event_get_code(e);
  if(code==LV_EVENT_PRESSED || code==LV_EVENT_PRESS_LOST){buttonLongPress=false;return;}
  if(code==LV_EVENT_LONG_PRESSED){buttonLongPress=true;return;}
  // Preserve the old short-click path. CLICKED also follows long press,
  // but must not dispatch a second event for ordinary taps.
  if(code==LV_EVENT_SHORT_CLICKED || (code==LV_EVENT_CLICKED && buttonLongPress)){
    const bool longPress=code==LV_EVENT_CLICKED;buttonLongPress=false;
    if(loaded && onButton) onButton(activePageId,(uint16_t)(uintptr_t)lv_event_get_user_data(e),longPress);
  }
}
static void setHint(const char *message) {
  if (!hint) return;
  lv_label_set_text(hint, message);
  lv_obj_set_hidden(hint, false);
}
static bool render(const Page &page) {
  if (!canvasPixels) return false;
  cdc_assets::AssetView image;
  const auto &m = page.manifest;
  if (!cdc_assets::getAsset(m.backgroundId, image) ||
      image.length != deck_proto::IMAGE_BYTES || image.crc != m.backgroundCrc) return false;
  memcpy(canvasPixels, image.data, deck_proto::IMAGE_BYTES);
  if (!m.flat) {
    for (int i = 0; i < m.count; ++i) {
      const auto &b = m.buttons[i];
      cdc_assets::AssetView icon;
      if (!cdc_assets::getAsset(b.assetId, icon) || icon.crc != b.crc ||
          icon.length != (uint32_t)b.w * b.h * 2 ||
          !deck_proto::blit565(canvasPixels, deck_proto::WIDTH, deck_proto::HEIGHT,
                               icon.data, b.w, b.h, b.x, b.y)) return false;
    }
  }
  // Render immutable page, then overlay any plugin artwork cached in PSRAM.
  overlayForPage(m.pageId);
  // The canvas pixel storage is permanent and is never owned by CDC's asset cache.
  buttonLongPress=false;
  lv_obj_clean(hitLayer);
  renderedCount = m.count;
  for (int i = 0; i < m.count; ++i) {
    const auto &b = m.buttons[i];
    lv_obj_t *hit = lv_obj_create(hitLayer);
    lv_obj_remove_style_all(hit);
    lv_obj_set_pos(hit, b.x, b.y);
    lv_obj_set_size(hit, b.w, b.h);
    lv_obj_set_clickable(hit, true);
    lv_obj_set_scrollable(hit, false);
    for(auto ev:{LV_EVENT_PRESSED,LV_EVENT_PRESS_LOST,LV_EVENT_LONG_PRESSED,LV_EVENT_SHORT_CLICKED,LV_EVENT_CLICKED})
      lv_obj_add_event_cb(hit,buttonClick,ev,(void *)(uintptr_t)b.id);
    renderedIds[i] = b.id;
    lv_obj_t *border = lv_obj_create(hit);
    lv_obj_remove_style_all(border);
    lv_obj_set_pos(border, 0, 0);
    lv_obj_set_size(border, b.w, b.h);
    lv_obj_set_style_radius(border, 5, 0);
    lv_obj_set_clickable(border, false);
    lv_obj_set_scrollable(border, false);
    lv_obj_t *statusLabel = lv_label_create(border);
    lv_obj_set_style_text_font(statusLabel, &lv_font_montserrat_12, 0);
    lv_obj_set_style_pad_hor(statusLabel, 3, 0);
    lv_obj_set_style_pad_ver(statusLabel, 1, 0);
    lv_obj_align(statusLabel, LV_ALIGN_TOP_RIGHT, -2, 2);
    lv_obj_set_clickable(statusLabel, false);
    badges[i] = border;
    badgeText[i] = statusLabel;
    const LiveState *state = findLive(m.pageId, b.id);
    drawBadge(i, state ? state->state : 0, state ? state->tag : "");
    if (m.flat && (b.flags & deck_proto::LABEL_ON_DEVICE) && b.label[0]) {
      lv_obj_t *label = lv_label_create(hit);
      lv_label_set_text(label, b.label);
      lv_obj_set_width(label, b.w - 4);
      lv_label_set_long_mode(label, LV_LABEL_LONG_CLIP);
      lv_obj_set_style_text_align(label, LV_TEXT_ALIGN_CENTER, 0);
      lv_obj_set_style_text_color(label, lv_color_white(), 0);
      lv_obj_set_style_text_font(label, &lv_font_montserrat_12, 0);
      // Same rule as DeckArt.ButtonBitmap() on Windows:
      // image-backed buttons have bottom captions; text-only buttons are centred.
      if (b.flags & deck_proto::LABEL_CENTER)
        lv_obj_align(label, LV_ALIGN_CENTER, 0, 0);
      else
        lv_obj_align(label, LV_ALIGN_BOTTOM_MID, 0, -2);
      lv_obj_set_clickable(label, false);
    }
  }
  lv_obj_invalidate(canvas);
  lv_obj_set_hidden(hint, true);
  return true;
}
static int findPage(uint8_t id) {
  for (int i = 0; i < count; ++i) if (pageIds[i] == id) return i;
  return -1;
}
static bool validPageAsset(uint8_t id, Page &out) {
  cdc_assets::AssetView raw;
  const uint32_t manifestId = deck_proto::pageManifestId(id);
  if (!cdc_assets::getAsset(manifestId, raw)) return false;
  // Already validated immutable asset; avoid rechecking every macro CRC on each scan.
  for (int i=0;i<count;++i) if (pageIds[i]==id && pages[i].ready && pages[i].manifestCrc==raw.crc) {
    out=pages[i]; return true;
  }
  deck_proto::Manifest m{};
  if (!deck_proto::decode(raw.data, raw.length, m) || !m.flat || m.pageId != id) return false;
  cdc_assets::AssetView image;
  if (!cdc_assets::getAsset(m.backgroundId, image) ||
      image.length != deck_proto::IMAGE_BYTES || image.crc != m.backgroundCrc) return false;
  out.manifest = m; out.manifestCrc = raw.crc; out.ready = true;
  return true;
}
static void refresh() {
  cdc_assets::AssetView rawIndex;
  if (cdc_assets::getAsset(deck_proto::INDEX_ID, rawIndex)) {
    if (!indexScratch) indexScratch = (deck_proto::Index *)heap_caps_malloc(
        sizeof(deck_proto::Index), MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    if (!navPixels) navPixels = (uint8_t (*)[deck_proto::NAV_ICON_BYTES])heap_caps_malloc(
        deck_proto::MAX_PAGES * deck_proto::NAV_ICON_BYTES, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    if (!indexScratch || !navPixels) return;
    auto &idx = *indexScratch;
    if (!deck_proto::decodeIndex(rawIndex.data, rawIndex.length, idx)) return;
    if (rawIndex.crc != indexCrc) {
      // The index is committed LAST by Windows. Never advertise an incomplete page.
      static Page incoming[deck_proto::MAX_PAGES]; // avoid exhausting Arduino loop stack
      // Restore the selected page first; keep manifest entries in index order.
      for (int pass = -1; pass < idx.count; ++pass) {
        int i = pass < 0 ? -1 : pass;
        if (pass < 0) {
          for (int k = 0; k < idx.count; ++k)
            if (idx.pages[k] == idx.selectedPage) { i = k; break; }
        }
        if (i < 0 || (pass >= 0 && idx.pages[i] == idx.selectedPage)) continue;
        if (!validPageAsset(idx.pages[i], incoming[i])) return;
      }
      bool changed = count != idx.count;
      for (int i = 0; i < idx.count; ++i) {
        if (i >= count || pageIds[i] != idx.pages[i] ||
            strcmp(pages[i].manifest.name, incoming[i].manifest.name) != 0) changed = true;
      }
      // Remove overlays for pages that no longer have a visible index entry.
      // They will be rehydrated by Windows if/when the page becomes visible.
      for (int j = 0; j < count; ++j) {
        bool stillVisible = false;
        for (int i = 0; i < idx.count; ++i)
          if (pageIds[j] == idx.pages[i]) { stillVisible = true; break; }
        if (!stillVisible) clearPagePatches(pageIds[j]);
      }
      // Drop overlays only if a page's underlying manifest changed. This
      // prevents old plugin artwork surviving an edited/replaced deck while
      // preserving overlays across ordinary local tab switches.
      for (int i = 0; i < idx.count; ++i) {
        for (int j = 0; j < count; ++j)
          if (pageIds[j] == idx.pages[i] &&
              pages[j].manifestCrc != incoming[i].manifestCrc)
            clearPagePatches(idx.pages[i]);
      }
      count = idx.count;
      for (int i = 0; i < count; ++i) { pageIds[i] = idx.pages[i]; pages[i] = incoming[i]; }
      for (int i = 0; i < count; ++i) {
        navStyles[i] = idx.display[i];
        memcpy(navPixels[i], idx.icons[i], deck_proto::NAV_ICON_BYTES);
      }
      // Even a navigation-only index edit must rebuild the LVGL tab bar.
      ++revision;
      indexCrc = rawIndex.crc;
      waitingForIndex = false;
      if (changed) ++revision;
      activePageId = idx.selectedPage;
      visibleManifestCrc = 0; // the newly committed index may replace a page
    } else {
      // Save & Sync can replace individual images/manifests without changing the index.
      for (int i = 0; i < count; ++i) {
        Page next;
        if (validPageAsset(pageIds[i], next) && pages[i].manifestCrc != next.manifestCrc) {
          clearPagePatches(pageIds[i]);
          if (strcmp(pages[i].manifest.name, next.manifest.name) != 0) ++revision;
          pages[i] = next;
          if (activePageId == pageIds[i]) visibleManifestCrc = 0;
        }
      }
    }
  } else if (waitingForIndex) {
    // Compatibility with the old, single-page SDP1/SDP2 uploader.
    cdc_assets::AssetView legacy;
    if (cdc_assets::getAsset(deck_proto::MANIFEST_ID, legacy)) {
      deck_proto::Manifest m;
      if (deck_proto::decode(legacy.data, legacy.length, m)) {
        cdc_assets::AssetView bg;
        if (cdc_assets::getAsset(m.backgroundId, bg) &&
            bg.length == deck_proto::IMAGE_BYTES && bg.crc == m.backgroundCrc) {
          bool valid = true;
          for (int i = 0; i < m.count; ++i) {
            cdc_assets::AssetView img;
            if (!cdc_assets::getAsset(m.buttons[i].assetId, img) ||
                img.crc != m.buttons[i].crc || img.length != (uint32_t)m.buttons[i].w * m.buttons[i].h * 2) valid = false;
          }
          if (valid && (count != 1 || pages[0].manifestCrc != legacy.crc)) {
            count = 1; pageIds[0] = m.pageId;
            pages[0].manifest = m; pages[0].manifestCrc = legacy.crc;
            pages[0].ready = true;
            activePageId = m.pageId;
            visibleManifestCrc = 0;
            ++revision;
          }
        }
      }
    }
  }
  int current = findPage(activePageId);
  if (current >= 0 && pages[current].ready &&
      (!loaded || visibleManifestCrc != pages[current].manifestCrc)) {
    if (render(pages[current])) { loaded = true; visibleManifestCrc = pages[current].manifestCrc; }
  }
}
} // namespace

void begin(lv_obj_t *screen, int barHeight, ButtonCallback cb) {
  onButton = cb;
  root = lv_obj_create(screen);
  lv_obj_remove_style_all(root);
  lv_obj_set_pos(root, 0, barHeight);
  lv_obj_set_size(root, deck_proto::WIDTH, deck_proto::HEIGHT);
  lv_obj_set_scrollable(root, false);
  lv_obj_set_style_bg_opa(root, LV_OPA_COVER, 0);
  lv_obj_set_style_bg_color(root, lv_color_hex(0x1B263A), 0);
  canvasPixels = (uint8_t *)heap_caps_malloc(deck_proto::IMAGE_BYTES, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
  if (canvasPixels) {
    memset(canvasPixels, 0, deck_proto::IMAGE_BYTES);
    canvas = lv_canvas_create(root);
    lv_canvas_set_buffer(canvas, canvasPixels, deck_proto::WIDTH, deck_proto::HEIGHT, LV_COLOR_FORMAT_RGB565);
    lv_obj_set_pos(canvas, 0, 0);
    lv_obj_set_clickable(canvas, false);
  }
  neighbourPixels = (uint8_t *)heap_caps_malloc(deck_proto::IMAGE_BYTES, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
  if (neighbourPixels) {
    neighbourCanvas = lv_canvas_create(root);
    lv_canvas_set_buffer(neighbourCanvas, neighbourPixels, deck_proto::WIDTH,
                         deck_proto::HEIGHT, LV_COLOR_FORMAT_RGB565);
    lv_obj_add_flag(neighbourCanvas, LV_OBJ_FLAG_HIDDEN);
    lv_obj_set_clickable(neighbourCanvas, false);
  }
  hitLayer = lv_obj_create(root);
  lv_obj_remove_style_all(hitLayer);
  lv_obj_set_size(hitLayer, deck_proto::WIDTH, deck_proto::HEIGHT);
  lv_obj_set_pos(hitLayer, 0, 0);
  lv_obj_set_clickable(hitLayer, false);
  lv_obj_set_scrollable(hitLayer, false);
  hint = lv_label_create(root);
  lv_label_set_text(hint, "Waiting for sync...\nPlease make sure EmojiPad Tray is running");
  lv_obj_set_style_text_align(hint, LV_TEXT_ALIGN_CENTER, 0);
  lv_obj_center(hint);
  if (!canvasPixels) setHint("Not enough PSRAM for Stream Deck canvas");
  lv_obj_set_hidden(root, true);
}
void poll() {
  if (!root || (int32_t)(millis() - nextScanMs) < 0) return;
  nextScanMs = millis() + 200;
  if (!swipeAnimating && swipeOffset == 0) refresh();
}
void setVisible(bool visible) {
  if (!visible) clearSwipeVisual();
  if (root) lv_obj_set_hidden(root, !visible);
}
int pageCount() { return count; }
uint8_t pageIdAt(int index) { return index >= 0 && index < count ? pageIds[index] : 0; }
uint8_t pageNavStyleAt(int index) { return index >= 0 && index < count ? navStyles[index] : 0; }
const uint8_t *pageNavIconAt(int index) { return navPixels && index >= 0 && index < count ? navPixels[index] : nullptr; }
const char *pageNameAt(int index) { return index >= 0 && index < count ? pages[index].manifest.name : ""; }
uint16_t holdButtonAt(int x,int y) {
  if(!loaded||swipeAnimating||swipeOffset!=0)return 0;
  int index=findPage(activePageId); if(index<0)return 0;
  const auto &m=pages[index].manifest;
  for(unsigned i=0;i<m.count;++i) {
    const auto &b=m.buttons[i];
    if(x>=b.x&&y>=b.y&&x<b.x+b.w&&y<b.y+b.h) {
      const uint8_t *data=nullptr;uint32_t len=0;
      if(localMacro(activePageId,b.id,data,len)&&data&&len>=macro_vm::HEADER&&data[4]>=3&&data[5]==2)return b.id;
    }
  }
  return 0;
}
bool localMacro(uint8_t page, uint16_t button, const uint8_t *&data, uint32_t &length) {
  data=nullptr; length=0;
  const auto *b=findButton(page,button);
  if (!b || !(b->flags & deck_proto::LOCAL_MACRO)) return false;
  cdc_assets::AssetView raw;
  if (!cdc_assets::getAsset(deck_proto::pageManifestId(page),raw) || raw.crc!=visibleManifestCrc ||
      b->macroOffset>raw.length || raw.length-b->macroOffset<macro_vm::HEADER) return true;
  const uint8_t *p=raw.data+b->macroOffset;
  uint32_t n=macro_vm::u32(p+8);
  if (n<=raw.length-b->macroOffset && n<=macro_vm::MAX_BYTES) { data=p; length=n; }
  return true;
}
uint8_t selectedPage() { return activePageId; }
bool selectPage(uint8_t id) {
  clearSwipeVisual();
  int i = findPage(id);
  if (i < 0 || !pages[i].ready) return false;
  uint8_t previous = activePageId;
  activePageId = id;
  // The UI stays stable if a transient image upload is in progress.
  if (render(pages[i])) { loaded = true; visibleManifestCrc = pages[i].manifestCrc; return true; }
  activePageId = previous;
  return false;
}
bool swipeVisualAvailable() { return neighbourCanvas != nullptr; }
void dragSwipe(int dx) {
  if (!loaded || !root || !canvas || !hitLayer || swipeAnimating || !neighbourCanvas) return;
  if (dx > deck_proto::WIDTH) dx = deck_proto::WIDTH;
  if (dx < -deck_proto::WIDTH) dx = -deck_proto::WIDTH;
  const int current = findPage(activePageId);
  if (current < 0) return;
  const int target = current + (dx < 0 ? 1 : -1);
  if (!dx) { placeSwipe(0); return; }
  if (target < 0 || target >= count || !pages[target].ready) {
    // Resist a drag beyond the first or last visible deck.
    neighbourIndex = -1;
    if (neighbourCanvas) lv_obj_add_flag(neighbourCanvas, LV_OBJ_FLAG_HIDDEN);
    placeSwipe(dx / 5);
    return;
  }
  if (neighbourIndex != target) {
    if (!renderNeighbour(target)) return;
    neighbourIndex = target;
  }
  placeSwipe(dx);
}
bool settleSwipe(int direction) {
  if (!swipeOffset || !canvas || swipeAnimating) return false;
  const int current = findPage(activePageId);
  const int target = current + direction;
  const bool valid = direction != 0 && current >= 0 && target >= 0 &&
                     target < count && neighbourIndex == target && pages[target].ready;
  swipeCommitDirection = valid ? direction : 0;
  swipeAnimFrom = swipeOffset;
  swipeAnimTo = valid ? (direction > 0 ? -deck_proto::WIDTH : deck_proto::WIDTH) : 0;
  swipeAnimStart = millis();
  swipeAnimating = true;
  return true;
}
void tickSwipe() {
  if (!swipeAnimating) return;
  uint32_t elapsed = millis() - swipeAnimStart;
  if (elapsed >= SWIPE_SETTLE_MS) {
    placeSwipe(swipeAnimTo);
    swipeAnimating = false;
    swipeCompletedDirection = swipeCommitDirection;
    if (!swipeCommitDirection) clearSwipeVisual();
    return;
  }
  // Cubic ease-out, using integer arithmetic on the 480px travel distance.
  const int32_t remain = (int32_t)(SWIPE_SETTLE_MS - elapsed);
  const int32_t total = (int32_t)SWIPE_SETTLE_MS * SWIPE_SETTLE_MS * SWIPE_SETTLE_MS;
  const int32_t factor = (int32_t)(((int64_t)remain * remain * remain * 1024) / total);
  const int offset = swipeAnimTo + (int)(((int64_t)(swipeAnimFrom - swipeAnimTo) * factor) / 1024);
  placeSwipe(offset);
}
int takeCompletedSwipe() {
  const int direction = swipeCompletedDirection;
  swipeCompletedDirection = 0;
  return direction;
}
bool ready() { return loaded; }
uint32_t listRevision() { return revision; }
void setButtonStatus(uint8_t pageId, uint16_t buttonId, uint8_t state, const char *tag) {
  if (!pageId || !buttonId || state > 3) return;
  LiveState *entry = findLive(pageId, buttonId);
  if (!entry) {
    for (auto &candidate : live) {
      if (candidate.pageId == 0) { entry = &candidate; break; }
    }
  }
  if (!entry) return; // bounded, never allocate on HID input
  entry->pageId = pageId; entry->buttonId = buttonId; entry->state = state;
  strlcpy(entry->tag, tag ? tag : "", sizeof(entry->tag));
  if (activePageId != pageId) return;
  for (int i = 0; i < renderedCount; ++i)
    if (renderedIds[i] == buttonId) { drawBadge(i, state, entry->tag); break; }
}
void clearButtonStatuses() {
  memset(live, 0, sizeof live);
  for (int i = 0; i < renderedCount; ++i) drawBadge(i, 0, "");
}
}

namespace streamdeck {
PatchResult setImagePatch(uint8_t page, uint16_t button,
                          uint16_t x, uint16_t y, uint16_t w, uint16_t h,
                          const uint8_t *data, uint32_t bytes) {
  const auto *b=findButton(page,button);
  if (!b || !data || !w || !h || b->x!=x || b->y!=y || b->w!=w || b->h!=h ||
      (uint32_t)w*h*2 != bytes || bytes > 256*1024) return PatchResult::Invalid;
  Patch *slot=findPatch(page,button);
  if (!slot) {
    for (auto &candidate:patches) if (!candidate.pixels) { slot=&candidate;break; }
  }
  if (!slot || patchMemory - slot->bytes + bytes > MAX_PATCH_MEMORY)
    return PatchResult::NoMemory;
  // Live sensors usually produce the same-sized rectangle every update.
  // Reuse its PSRAM allocation to avoid fragmentation over days/weeks.
  if (slot->pixels && slot->bytes == bytes && slot->x == x &&
      slot->y == y && slot->w == w && slot->h == h) {
    memcpy(slot->pixels, data, bytes);
    redrawPatchArea(page, button);
    return PatchResult::Ok;
  }
  // Allocate before freeing the old patch: failed updates leave it unchanged.
  uint8_t *copy=(uint8_t*)heap_caps_malloc(bytes,MALLOC_CAP_SPIRAM|MALLOC_CAP_8BIT);
  if (!copy) return PatchResult::NoMemory;
  memcpy(copy,data,bytes);
  uint32_t old=slot->bytes;
  if (slot->pixels) heap_caps_free(slot->pixels);
  *slot={page,button,x,y,w,h,copy,bytes};
  patchMemory=patchMemory-old+bytes;
  redrawPatchArea(page,button);
  return PatchResult::Ok;
}
PatchResult clearImagePatch(uint8_t page, uint16_t button) {
  Patch *slot=findPatch(page,button);
  if (!slot) return findButton(page,button) ? PatchResult::Ok : PatchResult::Invalid;
  uint32_t old=slot->bytes;
  heap_caps_free(slot->pixels);
  *slot=Patch{};
  patchMemory-=old;
  redrawPatchArea(page,button);
  return PatchResult::Ok;
}
} // namespace streamdeck
