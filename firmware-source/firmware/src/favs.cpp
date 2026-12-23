#include "favs.h"
#include <algorithm>
#include "builtin_emoji.h"

namespace {
  constexpr uint32_t DECAY_EVERY = 200;      // taps between halvings, so stale favourites can be overtaken
  constexpr uint32_t SAVE_DELAY_MS = 30000;  // batch NVS writes instead of one per tap

  using favs::Entry;

  Preferences *s_prefs = nullptr;
  uint16_t s_count[BUILTIN_COUNT];
  int16_t s_slot[favs::SLOTS];
  bool s_in[BUILTIN_COUNT];
  uint32_t s_taps = 0;
  Entry *s_staging = nullptr;
  uint16_t s_restoreTotal = 0, s_restoreReceived = 0;
  uint32_t s_restoreTaps = 0, s_restoreHash = 0, s_restoreMs = 0;

  uint32_t hashByte(uint32_t h, uint8_t v) { return (h ^ v) * 16777619u; }
  uint32_t hashU32(uint32_t h, uint32_t v) {
    for (int i = 0; i < 4; i++) h = hashByte(h, (uint8_t)(v >> (8 * i)));
    return h;
  }
  uint32_t snapshotHash(uint32_t taps, const Entry *items, uint16_t count) {
    uint32_t h = hashU32(2166136261u, taps);
    for (uint16_t i = 0; i < count; i++) {
      h = hashU32(h, items[i].key);
      h = hashByte(h, (uint8_t)items[i].count);
      h = hashByte(h, (uint8_t)(items[i].count >> 8));
    }
    return h;
  }

  bool s_dirty = false;
  uint32_t s_lastChange = 0;

  // Counts are keyed by the codepoint sequence, not the tile index, so they
  // follow the right emoji when milestone 2 swaps in a bigger/reordered set
  uint32_t keyOf(int idx) {
    uint32_t h = 2166136261u;  // FNV-1a
    const BuiltinEmoji &e = BUILTIN_EMOJI[idx];
    for (int i = 0; i < e.len; i++)
      for (int b = 0; b < 4; b++) {
        h ^= (e.cp[i] >> (8 * b)) & 0xFF;
        h *= 16777619u;
      }
    return h;
  }

  void load() {
    size_t n = s_prefs->getBytesLength("usage") / sizeof(Entry);
    if (n) {
      Entry *buf = (Entry *)malloc(n * sizeof(Entry));
      if (buf) {
        s_prefs->getBytes("usage", buf, n * sizeof(Entry));
        for (size_t i = 0; i < n; i++)
          for (int j = 0; j < BUILTIN_COUNT; j++)
            if (keyOf(j) == buf[i].key) { s_count[j] = buf[i].count; break; }
        free(buf);
      }
    }
    s_taps = s_prefs->getUInt("taps", 0);
  }

  void save() {
    // Only emoji that have been used: a handful of entries, not a 6 KB blob of zeros
    int n = 0;
    for (int j = 0; j < BUILTIN_COUNT; j++) n += s_count[j] != 0;
    if (n) {
      Entry *buf = (Entry *)malloc(n * sizeof(Entry));
      if (!buf) return;  // try again next service() tick
      int k = 0;
      for (int j = 0; j < BUILTIN_COUNT; j++)
        if (s_count[j]) buf[k++] = {keyOf(j), s_count[j]};
      s_prefs->putBytes("usage", buf, n * sizeof(Entry));
      free(buf);
    } else {
      s_prefs->remove("usage");
    }
    s_prefs->putUInt("taps", s_taps);
    s_dirty = false;
  }
}

namespace favs {
  Snapshot snapshot() {
    uint16_t n = 0;
    uint32_t h = hashU32(2166136261u, s_taps);
    for (int i = 0; i < BUILTIN_COUNT; i++) if (s_count[i]) {
      n++;
      h = hashU32(h, keyOf(i));
      h = hashByte(h, (uint8_t)s_count[i]);
      h = hashByte(h, (uint8_t)(s_count[i] >> 8));
    }
    bool present = s_prefs && (s_prefs->isKey("usage") || s_prefs->isKey("taps"));
    return {n, s_taps, h, present || n != 0 || s_taps != 0,
            s_prefs && s_prefs->getBool("favsclear", false)};
  }

  uint8_t exportEntries(uint16_t start, Entry *out, uint8_t capacity) {
    if (!out || capacity > 9) return 0;
    uint16_t pos = 0;
    uint8_t written = 0;
    for (int i = 0; i < BUILTIN_COUNT && written < capacity; i++) if (s_count[i]) {
      if (pos++ >= start) out[written++] = {keyOf(i), s_count[i]};
    }
    return written;
  }

  void restoreCancel() {
    if (s_staging) free(s_staging);
    s_staging = nullptr;
    s_restoreTotal = s_restoreReceived = 0;
  }

