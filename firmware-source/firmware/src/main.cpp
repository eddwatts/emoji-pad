#include "host_standby.h"
// Emoji Pad — milestone 1
// JC4827W543C: Favourites home + emoji catalogue + auto-clicker page, USB composite
// (keyboard + mouse + vendor HID). Emoji go to the tray app over vendor HID,
// which injects them as Unicode; the clicker is a plain USB mouse.

#include <Arduino.h>
#include <FS.h>  // Ensure core FS dependency is discovered for ESP32 USB library
#include <Arduino_GFX_Library.h>
#include <Preferences.h>
#include <esp_system.h>
#include <esp_task_wdt.h>
#include <esp_heap_caps.h>
#include <lvgl.h>
#include <lvgl_private.h>  // lv_image_decoder_dsc_t is private in LVGL 9.6; needed for tile prefetch
#include "USB.h"
#include "USBHIDKeyboard.h"
#include "USBHIDMouse.h"
#include "pad_vendor_hid.h"
#include "pad_telemetry_hid.h"
#include "status_dashboard.h"
#include "history_graph.h"
#include "stats_history_api.h"
#include "cable_gap.h"
#include "esp32-hal-tinyusb.h" // usb_persist_restart(RESTART_BOOTLOADER) on ESP32-S3

#include "board.h"
#include "clicker.h"
#include "builtin_emoji.h"
#include "favs.h"
#include "safe_touch.h"
#ifndef TOUCH_XPT2046
#include <Wire.h>
#endif
#include "cdc_assets.h"
#include "sd_asset_cache.h"
#include "streamdeck.h"
#include "deck_protocol.h"
#include "deck_swipe.h"
#include "deck_view_report.h"
#include "macro_vm.h"
#include "tusb.h"
#include "firmware_build.h"

// ---------------- hardware ----------------
static Arduino_DataBus *bus = new Arduino_ESP32QSPI(LCD_CS, LCD_SCK, LCD_D0, LCD_D1, LCD_D2, LCD_D3);
static Arduino_GFX *gfx = new Arduino_NV3041A(bus, GFX_NOT_DEFINED, 0 /* rotation */, true /* IPS */);
#ifdef TOUCH_XPT2046
static safe_touch::Touch tp;
#else
static safe_touch::Touch tp(TP_SDA, TP_SCL, TP_INT, TP_RST, LCD_W, LCD_H);
#endif

// Constructed as globals on purpose: HID devices register their report descriptors
// in their constructors, which must happen before USB enumerates (CDC-on-boot starts it pre-setup)
USBHIDKeyboard Keyboard;  // local macro keyboard; same USB descriptor as Stage 10.11
USBHIDMouse Mouse;
PadVendorHID Vendor;
PadTelemetryHID Telemetry;
static_assert(PROTO_REPORT_LEN == PadVendorHID::kReportLength, "Vendor HID report length changed");

static Preferences prefs;

// Crash diagnosis survives software/panic/watchdog resets (no flash writes).
// Serial over native USB can vanish during a crash; the following boot prints
// both the ESP-IDF reset reason and the last operation entered in loop().
RTC_NOINIT_ATTR static uint32_t crashMagic;
RTC_NOINIT_ATTR static uint32_t crashStage;
RTC_NOINIT_ATTR static uint32_t crashUptimeMs;
RTC_NOINIT_ATTR static uint32_t crashBootCount;
constexpr uint32_t CRASH_MAGIC = 0xED06DA7A;
constexpr uint32_t WDT_TIMEOUT_MS = 12000;
static bool watchdogEnabled = false;
static esp_reset_reason_t bootResetReason = ESP_RST_UNKNOWN;
static uint32_t previousStage = 0;
static uint32_t previousUptimeMs = 0;
static uint32_t bootCount = 0;
static bool previousDiagnosticValid = false;

static const char *resetReasonName(esp_reset_reason_t r) {
  switch (r) {
    case ESP_RST_POWERON: return "POWERON";
    case ESP_RST_EXT: return "EXTERNAL";
    case ESP_RST_SW: return "SOFTWARE";
    case ESP_RST_PANIC: return "PANIC";
    case ESP_RST_INT_WDT: return "INT_WDT";
    case ESP_RST_TASK_WDT: return "TASK_WDT";
    case ESP_RST_WDT: return "OTHER_WDT";
    case ESP_RST_DEEPSLEEP: return "DEEPSLEEP";
    case ESP_RST_BROWNOUT: return "BROWNOUT";
    case ESP_RST_SDIO: return "SDIO";
    case (esp_reset_reason_t)11: return "USB";
    case (esp_reset_reason_t)12: return "JTAG";
    case (esp_reset_reason_t)13: return "EFUSE";
    case (esp_reset_reason_t)14: return "POWER_GLITCH";
    case (esp_reset_reason_t)15: return "CPU_LOCKUP";
    default: return "UNKNOWN";
  }
}

static const char *stageName(uint32_t s) {
  switch (s) {
    case 1: return "pollHost";
    case 2: return "BOOT button";
    case 3: return "lv_timer_handler";
    case 4: return "prefetchStep";
    case 5: return "delay/loop complete";
    case 6: return "first frame";
    case 7: return "CDC bulk receive";
    case 8: return "Stream Deck image compose";
    case 10: return "setup entered";
    case 11: return "USB CDC init";
    case 12: return "USB HID init";
    case 13: return "USB started";
    case 14: return "LCD init";
    case 15: return "touch/I2C init";
    case 16: return "settings read";
    case 17: return "PSRAM probe";
    case 18: return "LVGL init";
    case 19: return "LVGL buffers";
    case 20: return "LVGL input";
    case 21: return "emoji catalog/favourites";
    case 22: return "UI built";
    case 23: return "watchdog config";
    case 24: return "running";
    case 100: return "requested ROM bootloader";
    default: return "unknown/setup";
  }
}

static void setCrashStage(uint32_t s) {
  crashStage = s;
  crashUptimeMs = millis();
}

static void printBootReason() {
  if (!cdc_assets::claimed()) Serial.printf("FIRMWARE: EmojiPad v%s | built %s | build-id %s\n",
                EMOJIPAD_FIRMWARE_VERSION, EMOJIPAD_BUILD_TIMESTAMP, EMOJIPAD_BUILD_ID);
  if (!cdc_assets::claimed()) Serial.println(EMOJIPAD_BOARD_MARKER);
  if (!cdc_assets::claimed()) Serial.printf("BOOT: reset=%s (%d), previous stage=%s (%lu), last uptime=%lu ms\n",
                resetReasonName(bootResetReason), (int)bootResetReason,
                stageName(previousStage), (unsigned long)previousStage,
                (unsigned long)previousUptimeMs);
}

// Vendor HID diagnostic query, versioned and independent of CDC availability.
// Reset reason + RTC checkpoint are read ONLY on the following successful boot.
static void writeDiagU32(uint8_t *dst, uint32_t v) {
  for (int i = 0; i < 4; ++i) dst[i] = (uint8_t)(v >> (8 * i));
}
static void sendBootDiagnostics() {
  uint8_t msg[PROTO_REPORT_LEN] = {};
  msg[0] = MSG_DIAG_REPLY;
  msg[1] = 2; // version 2 extends the v1 layout without changing existing offsets
  msg[2] = (uint8_t)bootResetReason;
  msg[3] = (uint8_t)previousStage;
  msg[4] = (uint8_t)crashStage;
  msg[5] = (watchdogEnabled ? 1 : 0) | (previousDiagnosticValid ? 2 : 0);
  writeDiagU32(msg + 6, previousUptimeMs);
  writeDiagU32(msg + 10, millis());
  writeDiagU32(msg + 14, heap_caps_get_free_size(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT));
  writeDiagU32(msg + 18, heap_caps_get_minimum_free_size(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT));
  writeDiagU32(msg + 22, ESP.getFreePsram());
  writeDiagU32(msg + 26, bootCount);
  writeDiagU32(msg + 30, safe_touch::i2cErrors());
  // 34..41: NUL-padded firmware version; 42..61: exactly 20 ASCII bytes
  // containing the compile date/time ("Mmm dd yyyy hh:mm:ss").
  // Byte 62 advertises the board independently of the numeric version.
  // HID payload is 63 bytes; all prior offsets stay unchanged.
  strncpy((char *)(msg + 34), EMOJIPAD_FIRMWARE_VERSION, 8);
  memcpy(msg + 42, EMOJIPAD_BUILD_TIMESTAMP, 20);
  msg[62] = EMOJIPAD_BOARD_CODE;
  Vendor.write(msg, sizeof msg);
}

static void configureWatchdog() {
  // Arduino 3.x / ESP-IDF 5: existing Arduino WDT may already be initialised.
  // Subscribe the loop task; feed only after every full successful iteration.
  esp_task_wdt_config_t cfg = {};
  cfg.timeout_ms = WDT_TIMEOUT_MS;
  cfg.idle_core_mask = 0; // do not add any *new* idle-task subscribers
  cfg.trigger_panic = true; // a timeout must actually reset the chip
  esp_err_t err = esp_task_wdt_init(&cfg);
  if (err == ESP_ERR_INVALID_STATE) err = esp_task_wdt_reconfigure(&cfg);
  if (err == ESP_OK) {
    err = esp_task_wdt_add(NULL);
    if (err == ESP_ERR_INVALID_ARG && esp_task_wdt_status(NULL) == ESP_OK)
      err = ESP_OK; // Arduino had already subscribed this task
  }
  watchdogEnabled = err == ESP_OK;
  if (!cdc_assets::claimed()) Serial.printf("WDT: %s, timeout=%lu ms, result=0x%x\n",
                watchdogEnabled ? "armed (loop task)" : "FAILED",
                (unsigned long)WDT_TIMEOUT_MS, (unsigned)err);
}

[[noreturn]] static void fatalBoot(const char *why) {
  if (!cdc_assets::claimed()) Serial.printf("FATAL SETUP: %s; restarting in 5 seconds\n", why);
  delay(5000);
  ESP.restart();
  for (;;) delay(1000);
}

// ---------------- layout ----------------
constexpr int BAR_H = 40;                            // tall enough for finger-sized category tabs
constexpr int COLS = 8, ROWS = 4, PER_PAGE = COLS * ROWS;
// [Clicker] <- [Favourites (home)] -> [Smileys] -> [People] -> ...
constexpr int CLICKER_TILE = 0;
constexpr int FAV_TILE = 1;
constexpr int CAT_FIRST = 2;
constexpr uint32_t SNAP_HOME_MS = 30000;  // idle on a catalogue page -> back to Favourites
static_assert(favs::SLOTS == PER_PAGE, "Favourites fills exactly one page");
constexpr int CELL_W = LCD_W / COLS;                 // 60
constexpr int CELL_H = (LCD_H - BAR_H) / ROWS;       // 58

// Catalogue pages: each category starts on a fresh page so a tab always lands on its own content
struct CatPage { uint8_t cat; uint16_t first; uint8_t count; };
static CatPage catPages[BUILTIN_COUNT];  // worst case: one emoji per page
static int catPageCount = 0;
static int tileCount = 0;

static void planCatalogue() {
  for (int c = 0; c < BUILTIN_CAT_COUNT; c++)
    for (int off = 0; off < BUILTIN_CATS[c].count; off += PER_PAGE)
      catPages[catPageCount++] = {(uint8_t)c, (uint16_t)(BUILTIN_CATS[c].first + off),
                                  (uint8_t)min(PER_PAGE, BUILTIN_CATS[c].count - off)};
  tileCount = CAT_FIRST + catPageCount;
}

static int firstPageOf(int cat) {
  for (int p = 0; p < catPageCount; p++)
    if (catPages[p].cat == cat) return p;
  return 0;
}

// ---------------- state ----------------
static lv_obj_t *tileview, *barHost;
static lv_obj_t *btnStart, *lblStart, *lblSpeed, *lblInfo, *slider, *bmButton, *bmJitter, *swDelay;
static lv_timer_t *countdownTimer = nullptr;
static int countdownLeft = 0;
static char stopReason[48] = "Ready";
static lv_obj_t *favImg[PER_PAGE];
static lv_obj_t *favBtn[PER_PAGE];
static lv_obj_t *favHint[PER_PAGE];
static lv_obj_t *catImg[BUILTIN_COUNT];   // null while the emoji's page isn't built
static lv_obj_t *catStar[BUILTIN_COUNT];
// ~30 catalogue pages x 32 tiles x 4 widgets would be thousands of objects, so only
// pages near the current one exist; the rest are empty tiles until you get close
constexpr int BUILD_PAGES = 2;  // each side of the current page
static lv_obj_t *catTile[BUILTIN_COUNT];
static bool catBuilt[BUILTIN_COUNT];
static lv_obj_t *tabBar;
// Stream Deck shares the existing top bar position and the existing Favourites/Clicker tiles.
// Only the external-artwork page is new; nothing is duplicated from the emoji catalogue.
static lv_obj_t *deckBar = nullptr;
static lv_obj_t *statusTab=nullptr, *statusRoot=nullptr;
static StatusDashboard statusDashboard;
static pad_telemetry::Identities statusIdentities;
static bool statusOpen=false, statusLive=false, statusSeen=false;
static uint32_t statusReceived=0;
static pad_telemetry::Sample statusSample{};
static pcstats::History statusHistory;
static HistoryGraph statusGraph(statusHistory);
static StatsSdLog statusLog;
static pcstats::CableGap statusGap;
static uint8_t statusFaults=0,lastLoggedFaults=0;
static bool lastLoggedGap=false;
static bool statusEverLive=false;
StatsSdLog& statsHistory(){return statusLog;}
bool statsRetention(uint32_t days){
  if(!stats_daily::retention(days)||!statusLog.canRecord())return false;
  if(statusLog.days()==days)return true;
  if(prefs.putUChar("statsDays",uint8_t(days))!=1)return false;
  statusLog.setDays(uint8_t(days));return true;
}
bool statsBaseline(bool clear){
  if(!clear&&(!statusLive||(statusSample.valid&0xc0u)!=0xc0u||statusFaults))return false;
  uint16_t v=clear?0xffff:statusGap.gap();
  if(prefs.putUShort("statsGap",v)!=2)return false;
  statusGap.baseline(v);return true;
}
static stats_sd::Clock statusClock;
static pcstats_ext::CableSample statusCables{};
static bool statusCableSeen=false, historyAllocated=false, statusLogged=false;
static uint32_t lastStatusLog=0, lastGraphRefresh=0, hostnameReceived=0;
static size_t statusHistoryCapacity=0;
static pcstats::HistoryEntry* statusHistoryStorage=nullptr;
static char statusHostname[37]="PC STATUS";
static lv_obj_t *statusHostLabel=nullptr,*statusLogLabel=nullptr,*statusResetDialog=nullptr;
static lv_obj_t* statusUnitLabel=nullptr;
static pcstats_units::TemperatureUnit statusUnit=pcstats_units::TemperatureUnit::Celsius;
static const char* shownStatsLog=nullptr;
static bool statsResetIncludesSd=false;
static void closeStatus();
static lv_obj_t *deckTab[deck_proto::MAX_PAGES + 2] = {};
static lv_obj_t *deckPageLabel[deck_proto::MAX_PAGES] = {};
static uint32_t knownDeckListRevision = 0;
static int shownDeckTabs = 0;
static lv_obj_t *deckNavImage[deck_proto::MAX_PAGES] = {};
static lv_image_dsc_t deckNavImageDesc[deck_proto::MAX_PAGES] = {};
static bool deckMode = false;
static int streamTab = 2;  // 0 = clicker, 1 = favourites, 2+ = cached deck tabs
static int previousEmojiTile = FAV_TILE;

