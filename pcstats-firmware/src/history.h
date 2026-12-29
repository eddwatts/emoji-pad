#pragma once
#include <stdint.h>
#include <stddef.h>
#include "telemetry_protocol.h"

namespace pcstats {
constexpr uint32_t HISTORY_WINDOW_MS = 12u * 60u * 60u * 1000u;
constexpr uint32_t HISTORY_MIN_INTERVAL_MS = 900u; // 1 Hz with host scheduling jitter
// Allocate for nominal 1 Hz telemetry; the lower acceptance threshold only tolerates jitter.
constexpr size_t HISTORY_CAPACITY = HISTORY_WINDOW_MS / 1000u + 1u;

// One timestamp shared by six core and two optional cable readings. Allocation is supplied by
// the firmware so the 844 KiB ring can live in PSRAM, not internal DMA memory.
struct HistoryEntry {
  uint32_t ms;
  uint16_t values[8];
  uint8_t valid;
  uint8_t reserved;
};
static_assert(sizeof(HistoryEntry) == 24, "Unexpected history entry packing");

struct HistoryHit { uint32_t ageMs; uint16_t value; };
class History {
  HistoryEntry* data_ = nullptr;
  size_t cap_ = 0, start_ = 0, count_ = 0;
  uint32_t previousMs_ = 0;
  bool received_ = false;

 public:
  History() = default;
  void attach(HistoryEntry* storage, size_t capacity) {
    data_ = storage;
    cap_ = capacity;
    start_ = count_ = 0;
    received_ = false;
  }
  bool ready() const { return data_ && cap_; }
  size_t size() const { return count_; }
  const HistoryEntry& at(size_t i) const { return data_[(start_ + i) % cap_]; }

  void expire(uint32_t now) {
    // millis() wrap safe: history is only 12 hours, well below 2^31 ms.
    while(count_ && uint32_t(now - at(0).ms) > HISTORY_WINDOW_MS) {
      start_ = (start_ + 1) % cap_;
      --count_;
    }
  }
  // True if a new history sample was appended; 900 ms tolerance avoids dropping 1 Hz jitter.
  bool record(const pad_telemetry::Sample& sample, uint32_t ms) {
    if(!ready()) return false;
    expire(ms);
    HistoryEntry entry{};
    entry.ms = ms;
    entry.valid = sample.valid;
    for(unsigned i=0;i<8;++i) entry.values[i] = sample.values[i];
    bool appended = true;
    if(received_ && count_ && uint32_t(ms - previousMs_) < HISTORY_MIN_INTERVAL_MS) {
      // Coalesce an unusually fast host stream without exhausting the ring.
      data_[(start_ + count_ - 1) % cap_] = entry;
      appended = false;
    } else {
      if(count_ == cap_) { start_ = (start_ + 1) % cap_; --count_; }
      data_[(start_ + count_) % cap_] = entry;
      ++count_;
      previousMs_ = ms; // window starts at this point, even if later coalesced
    }
    received_ = true;
    return appended;
  }

  bool nearest(unsigned sensor, uint32_t ageWantedMs, uint32_t now,
               HistoryHit& hit, uint32_t toleranceMs = 15000) const {
    if(sensor >= 8) return false;
    uint32_t best = toleranceMs + 1;
    bool found = false;
    for(size_t i=0;i<count_;++i) {
      const auto& p = at(i);
      const uint32_t age = uint32_t(now - p.ms);
      if(age > HISTORY_WINDOW_MS || !(p.valid & (1u << sensor))) continue;
      const uint32_t distance = age > ageWantedMs ? age - ageWantedMs : ageWantedMs - age;
      if(distance < best) { best = distance; hit={age,p.values[sensor]}; found=true; }
    }
    return found;
  }
};
}