  bool restoreBegin(uint16_t count, uint32_t taps, uint32_t checksum) {
    restoreCancel();
    if (!s_prefs || count == 0 || count > BUILTIN_COUNT || taps == 0) return false;
    s_staging = (Entry *)malloc((size_t)count * sizeof(Entry));
    if (!s_staging) return false;
    s_restoreTotal = count;
    s_restoreTaps = taps;
    s_restoreHash = checksum;
    s_restoreMs = millis();
    return true;
  }

  uint16_t restoreReceived() { return s_restoreReceived; }

  bool restoreData(uint16_t start, const Entry *items, uint8_t count) {
    if (!s_staging || !items || !count || count > 9 || start != s_restoreReceived ||
        (uint32_t)start + count > s_restoreTotal) return false;
    memcpy(s_staging + start, items, count * sizeof(Entry));
    s_restoreReceived += count;
    s_restoreMs = millis();
    return true;
  }

  bool restoreCommit() {
    if (!s_staging || s_restoreReceived != s_restoreTotal ||
        snapshotHash(s_restoreTaps, s_staging, s_restoreTotal) != s_restoreHash) return false;
    // Never commit unknown keys, zeros or duplicate keys to NVS.
    for (uint16_t i = 0; i < s_restoreTotal; i++) {
      if (s_staging[i].count == 0) return false;
      bool found = false;
      for (int j = 0; j < BUILTIN_COUNT; j++) if (keyOf(j) == s_staging[i].key) { found = true; break; }
      if (!found) return false;
      for (uint16_t j = 0; j < i; j++) if (s_staging[j].key == s_staging[i].key) return false;
    }
    size_t bytes = (size_t)s_restoreTotal * sizeof(Entry);
    if (s_prefs->putBytes("usage", s_staging, bytes) != bytes) return false;
    if (s_prefs->putUInt("taps", s_restoreTaps) != sizeof(uint32_t)) return false;
    s_prefs->remove("favsclear");
    restoreCancel();
    begin(s_prefs); // rebuild sorted favourites in RAM; caller refreshes existing LVGL objects
    return true;
  }

  void begin(Preferences *prefs) {
    s_prefs = prefs;
    memset(s_count, 0, sizeof s_count);
    load();

    // Stable sort: with all counts zero (first boot) this is exactly the first 32 = the old page 1
    // Heap, not stack: ~1,000 entries is a big bite of the Arduino loop task's 8 KB stack
    int *order = (int *)malloc(BUILTIN_COUNT * sizeof(int));
    if (!order) {
      // OOM fallback: use the original catalogue order instead of dereferencing null.
      memset(s_in, 0, sizeof s_in);
      for (int s = 0; s < SLOTS; s++) {
        s_slot[s] = s < BUILTIN_COUNT ? s : -1;
        if (s_slot[s] >= 0) s_in[s_slot[s]] = true;
      }
      return;
    }
    for (int i = 0; i < BUILTIN_COUNT; i++) order[i] = i;
    std::stable_sort(order, order + BUILTIN_COUNT, [](int a, int b) { return s_count[a] > s_count[b]; });

    memset(s_in, 0, sizeof s_in);
    for (int s = 0; s < SLOTS; s++) {
      s_slot[s] = s < BUILTIN_COUNT ? order[s] : -1;
      if (s_slot[s] >= 0) s_in[s_slot[s]] = true;
    }
    free(order);
  }

  int slot(int s) { return (s >= 0 && s < SLOTS) ? s_slot[s] : -1; }
  bool contains(int idx) { return s_in[idx]; }

  int recordUse(int idx, int *evicted) {
    *evicted = -1;
    if (s_count[idx] < UINT16_MAX) s_count[idx]++;
    if (++s_taps % DECAY_EVERY == 0)
      for (auto &c : s_count) c >>= 1;
    s_dirty = true;
    s_lastChange = millis();

    if (s_in[idx]) return -1;  // already a favourite: count only, never move it

    // Weakest slot; on ties take the LAST one, so early uses replace bottom-right seeds, not the top-left
    int weakest = -1;
    for (int s = 0; s < SLOTS; s++) {
      if (s_slot[s] < 0) { weakest = s; break; }
      if (weakest < 0 || s_count[s_slot[s]] <= s_count[s_slot[weakest]]) weakest = s;
    }
    if (weakest < 0) return -1;

    int old = s_slot[weakest];
    if (old >= 0 && s_count[idx] <= s_count[old]) return -1;  // must strictly beat it: no churn on ties

    if (old >= 0) s_in[old] = false;
    s_slot[weakest] = idx;
    s_in[idx] = true;
    *evicted = old;
    return weakest;
  }

  void service() {
    if (s_staging && millis() - s_restoreMs > 15000u) restoreCancel();
    if (s_dirty && millis() - s_lastChange > SAVE_DELAY_MS) save();
  }
}
