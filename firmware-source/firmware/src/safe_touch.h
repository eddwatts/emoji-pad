#pragma once
// Validated GT911 polling, replacing TAMC_GT911::read() (which trusts touch count).
// Uses TAMC_GT911 only for hardware initialisation and the public point storage.
#include <Arduino.h>
#include "board.h"
#ifdef TOUCH_XPT2046
class Arduino_GFX;
namespace safe_touch {
  struct Touch {
    bool isTouched = false;
    uint8_t touches = 0;
    struct Point { uint16_t x = 0, y = 0; } points[1];
  };
  void beginResistive(Arduino_GFX &gfx);
  void read(Touch &touch);
  uint32_t i2cErrors(); // same diagnostic field; zero for SPI
  uint32_t invalidCounts();
}
#else
#include <TAMC_GT911.h>

namespace safe_touch {
  using Touch = TAMC_GT911;
  void begin();
  void read(TAMC_GT911 &touch);
  uint32_t i2cErrors();
  uint32_t invalidCounts();
}

#endif
