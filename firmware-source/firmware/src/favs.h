#pragma once
#include <Arduino.h>
#include <Preferences.h>

// Favourites = copies of the most-used emoji. The catalogue never reorders;
// Favourites uses sticky slots so a tile never moves while it might be aimed at:
//  - tapping an emoji already on Favourites only bumps its count
//  - a catalogue emoji that out-counts the weakest favourite takes that slot
//    (happens while you're on a catalogue page, so nothing moves under your finger)
//  - full re-sort by count only at boot
namespace favs {
  struct __attribute__((packed)) Entry { uint32_t key; uint16_t count; };
  static_assert(sizeof(Entry) == 6, "Favourite wire entry must be six bytes");
  struct Snapshot { uint16_t entries; uint32_t taps; uint32_t checksum; bool hasData; bool wasCleared; };
  Snapshot snapshot();
  uint8_t exportEntries(uint16_t start, Entry *out, uint8_t capacity);
  bool restoreBegin(uint16_t count, uint32_t taps, uint32_t checksum);
  bool restoreData(uint16_t start, const Entry *items, uint8_t count);
  bool restoreCommit();
  void restoreCancel();
  uint16_t restoreReceived();
  constexpr int SLOTS = 32;

  void begin(Preferences *prefs);  // load counts from NVS, build slots (seeded with the first 32 on first boot)
  int slot(int s);                  // emoji index in slot s, or -1
  bool contains(int idx);

  // Count a use. Returns the slot that changed (or -1); *evicted = emoji that left Favourites (or -1).
  int recordUse(int idx, int *evicted);

  void service();  // call periodically: debounced NVS save
}