static lv_obj_t *tabBtn[BUILTIN_TAB_COUNT];
constexpr int HOST_W = 40;  // USB status icon at the far left; also the flip-hold target
static lv_obj_t *overlay = nullptr;  // tone picker or flip dialog — at most one at a time
static int toneTarget = -1;
// One skin tone for every tone-capable emoji, like a phone keyboard.
// 0 = default yellow, 1..5 = U+1F3FB..U+1F3FF
static uint8_t globalTone = 0;
static bool flipped = false;  // display + touch rotated 180 (USB on the other side)
static uint32_t lastTouchMs = 0;

static uint32_t hostSeenMs = 0;
static bool hostOnline = false;
static deck_view_report::Reporter deckViewReporter;
// Auto-clicker tab is a parent setting in the tray app. No tray app = no permission,
// so a running clicker can never outlive the app that's watching which window has focus.
static bool clickerEnabled = false;
static lv_obj_t *clickerBody;

static const uint8_t BUTTON_IDS[] = {MOUSE_LEFT, MOUSE_RIGHT, MOUSE_MIDDLE};
static const uint8_t JITTER_PCTS[] = {0, 10, 25};
static const char *BUTTON_MAP[] = {"Left", "Right", "Middle", ""};
static const char *JITTER_MAP[] = {"Steady", "+/-10%", "+/-25%", ""};

// Log scale: linear travel would cram the useful 1-10 CPS range into the first fifth
static float speedFromSlider(int32_t v) { return 0.5f * powf(100.0f, v / 1000.0f); }  // 0.5..50 CPS

// ---------------- forward decls ----------------
static void updateBar();
static void refreshDeckTabs();
static void updateClickerUi();
static void applyClickerEnabled(bool enabled);
static void schedulePrefetch(int tile);
static void buildCatalogPage(lv_obj_t *tile, int page);
static void goToTile(int tile);
static void selectStreamTab(int tab);
static void setPadMode(bool toDeck, bool persist = true);
static void sendDeckButton(uint8_t pageId, uint16_t buttonId,bool longPress);
static bool startLocalMacro(uint8_t pageId,uint16_t buttonId,bool hold,bool overridePrompts=false);

// ======================================================================
// Clicker control (UI side)
// ======================================================================
static bool clickerBusy() { return clicker::running() || countdownTimer != nullptr; }

static void stopClicker(const char *why) {
  clicker::stop();
  if (countdownTimer) {
    lv_timer_delete(countdownTimer);
    countdownTimer = nullptr;
  }
  strlcpy(stopReason, why, sizeof stopReason);
  updateClickerUi();
}

static void countdownCb(lv_timer_t *t) {
  if (--countdownLeft > 0) {
    updateClickerUi();
    return;
  }
  lv_timer_delete(t);
  countdownTimer = nullptr;
  clicker::start();
  updateClickerUi();
}

static void startClicker() {
  if (lv_obj_has_state(swDelay, LV_STATE_CHECKED)) {
    // Gives time to move the cursor onto the target after tapping Start
    countdownLeft = 3;
    countdownTimer = lv_timer_create(countdownCb, 1000, nullptr);
  } else {
    clicker::start();
  }
  updateClickerUi();
}

// ======================================================================
// Host link (vendor HID)
// ======================================================================
static lv_obj_t *toast = nullptr;

static void toastDoneCb(lv_timer_t *) {
  if (toast) lv_obj_delete(toast);
  toast = nullptr;
}

// Short message near the bottom: the bar is all tabs now, so there's no room for text there
static void showToast(const char *msg) {
  if (!toast) {
    toast = lv_label_create(lv_layer_top());
    lv_obj_set_style_bg_opa(toast, LV_OPA_COVER, 0);
    lv_obj_set_style_bg_color(toast, lv_color_hex(0x2A2416), 0);
    lv_obj_set_style_text_color(toast, lv_color_hex(0xFFB65C), 0);
    lv_obj_set_style_radius(toast, 10, 0);
    lv_obj_set_style_pad_hor(toast, 14, 0);
    lv_obj_set_style_pad_ver(toast, 8, 0);
    lv_obj_align(toast, LV_ALIGN_BOTTOM_MID, 0, -10);
    lv_timer_t *t = lv_timer_create(toastDoneCb, 2000, nullptr);
    lv_timer_set_repeat_count(t, 1);
  }
  lv_label_set_text(toast, msg);
}

// All macro state lives on the Arduino loop, never a USB callback.
static macro_vm::Engine macroEngine;
static uint8_t *macroBytes = nullptr;
static uint8_t macroPage = 0;
static uint16_t macroButton = 0;
static bool macroReleasePending = false;
static bool displayBacklightOn = true;
static lv_obj_t *macroPromptLabel = nullptr;
static uint32_t macroPromptValue = 0;
static bool macroPromptFresh = false;
static void closeOverlay();
static void showMacroPrompt();
static bool macroUsbOnline() { return tud_mounted() && !tud_suspended(); }
struct MacroHid : macro_vm::Sink {
  bool keyEvent(uint8_t k,bool down) override { return down ? Keyboard.pressRaw(k)!=0 : Keyboard.releaseRaw(k)!=0; }
  void mouseEvent(uint8_t b,bool down) override { if(down) Mouse.press(b); else Mouse.release(b); }
  void move(int8_t x,int8_t y,int8_t wheel) override { Mouse.move(x,y,wheel); }
  void releaseAll() override {
    if (macroUsbOnline() && tud_hid_ready()) { Keyboard.releaseAll(); Mouse.release(1|2|4); }
    else macroReleasePending = true;
  }
};
static MacroHid macroHid;
static void finishMacro() {
  if (!macroBytes) return;
  if (macroPromptLabel) closeOverlay();
  heap_caps_free(macroBytes); macroBytes=nullptr;
  streamdeck::setButtonStatus(macroPage,macroButton,0,"");
  if (macroEngine.error()) showToast(macroEngine.error());
}
static void stopMacro() { macroEngine.stop(macroHid); finishMacro(); }
static void serviceMacro() {
  if (!macroUsbOnline()) { if(macroEngine.running()) stopMacro(); return; }
  if (macroReleasePending && tud_hid_ready()) { macroReleasePending=false; macroHid.releaseAll(); }
  static uint32_t lastReady = 0;
  if (tud_hid_ready() || !macroEngine.running()) lastReady=millis();
  if (macroEngine.running()) {
    if (cdc_assets::claimed() || millis()-lastReady > 2000 || !displayBacklightOn || !deckMode || streamTab<2 || streamdeck::selectedPage()!=macroPage) stopMacro();
    else if (tud_hid_ready()) macroEngine.tick(millis(),macroHid);
  }
  if (macroEngine.waiting() && !macroPromptLabel) showMacroPrompt();
  if (!macroEngine.running()) finishMacro();
}
static void setHidden(lv_obj_t *o, bool hidden) { lv_obj_set_hidden(o, hidden); }

static bool toneCapable(int idx) { return idx >= 0 && BUILTIN_TONE_ROW[idx] >= 0; }

// The tile shows the tone that a plain tap will send
static const lv_image_dsc_t *tileSrc(int idx) {
  return (toneCapable(idx) && globalTone) ? &TONE_IMG[BUILTIN_TONE_ROW[idx]][globalTone - 1]
                                         : &BUILTIN_IMG[idx];
}

static bool sendEmoji(int idx) {
  if (!hostOnline) {
    // No host app = nothing on Windows can turn codepoints into text
    showToast(LV_SYMBOL_USB "  Start EmojiPadTray on the PC");
    return false;
  }
  const BuiltinEmoji &e = BUILTIN_EMOJI[idx];
  uint8_t buf[PROTO_REPORT_LEN] = {0};
  buf[0] = MSG_EMOJI;
  const bool toned = toneCapable(idx) && globalTone;
  int n = 0;
  auto put = [&](uint32_t cp) { memcpy(&buf[2 + 4 * n++], &cp, 4); };  // ESP32 is LE, matches the wire format
  for (int i = 0; i < e.len; i++) {
    // The skin-tone modifier takes the place of an emoji-presentation selector (FE0F)
    // right after the base, e.g. 261D FE0F -> 261D 1F3FB. The generator only marks
    // emoji as tone-capable when this rule gives exactly Unicode's sequence.
    if (toned && i == 1 && e.cp[1] == 0xFE0F) continue;
    put(e.cp[i]);
    if (toned && i == 0) put(0x1F3FAu + globalTone);
  }
  buf[1] = n;
  Vendor.write(buf, sizeof buf);
  return true;
}

static void useEmoji(int idx) {
  if (!sendEmoji(idx)) return;  // only count emoji that actually reached the PC

  int evicted;
  int changed = favs::recordUse(idx, &evicted);
  if (changed < 0) return;
  // A catalogue emoji earned a Favourites slot: swap the copy, move the star
  lv_image_set_src(favImg[changed], tileSrc(idx));
  lv_obj_set_hidden(favBtn[changed], false);
  setHidden(favHint[changed], !toneCapable(idx));
  // Catalogue pages are built on demand: a star only exists if its page does
  if (catStar[idx]) lv_obj_set_hidden(catStar[idx], false);
  if (evicted >= 0 && catStar[evicted]) lv_obj_set_hidden(catStar[evicted], true);
}

// ======================================================================
// Overlays: skin-tone picker (long press a tile) and flip dialog (hold the PC status)
// ======================================================================
static void closeOverlay() {
  if (!overlay) return;
  lv_obj_delete_async(overlay);  // may be called from inside one of its own children's events
  overlay = nullptr;
  toneTarget = -1;
  if (macroPromptLabel) {
    macroPromptLabel = nullptr;
    if (macroEngine.waiting()) stopMacro();
  }
}

// Dimmed full-screen backdrop on the top layer: tap outside cancels, and it swallows swipes meant for pages underneath
static lv_obj_t *makeOverlay() {
  closeOverlay();
  overlay = lv_obj_create(lv_layer_top());
  lv_obj_remove_style_all(overlay);
  lv_obj_set_size(overlay, LCD_W, LCD_H);
  lv_obj_set_style_bg_color(overlay, lv_color_black(), 0);
  lv_obj_set_style_bg_opa(overlay, LV_OPA_50, 0);
  lv_obj_set_clickable(overlay, true);
  lv_obj_add_event_cb(overlay, [](lv_event_t *) { closeOverlay(); }, LV_EVENT_CLICKED, nullptr);
  return overlay;
}

static lv_obj_t *makeCard(int w, int h) {
  lv_obj_t *card = lv_obj_create(overlay);
  lv_obj_remove_style_all(card);
  lv_obj_set_size(card, w, h);
  lv_obj_set_style_bg_opa(card, LV_OPA_COVER, 0);
  lv_obj_set_style_bg_color(card, lv_color_hex(0x232838), 0);
  lv_obj_set_style_radius(card, 14, 0);
  lv_obj_set_clickable(card, true);  // a tap on the card's padding must not fall through and cancel
  return card;
}

// Macro prompt: modal overlay, built/removed only on the Arduino/LVGL loop.
// Any dismissal other than OK cancels the macro and releases input.
static void macroPromptKey(lv_event_t *e) {
  if (!macroPromptLabel || !macroEngine.waiting()) return;
  const int k=(int)(intptr_t)lv_event_get_user_data(e);
  if(k==13) { closeOverlay(); return; }
  if(k>=20 && k<=24) { if(macroEngine.answer((uint32_t)(k-20),millis())) closeOverlay(); return; }
  if(k==12) { if(macroEngine.answer(macroPromptValue,millis())) closeOverlay(); return; }
  if(k==10) { macroPromptValue=0; macroPromptFresh=false; }
  else if(k==11) { macroPromptValue/=10; macroPromptFresh=false; }
  else if(k>=0 && k<=9) {
    uint32_t next=(macroPromptFresh?0:macroPromptValue)*10u+(uint32_t)k;
    if(next<=10000u) { macroPromptValue=next; macroPromptFresh=false; }
  }
  lv_label_set_text_fmt(macroPromptLabel,"%lu",(unsigned long)macroPromptValue);
}
static void showMacroPrompt() {
  makeOverlay();
  lv_obj_t *card=makeCard(420,252);
  lv_obj_center(card);
  lv_obj_t *label=lv_label_create(card);
  lv_label_set_text(label, *macroEngine.promptTitle()?macroEngine.promptTitle():"Enter a number (0-10000)");
  lv_obj_set_width(label,396); lv_label_set_long_mode(label,LV_LABEL_LONG_CLIP); lv_obj_set_style_text_align(label,LV_TEXT_ALIGN_CENTER,0);
  lv_obj_set_style_text_font(label,&lv_font_montserrat_20,0);
  lv_obj_align(label,LV_ALIGN_TOP_MID,0,5);
  macroPromptValue=macroEngine.defaultNumber();
  macroPromptFresh=true;
  macroPromptLabel=lv_label_create(card);
  lv_obj_set_style_text_font(macroPromptLabel,&lv_font_montserrat_20,0);
  lv_label_set_text_fmt(macroPromptLabel,"%lu",(unsigned long)macroPromptValue);
  lv_obj_align(macroPromptLabel,LV_ALIGN_TOP_MID,0,29);
  const char *names[]={"7","8","9","4","5","6","1","2","3","CLR","0","DEL"};
  const int codes[]={7,8,9,4,5,6,1,2,3,10,0,11};
  auto button=[&](const char *name,int code,int x,int y,int w,int h,uint32_t color) {
    lv_obj_t *b=lv_button_create(card);
    lv_obj_set_size(b,w,h); lv_obj_set_pos(b,x,y);
    lv_obj_set_style_bg_color(b,lv_color_hex(color),0);
    lv_obj_add_event_cb(b,macroPromptKey,LV_EVENT_CLICKED,(void*)(intptr_t)code);
    lv_obj_t *t=lv_label_create(b);lv_label_set_text(t,name);lv_obj_set_width(t,w-12);lv_label_set_long_mode(t,LV_LABEL_LONG_CLIP);lv_obj_set_style_text_align(t,LV_TEXT_ALIGN_CENTER,0);lv_obj_center(t);
  };
  if(macroEngine.choiceMode()) {
    lv_label_set_text(macroPromptLabel,"");
    uint8_t mode=macroEngine.choiceMode();
    if(mode==1) {button("No",20,12,75,194,82,macroEngine.defaultNumber()==0?0x853A43:0x3B465B);button("Yes",21,214,75,194,82,macroEngine.defaultNumber()==1?0x26734B:0x3B465B); }
    else for(unsigned i=1;i<=mode;++i) button(macroEngine.promptChoice(i),20+i,12,47+(i-1)*39,396,36,macroEngine.defaultNumber()==i?0x26734B:0x3B465B);
    button("Cancel",13,12,208,396,36,0x853A43);return;
  }
  for(int i=0;i<12;++i) button(names[i],codes[i],12+(i%3)*132,58+(i/3)*37,128,34,0x3B465B);
  button("Cancel",13,12,208,194,36,0x853A43);
  button("OK",12,214,208,194,36,0x26734B);
}

