#include "deck_protocol.h"
#include "macro_vm.h"
#include <string.h>

namespace deck_proto {
static uint16_t u16(const uint8_t *p) { return (uint16_t)(p[0] | (uint16_t(p[1]) << 8)); }
static uint32_t u32(const uint8_t *p) {
  return uint32_t(p[0]) | uint32_t(p[1]) << 8 | uint32_t(p[2]) << 16 | uint32_t(p[3]) << 24;
}
uint32_t iconId(int index) { return ICON0_ID + (uint32_t(index) << 24); }

static bool validName(const char *name) {
  if (!name[0]) return false;
  for (int i = 0; i < 24 && name[i]; ++i)
    if ((unsigned char)name[i] < 32 || (unsigned char)name[i] > 126) return false;
  return true;
}
static bool validButton(const Manifest &m, int i) {
  const Button &b = m.buttons[i];
  if (!b.id || !b.w || !b.h || b.x >= WIDTH || b.y >= HEIGHT ||
      b.w > WIDTH - b.x || b.h > HEIGHT - b.y) return false;
  if (!m.flat && (!b.assetId || b.assetId == MANIFEST_ID || b.assetId == m.backgroundId)) return false;
  for (int j = 0; j < i; ++j) if (m.buttons[j].id == b.id) return false;
  return true;
}

bool decode(const uint8_t *data, size_t length, Manifest &out) {
  if (!data || length < 40) return false;
  Manifest m{};
  if (memcmp(data, "SDP1", 4) == 0) {
    if (length != V1_MANIFEST_BYTES || data[4] != 1 || data[5] != 6 || data[6] || data[7]) return false;
    m.count = 6;
    m.backgroundCrc = u32(data + 8);
    m.revision = u32(data + 36);
    memcpy(m.name, data + 12, 24);
    for (int i = 0; i < m.count; ++i) {
      const uint8_t *p = data + 40 + i * 16;
      Button &b = m.buttons[i];
      b.id = u16(p); b.x = u16(p + 2); b.y = u16(p + 4);
      b.w = u16(p + 6); b.h = u16(p + 8);
      b.assetId = iconId(i); b.crc = u32(p + 12);
      if (p[10] || p[11]) return false;
    }
  } else if (memcmp(data, "SDP2", 4) == 0) {
    if (length < V2_HEADER_BYTES || data[4] != 2 || data[5] > MAX_BUTTONS || data[6] || data[7]) return false;
    m.count = data[5];
    if (length != V2_HEADER_BYTES + (size_t)m.count * V2_BUTTON_BYTES) return false;
    m.backgroundId = u32(data + 8); m.backgroundCrc = u32(data + 12);
    memcpy(m.name, data + 16, 24);
    m.revision = u32(data + 40); m.pageId = data[44];
    if (!m.pageId || data[45] || data[46] || data[47]) return false;
    for (int i = 0; i < m.count; ++i) {
      const uint8_t *p = data + V2_HEADER_BYTES + i * V2_BUTTON_BYTES;
      Button &b = m.buttons[i];
      b.id = u16(p); b.x = u16(p + 2); b.y = u16(p + 4);
      b.w = u16(p + 6); b.h = u16(p + 8);
      b.assetId = u32(p + 12); b.crc = u32(p + 16);
      if (p[10] || p[11] || u32(p + 20)) return false;
    }
  } else if (memcmp(data, "SDP3", 4) == 0 || memcmp(data, "SDP4", 4) == 0) {
    const bool local = data[3] == '4';
    if (length < V3_HEADER_BYTES || data[4] != (local ? 4 : 3) || data[5] > MAX_BUTTONS || data[6] || data[7]) return false;
    m.flat = true; m.count = data[5];
    size_t next = V3_HEADER_BYTES + (size_t)m.count * V3_BUTTON_BYTES;
    if (length < next || length-next>65536u || (!local && length != next)) return false;
    m.backgroundId = u32(data + 8); m.backgroundCrc = u32(data + 12);
    memcpy(m.name, data + 16, 24);
    m.revision = u32(data + 40); m.pageId = data[44];
    if (!m.pageId || m.backgroundId != pageImageId(m.pageId) || data[45] || data[46] || data[47]) return false;
    for (int i = 0; i < m.count; ++i) {
      const uint8_t *p = data + V3_HEADER_BYTES + i * V3_BUTTON_BYTES;
      Button &b = m.buttons[i];
      b.id = u16(p); b.x = u16(p + 2); b.y = u16(p + 4);
      b.w = u16(p + 6); b.h = u16(p + 8);
      memcpy(b.label, p + 10, 24); b.label[24] = 0;
      b.flags = p[34];
      if ((b.flags & ~(LABEL_ON_DEVICE | LABEL_CENTER | (local ? LOCAL_MACRO : 0))) ||
          ((b.flags & LABEL_CENTER) && !(b.flags & LABEL_ON_DEVICE)) || p[39]) return false;
      b.macroOffset = u32(p+35);
      if (b.flags & LOCAL_MACRO) {
        if (b.macroOffset != next || length-next < macro_vm::HEADER) return false;
        size_t n = macro_vm::u32(data+next+8);
        if (n > length-next || !macro_vm::valid(data+next,n)) return false;
        next += n;
      } else if (b.macroOffset) return false;
      if ((b.flags & LABEL_ON_DEVICE) && !memchr(p + 10, 0, 24)) return false;
    }
    if (next != length) return false;
  } else return false;
  m.name[24] = 0;
  if (!validName(m.name) || !m.backgroundId || m.backgroundId == MANIFEST_ID) return false;
  for (int i = 0; i < m.count; ++i) if (!validButton(m, i)) return false;
  out = m;
  return true;
}

bool decodeIndex(const uint8_t *data, size_t length, Index &out) {
  if (!data || length < INDEX_HEADER_BYTES || memcmp(data, "SDIX", 4) != 0 ||
      (data[4] != 1 && data[4] != 2) || data[5] == 0 || data[5] > MAX_PAGES ||
      data[7] != 0) return false;
  bool modern = data[4] == 2;
  size_t step = modern ? INDEX_V2_ENTRY_BYTES : 1;
  if (length != INDEX_HEADER_BYTES + (size_t)data[5] * step) return false;
  // Validate the complete index before mutating out. Avoid an 18KB stack object.
  // The UI task has a small stack, and nav images are 24x24 RGB565 each.
  bool selectedFound = false;
  for (int i = 0; i < data[5]; ++i) {
    size_t off = INDEX_HEADER_BYTES + (size_t)i * step;
    if (!data[off] || (modern && data[off+1] > NAV_BOTH)) return false;
    selectedFound |= data[off] == data[6];
    for (int j = 0; j < i; ++j)
      if (data[off] == data[INDEX_HEADER_BYTES + (size_t)j * step]) return false;
  }
  if (!selectedFound) return false;
  memset(static_cast<void*>(&out), 0, sizeof(out));
  out.count = data[5]; out.selectedPage = data[6];
  for (int i = 0; i < out.count; ++i) {
    size_t off = INDEX_HEADER_BYTES + (size_t)i * step;
    uint8_t id = data[off];
    out.pages[i] = id;
    if (modern) {
      out.display[i] = data[off+1];
      memcpy(out.icons[i], data + off + 2, NAV_ICON_BYTES);
    }
  }
  return true;
}

bool blit565(uint8_t *dst, int dstW, int dstH,
             const uint8_t *src, int w, int h, int x, int y) {
  if (!dst || !src || dstW <= 0 || dstH <= 0 || w <= 0 || h <= 0 ||
      x < 0 || y < 0 || x >= dstW || y >= dstH ||
      w > dstW - x || h > dstH - y) return false;
  for (int row = 0; row < h; ++row)
    memcpy(dst + ((size_t)(y + row) * dstW + x) * 2,
           src + (size_t)row * w * 2, (size_t)w * 2);
  return true;
}
}
