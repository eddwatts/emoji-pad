// EmojiPad PC Stats 0.2.0 — a dedicated USB telemetry receiver.
// No touch, keyboard, mouse, vendor command collection, CDC, SD, NVS,
// macro engine, downloads, network connections, or application settings.
#include <Arduino.h>
#include <FS.h> // Arduino USB framework's transitive header dependency.
#include <Arduino_GFX_Library.h>
#include <esp_heap_caps.h>
#include <lvgl.h>
#include "USB.h"
#include "USBHID.h"
#include "board.h"
#include "pad_telemetry_hid.h"
#include "display_state.h"
#include "status_dashboard.h"

static Arduino_DataBus *bus = new Arduino_ESP32QSPI(LCD_CS, LCD_SCK, LCD_D0, LCD_D1, LCD_D2, LCD_D3);
static Arduino_GFX *gfx = new Arduino_NV3041A(bus, GFX_NOT_DEFINED, PCSTATS_ROTATION, true);

// The HID interface constructor must run BEFORE the device registers its
// descriptor. Start USB only after the one-frame receive queue is ready.
static USBHID hid;
static PadTelemetryHID telemetry;
static pcstats::DisplayState state(0);

static StatusDashboard dashboard;
static pad_telemetry::Identities identities;
static pad_telemetry::Sample latest{};
static lv_obj_t *statusLabel = nullptr;
static bool backlight = false;
static bool initialPaint = true;
static pcstats::Phase shownPhase = pcstats::Phase::Waiting;
static bool shownSensors = false;

static void setBacklight(bool on) {
  if (backlight != on) {
    digitalWrite(LCD_BL, on ? HIGH : LOW);
    backlight = on;
  }
}

static void fatalDisplay(const char *message) {
  gfx->fillScreen(0x0000);
  gfx->setTextSize(2);
  gfx->setTextColor(0xFFFF);
  gfx->setCursor(12, 90);
  gfx->println("PC Stats startup failed");
  gfx->setCursor(12, 125);
  gfx->println(message);
  setBacklight(true);
  while (true) delay(1000); // Physical ROM recovery remains available.
}

static void flush(lv_display_t *d, const lv_area_t *a, uint8_t *px) {
  gfx->draw16bitRGBBitmap(a->x1, a->y1, (uint16_t *)px,
                        lv_area_get_width(a), lv_area_get_height(a));
  lv_display_flush_ready(d);
}

static void roundArea(lv_event_t *e) {
  auto *a = static_cast<lv_area_t *>(lv_event_get_param(e));
  a->x1 &= ~1;
  a->x2 |= 1; // Tested even-column windows for the NV3041A.
}

static void buildDashboard() {
  auto *scr = lv_screen_active();
  lv_obj_remove_style_all(scr);
  lv_obj_set_scrollable(scr, false);
  lv_obj_set_style_bg_opa(scr, LV_OPA_COVER, 0);
  lv_obj_set_style_bg_color(scr, lv_color_hex(0x151923), 0);
  lv_obj_set_style_text_font(scr, &lv_font_montserrat_14, 0);

  auto *title = lv_label_create(scr);
  lv_label_set_text(title, "PC STATUS");
  lv_obj_set_style_text_color(title, lv_color_hex(0xC6D0DF), 0);
  lv_obj_align(title, LV_ALIGN_TOP_LEFT, 9, 5);

  statusLabel = lv_label_create(scr);
  lv_label_set_text(statusLabel, "Waiting for sensor service");
  lv_obj_set_style_text_color(statusLabel, lv_color_hex(0xE9B65B), 0);
  lv_obj_align(statusLabel, LV_ALIGN_TOP_RIGHT, -9, 5);

  dashboard.build(scr,25,LCD_W,LCD_H-25);
}

