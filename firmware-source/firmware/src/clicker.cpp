#include "clicker.h"
#include "cdc_assets.h"
#include <esp_random.h>

namespace {
  USBHIDMouse *s_mouse = nullptr;
  TaskHandle_t s_taskHandle = nullptr;
  volatile bool s_running = false;
  volatile bool s_gate = true;
  volatile float s_cps = 10.0f;
  volatile float s_maxCps = 50.0f;
  volatile uint8_t s_button = MOUSE_LEFT;
  volatile uint8_t s_jitterPct = 0;
  volatile uint32_t s_count = 0;

  // Games that poll mouse state once per frame miss sub-frame clicks;
  // 20 ms spans a full 60 fps frame.
  constexpr uint32_t HOLD_MS = 20;

  void task(void *) {
    TickType_t next = xTaskGetTickCount();
    for (;;) {
      if (!s_running || !s_gate) {
        vTaskDelay(pdMS_TO_TICKS(10));
        next = xTaskGetTickCount();  // reset schedule so resuming doesn't burst to "catch up"
        continue;
      }

      float cps = s_cps < s_maxCps ? s_cps : s_maxCps;
      uint32_t interval = (uint32_t)(1000.0f / cps);
      uint32_t hold = min(HOLD_MS, interval / 2);

      int32_t gap = (int32_t)interval;
      if (s_jitterPct) {
        int32_t span = (int32_t)interval * s_jitterPct / 100;
        gap += (int32_t)(esp_random() % (uint32_t)(2 * span + 1)) - span;
      }
      gap = max(gap, (int32_t)hold + 2);  // never schedule the next press before this release

      uint8_t btn = s_button;  // latch: changing button mid-click must release the one pressed
      s_mouse->press(btn);
      vTaskDelay(pdMS_TO_TICKS(hold));
      s_mouse->release(btn);
      s_count = s_count + 1;

      // Fixed cadence from the press time, not from "now", so hold/USB latency doesn't drift the rate
      vTaskDelayUntil(&next, pdMS_TO_TICKS(gap));
    }
  }
}

namespace clicker {
  void begin(USBHIDMouse *mouse) {
    s_mouse = mouse;
    // Core 0: Arduino loop + LVGL live on core 1, keep them from starving each other
    BaseType_t result = xTaskCreatePinnedToCore(task, "clicker", 4096, nullptr, 5, &s_taskHandle, 0);
    if (result != pdPASS) {
      s_gate = false;
      if (!cdc_assets::claimed()) Serial.println("ERROR: clicker task could not be created");
    }
  }

  void start() { s_count = 0; s_running = true; }
  void stop() { s_running = false; }
  bool running() { return s_running; }

  void setCps(float cps) { s_cps = constrain(cps, 0.1f, 100.0f); }
  void setMaxCps(float cps) { s_maxCps = cps > 0 ? cps : 50.0f; }
  float effectiveCps() { return s_cps < s_maxCps ? s_cps : s_maxCps; }
  void setButton(uint8_t b) { s_button = b; }
  void setJitterPct(uint8_t pct) { s_jitterPct = min<uint8_t>(pct, 50); }
  void setGate(bool allowed) { s_gate = allowed; }
  bool gated() { return !s_gate; }

  uint32_t clickCount() { return s_count; }
  uint32_t stackFreeBytes() { return s_taskHandle ? uxTaskGetStackHighWaterMark(s_taskHandle) : 0; }
}
