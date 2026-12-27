#include "history_csv.h"
#include <cassert>
#include <cstring>
#include <string>
#include <vector>

using namespace pcstats;
static void inject(History& h, uint32_t when, uint16_t v, uint8_t valid = 0x3f) {
  pad_telemetry::Sample s{};
  s.valid = valid;
  for (auto& value : s.values) value = v;
  h.record(s, when);
}
static std::string line(const HistoryCsvSnapshot& x, size_t i) {
  char result[HistoryCsvSnapshot::MAX_LINE];
  const size_t length = x.formatLine(i, result, sizeof(result));
  assert(length > 0);
  assert(result[length] == 0);
  assert(result[length-2] == '\r');
  assert(result[length-1] == '\n');
  return std::string(result, length);
}
int main() {
  std::vector<HistoryEntry> ring(HISTORY_CAPACITY);
  std::vector<HistoryEntry> copy(HISTORY_CAPACITY);
  History h;
  h.attach(ring.data(), ring.size());
  HistoryCsvSnapshot snapshot;
  snapshot.attach(copy.data(), copy.size());

  assert(snapshot.capture(h, 1200));
  assert(snapshot.rowCount() == 0);
  assert(snapshot.lineCount() == 1);
  assert(line(snapshot, 0) ==
    "capture_ms,age_ms_at_export,cpu_temp_c,cpu_load_pct,gpu_temp_c,gpu_load_pct,ram_pct,vram_pct\r\n");
  assert(snapshot.formatLine(1, nullptr, 128) == 0);

  inject(h, 1000, 579, 0x25); // CPU T, GPU T, VRAM valid; others blank
  inject(h, 2000, 801);
  assert(snapshot.capture(h, 2500));
  assert(snapshot.rowCount() == 2);
  assert(line(snapshot, 1) == "1000,1500,57.9,,57.9,,,57.9\r\n");
  assert(line(snapshot, 2) == "2000,500,80.1,80.1,80.1,80.1,80.1,80.1\r\n");
  // A further sample must not alter the export in progress.
  inject(h, 3000, 222);
  assert(snapshot.rowCount() == 2);
  assert(line(snapshot, 2) == "2000,500,80.1,80.1,80.1,80.1,80.1,80.1\r\n");
  assert(!snapshot.formatLine(2, nullptr, 0));

  // Ring rollover, and millis() wrap. Oldest retained data is exported first.
  h.attach(ring.data(), ring.size());
  uint32_t t = UINT32_MAX - 3000u;
  inject(h, t, 123);
  t += 1000;
  inject(h, t, 456);
  t += 5000;
  inject(h, t, 789);
  assert(snapshot.capture(h, t + 250));
  assert(snapshot.rowCount() == 3);
  assert(line(snapshot, 1) == "4294964295,6250,12.3,12.3,12.3,12.3,12.3,12.3\r\n");
  assert(line(snapshot, 3) == "2999,250,78.9,78.9,78.9,78.9,78.9,78.9\r\n");

  h.attach(ring.data(), ring.size());
  for (size_t i = 0; i < HISTORY_CAPACITY + 100; ++i)
    inject(h, uint32_t(i * 1000), uint16_t(i % 1000));
  assert(h.size() == HISTORY_CAPACITY);
  assert(snapshot.capture(h, uint32_t((HISTORY_CAPACITY+99)*1000)));
  assert(snapshot.rowCount() == HISTORY_CAPACITY);
  assert(line(snapshot, 1).find("100000,43200000,") == 0);
  assert(line(snapshot, snapshot.rowCount()).find("43300000,0,") == 0);

  // Rejected export when clone storage is too small.
  HistoryCsvSnapshot insufficient;
  HistoryEntry one{};
  insufficient.attach(&one, 1);
  assert(!insufficient.capture(h, uint32_t((HISTORY_CAPACITY+99)*1000)));
}
