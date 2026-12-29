#pragma once
#include <Arduino.h>
#include "board.h"
#ifdef TOUCH_XPT2046
class SPIClass;
#endif
namespace sd_asset_cache {
  #ifdef TOUCH_XPT2046
  bool beginSharedSpi();
  SPIClass &sharedSpi();
  #endif
  void begin(); // Never formats a card or changes files outside /emojipad
  bool available();
  bool idleForStats(); // share the existing mount; no ordinary stats IO during asset work
// Safe between CDC commands: queued assets may wait, but no SD file may be open.
bool idleForEmergencyStats();
  void printDiagnostics(); // call only when binary CDC has released Serial
  uint32_t capacityMiB();
  uint32_t freeMiB();
  // Bounded incremental restores (one 4 KiB read per loop).
  void poll();
  bool loadAsync(uint32_t id, uint8_t *&bytes, uint32_t &length, uint32_t &crc);
  // Query the validated file header without loading the entire image into PSRAM.
  bool info(uint32_t id, uint32_t &length, uint32_t &crc);
  void cancel(uint32_t id);
  // Maintenance: never formats SD or touches files outside /emojipad.
  bool requestClear(); // schedules deletion of recognised cached assets only
  bool clearing();
  uint32_t removedCount();
  uint32_t freeSpaceMiB();
  // Queue a PSRAM-owned snapshot; bounded writes are performed by poll().
  enum class QueueResult : uint8_t { Queued, Busy, Unavailable, NoMemory };
  QueueResult store(uint32_t id, const uint8_t *bytes, uint32_t length, uint32_t crc);
  // Completion is reported only after the .tmp file has been closed and renamed.
  struct SaveResult { uint32_t id, crc; bool saved; };
  bool takeSaveResult(SaveResult &result);
  bool canQueue();
}
