#pragma once
#include <Arduino.h>

// Version 1 CDC bulk transport. All commands and replies are binary once
// HELLO has been received. HID remains the normal control channel.
namespace cdc_assets {
  void begin();
  void poll();
  // SD write completion / bounded retry from CRC-verified PSRAM copies.
  void servicePersistence();
  bool claimed();             // the USB CDC port is reserved for binary data
  uint32_t bytesStored();     // total committed data in PSRAM
  struct AssetView { const uint8_t *data; uint32_t length; uint32_t crc; };
  // Valid until that asset ID is replaced or the board reboots. Do not keep
  // pointer in an LVGL object across an upload; stage and swap on commit.
  bool getAsset(uint32_t id, AssetView &out);
}