// ---- skin tone ----
static const uint32_t SWATCH[6] = {0xFFC83D, 0xF7DECE, 0xF3D2A2, 0xD5AB88, 0xAF7E57, 0x7C533E};  // Twemoji's tones

static void refreshToneTiles() {
  for (int i = 0; i < BUILTIN_COUNT; i++)
    if (toneCapable(i) && catImg[i]) lv_image_set_src(catImg[i], tileSrc(i));
  for (int s = 0; s < PER_PAGE; s++)
    if (toneCapable(favs::slot(s))) lv_image_set_src(favImg[s], tileSrc(favs::slot(s)));
}

static void onToneChosen(lv_event_t *e) {
  int tone = (int)(intptr_t)lv_event_get_user_data(e);
  int idx = toneTarget;
  closeOverlay();
  if (idx < 0) return;
  if (tone != globalTone) {
    globalTone = tone;
    prefs.putUChar("tone", tone);  // rare event, no need to debounce
    refreshToneTiles();
    schedulePrefetch(lv_obj_get_index(lv_tileview_get_tile_active(tileview)));  // new tone = new images to unpack
  }
  useEmoji(idx);  // choosing = sending, like a phone keyboard
}

static void openTonePicker(int idx, lv_obj_t *anchor) {
  makeOverlay();
  toneTarget = idx;

  // [preview of this emoji as a tap sends it now] [6 colour swatches]
  constexpr int PREV = 56, SW = 48, PAD = 6;
  constexpr int W = PREV + 6 * SW + 8 * PAD, H = PREV + 2 * PAD;
  lv_obj_t *card = makeCard(W, H);
  lv_obj_set_style_pad_all(card, PAD, 0);
  lv_obj_set_style_pad_column(card, PAD, 0);
  lv_obj_set_flex_flow(card, LV_FLEX_FLOW_ROW);
  lv_obj_set_flex_align(card, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);

  // Above the tile if there's room, else below; clamped to the screen
  lv_area_t a;
  lv_obj_get_coords(anchor, &a);
  int x = constrain((a.x1 + a.x2) / 2 - W / 2, 4, LCD_W - W - 4);
  int y = a.y1 - H - 6;
  if (y < BAR_H) y = a.y2 + 6;
  lv_obj_set_pos(card, x, y);

  lv_obj_t *prev = lv_image_create(card);
  lv_image_set_src(prev, tileSrc(idx));
  lv_obj_set_size(prev, PREV, PREV);
  lv_image_set_inner_align(prev, LV_IMAGE_ALIGN_CENTER);

  for (int t = 0; t <= 5; t++) {
    lv_obj_t *b = lv_button_create(card);
    lv_obj_remove_style_all(b);
    lv_obj_set_size(b, SW, SW);
    lv_obj_set_style_radius(b, LV_RADIUS_CIRCLE, 0);
    lv_obj_set_style_bg_opa(b, LV_OPA_COVER, LV_STATE_PRESSED);
    lv_obj_set_style_bg_color(b, lv_color_hex(0x3A4670), LV_STATE_PRESSED);
    if (t == globalTone) {  // ring the current one
      lv_obj_set_style_border_width(b, 3, 0);
      lv_obj_set_style_border_color(b, lv_color_hex(0x1F6FD1), 0);
    }
    lv_obj_add_event_cb(b, onToneChosen, LV_EVENT_CLICKED, (void *)(intptr_t)t);

    lv_obj_t *dot = lv_obj_create(b);
    lv_obj_remove_style_all(dot);
    lv_obj_set_size(dot, 34, 34);
    lv_obj_set_style_radius(dot, LV_RADIUS_CIRCLE, 0);
    lv_obj_set_style_bg_opa(dot, LV_OPA_COVER, 0);
    lv_obj_set_style_bg_color(dot, lv_color_hex(SWATCH[t]), 0);
    lv_obj_set_clickable(dot, false);
    lv_obj_center(dot);
  }
}

// ---- 180 flip ----
static void applyRotation() {
  gfx->setRotation(flipped ? 2 : 0);  // NV3041A MADCTL only; still 480x272 so LVGL layout is untouched
  lv_obj_invalidate(lv_screen_active());
  lv_obj_invalidate(lv_layer_top());
}

static void openFlipDialog() {
  makeOverlay();
  lv_obj_t *card = makeCard(320, 130);
  lv_obj_center(card);
  lv_obj_set_style_pad_all(card, 14, 0);
  lv_obj_set_style_pad_row(card, 14, 0);
  lv_obj_set_flex_flow(card, LV_FLEX_FLOW_COLUMN);
  lv_obj_set_flex_align(card, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);

  lv_obj_t *lbl = lv_label_create(card);
  lv_label_set_text(lbl, "Flip the screen upside down?");  // built-in font has no degree sign
  lv_obj_set_style_text_font(lbl, &lv_font_montserrat_20, 0);

  lv_obj_t *row = lv_obj_create(card);
  lv_obj_remove_style_all(row);
  lv_obj_set_size(row, LV_PCT(100), 48);
  lv_obj_set_flex_flow(row, LV_FLEX_FLOW_ROW);
  lv_obj_set_flex_align(row, LV_FLEX_ALIGN_SPACE_EVENLY, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);

  lv_obj_t *cancel = lv_button_create(row);
  lv_obj_set_size(cancel, 120, 44);
  lv_obj_set_style_bg_color(cancel, lv_color_hex(0x3B3F46), 0);
  lv_obj_add_event_cb(cancel, [](lv_event_t *) { closeOverlay(); }, LV_EVENT_CLICKED, nullptr);
  lbl = lv_label_create(cancel);
  lv_label_set_text(lbl, "Cancel");
  lv_obj_center(lbl);

  lv_obj_t *ok = lv_button_create(row);
  lv_obj_set_size(ok, 120, 44);
  lv_obj_add_event_cb(ok, [](lv_event_t *) {
    flipped = !flipped;
    prefs.putBool("flip", flipped);
    closeOverlay();
    applyRotation();
  }, LV_EVENT_CLICKED, nullptr);
  lbl = lv_label_create(ok);
  lv_label_set_text(lbl, "Flip");
  lv_obj_center(lbl);
}

// ROM download mode does not drive the LCD. On this board the panel retains its
// last frame after USB re-enumeration, so paint a clear firmware-update screen
// directly over QSPI *before* handing control to the ROM bootloader.
// Do not create LVGL objects here: no LVGL task runs once the ROM takes over.
static void showBootloaderScreen() {
  // gfx rotation is already set by applyRotation()/setup(), including flipped mode.
  gfx->fillScreen(0x0000);
  gfx->fillRect(0, 0, LCD_W, 5, 0x3A5F); // small blue accent at the top
  gfx->fillRect(0, LCD_H - 5, LCD_W, 5, 0x3A5F);

  // Default built-in 6x8 font: at size 2 each character occupies ~12x16 px.
  gfx->setTextSize(2);
  gfx->setTextColor(0x9E7F); // light blue
  gfx->setCursor(150, 74);
  gfx->print("FIRMWARE UPDATE");

  gfx->setTextColor(0xFFFF); // white
  gfx->setCursor(120, 117);
  gfx->print("Waiting for firmware");

  gfx->setTextSize(1);
  gfx->setTextColor(0xBDF7); // soft grey
  gfx->setCursor(165, 164);
  gfx->print("Use PlatformIO to upload");

  // Keep the backlight on even if the user entered update mode from a blank UI.
  digitalWrite(LCD_BL, HIGH);
  delay(100); // LCD writes are synchronous; allow the panel to settle visually.
}

static uint16_t readFav16(const uint8_t *p) { return (uint16_t)(p[0] | (p[1] << 8)); }
static uint32_t readFav32(const uint8_t *p) {
  return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) | ((uint32_t)p[3] << 24);
}
static void writeFav16(uint8_t *p, uint16_t v) { p[0] = (uint8_t)v; p[1] = (uint8_t)(v >> 8); }
static void sendFavInfo() {
  const auto snap = favs::snapshot();
  uint8_t msg[PROTO_REPORT_LEN] = {};
  msg[0] = MSG_FAV_INFO; msg[1] = 1;
  msg[2] = (snap.hasData ? 1 : 0) | (snap.wasCleared ? 2 : 0);
  writeFav16(msg + 3, snap.entries);
  writeDiagU32(msg + 5, snap.taps);
  writeDiagU32(msg + 9, snap.checksum);
  Vendor.write(msg, sizeof msg);
}
static void sendFavChunk(uint16_t start) {
  auto snap = favs::snapshot();
  uint8_t msg[PROTO_REPORT_LEN] = {};
  msg[0] = MSG_FAV_CHUNK; msg[1] = 1;
  writeFav16(msg + 2, start);
  writeDiagU32(msg + 5, snap.checksum);
  favs::Entry buf[9] = {};
  msg[4] = start < snap.entries ? favs::exportEntries(start, buf, 9) : 0;
  memcpy(msg + 9, buf, (size_t)msg[4] * sizeof(favs::Entry));
  Vendor.write(msg, sizeof msg);
}
static void sendFavAck(uint8_t op, uint8_t status) {
  uint8_t msg[PROTO_REPORT_LEN] = {};
  msg[0] = MSG_FAV_ACK; msg[1] = 1; msg[2] = op; msg[3] = status;
  writeFav16(msg + 4, favs::restoreReceived());
  Vendor.write(msg, sizeof msg);
}
static void refreshFavDisplay() {
  for (int i = 0; i < PER_PAGE; i++) {
    const int idx = favs::slot(i);
    if (idx >= 0) lv_image_set_src(favImg[i], tileSrc(idx));
    setHidden(favBtn[i], idx < 0);
    setHidden(favHint[i], idx < 0 || !toneCapable(idx));
  }
  for (int i = 0; i < BUILTIN_COUNT; i++)
    if (catStar[i]) setHidden(catStar[i], !favs::contains(i));
  schedulePrefetch(FAV_TILE);
}
static void handleFavRestore(const uint8_t *buf) {
  uint8_t status = 1;
  switch (buf[1]) {
    case 'B':
      status = favs::restoreBegin(readFav16(buf + 3), readFav32(buf + 5), readFav32(buf + 9)) ? 0 : 1;
      break;
    case 'D': {
      uint8_t n = buf[4];
      favs::Entry items[9] = {};
      if (n > 0 && n <= 9) {
        memcpy(items, buf + 5, (size_t)n * sizeof(favs::Entry));
        status = favs::restoreData(readFav16(buf + 2), items, n) ? 0 : 2;
      }
      break;
    }
    case 'C':
      status = favs::restoreCommit() ? 0 : 3;
      if (status == 0) refreshFavDisplay();
      favs::restoreCancel();
      break;
    case 'X': favs::restoreCancel(); status = 0; break;
  }
  sendFavAck(buf[1], status);
}

// Stage 10.7.1: only the LCD backlight is blanked. USB, LVGL and SD stay active.
// A local wake while the Windows host requests OFF lasts for 30 seconds of touch
// inactivity, then blanks again without needing a second Windows notification.
static bool screenWakeSwallow = false;
static bool screenWakeTouchPresent = false;
static bool hostRequestedDisplayOff = false;
static HostStandby hostStandby;
static bool displaySleepRequested(){return hostRequestedDisplayOff || hostStandby.asleep();}
static bool temporaryTouchWake = false;
static uint32_t lastTouchWakeActivityMs = 0;
static void setDisplayBacklight(bool on);
constexpr uint32_t TOUCH_WAKE_TIMEOUT_MS = 30000;

static void applyHostDisplayPower(bool on) {
  hostRequestedDisplayOff = !on;
  temporaryTouchWake = false; // Windows has explicitly changed/resent its choice.
  setDisplayBacklight(!displaySleepRequested());
}

static void serviceTemporaryTouchWake() {
  if (temporaryTouchWake && displaySleepRequested() &&
      (uint32_t)(millis() - lastTouchWakeActivityMs) >= TOUCH_WAKE_TIMEOUT_MS) {
    temporaryTouchWake = false;
    setDisplayBacklight(false);
    if (!cdc_assets::claimed()) Serial.println("DISPLAY POWER: touch wake timed out (30 s); standby or Windows off");
  }
}

static void setDisplayBacklight(bool on) {
  displayBacklightOn = on;
  digitalWrite(LCD_BL, on ? HIGH : LOW);
}

