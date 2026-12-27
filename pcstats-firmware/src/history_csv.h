#pragma once
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include "history.h"

namespace pcstats {
// The COM export is a fixed snapshot, not a live iterator over the ring.
// Optional RAM-only export: a second 844 KiB PSRAM allocation freezes rows
// from changing rows that have not yet been transmitted.
class HistoryCsvSnapshot {
  HistoryEntry* rows_ = nullptr;
  size_t capacity_ = 0;
  size_t count_ = 0;
  uint32_t capturedAtMs_ = 0;

 public:
  static constexpr size_t MAX_LINE = 128;
  static constexpr const char* HEADER =
      "capture_ms,age_ms_at_export,cpu_temp_c,cpu_load_pct,gpu_temp_c,gpu_load_pct,ram_pct,vram_pct\r\n";

  void attach(HistoryEntry* storage, size_t capacity) {
    rows_ = storage;
    capacity_ = capacity;
    count_ = 0;
    capturedAtMs_ = 0;
  }
  bool ready() const { return rows_ && capacity_; }
  bool capture(const History& source, uint32_t now) {
    if (!ready()) return false;
    count_ = 0;
    capturedAtMs_ = now;
    // Ignore anything older than the rolling window. This is safe across
    // millis() rollover because the window is just 12 hours.
    for (size_t i = 0; i < source.size(); ++i) {
      const auto& item = source.at(i);
      if (uint32_t(now - item.ms) > HISTORY_WINDOW_MS) continue;
      if (count_ == capacity_) return false;
      rows_[count_++] = item;
    }
    return true;
  }
  size_t rowCount() const { return count_; }
  size_t lineCount() const { return 1 + count_; } // header + data rows
  uint32_t exportTimeMs() const { return capturedAtMs_; }

  // lines are plain CSV only: no prompts, debugging logs, banners or terminator.
  // Index zero is the header; 1..N are data. Unavailable sensors are blank.
  size_t formatLine(size_t line, char* dest, size_t len) const {
    if (!dest || len < MAX_LINE || line >= lineCount()) return 0;
    if (line == 0) {
      const int written = snprintf(dest, len, "%s", HEADER);
      return written > 0 && size_t(written) < len ? size_t(written) : 0;
    }
    const auto& item = rows_[line - 1];
    size_t n = 0;
    int written = snprintf(dest, len, "%lu,%lu", static_cast<unsigned long>(item.ms),
                           static_cast<unsigned long>(uint32_t(capturedAtMs_ - item.ms)));
    if (written <= 0 || size_t(written) >= len) return 0;
    n = size_t(written);
    for (unsigned sensor = 0; sensor < 6; ++sensor) {
      if (item.valid & (1u << sensor)) {
        const unsigned raw = item.values[sensor];
        written = snprintf(dest + n, len - n, ",%u.%u", raw / 10, raw % 10);
      } else {
        written = snprintf(dest + n, len - n, ",");
      }
      if (written <= 0 || size_t(written) >= len - n) return 0;
      n += size_t(written);
    }
    if (len - n < 3) return 0;
    dest[n++] = '\r';
    dest[n++] = '\n';
    dest[n] = '\0';
    return n;
  }
};
} // namespace pcstats
