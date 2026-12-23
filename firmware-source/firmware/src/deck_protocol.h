#pragma once
#include <stddef.h>
#include <stdint.h>

// SDP3 transfers a single flattened RGB565 frame per page plus touch zones
// and optional device-rendered ASCII captions. SDP1/SDP2 remain readable.
namespace deck_proto {
constexpr uint32_t MANIFEST_ID = 0x464D4453u; // legacy 'SDMF'
constexpr uint32_t BACKGROUND_ID = 0x47424453u;
constexpr uint32_t ICON0_ID = 0x30494453u;
constexpr uint32_t INDEX_ID = 0x72000000u;
constexpr int WIDTH = 480, HEIGHT = 232;
constexpr int MAX_BUTTONS = 24, MAX_PAGES = 16;
constexpr size_t IMAGE_BYTES = (size_t)WIDTH * HEIGHT * 2;
constexpr size_t V1_MANIFEST_BYTES = 40 + 6 * 16;
constexpr size_t V2_HEADER_BYTES = 48, V2_BUTTON_BYTES = 24;
constexpr size_t V3_HEADER_BYTES = 48, V3_BUTTON_BYTES = 40;
constexpr size_t INDEX_HEADER_BYTES = 8;
constexpr int NAV_ICON_W = 24, NAV_ICON_H = 24;
constexpr size_t NAV_ICON_BYTES = NAV_ICON_W * NAV_ICON_H * 2;
constexpr size_t INDEX_V2_ENTRY_BYTES = 2 + NAV_ICON_BYTES;
constexpr uint8_t NAV_NAME = 0, NAV_ICON = 1, NAV_BOTH = 2;
constexpr uint8_t LABEL_ON_DEVICE = 1;
constexpr uint8_t LOCAL_MACRO = 4;
constexpr uint8_t LABEL_CENTER = 2; // text-only button: match centre-aligned PC preview

constexpr uint32_t pageImageId(uint8_t pageId) { return 0x70000000u | pageId; }
constexpr uint32_t pageManifestId(uint8_t pageId) { return 0x71000000u | pageId; }

struct Button {
  uint16_t id = 0, x = 0, y = 0, w = 0, h = 0;
  uint32_t assetId = 0, crc = 0;
  uint32_t macroOffset = 0;
  char label[25] = {};
  uint8_t flags = 0;
};
struct Manifest {
  char name[25] = {};
  uint8_t pageId = 1;
  uint8_t count = 0;
  bool flat = false;
  uint32_t backgroundId = BACKGROUND_ID;
  uint32_t backgroundCrc = 0;
  uint32_t revision = 0;
  Button buttons[MAX_BUTTONS] = {};
};
struct Index {
  uint8_t count = 0;
  uint8_t selectedPage = 0;
  uint8_t pages[MAX_PAGES] = {};
  uint8_t display[MAX_PAGES] = {};
  uint8_t icons[MAX_PAGES][NAV_ICON_BYTES] = {};
};
bool decode(const uint8_t *data, size_t length, Manifest &out);
bool decodeIndex(const uint8_t *data, size_t length, Index &out);
uint32_t iconId(int index);
bool blit565(uint8_t *dst, int dstW, int dstH,
             const uint8_t *src, int w, int h, int x, int y);
}