static uint32_t bootloaderRequestedMs = 0;
static void serviceHostStandby(){
  bool maintenance=bootloaderRequestedMs || cdc_assets::claimed();
  if(hostStandby.poll(millis(),macroUsbOnline(),hostOnline,maintenance)){
    temporaryTouchWake=false;
    setDisplayBacklight(!displaySleepRequested());
  }
}
static void pollHost() {
  uint8_t buf[PROTO_REPORT_LEN];
  // Vendor HID is exposed as a byte stream; host always sends whole reports, so read in report-sized chunks
  // Prevent an unbounded host queue from starving rendering and the loop watchdog.
  for (int reports = 0; reports < 16 && Vendor.available() >= PROTO_REPORT_LEN; ++reports) {
    if (Vendor.read(buf, PROTO_REPORT_LEN) != PROTO_REPORT_LEN) break;
    if (buf[0] == MSG_ENTER_BOOTLOADER &&
        buf[1] == 'B' && buf[2] == 'O' && buf[3] == 'O' &&
        buf[4] == 'T' && buf[5] == 0xA5
#ifdef TOUCH_XPT2046
        && buf[6] == 'R' // older C-only host may not request R ROM mode
#endif
        ) {
      // Defer the reboot until outside the HID processing loop. Windows may
      // receive the write's completion before the device re-enumerates.
      bootloaderRequestedMs = millis();
      if (!cdc_assets::claimed()) Serial.println("MAINTENANCE: entering ROM download mode");
    } else if (buf[0] == MSG_DIAG_QUERY && buf[1] == 'D' && buf[2] == 'I' &&
               buf[3] == 'A' && buf[4] == 'G') {
      sendBootDiagnostics();
    } else if (buf[0] == MSG_FAV_GET_INFO && buf[1] == 'I') {
      sendFavInfo();
    } else if (buf[0] == MSG_FAV_GET_CHUNK) {
      sendFavChunk(readFav16(buf + 1));
    } else if (buf[0] == MSG_FAV_RESTORE) {
      handleFavRestore(buf);
    } else if (buf[0] == MSG_BUTTON_FEEDBACK && buf[4] <= 3 && buf[5] <= 14) {
      char tag[15] = {};
      memcpy(tag, buf + 6, buf[5]);
      streamdeck::setButtonStatus(buf[1], (uint16_t)(buf[2] | (buf[3] << 8)), buf[4], tag);
    } else if (buf[0] == MSG_DISPLAY_POWER && buf[2] == 'D' && buf[3] == 'P' && buf[1] <= 1) {
      applyHostDisplayPower(buf[1] != 0);
      if (!cdc_assets::claimed()) Serial.printf("DISPLAY POWER: %s (Windows command)\n", displayBacklightOn ? "on" : "off");
    } else if (buf[0] == MSG_HOST_STATE) {
      hostSeenMs = millis();
      hostStandby.heartbeat(hostSeenMs);
      if (buf[7]=='S' && buf[8]=='B' && buf[9]<=1) hostStandby.configure(buf[9]!=0);
      // Optional view refresh on a newly verified host connection. Older
      // heartbeats leave these reserved bytes zero.
      if (buf[5] == 'P' && buf[6] == 'G') deckViewReporter.reset();
      clicker::setGate(buf[1] != 0);
      clicker::setMaxCps((buf[2] | (buf[3] << 8)) / 10.0f);
      applyClickerEnabled(buf[4] & HOST_FLAG_CLICKER);
    }
  }

  bool online = macroUsbOnline() && hostSeenMs && (millis() - hostSeenMs < HOST_TIMEOUT_MS);
  if (online == hostOnline) return;
  hostOnline = online;
  if (!online) {
    // Host crashed/closed: drop its gate and cap, and don't leave a clicker
    // running with nobody watching which window has focus
    clicker::setGate(false);
    clicker::setMaxCps(50);
    if (clickerBusy()) stopClicker("Stopped (PC app closed)");
    // Standby is independent of monitor commands. Do not force the backlight
    // on when Windows powers down. Opting out restores standalone behavior.
    if(!hostStandby.enabled()){
      hostRequestedDisplayOff=false;
      temporaryTouchWake=false;
      setDisplayBacklight(true);
    }
    streamdeck::clearButtonStatuses();
    if (macroEngine.running()) streamdeck::setButtonStatus(macroPage,macroButton,1,"RUN");
    applyClickerEnabled(false);
  }
  updateBar();
}

// ======================================================================
// LVGL glue
// ======================================================================
static void flushCb(lv_display_t *d, const lv_area_t *a, uint8_t *px) {
  gfx->draw16bitRGBBitmap(a->x1, a->y1, (uint16_t *)px, lv_area_get_width(a), lv_area_get_height(a));
  lv_display_flush_ready(d);
}

static void rounderCb(lv_event_t *e) {
  // QSPI panel controllers often glitch on odd column windows; costs at most 1px of extra redraw
  lv_area_t *a = (lv_area_t *)lv_event_get_param(e);
  a->x1 &= ~1;
  a->x2 |= 1;
}

// Only used on Stream Deck artwork, never the top navigation, emoji tileview,
// clicker or modal overlays. Keep event suppression active through LVGL's
// release processing; SHORT_CLICKED is dispatched *after* the input callback.
static deck_swipe::Gesture deckSwipe;
static bool deckSwipeSuppressClick = false;
static int pendingDeckSwipe = 0;
static bool pendingDeckDrag = false, pendingDeckSettle = false;
static bool deckSwipeHadDrag = false;
static int deckSwipeDragX = 0;
static bool swallowTouch = false;
static bool fingerDown = false;
static uint32_t barHoldStart = 0;  // 0 = not a flip-hold candidate
static int holdX, holdY;
constexpr uint32_t FLIP_HOLD_MS = 2000;

// TAMC_GT911 clears the GT911's status register after every read, so polling between
// two of the chip's reports reads "0 touches" even while a finger is held still. Taken
// literally, a held finger becomes a stream of tiny taps and long-press (skin tones) and
// the 2 s flip hold never fire. Only believe a release after this many empty reads in a row.
constexpr uint8_t RELEASE_READS = 3;  // ~3 polls, ~40-50 ms: well under a real tap gap
static uint8_t emptyReads = 0;
#ifdef TOUCH_XPT2046
static uint8_t wakeEmptyReads = 0;
#endif
static lv_point_t lastPoint;

static void touchCb(lv_indev_t *, lv_indev_data_t *data) {
  safe_touch::read(tp);
  // A dark screen consumes its first complete touch gesture solely to wake.
  // Returning RELEASED throughout prevents both deck and LVGL actions, including
  // short clicks dispatched after a release. Release must finish before new taps.
  if (!displayBacklightOn && tp.isTouched && tp.touches > 0) {
    if(macroEngine.holdMode()) stopMacro();
    setDisplayBacklight(true);
    // Only time out locally-woken screens when Windows continues to request OFF.
    temporaryTouchWake = displaySleepRequested();
    lastTouchWakeActivityMs = millis();
    screenWakeSwallow = true;
    screenWakeTouchPresent = true;
#ifdef TOUCH_XPT2046
    wakeEmptyReads = 0;
#endif
    deckSwipe.cancel();
    deckSwipeSuppressClick = true;
    pendingDeckSwipe = 0;
    pendingDeckDrag = false;
    data->state = LV_INDEV_STATE_RELEASED;
    return;
  }
  if (screenWakeSwallow) {
    if (tp.isTouched && tp.touches > 0) {
      screenWakeTouchPresent = true;
#ifdef TOUCH_XPT2046
      wakeEmptyReads = 0;
#endif
      if (temporaryTouchWake) lastTouchWakeActivityMs = millis();
    }
    else if (screenWakeTouchPresent) {
#ifdef TOUCH_XPT2046
      if (++wakeEmptyReads >= RELEASE_READS) {
        screenWakeTouchPresent = false; screenWakeSwallow = false; wakeEmptyReads = 0;
      }
#else
      screenWakeTouchPresent = false; screenWakeSwallow = false;
#endif
    }
    data->state = LV_INDEV_STATE_RELEASED;
    fingerDown = false;
    swallowTouch = false;
    return;
  }
  // Subsequent interaction extends the temporary wake inactivity interval.
  if (temporaryTouchWake && tp.isTouched && tp.touches > 0)
    lastTouchWakeActivityMs = millis();
  if (!tp.isTouched || tp.touches == 0) {
    if (fingerDown && ++emptyReads < RELEASE_READS) {
      // A missing GT911 report or a noisy resistive sample: keep the press alive briefly
      data->point = lastPoint;
      data->state = swallowTouch ? LV_INDEV_STATE_RELEASED : LV_INDEV_STATE_PRESSED;
      return;
    }
    emptyReads = 0;
    // Process the page change in loop(), after LVGL has dispatched RELEASED
    // and CLICKED/SHORT_CLICKED. A swipe must never activate the button underneath.
    if (fingerDown) {
      if(macroEngine.holdMode()) stopMacro();
      if (!swallowTouch) {
        const int direction = deckSwipe.release();
        if (direction) pendingDeckSwipe = direction;
        if (deckSwipeHadDrag) pendingDeckSettle = true;
      } else deckSwipe.cancel();
      deckSwipeSuppressClick = deckSwipeSuppressClick || deckSwipe.consumed;
    }
    swallowTouch = false;
    fingerDown = false;
    barHoldStart = 0;
    data->state = LV_INDEV_STATE_RELEASED;
    return;
  }
  emptyReads = 0;

  int x = tp.points[0].x, y = tp.points[0].y;
  if (TP_SWAP_XY) { int t = x; x = y; y = t; }
  // A 180 flip is just both axes mirrored on top of the panel's own orientation
  if (TP_INVERT_X ^ flipped) x = LCD_W - 1 - x;
  if (TP_INVERT_Y ^ flipped) y = LCD_H - 1 - y;
  x = constrain(x, 0, LCD_W - 1);
  y = constrain(y, 0, LCD_H - 1);
  lastTouchMs = millis();
#ifdef DEBUG_TOUCH
  if (!cdc_assets::claimed()) Serial.printf("touch raw=(%u,%u) mapped=(%d,%d)\n", tp.points[0].x, tp.points[0].y, x, y);
#endif

  // Any touch while clicking = stop. Swallow the whole gesture so the same
  // touch doesn't also hit whatever is under the finger.
  if (!fingerDown && deckMode && !statusOpen && streamTab>=2 && !overlay && !macroEngine.running() && !clickerBusy()) {
    uint16_t button=streamdeck::holdButtonAt(x,y-BAR_H);
    if(button) {
      deckSwipe.cancel();deckSwipeSuppressClick=true;fingerDown=true;swallowTouch=true;
      startLocalMacro(streamdeck::selectedPage(),button,true);
      data->state=LV_INDEV_STATE_RELEASED;return;
    }
  }
  if(macroEngine.holdMode() && streamdeck::holdButtonAt(x,y-BAR_H)!=macroButton) stopMacro();
  if (!fingerDown) {
    // Start of a distinct physical contact: any previous click suppression
    // was already consumed by LVGL's previous release event.
    deckSwipeSuppressClick = false;
    deckSwipeHadDrag = false;
    pendingDeckDrag = false;
    deckSwipe.begin(x, y, deckMode && !statusOpen && streamTab >= 2 &&
                    streamdeck::pageCount() >= 2 && y >= BAR_H + 5 && !overlay);
  } else {
    deckSwipe.move(x, y);
    if (deckSwipe.candidate) {
      const int dx = (int)deckSwipe.lastX - deckSwipe.startX;
      const int dy = (int)deckSwipe.lastY - deckSwipe.startY;
      // Small horizontal drags already move the artwork. Do not let a
      // 15-60px snap-back gesture accidentally activate an application.
      if (abs(dx) >= 12 && abs(dx) * 2 >= abs(dy) * 3) {
        deckSwipeHadDrag = true;
        deckSwipeSuppressClick = true;
        deckSwipeDragX = dx;
        pendingDeckDrag = true;
      } else if (deckSwipeHadDrag) {
        deckSwipeDragX = dx;
        pendingDeckDrag = true;
      }
    }
    if (deckSwipe.consumed) deckSwipeSuppressClick = true;
  }
  if (!swallowTouch && clickerBusy()) {
    stopClicker("Stopped (screen touched)");
    swallowTouch = true;
  }
  if (swallowTouch) {
    deckSwipe.cancel();
    data->state = LV_INDEV_STATE_RELEASED;
    return;
  }

  // Flip gesture: hold the USB status icon still for 2 s. Own timer rather than
  // LVGL long-press so it can't collide with the tile long-press for skin tones,
  // and only the icon's strip so the tabs beside it are never a candidate.
  if (!fingerDown) {
    barHoldStart = (y < BAR_H && x < HOST_W && !overlay) ? millis() : 0;
    holdX = x;
    holdY = y;
  } else if (barHoldStart && (abs(x - holdX) > 20 || abs(y - holdY) > 20)) {
    barHoldStart = 0;  // finger moved: it's a swipe, not a hold
  }
  fingerDown = true;
  if (barHoldStart && millis() - barHoldStart > FLIP_HOLD_MS) {
    barHoldStart = 0;
    openFlipDialog();
    swallowTouch = true;  // lifting the finger must not tap the dialog's buttons
    data->state = LV_INDEV_STATE_RELEASED;
    return;
  }

  data->point.x = x;
  data->point.y = y;
  lastPoint = data->point;
  data->state = LV_INDEV_STATE_PRESSED;
}

// ======================================================================
// Decoded-tile prefetch: keep ±2 pages unpacked so swipes never wait on LZ4
// ======================================================================
constexpr int PREFETCH_PAGES = 2;            // each side of the current page
constexpr int PREFETCH_PER_LOOP = 4;          // ~0.5 ms each: small enough not to stall touch or animation
static int16_t prefetchQueue[2 * PREFETCH_PAGES * PER_PAGE];
static int prefetchLen = 0, prefetchPos = 0;

static void queuePage(int tile) {
  if (tile == FAV_TILE) {
    for (int s = 0; s < PER_PAGE; s++)
      if (favs::slot(s) >= 0) prefetchQueue[prefetchLen++] = favs::slot(s);
  } else if (tile >= CAT_FIRST && tile < tileCount) {
    const CatPage &cp = catPages[tile - CAT_FIRST];
    for (int i = 0; i < cp.count; i++) prefetchQueue[prefetchLen++] = cp.first + i;
  }  // clicker page has no tiles
}

static void schedulePrefetch(int tile) {
  prefetchLen = prefetchPos = 0;
  // Nearest first: the page you're most likely to swipe to next is ready soonest
  for (int d = 1; d <= PREFETCH_PAGES; d++) {
    queuePage(tile + d);
    queuePage(tile - d);
  }
}

static void prefetchStep() {
  for (int n = 0; n < PREFETCH_PER_LOOP && prefetchPos < prefetchLen; n++) {
    // Open+close with NULL args = same cache key the software renderer uses, so the
    // decoded tile stays in LVGL's image cache for the real draw. Cache hits cost ~nothing.
    lv_image_decoder_dsc_t dsc;
    if (lv_image_decoder_open(&dsc, tileSrc(prefetchQueue[prefetchPos++]), nullptr) == LV_RESULT_OK)
      lv_image_decoder_close(&dsc);
  }
}

// ======================================================================
// UI
// ======================================================================
static lv_style_t stCell, stCellPressed;

// Tabs mirror the swipe order: [Mouse] [Favourites] [category 0] [category 1] ...
static int tabForTile(int tile) {
  if (tile < CAT_FIRST) return tile;  // CLICKER_TILE = 0, FAV_TILE = 1
  return BUILTIN_NAV_TABS + catPages[tile - CAT_FIRST].cat;
}

static int tileForTab(int tab) {
  if (tab < BUILTIN_NAV_TABS) return tab;
  return CAT_FIRST + firstPageOf(tab - BUILTIN_NAV_TABS);
}