static bool render(pcstats::Phase phase) {
  bool dirty = initialPaint;
  const bool sensors = state.hasSensors();
  if (initialPaint || phase != shownPhase || sensors != shownSensors) {
    const char *message = "Waiting for sensor service";
    uint32_t color = 0xE9B65B;
    if (phase == pcstats::Phase::Live) {
      message = sensors ? "Live" : "No sensors available";
      color = sensors ? 0x5BD47A : 0xE9B65B;
    } else if (phase == pcstats::Phase::Lost || phase == pcstats::Phase::Asleep) {
      message = "Telemetry disconnected";
      color = 0xEC6464;
    }
    lv_label_set_text(statusLabel, message);
    lv_obj_set_style_text_color(statusLabel, lv_color_hex(color), 0);
    lv_obj_align(statusLabel, LV_ALIGN_TOP_RIGHT, -9, 5);
    shownPhase = phase;
    shownSensors = sensors;
    dirty = true;
  }
  dirty=dashboard.render(latest,identities,phase==pcstats::Phase::Live)||dirty;
  initialPaint = false;
  return dirty;
}

void setup() {
  pinMode(LCD_BL, OUTPUT);
  digitalWrite(LCD_BL, LOW);
  // Do not start USB if there is nowhere to receive reports.
  const bool queueOk = telemetry.begin();
  if (queueOk) {
    hid.begin();
    USB.begin();
  }
  if (!gfx->begin(LCD_QSPI_HZ)) {
    while (true) delay(1000); // LCD init failed; keep backlight off.
  }
  gfx->fillScreen(0x0000);
  if (!queueOk) fatalDisplay("USB queue failed");
  if (!psramFound()) fatalDisplay("N4R8 PSRAM required");

  lv_init();
  lv_tick_set_cb([]() -> uint32_t { return millis(); });
  auto *disp = lv_display_create(LCD_W, LCD_H);
  if (!disp) fatalDisplay("LCD allocation failed");
  // Same DMA buffer dimensions as the proven full EmojiPad firmware.
  constexpr size_t bytes = LCD_W * 40 * sizeof(uint16_t);
  void *buf1 = heap_caps_malloc(bytes, MALLOC_CAP_INTERNAL | MALLOC_CAP_DMA);
  void *buf2 = heap_caps_malloc(bytes, MALLOC_CAP_INTERNAL | MALLOC_CAP_DMA);
  if (!buf1 || !buf2) fatalDisplay("Draw buffers failed");
  lv_display_set_buffers(disp, buf1, buf2, bytes, LV_DISPLAY_RENDER_MODE_PARTIAL);
  lv_display_set_flush_cb(disp, flush);
  lv_display_add_event_cb(disp, roundArea, LV_EVENT_INVALIDATE_AREA, nullptr);
  auto *theme = lv_theme_default_init(disp, lv_color_hex(0x1F6FD1),
                                     lv_palette_main(LV_PALETTE_RED), true, LV_FONT_DEFAULT);
  lv_display_set_theme(disp, theme);
  buildDashboard();
  state = pcstats::DisplayState(millis()); // Waiting grace begins at first paint.
}

void loop() {
  PadTelemetryHID::Frame frame{};
  if (telemetry.take(frame)) {
    latest=frame.sample;
    state.receive(frame.sample,frame.received);
  }
  for(unsigned slot=0;slot<2;++slot) {
    PadTelemetryHID::IdentityFrame name{};
    if(telemetry.takeIdentity(slot,name)) identities.receive(slot,name.identity,name.received);
  }
  identities.expire(millis());
  auto phase = state.poll(millis());
  if (phase == pcstats::Phase::Asleep) {
    // Keep USB alive, but perform no LVGL work until a fresh frame wakes us.
    setBacklight(false);
  } else {
    bool dirty = render(phase);
    if (dirty || !backlight) {
      // No animations or input devices. Redraw only after a real change,
      // never continuously paint the whole screen on each service packet.
      lv_timer_handler();
      lv_refr_now(nullptr);
      setBacklight(true);
    }
  }
  delay(50); // 20 inexpensive queue checks per second; service normally 2 s.
}
