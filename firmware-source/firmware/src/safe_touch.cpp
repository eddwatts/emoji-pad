#include "safe_touch.h"
#ifndef TOUCH_XPT2046
#include <Wire.h>

namespace {
  uint32_t s_i2cErrors = 0;
  uint32_t s_invalidCounts = 0;

  // GT911 is initialised at address 0x5D by tp.begin() on this board.
  constexpr uint8_t ADDRESS = GT911_ADDR1;

  bool readReg(uint16_t reg, uint8_t *dst, uint8_t len) {
    Wire.beginTransmission(ADDRESS);
    Wire.write((uint8_t)(reg >> 8));
    Wire.write((uint8_t)reg);
    if (Wire.endTransmission(false) != 0) return false;
    if (Wire.requestFrom(ADDRESS, len, (uint8_t)true) != len) {
      while (Wire.available()) (void)Wire.read();
      return false;
    }
    for (uint8_t i = 0; i < len; ++i) {
      if (!Wire.available()) return false;
      dst[i] = (uint8_t)Wire.read();
    }
    return true;
  }

  bool clearReady() {
    Wire.beginTransmission(ADDRESS);
    Wire.write((uint8_t)(GT911_POINT_INFO >> 8));
    Wire.write((uint8_t)GT911_POINT_INFO);
    Wire.write((uint8_t)0);
    return Wire.endTransmission() == 0;
  }
}

namespace safe_touch {
  void begin() {
    // Do not leave an I2C transaction blocked indefinitely when the controller glitches.
    Wire.setTimeOut(25);
  }

  void read(TAMC_GT911 &touch) {
    touch.touches = 0;
    touch.isTouched = false;

    uint8_t status = 0;
    if (!readReg(GT911_POINT_INFO, &status, 1)) {
      ++s_i2cErrors;
      return;
    }
    if ((status & 0x80) == 0) return;  // no fresh sample available

    const uint8_t count = status & 0x0F;
    // A failing I2C read used to become 0xFF (= 15 touches), corrupting points[5].
    if (count > 5) {
      ++s_invalidCounts;
      if (!clearReady()) ++s_i2cErrors;
      return;
    }
    if (count == 0) {
      if (!clearReady()) ++s_i2cErrors;
      return;
    }

    // UI uses only the first finger. Never access more than one element of points[].
    uint8_t point[7];
    if (!readReg(GT911_POINT_1, point, sizeof point)) {
      ++s_i2cErrors;
      if (!clearReady()) ++s_i2cErrors;
      return;
    }
    const uint16_t x = (uint16_t)point[1] | ((uint16_t)point[2] << 8);
    const uint16_t y = (uint16_t)point[3] | ((uint16_t)point[4] << 8);
    const uint16_t size = (uint16_t)point[5] | ((uint16_t)point[6] << 8);
    // ROTATION_INVERTED in TAMC is raw X/Y passthrough, as used in main.cpp.
    touch.points[0] = TP_Point(point[0], x, y, (uint8_t)min<uint16_t>(size, 255));
    touch.touches = count;
    touch.isTouched = true;
    if (!clearReady()) ++s_i2cErrors;
  }

  uint32_t i2cErrors() { return s_i2cErrors; }
  uint32_t invalidCounts() { return s_invalidCounts; }
}

#endif