static void updateBar() {
  if (statusTab) lv_obj_set_style_bg_opa(statusTab, statusOpen ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
  lv_obj_set_style_text_color(barHost, lv_color_hex(hostOnline ? 0x5BD47A : 0x5A6075), 0);
  if (deckMode) {
    for (int i = 0; i < 2 + shownDeckTabs; ++i)
      if (deckTab[i]) lv_obj_set_style_bg_opa(deckTab[i], !statusOpen && i == streamTab ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
    if (!statusOpen && streamTab >= 0 && streamTab < 2 + shownDeckTabs && deckTab[streamTab])
      lv_obj_scroll_to_view(deckTab[streamTab], LV_ANIM_ON);
    return;
  }

  int active = tabForTile(lv_obj_get_index(lv_tileview_get_tile_active(tileview)));
  for (int t = 0; t < BUILTIN_TAB_COUNT; t++)
    lv_obj_set_style_bg_opa(tabBtn[t], !statusOpen && t == active ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
  // Only matters once there are more tabs than fit: keeps the current one on screen
  if (!statusOpen) lv_obj_scroll_to_view(tabBtn[active], LV_ANIM_ON);
}

static void updateClickerUi() {
  char buf[64];
  float req = speedFromSlider(lv_slider_get_value(slider));
  float eff = clicker::effectiveCps();
  if (eff + 0.05f < req) snprintf(buf, sizeof buf, "%.1f CPS  (capped at %.0f here)", req, eff);
  else snprintf(buf, sizeof buf, "%.1f CPS  -  every %u ms", req, (unsigned)(1000.0f / req));
  lv_label_set_text(lblSpeed, buf);

  uint32_t colour;
  if (countdownTimer) {
    snprintf(buf, sizeof buf, "%d...", countdownLeft);
    colour = 0xB5650F;  // darker than LVGL orange so white text stays readable
  } else if (clicker::running() && clicker::gated()) {
    snprintf(buf, sizeof buf, "PAUSED");
    colour = 0x5A6075;
  } else if (clicker::running()) {
    snprintf(buf, sizeof buf, "STOP");
    colour = 0xD9363E;
  } else {
    snprintf(buf, sizeof buf, "START");
    colour = 0x2E9E52;
  }
  lv_label_set_text(lblStart, buf);
  lv_obj_set_style_bg_color(btnStart, lv_color_hex(colour), 0);

  if (clicker::running()) {
    snprintf(buf, sizeof buf, "Clicks: %lu%s", (unsigned long)clicker::clickCount(),
             clicker::gated() ? "  -  host gate closed" : "  -  touch screen to stop");
    lv_label_set_text(lblInfo, buf);
  } else {
    lv_label_set_text(lblInfo, countdownTimer ? "Move the cursor to the target" : stopReason);
  }
}

static void refreshTimerCb(lv_timer_t *) {
  if (clickerBusy()) updateClickerUi();
}

static void slowTimerCb(lv_timer_t *) {
  favs::service();
  if (deckMode || statusOpen) return;
  int tile = lv_obj_get_index(lv_tileview_get_tile_active(tileview));
  if (tile >= CAT_FIRST && millis() - lastTouchMs > SNAP_HOME_MS) {
    // So the pad always greets you with Favourites, not wherever someone left it
    closeOverlay();
    goToTile(FAV_TILE);
  }
}

// ---- events ----
static void onFavClicked(lv_event_t *e) {
  int idx = favs::slot((int)(intptr_t)lv_event_get_user_data(e));
  if (idx >= 0) useEmoji(idx);
}

static void onCatClicked(lv_event_t *e) {
  useEmoji((int)(intptr_t)lv_event_get_user_data(e));
}

static void onFavLongPressed(lv_event_t *e) {
  int idx = favs::slot((int)(intptr_t)lv_event_get_user_data(e));
  if (toneCapable(idx)) openTonePicker(idx, (lv_obj_t *)lv_event_get_target(e));
}

static void onCatLongPressed(lv_event_t *e) {
  openTonePicker((int)(intptr_t)lv_event_get_user_data(e), (lv_obj_t *)lv_event_get_target(e));
}

static void onTabClicked(lv_event_t *e) {
  closeStatus();
  int tab = (int)(intptr_t)lv_event_get_user_data(e);
  goToTile(tileForTab(tab));
}

static void onStreamTabClicked(lv_event_t *e) {
  selectStreamTab((int)(intptr_t)lv_event_get_user_data(e));
}

static bool startLocalMacro(uint8_t pageId,uint16_t buttonId,bool hold,bool overridePrompts) {
  const uint8_t *bytes=nullptr; uint32_t length=0;
  if (streamdeck::localMacro(pageId,buttonId,bytes,length)) {
    if(bytes && length>=macro_vm::HEADER && (bytes[5]==2)!=hold) return true;
    if (!bytes || !macroUsbOnline() || macroReleasePending || cdc_assets::claimed() || clickerBusy()) {
      showToast("Macro not ready"); return true;
    }
    macroBytes=(uint8_t*)heap_caps_malloc(length,MALLOC_CAP_SPIRAM|MALLOC_CAP_8BIT);
    if (!macroBytes) { showToast("Macro: out of memory"); return true; }
    memcpy(macroBytes,bytes,length);
    if (!macroEngine.start(macroBytes,length,millis(),overridePrompts)) {
      heap_caps_free(macroBytes); macroBytes=nullptr; showToast("Invalid macro"); return true;
    }
    macroPage=pageId; macroButton=buttonId;
    streamdeck::setButtonStatus(pageId,buttonId,1,"RUN"); return true;
  }
  return false;
}

static void sendDeckButton(uint8_t pageId, uint16_t buttonId,bool longPress) {
  // LVGL sends click events after touchCb reports release, so suppress
  // accidental launches even when the final finger position is over a button.
  if (deckSwipeSuppressClick) return;
  if (!deckMode || statusOpen || streamTab < 2 || !streamdeck::ready()) return;
  if (longPress) {
    const uint8_t *bytes=nullptr;uint32_t length=0;
    if (!macroEngine.running() && streamdeck::localMacro(pageId,buttonId,bytes,length) && macro_vm::hasDefaultPrompt(bytes,length))
      startLocalMacro(pageId,buttonId,false,true);
    return; // long press never triggers a host action
  }
  if (macroEngine.running()) { stopMacro(); showToast("Macro stopped"); return; }
  if (startLocalMacro(pageId,buttonId,false)) return;
  if (!hostOnline) {
    showToast(LV_SYMBOL_USB "  Start EmojiPadTray on the PC");
    return;
  }
  uint8_t report[PROTO_REPORT_LEN] = {};
  report[0] = MSG_DECK_BUTTON;
  report[1] = pageId; // stable page ID supplied in the manifest
  report[2] = buttonId & 0xff;
  report[3] = buttonId >> 8;
  report[4] = 1; // short click
  Vendor.write(report, sizeof report);
}

static bool sendPageSelected(uint8_t pageId) {
  uint8_t report[PROTO_REPORT_LEN] = {};
  report[0] = MSG_DECK_PAGE_SELECTED;
  report[1] = pageId; // Zero: no visible deck (emoji, built-ins, status, display off).
  return Vendor.write(report, sizeof report) == sizeof report;
}

static void serviceDeckView() {
  const uint8_t page = deck_view_report::visiblePage(deckMode, statusOpen,
      displayBacklightOn, streamTab, streamdeck::ready(), streamdeck::selectedPage());
  deckViewReporter.poll(hostOnline, page, millis(), sendPageSelected);
}

static void selectStreamTab(int tab) {
  if (tab < 0 || tab >= 2 + shownDeckTabs) return;
  closeStatus();
  if (tab != streamTab) stopMacro();
  if (tab == 0 && !clickerEnabled) tab = 1;
  if (tab != 0 && clickerBusy()) stopClicker("Stopped (left page)");
  if (tab >= 2) {
    uint8_t id = streamdeck::pageIdAt(tab - 2);
    // Empty placeholder stays visible while waiting for the first sync.
    if (id && !streamdeck::selectPage(id)) return;
  }
  streamTab = tab;
  bool showDeck = tab >= 2;
  streamdeck::setVisible(showDeck);
  setHidden(tileview, showDeck);
  if (!showDeck) goToTile(tab == 0 ? CLICKER_TILE : FAV_TILE);
  updateBar();
}

static void refreshDeckTabs() {
  // Keep one placeholder tab until the first index arrives over CDC.
  int desired = streamdeck::pageCount() > 0 ? streamdeck::pageCount() : 1;
  for (int i = 0; i < desired; ++i) {
    int tab = i + 2;
    if (!deckTab[tab]) {
      deckTab[tab] = lv_button_create(deckBar);
      lv_obj_remove_style_all(deckTab[tab]);
      lv_obj_set_size(deckTab[tab], 112, 34);
      lv_obj_set_style_radius(deckTab[tab], 8, 0);
      lv_obj_set_style_bg_color(deckTab[tab], lv_color_hex(0x2E3450), 0);
      lv_obj_add_event_cb(deckTab[tab], onStreamTabClicked, LV_EVENT_CLICKED, (void *)(intptr_t)tab);
      deckNavImage[i] = lv_image_create(deckTab[tab]);
      lv_obj_add_flag(deckNavImage[i], LV_OBJ_FLAG_HIDDEN);
      deckPageLabel[i] = lv_label_create(deckTab[tab]);
      lv_obj_center(deckPageLabel[i]);
    }
    int style = streamdeck::pageCount() ? streamdeck::pageNavStyleAt(i) : 0;
    lv_obj_set_width(deckTab[tab], style == 1 ? 40 : 112);
    lv_label_set_text(deckPageLabel[i], streamdeck::pageCount() ? streamdeck::pageNameAt(i) : "Home");
    if (style != 0 && streamdeck::pageNavIconAt(i)) {
      lv_image_dsc_t &desc = deckNavImageDesc[i];
      memset(&desc, 0, sizeof(desc));
      desc.header.cf = LV_COLOR_FORMAT_RGB565;
      desc.header.w = deck_proto::NAV_ICON_W;
      desc.header.h = deck_proto::NAV_ICON_H;
      desc.header.stride = deck_proto::NAV_ICON_W * 2;
      desc.data_size = deck_proto::NAV_ICON_BYTES;
      desc.data = streamdeck::pageNavIconAt(i);
      lv_image_set_src(deckNavImage[i], &desc);
      lv_obj_remove_flag(deckNavImage[i], LV_OBJ_FLAG_HIDDEN);
      if (style == 1) {
        lv_obj_add_flag(deckPageLabel[i], LV_OBJ_FLAG_HIDDEN);
        lv_obj_center(deckNavImage[i]);
      } else {
        lv_obj_remove_flag(deckPageLabel[i], LV_OBJ_FLAG_HIDDEN);
        lv_obj_set_pos(deckNavImage[i], 3, 5);
        lv_obj_set_width(deckPageLabel[i], 79);
        lv_label_set_long_mode(deckPageLabel[i], LV_LABEL_LONG_DOT);
        lv_obj_set_pos(deckPageLabel[i], 29, 7);
      }
    } else {
      lv_obj_add_flag(deckNavImage[i], LV_OBJ_FLAG_HIDDEN);
      lv_obj_remove_flag(deckPageLabel[i], LV_OBJ_FLAG_HIDDEN);
      lv_obj_set_width(deckPageLabel[i], 104);
      lv_label_set_long_mode(deckPageLabel[i], LV_LABEL_LONG_DOT);
      lv_obj_center(deckPageLabel[i]);
    }
  }
  for (int i = desired; i < shownDeckTabs; ++i) {
    lv_obj_delete(deckTab[i + 2]);
    deckTab[i + 2] = nullptr;
    deckPageLabel[i] = nullptr;
    deckNavImage[i] = nullptr;
  }
  shownDeckTabs = desired;
  if (streamTab >= 2) {
    int selected = 0;
    for (int i = 0; i < streamdeck::pageCount(); ++i)
      if (streamdeck::pageIdAt(i) == streamdeck::selectedPage()) selected = i;
    streamTab = 2 + selected;
  }
  updateBar();
}

static void setPadMode(bool toDeck, bool persist) {
  if (deckMode == toDeck && !persist) return;
  if (deckMode == toDeck) return;
  closeStatus();
  closeOverlay();
  stopMacro();
  if (clickerBusy()) stopClicker("Stopped (mode changed)");
  if (!deckMode) previousEmojiTile = lv_obj_get_index(lv_tileview_get_tile_active(tileview));
  deckMode = toDeck;
  if (persist) prefs.putUChar("mode", toDeck ? 1 : 0);
  setHidden(tabBar, toDeck);
  setHidden(deckBar, !toDeck);
  // Disable catalogue swipes while the shared Favourites/Clicker tile is displayed in Deck mode.
  lv_obj_set_scrollable(tileview, !toDeck);
  if (toDeck) selectStreamTab(streamTab);
  else {
    streamdeck::setVisible(false);
    setHidden(tileview, false);
    goToTile(previousEmojiTile);
  }
  updateBar();
}

// Build catalogue pages within BUILD_PAGES of `tile`, free the rest
static void ensurePagesAround(int tile) {
  for (int p = 0; p < catPageCount; p++) {
    bool want = abs(CAT_FIRST + p - tile) <= BUILD_PAGES;
    if (want && !catBuilt[p]) {
      buildCatalogPage(catTile[p], p);
    } else if (!want && catBuilt[p]) {
      lv_obj_clean(catTile[p]);
      for (int i = 0; i < catPages[p].count; i++) catImg[catPages[p].first + i] = catStar[catPages[p].first + i] = nullptr;
    }
    catBuilt[p] = want;
  }
}

// Programmatic page change. Jumps of more than one page skip the animation:
// it would scroll through pages that aren't built (blank) and look slower anyway.
static void goToTile(int tile) {
  int cur = lv_obj_get_index(lv_tileview_get_tile_active(tileview));
  ensurePagesAround(tile);
  lv_tileview_set_tile_by_index(tileview, tile, 0, abs(tile - cur) <= 1 ? LV_ANIM_ON : LV_ANIM_OFF);
  lv_obj_send_event(tileview, LV_EVENT_VALUE_CHANGED, nullptr);  // no-anim jumps don't raise it themselves
}

static void onTileChanged(lv_event_t *) {
  closeOverlay();
  if (!deckMode) previousEmojiTile = lv_obj_get_index(lv_tileview_get_tile_active(tileview));
  ensurePagesAround(lv_obj_get_index(lv_tileview_get_tile_active(tileview)));
  schedulePrefetch(lv_obj_get_index(lv_tileview_get_tile_active(tileview)));
#ifdef DEBUG_TIMING
  // Time to draw the newly settled page; first visit = decompress, repeat visits = cache hits
  uint32_t t0 = micros();
  lv_refr_now(nullptr);
  if (!cdc_assets::claimed()) Serial.printf("page redraw %lu us\n", (unsigned long)(micros() - t0));
#endif
  int tile = lv_obj_get_index(lv_tileview_get_tile_active(tileview));
  if (tile == CLICKER_TILE && !clickerEnabled) {
    // Tab is switched off: a swipe left from Favourites just bounces back, like the edge of the list
    goToTile(FAV_TILE);
    return;
  }
  if (tile != CLICKER_TILE && clickerBusy()) stopClicker("Stopped (left page)");
  updateBar();
}

static void onStartClicked(lv_event_t *) {
  // Only reachable when idle: touches during a run are swallowed by touchCb as a stop
  startClicker();
}

static void onSpeedChanged(lv_event_t *) {
  clicker::setCps(speedFromSlider(lv_slider_get_value(slider)));
  updateClickerUi();
}

static void onSpeedReleased(lv_event_t *) {
  // Persist on release, not on every VALUE_CHANGED during the drag, to spare flash wear
  prefs.putUShort("speed", (uint16_t)lv_slider_get_value(slider));
}

static void onButtonChanged(lv_event_t *) {
  uint32_t i = lv_buttonmatrix_get_selected_button(bmButton);
  if (i >= 3) return;
  clicker::setButton(BUTTON_IDS[i]);
  prefs.putUChar("button", i);
}

static void onJitterChanged(lv_event_t *) {
  uint32_t i = lv_buttonmatrix_get_selected_button(bmJitter);
  if (i >= 3) return;
  clicker::setJitterPct(JITTER_PCTS[i]);
  prefs.putUChar("jitter", i);
}

static void onDelayChanged(lv_event_t *) {
  prefs.putBool("delay", lv_obj_has_state(swDelay, LV_STATE_CHECKED));
}

// ---- builders ----
static lv_obj_t *makeSelector(lv_obj_t *parent, const char **map, uint32_t selected,
                              lv_event_cb_t cb, int x, int y, int w) {
  lv_obj_t *bm = lv_buttonmatrix_create(parent);
  lv_buttonmatrix_set_map(bm, map);
  lv_buttonmatrix_set_button_ctrl_all(bm, LV_BUTTONMATRIX_CTRL_CHECKABLE);
  lv_buttonmatrix_set_one_checked(bm, true);
  lv_buttonmatrix_set_button_ctrl(bm, selected, LV_BUTTONMATRIX_CTRL_CHECKED);
  lv_obj_set_pos(bm, x, y);
  lv_obj_set_size(bm, w, 44);
  lv_obj_set_style_pad_all(bm, 4, 0);
  lv_obj_add_event_cb(bm, cb, LV_EVENT_VALUE_CHANGED, nullptr);
  return bm;
}

static lv_obj_t *makeCell(lv_obj_t *tile, int slot, int idx, lv_event_cb_t tapCb, lv_event_cb_t longCb,
                          intptr_t userData, lv_obj_t **imgOut, lv_obj_t **hintOut) {
  lv_obj_t *btn = lv_button_create(tile);
  lv_obj_remove_style_all(btn);
  lv_obj_add_style(btn, &stCell, 0);
  lv_obj_add_style(btn, &stCellPressed, LV_STATE_PRESSED);
  lv_obj_set_pos(btn, (slot % COLS) * CELL_W + 2, (slot / COLS) * CELL_H + 2);
  lv_obj_set_size(btn, CELL_W - 4, CELL_H - 4);
  // SHORT_CLICKED, not CLICKED: CLICKED also fires on release after a long press,
  // which would send the emoji as the tone picker opens
  lv_obj_add_event_cb(btn, tapCb, LV_EVENT_SHORT_CLICKED, (void *)userData);
  if (longCb) lv_obj_add_event_cb(btn, longCb, LV_EVENT_LONG_PRESSED, (void *)userData);

  lv_obj_t *img = lv_image_create(btn);
  if (idx >= 0) lv_image_set_src(img, tileSrc(idx));
  lv_obj_center(img);
  if (imgOut) *imgOut = img;

  if (hintOut) {
    // Small dot = "hold for skin tones"
    lv_obj_t *dot = lv_obj_create(btn);
    lv_obj_remove_style_all(dot);
    lv_obj_set_size(dot, 6, 6);
    lv_obj_set_style_radius(dot, LV_RADIUS_CIRCLE, 0);
    lv_obj_set_style_bg_opa(dot, LV_OPA_COVER, 0);
    lv_obj_set_style_bg_color(dot, lv_color_hex(0x9AA0B4), 0);
    lv_obj_align(dot, LV_ALIGN_BOTTOM_RIGHT, -4, -4);
    lv_obj_set_clickable(dot, false);
    setHidden(dot, !toneCapable(idx));
    *hintOut = dot;
  }
  return btn;
}

static void buildFavPage(lv_obj_t *tile) {
  lv_obj_set_scrollable(tile, false);  // drags chain straight to the tileview = page swipe
  for (int s = 0; s < PER_PAGE; s++) {
    int idx = favs::slot(s);
    // user_data is the SLOT: the emoji in it can change, the button never does
    favBtn[s] = makeCell(tile, s, idx, onFavClicked, onFavLongPressed, s, &favImg[s], &favHint[s]);
    if (idx < 0) lv_obj_set_hidden(favBtn[s], true);
  }
}

static void buildCatalogPage(lv_obj_t *tile, int page) {
  lv_obj_set_scrollable(tile, false);
  const CatPage &cp = catPages[page];
  for (int slot = 0; slot < cp.count; slot++) {
    int idx = cp.first + slot;
    lv_obj_t *hint;
    lv_obj_t *btn = makeCell(tile, slot, idx, onCatClicked, toneCapable(idx) ? onCatLongPressed : nullptr,
                             idx, &catImg[idx], &hint);

    catStar[idx] = lv_image_create(btn);
    lv_image_set_src(catStar[idx], &STAR_IMG);
    lv_obj_align(catStar[idx], LV_ALIGN_TOP_RIGHT, 0, 0);  // inside the cell: LVGL clips children to the button
    lv_obj_set_clickable(catStar[idx], false);  // taps go to the tile, not the badge
    if (!favs::contains(idx)) lv_obj_set_hidden(catStar[idx], true);
  }
}

static void applyClickerEnabled(bool enabled) {
  if (enabled == clickerEnabled) return;
  clickerEnabled = enabled;
  if (!enabled && clickerBusy()) stopClicker("Turned off in the tray app");
  setHidden(tabBtn[CLICKER_TILE], !enabled);   // hidden tabs drop out of the flex row entirely
  if (deckTab[0]) setHidden(deckTab[0], !enabled);
  setHidden(clickerBody, !enabled);            // blank page during the bounce-back, not a peek at the controls
  if (!enabled && deckMode && streamTab == 0) {
    if (statusOpen) {streamTab=1; goToTile(FAV_TILE);}
    else selectStreamTab(1);
  }
  else if (!enabled && lv_obj_get_index(lv_tileview_get_tile_active(tileview)) == CLICKER_TILE)
    goToTile(FAV_TILE);
  updateBar();
}

static void buildClickerPage(lv_obj_t *page) {
  lv_obj_set_scrollable(page, false);
  // All controls live in one container so the whole page can be hidden when the tab is off
  clickerBody = lv_obj_create(page);
  lv_obj_remove_style_all(clickerBody);
  lv_obj_set_size(clickerBody, LV_PCT(100), LV_PCT(100));
  lv_obj_set_scrollable(clickerBody, false);
  lv_obj_t *tile = clickerBody;

  uint8_t btnIdx = min<uint8_t>(prefs.getUChar("button", 0), 2);
  uint8_t jitIdx = min<uint8_t>(prefs.getUChar("jitter", 0), 2);
  uint16_t speed = min<uint16_t>(prefs.getUShort("speed", 500), 1000);
  bool delayOn = prefs.getBool("delay", true);

  bmButton = makeSelector(tile, BUTTON_MAP, btnIdx, onButtonChanged, 10, 6, 270);

  lv_obj_t *lbl = lv_label_create(tile);
  lv_label_set_text(lbl, "3s delay");
  lv_obj_set_pos(lbl, 320, 18);
  swDelay = lv_switch_create(tile);
  lv_obj_set_pos(swDelay, 400, 12);
  if (delayOn) lv_obj_add_state(swDelay, LV_STATE_CHECKED);
  lv_obj_add_event_cb(swDelay, onDelayChanged, LV_EVENT_VALUE_CHANGED, nullptr);

  btnStart = lv_button_create(tile);
  lv_obj_set_pos(btnStart, 10, 58);
  lv_obj_set_size(btnStart, 220, 76);
  lv_obj_add_event_cb(btnStart, onStartClicked, LV_EVENT_CLICKED, nullptr);
  lblStart = lv_label_create(btnStart);
  lv_obj_set_style_text_font(lblStart, &lv_font_montserrat_28, 0);
  lv_obj_center(lblStart);

  lbl = lv_label_create(tile);
  lv_label_set_text(lbl, "Random gaps");
  lv_obj_set_pos(lbl, 252, 60);
  bmJitter = makeSelector(tile, JITTER_MAP, jitIdx, onJitterChanged, 248, 82, 222);

  lblInfo = lv_label_create(tile);
  lv_obj_set_pos(lblInfo, 12, 140);

  lblSpeed = lv_label_create(tile);
  lv_obj_set_style_text_font(lblSpeed, &lv_font_montserrat_20, 0);
  lv_obj_set_pos(lblSpeed, 12, 162);

  slider = lv_slider_create(tile);
  lv_slider_set_range(slider, 0, 1000);
  lv_slider_set_value(slider, speed, LV_ANIM_OFF);
  lv_obj_set_pos(slider, 24, 200);  // tile is 232 tall now the bar is 40
  lv_obj_set_size(slider, LCD_W - 48, 16);
  lv_obj_set_scroll_chain(slider, false);  // dragging the knob must not swipe the page
  lv_obj_add_event_cb(slider, onSpeedChanged, LV_EVENT_VALUE_CHANGED, nullptr);
  lv_obj_add_event_cb(slider, onSpeedReleased, LV_EVENT_RELEASED, nullptr);

  clicker::setButton(BUTTON_IDS[btnIdx]);
  clicker::setJitterPct(JITTER_PCTS[jitIdx]);
  clicker::setCps(speedFromSlider(speed));
}

// History is independent of the visible page and never touches SD from a HID
// callback. Allocate PSRAM only once a sensor host is actually present.
static void ensureStatusHistory() {
  if(historyAllocated)return;
  historyAllocated=true;
  constexpr size_t fallback=600000u/pcstats::HISTORY_MIN_INTERVAL_MS+1u;
  const size_t capacities[]={pcstats::HISTORY_CAPACITY,fallback};
  for(size_t capacity:capacities) {
    statusHistoryStorage=static_cast<pcstats::HistoryEntry*>(heap_caps_calloc(
        capacity,sizeof(pcstats::HistoryEntry),MALLOC_CAP_SPIRAM|MALLOC_CAP_8BIT));
    if(statusHistoryStorage){statusHistoryCapacity=capacity;statusHistory.attach(statusHistoryStorage,capacity);break;}
  }
}
static void renderStatus() {
  if(!statusOpen)return;
  if(strcmp(lv_label_get_text(statusHostLabel),statusHostname)!=0)
    lv_label_set_text(statusHostLabel,statusHostname);
  const char* label=statusLog.label();
  if(label!=shownStatsLog){shownStatsLog=label;lv_label_set_text(statusLogLabel,label);}
  statusDashboard.render(statusSample,statusIdentities,statusLive,statusFaults,statusGap.warning());
}
static void updateStatusUnit() {
  statusDashboard.setUnit(statusUnit);
  statusGraph.setUnit(statusUnit);
  lv_label_set_text(statusUnitLabel,statusUnit==pcstats_units::TemperatureUnit::Celsius?"°C":"°F");
}
static void toggleStatusUnit(lv_event_t*) {
  if(!statusOpen||statusResetDialog)return;
  const auto next=statusUnit==pcstats_units::TemperatureUnit::Celsius
      ?pcstats_units::TemperatureUnit::Fahrenheit:pcstats_units::TemperatureUnit::Celsius;
  // Persist only on a deliberate tap; no extra writes from telemetry.
  if(prefs.putUChar("statsUnit",uint8_t(next))!=1)return;
  statusUnit=next;
  updateStatusUnit();
  renderStatus();
}
static void closeStatsReset(lv_event_t* =nullptr) {
  if(statusResetDialog){lv_obj_delete_async(statusResetDialog);statusResetDialog=nullptr;}
}
static void resetStatsConfirmed(lv_event_t*) {
  // Reset only our own validated files, incrementally in the main loop.
  if(statsResetIncludesSd)statusLog.requestReset(); // only what the dialog confirmed
  if(statusHistoryStorage)statusHistory.attach(statusHistoryStorage,statusHistoryCapacity);
  statusLogged=false;
  closeStatsReset();
}
static void askStatsReset(lv_event_t*) {
  if(!statusOpen||statusResetDialog)return;
  statusResetDialog=lv_obj_create(statusRoot);
  lv_obj_set_pos(statusResetDialog,0,0);
  lv_obj_set_size(statusResetDialog,LCD_W,LCD_H-BAR_H);
  lv_obj_set_style_bg_color(statusResetDialog,lv_color_hex(0x111823),0);
  lv_obj_set_style_bg_opa(statusResetDialog,LV_OPA_90,0);
  lv_obj_set_style_border_width(statusResetDialog,0,0);
  lv_obj_set_style_radius(statusResetDialog,0,0);
  lv_obj_set_style_pad_all(statusResetDialog,0,0);
  lv_obj_set_scrollable(statusResetDialog,false);
  auto* message=lv_label_create(statusResetDialog);
  lv_obj_set_width(message,440);
  lv_obj_set_style_text_align(message,LV_TEXT_ALIGN_CENTER,0);
  lv_obj_set_style_text_color(message,lv_color_hex(0xFFFFFF),0);
  statsResetIncludesSd=statusLog.canReset();
  lv_label_set_text(message,statsResetIncludesSd
      ?"Start a new recording?\nThis clears daily CSV files and graphs.\nCopy the CSV files first if you want to keep them."
      :"Clear the current graphs?\nSD files will not be changed.");
  lv_obj_align(message,LV_ALIGN_TOP_MID,0,45);
  for(unsigned i=0;i<2;++i){
    auto* b=lv_button_create(statusResetDialog);lv_obj_set_size(b,150,40);
    lv_obj_set_pos(b,75+180*i,145);
    lv_obj_set_style_bg_color(b,lv_color_hex(i?0xB94848:0x394355),0);
    auto* t=lv_label_create(b);lv_label_set_text(t,i?"New run":"Cancel");lv_obj_center(t);
    lv_obj_add_event_cb(b,i?resetStatsConfirmed:closeStatsReset,LV_EVENT_CLICKED,nullptr);
  }
  lv_obj_move_foreground(statusResetDialog);
}
static void openStatusGraph(uint8_t sensor){
  if(statusOpen&&statusLive&&!statusResetDialog&&(sensor<6||(statusSample.valid&(1u<<sensor)))){
    statusGraph.show(sensor,statusIdentities,millis());lastGraphRefresh=millis();
  }
}
static void closeStatus() {
  if (!statusOpen) return;
  closeStatsReset();statusGraph.hide();
  statusOpen=false;
  setHidden(statusRoot,true);
  bool showDeck=deckMode && streamTab>=2;
  streamdeck::setVisible(showDeck);
  setHidden(tileview,showDeck);
  updateBar();
}
static void openStatus(lv_event_t *) {
  if (!statusLive) return;
  if (statusOpen) {closeStatus();return;}
  stopMacro(); closeOverlay();
  if (clickerBusy()) stopClicker("Stopped (status page)");
  statusOpen=true;
  streamdeck::setVisible(false);
  setHidden(tileview,true);
  setHidden(statusRoot,false);
  lv_obj_move_foreground(statusRoot);
  renderStatus(); updateBar();
}
static void serviceStatus() {
  PadTelemetryHID::HostFrame host{};
  if(Telemetry.takeHost(host)){
    memcpy(statusHostname,host.hostname.text,sizeof(statusHostname));
    hostnameReceived=host.received;
  }
  PadTelemetryHID::ClockFrame clock{};
  if(Telemetry.takeClock(clock))statusClock.receive(clock);
  PadTelemetryHID::CableFrame cable{};
  if(Telemetry.takeCables(cable)){statusCables=cable;statusCableSeen=true;}
  PadTelemetryHID::Frame f{};
  const bool frame=Telemetry.take(f);
  if(frame){statusSample=f.sample;statusReceived=f.received;statusSeen=f.sample.valid!=0;}
  const uint32_t now=millis();
  if(statusCableSeen && !pcstats_ext::fresh(now,statusCables.received)){
    statusCableSeen=false;statusCables=pcstats_ext::CableSample{};
  }
  stats_sd::mergeCables(statusSample,statusCables,statusCableSeen,now);
  for(unsigned slot=0;slot<2;++slot) {
    PadTelemetryHID::IdentityFrame identity{};
    if(Telemetry.takeIdentity(slot,identity))statusIdentities.receive(slot,identity.identity,identity.received);
  }
  statusIdentities.expire(now);
  if(uint32_t(now-hostnameReceived)>=125000u)strcpy(statusHostname,"PC STATUS");
  bool live=pad_telemetry::fresh(now,statusReceived,statusSeen);
  const uint8_t faults=live&&statusCableSeen?statusCables.faults:0;
  statusGap.update(statusSample,live,now);
  const auto event=[&](stats_daily::Event kind,uint16_t detail){
    pad_telemetry::Sample blank{};
    statusLog.record({{now,statusClock.at(now),live?statusSample:blank},kind,detail});
  };
  if(live&&statusCableSeen&&faults!=lastLoggedFaults){
    if(faults&~lastLoggedFaults)event(stats_daily::CableFault,faults);
    if(lastLoggedFaults&~faults)event(stats_daily::CableClear,faults);
    lastLoggedFaults=faults;
  }
  statusFaults=faults;
  if(live&&(statusSample.valid&0xc0u)==0xc0u&&lastLoggedGap!=statusGap.warning()){
    // Missing sensors are not a positive indication that an imbalance cleared.
    if(statusGap.warning()||statusGap.gap()+30u<statusGap.threshold()){
      event(statusGap.warning()?stats_daily::GapWarning:stats_daily::GapClear,statusGap.gap());
      lastLoggedGap=statusGap.warning();
    }
  }
  if(live!=statusLive){
    if(statusEverLive)event(live?stats_daily::Resumed:stats_daily::Lost,0);
    if(live)statusEverLive=true;
  }
  statusHistory.expire(now);
  if(live&&frame){
    ensureStatusHistory();
    statusHistory.record(statusSample,now);
    if(statusLog.canRecord()&&(!statusLogged||uint32_t(now-lastStatusLog)>=pcstats::HISTORY_MIN_INTERVAL_MS)){
      statusLog.record({{now,statusClock.at(now),statusSample},stats_daily::Sample,0});
      statusLogged=true;lastStatusLog=now;
    }
  }
  if (live!=statusLive) {
    statusLive=live;
    setHidden(statusTab,!live);
    int left=HOST_W+(live?40:0);
    lv_obj_t *bars[]={tabBar,deckBar};
    for (lv_obj_t *tabs : bars) {
      lv_obj_set_x(tabs,left);lv_obj_set_width(tabs,LCD_W-left);
    }
    if (!live){
      closeStatus();statusCableSeen=false;
      strcpy(statusHostname,"PC STATUS");statusIdentities=pad_telemetry::Identities{};
    }
    updateBar();
  }
  if(statusOpen&&live){
    renderStatus();
    if(statusGraph.visible()&&uint32_t(now-lastGraphRefresh)>=5000u){
      statusGraph.refresh(statusIdentities,now);lastGraphRefresh=now;
    }
  }
}
static void serviceStatsStorage(){
#if !defined(EMOJIPAD_SD_CACHE_ENABLE) || EMOJIPAD_SD_CACHE_ENABLE
  const bool claimed=cdc_assets::claimed();
  const bool updating=bootloaderRequestedMs!=0;
  const uint32_t now=millis();
  // Urgent loss/fault writes can run between CDC commands, with no other
  // SD file open. No pruning/reset while a binary export is in progress.
  if(claimed||updating){
    if((updating||statusLog.emergencyPending())&&sd_asset_cache::idleForEmergencyStats())
      statusLog.pump(now,updating,false);
    return;
  }
  if(!sd_asset_cache::idleForStats()&&
     !(statusLog.emergencyPending()&&sd_asset_cache::idleForEmergencyStats()))return;
  statusLog.begin();
  statusLog.setToday(stats_daily::dayOf(statusClock.at(now)));
  statusLog.pump(now,!statusLive); // loss transition has already queued its event
#endif
}
static void buildStatus(lv_obj_t *scr,lv_obj_t *bar) {
  statusTab=lv_button_create(bar); lv_obj_remove_style_all(statusTab);
  lv_obj_set_pos(statusTab,HOST_W,3);lv_obj_set_size(statusTab,38,34);
  lv_obj_set_style_bg_color(statusTab,lv_color_hex(0x2E3450),0);
  lv_obj_set_style_radius(statusTab,8,0);
  lv_obj_t *icon=lv_label_create(statusTab);
  lv_label_set_text(icon,LV_SYMBOL_CHARGE);
  lv_obj_set_style_text_font(icon,&lv_font_montserrat_20,0);
  lv_obj_set_style_text_color(icon,lv_color_hex(0x5BD47A),0);lv_obj_center(icon);
  lv_obj_add_event_cb(statusTab,openStatus,LV_EVENT_CLICKED,nullptr);
  setHidden(statusTab,true);

  statusRoot=lv_obj_create(scr);
  lv_obj_remove_style_all(statusRoot);
  lv_obj_set_pos(statusRoot,0,BAR_H);lv_obj_set_size(statusRoot,LCD_W,LCD_H-BAR_H);
  lv_obj_set_scrollable(statusRoot,false);
  lv_obj_set_style_bg_color(statusRoot,lv_color_hex(0x151923),0);
  lv_obj_set_style_bg_opa(statusRoot,LV_OPA_COVER,0);
  statusHostLabel=lv_label_create(statusRoot);
  lv_obj_set_pos(statusHostLabel,7,4);lv_obj_set_width(statusHostLabel,217);
  lv_label_set_long_mode(statusHostLabel,LV_LABEL_LONG_DOT);
  lv_obj_set_style_text_color(statusHostLabel,lv_color_hex(0xD8E3EE),0);
  lv_label_set_text(statusHostLabel,statusHostname);
  statusLogLabel=lv_label_create(statusRoot);
  lv_obj_set_pos(statusLogLabel,230,4);lv_obj_set_width(statusLogLabel,105);
  lv_obj_set_style_text_color(statusLogLabel,lv_color_hex(0x9EADBE),0);
  lv_obj_set_style_text_font(statusLogLabel,&lv_font_montserrat_12,0);
  lv_label_set_text(statusLogLabel,"RAM only");
  auto* unit=lv_button_create(statusRoot);
  lv_obj_set_pos(unit,340,1);lv_obj_set_size(unit,46,23);
  lv_obj_set_style_radius(unit,5,0);
  lv_obj_set_style_bg_color(unit,lv_color_hex(0x394355),0);
  lv_obj_set_style_pad_all(unit,0,0);
  statusUnitLabel=lv_label_create(unit);
  lv_obj_set_style_text_font(statusUnitLabel,&lv_font_montserrat_14,0);
  lv_obj_center(statusUnitLabel);
  lv_obj_add_event_cb(unit,toggleStatusUnit,LV_EVENT_CLICKED,nullptr);
  auto* reset=lv_button_create(statusRoot);
  lv_obj_set_pos(reset,392,1);lv_obj_set_size(reset,84,23);
  lv_obj_set_style_radius(reset,5,0);
  lv_obj_set_style_bg_color(reset,lv_color_hex(0x394355),0);
  lv_obj_set_style_pad_all(reset,0,0);
  auto* text=lv_label_create(reset);lv_label_set_text(text,"New run");
  lv_obj_set_style_text_font(text,&lv_font_montserrat_12,0);lv_obj_center(text);
  lv_obj_add_event_cb(reset,askStatsReset,LV_EVENT_CLICKED,nullptr);
  statusDashboard.setTapCallback(openStatusGraph);
  statusDashboard.build(statusRoot,26,LCD_W,LCD_H-BAR_H-26);
  statusGraph.build(statusRoot);
  statusUnit=prefs.getUChar("statsUnit",0)==1?pcstats_units::TemperatureUnit::Fahrenheit
                                           :pcstats_units::TemperatureUnit::Celsius;
  updateStatusUnit();
  setHidden(statusRoot,true);
}

static void buildUi() {
  lv_obj_t *scr = lv_screen_active();
  lv_obj_set_style_bg_color(scr, lv_color_hex(0x0F1117), 0);

  lv_style_init(&stCell);
  lv_style_set_bg_opa(&stCell, LV_OPA_COVER);
  lv_style_set_bg_color(&stCell, lv_color_hex(0x1C2030));
  lv_style_set_radius(&stCell, 10);
  lv_style_init(&stCellPressed);
  lv_style_set_bg_color(&stCellPressed, lv_color_hex(0x3A4670));

  // Status bar
  lv_obj_t *bar = lv_obj_create(scr);
  lv_obj_remove_style_all(bar);
  lv_obj_set_size(bar, LCD_W, BAR_H);
  lv_obj_set_style_bg_opa(bar, LV_OPA_COVER, 0);
  lv_obj_set_style_bg_color(bar, lv_color_hex(0x161A24), 0);
  // Green = tray app linked, dim = not running. Text-free so the tabs get the width.
  barHost = lv_label_create(bar);
  lv_label_set_text(barHost, LV_SYMBOL_USB);
  lv_obj_set_style_text_font(barHost, &lv_font_montserrat_20, 0);
  lv_obj_align(barHost, LV_ALIGN_LEFT_MID, 10, 0);
  // Single tap switches modes; existing 2-second hold still opens the Flip dialog.
  lv_obj_t *modeHit = lv_obj_create(bar);
  lv_obj_remove_style_all(modeHit);
  lv_obj_set_pos(modeHit, 0, 0);
  lv_obj_set_size(modeHit, HOST_W, BAR_H);
  lv_obj_set_clickable(modeHit, true);
  lv_obj_add_event_cb(modeHit, [](lv_event_t *) { setPadMode(!deckMode); },
                      LV_EVENT_SHORT_CLICKED, nullptr);

  // Tabs in swipe order; scrolls sideways once the full set brings more categories than fit
  tabBar = lv_obj_create(bar);
  lv_obj_remove_style_all(tabBar);
  lv_obj_set_size(tabBar, LCD_W - HOST_W, BAR_H);
  lv_obj_set_pos(tabBar, HOST_W, 0);
  lv_obj_set_flex_flow(tabBar, LV_FLEX_FLOW_ROW);
  lv_obj_set_flex_align(tabBar, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
  lv_obj_set_style_pad_column(tabBar, 4, 0);
  lv_obj_set_scroll_dir(tabBar, LV_DIR_HOR);
  lv_obj_set_scrollbar_mode(tabBar, LV_SCROLLBAR_MODE_OFF);
  for (int t = 0; t < BUILTIN_TAB_COUNT; t++) {
    tabBtn[t] = lv_button_create(tabBar);
    lv_obj_remove_style_all(tabBtn[t]);
    lv_obj_set_size(tabBtn[t], 52, 34);
    lv_obj_set_style_radius(tabBtn[t], 8, 0);
    lv_obj_set_style_bg_color(tabBtn[t], lv_color_hex(0x2E3450), 0);
    lv_obj_add_event_cb(tabBtn[t], onTabClicked, LV_EVENT_CLICKED, (void *)(intptr_t)t);
    lv_obj_t *img = lv_image_create(tabBtn[t]);
    lv_image_set_src(img, &TAB_IMG[t]);
    lv_obj_center(img);
  }

  // Same top-bar geometry for Stream Deck: Mouse, shared Favourites, and Home.
  deckBar = lv_obj_create(bar);
  lv_obj_remove_style_all(deckBar);
  lv_obj_set_size(deckBar, LCD_W - HOST_W, BAR_H);
  lv_obj_set_pos(deckBar, HOST_W, 0);
  lv_obj_set_flex_flow(deckBar, LV_FLEX_FLOW_ROW);
  lv_obj_set_flex_align(deckBar, LV_FLEX_ALIGN_START, LV_FLEX_ALIGN_CENTER, LV_FLEX_ALIGN_CENTER);
  lv_obj_set_style_pad_column(deckBar, 4, 0);
  lv_obj_set_scroll_dir(deckBar, LV_DIR_HOR);
  lv_obj_set_scrollbar_mode(deckBar, LV_SCROLLBAR_MODE_OFF);
  for (int t = 0; t < 2; ++t) {
    deckTab[t] = lv_button_create(deckBar);
    lv_obj_remove_style_all(deckTab[t]);
    lv_obj_set_size(deckTab[t], 52, 34);
    lv_obj_set_style_radius(deckTab[t], 8, 0);
    lv_obj_set_style_bg_color(deckTab[t], lv_color_hex(0x2E3450), 0);
    lv_obj_add_event_cb(deckTab[t], onStreamTabClicked, LV_EVENT_CLICKED, (void *)(intptr_t)t);
    lv_obj_t *icon = lv_image_create(deckTab[t]);
    lv_image_set_src(icon, &TAB_IMG[t]);
    lv_obj_center(icon);
  }
  setHidden(deckBar, true);
  setHidden(deckTab[0], true); // host controls clicker availability

  // Pages
  tileview = lv_tileview_create(scr);
  lv_obj_set_size(tileview, LCD_W, LCD_H - BAR_H);
  lv_obj_set_pos(tileview, 0, BAR_H);
  lv_obj_set_style_bg_opa(tileview, LV_OPA_TRANSP, 0);
  lv_obj_set_scrollbar_mode(tileview, LV_SCROLLBAR_MODE_OFF);
  for (int i = 0; i < tileCount; i++) {
    int dir = (i > 0 ? LV_DIR_LEFT : 0) | (i < tileCount - 1 ? LV_DIR_RIGHT : 0);
    lv_obj_t *tile = lv_tileview_add_tile(tileview, i, 0, (lv_dir_t)dir);
    if (i == CLICKER_TILE) buildClickerPage(tile);
    else if (i == FAV_TILE) buildFavPage(tile);
    else {
      lv_obj_set_scrollable(tile, false);
      catTile[i - CAT_FIRST] = tile;  // filled on demand by ensurePagesAround()
    }
  }
  ensurePagesAround(FAV_TILE);
  lv_tileview_set_tile_by_index(tileview, FAV_TILE, 0, LV_ANIM_OFF);  // boot on home, clicker one swipe left
  schedulePrefetch(FAV_TILE);
  lv_obj_add_event_cb(tileview, onTileChanged, LV_EVENT_VALUE_CHANGED, nullptr);
  streamdeck::begin(scr, BAR_H, sendDeckButton); // initially hidden, waits for CDC assets
  buildStatus(scr,bar);
  refreshDeckTabs();

  // Off until the tray app says otherwise
  setHidden(tabBtn[CLICKER_TILE], true);
  setHidden(clickerBody, true);
  updateBar();
  updateClickerUi();
  lv_timer_create(refreshTimerCb, 200, nullptr);
  lv_timer_create(slowTimerCb, 1000, nullptr);
}

// ======================================================================
void setup() {
  // Prevent CDC open/close control-line toggles from entering ROM download mode.
  // Maintenance retains its explicit usb_persist_restart(RESTART_BOOTLOADER).
  Serial.enableReboot(false);
  bootResetReason = esp_reset_reason();
  if (crashMagic == CRASH_MAGIC) {
    previousDiagnosticValid = true;
    previousStage = crashStage;
    previousUptimeMs = crashUptimeMs;
    bootCount = crashBootCount < 1000000000UL ? crashBootCount + 1 : 1;
  } else bootCount = 1;
  crashMagic = CRASH_MAGIC;
  crashBootCount = bootCount;
  crashStage = 0;
  crashUptimeMs = 0;
  setCrashStage(10);
  Serial.begin(115200);
  setCrashStage(11);
  cdc_assets::begin();
  setCrashStage(12);
  // Whole-report queue: 32 x 63 bytes, non-blocking from TinyUSB callbacks.
  Keyboard.begin();
  Mouse.begin();
  if (!Vendor.begin()) fatalBoot("vendor HID queue allocation failed");
  if (!Telemetry.begin()) fatalBoot("telemetry HID queue allocation failed");
  USB.begin();  // no-op if CDC-on-boot already started the stack
  setCrashStage(13);
  printBootReason();

  pinMode(BOOT_BTN, INPUT_PULLUP);
  // Backlight stays off until LVGL has drawn a real frame: the panel's RAM powers up
  // full of random data, which otherwise shows as 1-2 s of static
  pinMode(LCD_BL, OUTPUT);
  digitalWrite(LCD_BL, LOW);

  setCrashStage(14);
  if (!gfx->begin(LCD_QSPI_HZ)) fatalBoot("display init failed - check QSPI pins");
  gfx->fillScreen(0x0000);  // belt and braces: clear the panel RAM before anything can light it
  setCrashStage(15);
#ifdef TOUCH_XPT2046
  safe_touch::beginResistive(*gfx);
#else
  // TAMC_GT911::begin() performs a 185-byte config read before safe_touch takes over.
  // The default Arduino Wire RX buffer is only 128 bytes. Configure it first.
  Wire.setBufferSize(256);
  tp.begin();
  tp.setRotation(ROTATION_INVERTED);  // = raw passthrough in TAMC_GT911; orientation handled by TP_* flags
  safe_touch::begin();  // set a bounded I2C timeout; safe_touch::read bypasses TAMC_GT911::read
#endif

  setCrashStage(16);
  prefs.begin("emojipad", false);
  statusLog.setDays(prefs.getUChar("statsDays",7));
  { const uint16_t baseline=prefs.getUShort("statsGap",0xffff);statusGap.baseline(baseline<=1500?baseline:0xffff); }
  flipped = prefs.getBool("flip", false);
  if (flipped) gfx->setRotation(2);  // before LVGL's first frame, so it never draws the wrong way up

  setCrashStage(17);
  if (!psramFound()) fatalBoot("no PSRAM (required by LVGL allocator)");
  setCrashStage(18);
  lv_init();
  lv_tick_set_cb([]() -> uint32_t { return millis(); });

  lv_display_t *disp = lv_display_create(LCD_W, LCD_H);
  if (!disp) fatalBoot("LVGL display allocation failed");
  // Internal DMA-capable RAM for draw buffers: PSRAM here halves flush throughput
  setCrashStage(19);
  const size_t bufBytes = LCD_W * 40 * sizeof(uint16_t);
  void *buf1 = heap_caps_malloc(bufBytes, MALLOC_CAP_INTERNAL | MALLOC_CAP_DMA);
  void *buf2 = heap_caps_malloc(bufBytes, MALLOC_CAP_INTERNAL | MALLOC_CAP_DMA);
  if (!buf1 || !buf2) fatalBoot("internal DMA draw-buffer allocation failed");
  lv_display_set_buffers(disp, buf1, buf2, bufBytes, LV_DISPLAY_RENDER_MODE_PARTIAL);
  lv_display_set_flush_cb(disp, flushCb);
  lv_display_add_event_cb(disp, rounderCb, LV_EVENT_INVALIDATE_AREA, nullptr);

  // Primary slightly darker than LVGL's default blue: white labels on selected buttons need the contrast
  lv_theme_t *th = lv_theme_default_init(disp, lv_color_hex(0x1F6FD1),
                                         lv_palette_main(LV_PALETTE_RED), true /* dark */, LV_FONT_DEFAULT);
  lv_display_set_theme(disp, th);

  setCrashStage(20);
  lv_indev_t *indev = lv_indev_create();
  lv_indev_set_type(indev, LV_INDEV_TYPE_POINTER);
  lv_indev_set_read_cb(indev, touchCb);
  // Start page dragging with less finger travel and give short swipes more
  // momentum. The 5px threshold remains above touch jitter and below a tap.
  // LVGL: lower throw percentage = slower deceleration (longer scroll).
  lv_indev_set_scroll_limit(indev, 5);
  lv_indev_set_scroll_throw(indev, 4);

  setCrashStage(21);
  builtin_emoji_init();
  planCatalogue();
  favs::begin(&prefs);
  globalTone = prefs.getUChar("tone", 0) % 6;  // % guards against a stale/corrupt value
  clicker::begin(&Mouse);
  buildUi();
  setCrashStage(22);
  // Restore only the selected MODE; external images are volatile PSRAM and are reuploaded by the tray.
  setPadMode(prefs.getUChar("mode", 0) == 1, false);

  // SD mounting is deliberately deferred until AFTER the LCD first frame/backlight.
  // A slow/missing card must never block display startup.
  if (!cdc_assets::claimed()) Serial.printf("EmojiPad up: %d catalogue pages, PSRAM %u KB free\n", catPageCount, ESP.getFreePsram() / 1024);
  setCrashStage(23);
  configureWatchdog();  // after potentially slow boot and first UI build
  setCrashStage(24);
}

void loop() {
  static bool firstFrame = true;
  static uint32_t lastDiagMs = 0;
  static uint32_t worstLoopMs = 0;
  const uint32_t startedMs = millis();
  if (firstFrame) {
    setCrashStage(6);
    // Boot-to-first-frame, for comparing tile formats/cache settings on real hardware
    lv_timer_handler();
    lv_refr_now(nullptr);       // make sure the whole first frame is on the panel...
    setDisplayBacklight(true); // ...then light it: boots straight to Favourites, no static
    if (!cdc_assets::claimed()) Serial.printf("First frame at %lu ms after boot\n", millis());
    firstFrame = false;
  }
  // Stage 9.0.2: first paint must always happen before optional SD probing.
  // Build with -DEMOJIPAD_SD_CACHE_ENABLE=0 to compare without touching SD hardware.
#ifndef EMOJIPAD_SD_CACHE_ENABLE
#define EMOJIPAD_SD_CACHE_ENABLE 1
#endif
#if EMOJIPAD_SD_CACHE_ENABLE
  static bool sdProbeDone = false;
  if (!sdProbeDone && millis() >= 1500) {
    sdProbeDone = true; // do not retry repeatedly on an absent/faulty card
    if (!cdc_assets::claimed()) Serial.println("SD diagnostic: deferred probe starting (screen already lit)");
    sd_asset_cache::begin();
    if (!cdc_assets::claimed()) Serial.println("SD diagnostic: deferred probe complete");
  }
#endif
  // A bootloader entry is explicitly requested from the tray maintenance menu.
  // Unlike ESP.restart(), this switches to the S3 ROM's programming port.
  // Run on the Arduino task, not inside a TinyUSB/HID callback.
  if (bootloaderRequestedMs && uint32_t(millis()-bootloaderRequestedMs)>=250 &&
      (!statusLog.pending()||uint32_t(millis()-bootloaderRequestedMs)>=5000)) {
    stopMacro();
    if (clickerBusy()) stopClicker("Firmware update");
    showBootloaderScreen(); // leave the last LCD frame as a visible update message
    setCrashStage(100);
    usb_persist_restart(RESTART_BOOTLOADER);
    // Normally unreachable. If the core declines the ROM restart, restore LVGL.
    bootloaderRequestedMs = 0;
    lv_obj_invalidate(lv_screen_active());
    lv_obj_invalidate(lv_layer_top());
    lv_refr_now(nullptr);
  }
  setCrashStage(7);
  const uint32_t cdcStarted = millis();
  cdc_assets::poll();
  const uint32_t cdcElapsed = millis() - cdcStarted;
  setCrashStage(8);
#if EMOJIPAD_SD_CACHE_ENABLE
  // A single 4 KiB cache read per loop allows HID, touch and LVGL to run.
  // Defer SD file IO while a binary CDC transfer is active.
  if (!cdc_assets::claimed()) {
    sd_asset_cache::poll();
    cdc_assets::servicePersistence();
  }
#endif
  const uint32_t deckStarted = millis();
  streamdeck::poll();
  const uint32_t deckElapsed = millis() - deckStarted;
  // Preserve slow timings while CDC is in binary mode; report them only
  // after the RELEASE reply. Printing into the binary stream breaks sync.
  static uint32_t slowCdcMs = 0, slowDeckMs = 0;
  if (cdcElapsed >= 50 && cdcElapsed > slowCdcMs) slowCdcMs = cdcElapsed;
  if (deckElapsed >= 50 && deckElapsed > slowDeckMs) slowDeckMs = deckElapsed;
  if (!cdc_assets::claimed()) {
#if EMOJIPAD_SD_CACHE_ENABLE
    sd_asset_cache::printDiagnostics();
#endif
    if (slowCdcMs) {
      Serial.printf("PERF: longest CDC poll=%lu ms\n", (unsigned long)slowCdcMs);
      slowCdcMs = 0;
    }
    if (slowDeckMs) {
      Serial.printf("PERF: longest deck refresh=%lu ms\n", (unsigned long)slowDeckMs);
      slowDeckMs = 0;
    }
  }
  if (knownDeckListRevision != streamdeck::listRevision()) {
    knownDeckListRevision = streamdeck::listRevision();
    refreshDeckTabs();
  }
  if (streamTab >= 2 && streamdeck::pageCount()) {
    int selected = streamTab - 2;
    if (selected >= streamdeck::pageCount() ||
        streamdeck::pageIdAt(selected) != streamdeck::selectedPage()) {
      for (int i = 0; i < streamdeck::pageCount(); ++i)
        if (streamdeck::pageIdAt(i) == streamdeck::selectedPage()) { streamTab = 2 + i; updateBar(); break; }
    }
  }
  setCrashStage(1);
  pollHost();
  serviceHostStandby();
  setCrashStage(2);
  if (digitalRead(BOOT_BTN) == LOW) { stopMacro(); if (clickerBusy()) stopClicker("Stopped (BOOT button)"); }
  serviceMacro();
  serviceStatus();
  serviceStatsStorage();
  setCrashStage(3);
  lv_timer_handler();
  serviceTemporaryTouchWake();
  setCrashStage(4);
  // Perform visual updates after LVGL processed touch input: no object tree
  // mutations from the GT911 indev read callback itself.
  if (pendingDeckDrag) {
    pendingDeckDrag = false;
    if (deckMode && !statusOpen && streamTab >= 2 && !overlay) streamdeck::dragSwipe(deckSwipeDragX);
  }
  if (pendingDeckSettle) {
    pendingDeckSettle = false;
    const bool animated = deckMode && !statusOpen && streamTab >= 2 && !overlay &&
                          streamdeck::swipeVisualAvailable() &&
                          streamdeck::settleSwipe(pendingDeckSwipe);
    if (!animated && pendingDeckSwipe && deckMode && !statusOpen && streamTab >= 2 && !overlay) {
      // PSRAM allocation failure: preserve Stage 10.6 instant navigation.
      const int target = streamTab + pendingDeckSwipe;
      if (target >= 2 && target < 2 + streamdeck::pageCount()) selectStreamTab(target);
    }
    pendingDeckSwipe = 0;
  }
  streamdeck::tickSwipe();
  const int completedSwipe = streamdeck::takeCompletedSwipe();
  if (completedSwipe && deckMode && !statusOpen && streamTab >= 2 && !overlay) {
    const int target = streamTab + completedSwipe;
    if (target >= 2 && target < 2 + streamdeck::pageCount()) {
      selectStreamTab(target);
      if (!cdc_assets::claimed()) Serial.printf("DECK SWIPE: %s -> tab %d (page %u)\n",
        completedSwipe > 0 ? "left" : "right", target,
        (unsigned)streamdeck::selectedPage());
    }
  }
  // Observe settled UI, including host-driven index updates and mode exits.
  serviceDeckView();
  prefetchStep();
  setCrashStage(5);
  delay(2);

  const uint32_t elapsedMs = millis() - startedMs;
  if (elapsedMs > worstLoopMs) worstLoopMs = elapsedMs;
  if (millis() - lastDiagMs >= 2000) {
    lastDiagMs = millis();
    const uint32_t freeInternal = heap_caps_get_free_size(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT) / 1024;
    const uint32_t minInternal = heap_caps_get_minimum_free_size(MALLOC_CAP_INTERNAL | MALLOC_CAP_8BIT) / 1024;
    const uint32_t freePsram = ESP.getFreePsram() / 1024;
    const int activePage = lv_obj_get_index(lv_tileview_get_tile_active(tileview));
    if (!cdc_assets::claimed()) Serial.printf("[%lus] heap %lu KB (min %lu) psram %lu KB, worst loop %lu ms, "
                  "host %s, page %d, clicker stack free %lu B, touch I2C errs %lu, bad counts %lu\n",
                  (unsigned long)(millis() / 1000),
                  (unsigned long)freeInternal, (unsigned long)minInternal,
                  (unsigned long)freePsram, (unsigned long)worstLoopMs,
                  hostOnline ? "linked" : "offline", activePage,
                  (unsigned long)clicker::stackFreeBytes(),
                  (unsigned long)safe_touch::i2cErrors(),
                  (unsigned long)safe_touch::invalidCounts());
    // USB CDC monitor may connect *after* first setup; repeat reset reason early.
    if (millis() < 11000) printBootReason();
    worstLoopMs = 0;
  }
  // This must stay at the end: a hung USB/LVGL/touch operation must NOT feed it.
  if (watchdogEnabled) esp_task_wdt_reset();
}
