#pragma once
// ---- Guition JC4827W543 N / R / C shared LCD pinout ----
// Confirmed against two independent sources: Arduino_GFX's ESP32_4827A043_QSPI profile
// and the ESPHome device page (devices.esphome.io/devices/guition-jc4827543c).
// Display NV3041A 480x272 IPS on QSPI
#define LCD_CS    45
#define LCD_SCK   47
#define LCD_D0    21
#define LCD_D1    48
#define LCD_D2    40
#define LCD_D3    39
#define LCD_BL     1
#define LCD_QSPI_HZ 40000000  // Arduino_GFX default; ESPHome runs this panel at 20 MHz — drop to that if you see noise
#define LCD_W    480
#define LCD_H    272


// Touch pins are in touch_input.h (selected per R/C/N build); no SD, speaker or radio.
#ifndef PCSTATS_ROTATION
#define PCSTATS_ROTATION 0
#endif
static_assert(PCSTATS_ROTATION == 0 || PCSTATS_ROTATION == 2, "Use rotation 0 or 2");
