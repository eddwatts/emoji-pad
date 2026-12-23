#pragma once
#include <Arduino.h>
#include "USBHIDMouse.h"

// Runs in its own FreeRTOS task so LVGL redraws and touch I2C reads can't skew timing.
// Setters are safe to call from the UI loop; the task only reads plain word-sized values.
namespace clicker {
  void begin(USBHIDMouse *mouse);

  void start();
  void stop();
  bool running();

  void setCps(float cps);          // requested rate from the slider
  void setMaxCps(float cps);       // cap pushed by the tray app for the focused game
  float effectiveCps();            // what will actually be used (min of the two)
  void setButton(uint8_t button);  // MOUSE_LEFT / MOUSE_RIGHT / MOUSE_MIDDLE
  void setJitterPct(uint8_t pct);  // +/- random spread on each gap, 0 = metronome
  void setGate(bool allowed);      // false = paused (target app not focused)
  bool gated();

  uint32_t clickCount();
  uint32_t stackFreeBytes();  // ESP-IDF task high-water mark (bytes)
}
