#include "sd_asset_cache.h"
#include "board.h"
#include <SPI.h>
#include <SD.h>
#include <esp_heap_caps.h>
#include <stdio.h>
#include <string.h>

namespace sd_asset_cache {
namespace {
// The NV3041A display uses the other SPI peripheral. Keep the SD card on
// HSPI to prevent display bus contention (green-tinted frames / SD errors).
SPIClass cardSPI(HSPI);
bool mounted = false;
// A page refresh can ask about the same absent assets every 200 ms. Avoid
// repeating expensive FAT directory scans for IDs confirmed absent.
constexpr size_t NEGATIVE_SLOTS = 96;
uint32_t absent[NEGATIVE_SLOTS] = {};
size_t absentCount = 0;
size_t absentReplace = 0;
uint32_t cacheMissesSkipped = 0;

bool knownAbsent(uint32_t id) {
  for (size_t i = 0; i < absentCount; ++i) if (absent[i] == id) return true;
  return false;
}
void rememberAbsent(uint32_t id) {
  if (knownAbsent(id)) return;
  if (absentCount < NEGATIVE_SLOTS) absent[absentCount++] = id;
  else { absent[absentReplace] = id; absentReplace = (absentReplace + 1) % NEGATIVE_SLOTS; }
}
void forgetAbsent(uint32_t id) {
  for (size_t i = 0; i < absentCount; ++i)
    if (absent[i] == id) { absent[i] = absent[--absentCount]; return; }
}

// Keep timings in RAM while binary CDC owns Serial. Do not inject log text
// into the binary frame stream; the main loop flushes later.
struct SlowOperation { uint32_t asset; uint32_t ms; const char *stage; };
SlowOperation events[32] = {};
size_t eventRead = 0, eventWrite = 0;
uint32_t droppedEvents = 0;
void timed(uint32_t id, const char *stage, uint32_t start) {
  const uint32_t elapsed = millis() - start;
  if (elapsed < 50) return;
  const size_t next = (eventWrite + 1) % 32;
  if (next == eventRead) { ++droppedEvents; return; }
  events[eventWrite] = {id, elapsed, stage};
  eventWrite = next;
}

constexpr const char *DIR = "/emojipad";
constexpr uint32_t MAX_BYTES = 1024 * 1024;
constexpr uint32_t SD_SPI_HZ = 10000000u; // Increase from diagnostic 1 MHz; conservative 10 MHz.
// Only the main Arduino task accesses SD. Never keep a file open while a
// binary CDC transfer owns the port; the transfer may replace a cached asset.
struct Restore {
  File file;
  uint32_t id = 0, length = 0, expected = 0, offset = 0, crc = 0xffffffffu;
  uint8_t *bytes = nullptr;
  bool active = false;
  bool ready = false;
  uint32_t readySinceMs = 0;
};
Restore restore;
// Bounded pending write queue: the upload ACK never waits for SD I/O.
// Each queued job owns its copy so a later page change cannot corrupt it.
struct SaveJob {
  File file;
  uint8_t *bytes = nullptr;
  uint32_t id = 0, length = 0, crc = 0, offset = 0;
  uint32_t phase = 0; // 0 idle, 1 open, 2 write, 3 close/verify-open, 4 verify chunks, 5 install
  uint32_t verifyOffset = 0, verifyCrc = 0xffffffffu;
};
constexpr size_t SAVE_QUEUE = 8;
SaveJob saves[SAVE_QUEUE];
size_t saveHead = 0, saveCount = 0;
SaveJob &activeSave() { return saves[saveHead]; }
String name(uint32_t id);
uint32_t read32(File &file);
uint32_t cacheHits = 0, cacheMisses = 0, cacheRestored = 0;
uint32_t writesQueued = 0, writesCommitted = 0, writesFailed = 0, writesSkipped = 0;
void discardRestore();
void releaseSave();
uint64_t bytesRead = 0, bytesWritten = 0;
// Small completion ring, consumed after RELEASE by the asset manager. The
// write queue has eight slots, so 16 outcomes is sufficient for one burst.
SaveResult results[16] = {};
size_t resultRead = 0, resultWrite = 0;
void reportSave(uint32_t id, uint32_t crc, bool saved) {
  const size_t next = (resultWrite + 1) % 16;
  if (next == resultRead) resultRead = (resultRead + 1) % 16;
  results[resultWrite] = {id, crc, saved};
  resultWrite = next;
}
// Directory scans are incremental: one entry per Arduino loop. A fresh boot
// removes only abandoned .bin.tmp files, never valid cache files. A manual
// clear removes recognised cache files after explicit host confirmation.
File scanDir;
uint8_t scanMode = 0; // 0 idle, 1 abandoned temps, 2 manual clear
bool clearRequested = false;
uint32_t clearRemoved = 0, clearErrors = 0, staleRemoved = 0;
uint32_t backupRecovered = 0, backupRemoved = 0, invalidHeaders = 0, crcRejected = 0;
uint32_t corruptFileId = 0;
bool corruptFilePending = false;
// Opt-in, one-shot fault injection for testing the existing bounded retry path.
// Leave undefined in ordinary builds. Never touches a real existing .bin file.
#if defined(EMOJIPAD_SD_TEST_FAIL_ONCE) && EMOJIPAD_SD_TEST_FAIL_ONCE
bool injectWriteFailure = true;
#endif
uint32_t statsVersion = 1;

bool recognisedName(const String &base, bool &temp) {
  temp = false;
  if (base.length() != 12 && base.length() != 16) return false;
  for (int i = 0; i < 8; ++i) {
    char c = base[i];
    if (!((c >= '0' && c <= '9') || (c >= 'A' && c <= 'F'))) return false;
  }
  if (base.substring(8, 12) != ".bin") return false;
  if (base.length() == 16) {
    if (base.substring(12) != ".tmp" && base.substring(12) != ".bak") return false;
    temp = true;
  }
  return true;
}
void stopScan() {
  if (scanDir) scanDir.close();
  scanMode = 0;
}
void scanOne() {
  if (!mounted) return;
  // Remove a CRC-rejected file after the reader has closed. Do not race an
  // active save of the same ID: the replacement will supersede it.
  if (corruptFilePending && !clearRequested) {
    const uint32_t id = corruptFileId;
    corruptFilePending = false;
    bool replacing = false;
    for (size_t i = 0; i < saveCount; ++i)
      if (saves[(saveHead + i) % SAVE_QUEUE].id == id) replacing = true;
    if (!replacing && SD.exists(name(id))) {
      if (SD.remove(name(id))) ++statsVersion;
      else { ++clearErrors; ++statsVersion; }
    }
  }
  if (clearRequested && scanMode != 2) {
    stopScan();
    // No newly queued writes can start while clear is pending.
    discardRestore();
    while (saveCount) releaseSave();
    scanDir = SD.open(DIR);
    scanMode = scanDir && scanDir.isDirectory() ? 2 : 0;
    if (!scanMode) { ++clearErrors; Serial.println("SD MAINT: clear failed to open /emojipad directory"); }
    clearRequested = false;
    ++statsVersion;
  }
  if (!scanMode) return;
  File entry = scanDir.openNextFile();
  if (!entry) {
    const bool manual = scanMode == 2;
    stopScan();
    if (manual) Serial.printf("SD MAINT: clear complete removed=%lu errors=%lu (reboot to repopulate)\n",
                              (unsigned long)clearRemoved, (unsigned long)clearErrors);
    ++statsVersion;
    return;
  }
  String base = String(entry.name());
  const int slash = base.lastIndexOf('/');
  if (slash >= 0) base = base.substring(slash + 1);
  const bool regular = !entry.isDirectory();
  entry.close(); // Windows/Linux FAT implementations generally need this before remove.
  bool temp = false;
  if (!regular || !recognisedName(base, temp)) return;
  const bool isBackup = base.endsWith(".bak");
  // At boot a .bak is either a recoverable pre-update asset (final missing),
  // or an obsolete backup (final exists). Do not discard it blindly.
  if (scanMode == 1 && isBackup) {
    const String backupPath = String(DIR) + "/" + base;
    const String finalPath = backupPath.substring(0, backupPath.length() - 4);
    if (!SD.exists(finalPath)) {
      if (SD.rename(backupPath, finalPath)) { ++backupRecovered; ++statsVersion; }
      else { ++clearErrors; ++statsVersion; }
    } else {
      // A crash may leave a truncated new final alongside a sound backup.
      // Validate its header/length before deciding that the backup is obsolete.
      File existing = SD.open(finalPath, FILE_READ);
      bool validHeader = false;
      if (existing && existing.size() >= 9) {
        const uint32_t expectedLength = read32(existing);
        read32(existing); // stored CRC, checked during normal restore
        validHeader = expectedLength && expectedLength <= MAX_BYTES &&
                      existing.size() == size_t(expectedLength) + 8;
      }
      if (existing) existing.close();
      if (!validHeader && SD.remove(finalPath) && SD.rename(backupPath, finalPath)) {
        ++backupRecovered; ++statsVersion;
      } else if (validHeader && SD.remove(backupPath)) {
        ++backupRemoved; ++statsVersion;
      } else { ++clearErrors; ++statsVersion; }
    }
    return;
  }
  if (scanMode == 1 && !temp) return;
  // Boot cleanup and a newly queued save could overlap. Never unlink an
  // in-progress temporary file; its CRC and rename still need to complete.
  if (scanMode == 1 && saveCount) {
    for (size_t i = 0; i < saveCount; ++i) {
      const SaveJob &job = saves[(saveHead + i) % SAVE_QUEUE];
      const String activeBase = name(job.id).substring(String(DIR).length() + 1) + ".tmp";
      if (base == activeBase) return;
    }
  }
  // Build a trusted path ourselves instead of using an entry-provided path.
  const String path = String(DIR) + "/" + base;
  if (SD.remove(path)) {
    if (scanMode == 2) ++clearRemoved;
    else ++staleRemoved;
    ++statsVersion;
  } else {
    if (scanMode == 2) ++clearErrors;
    ++statsVersion;
  }
}

void releaseSave() {
  if (activeSave().file) activeSave().file.close();
  if (activeSave().bytes) heap_caps_free(activeSave().bytes);
  activeSave() = SaveJob{};
  if (saveCount) { --saveCount; saveHead = (saveHead + 1) % SAVE_QUEUE; }
}
void failSave(const char *stage, uint32_t started) {
  const uint32_t id = activeSave().id;
  const uint32_t crc = activeSave().crc;
  const String tempPath = name(id) + ".tmp";
  releaseSave();
  reportSave(id, crc, false);
  SD.remove(tempPath);
  ++writesFailed;
  timed(id, stage, started);
}
void discardRestore() {
  if (restore.file) restore.file.close();
  if (restore.bytes) heap_caps_free(restore.bytes);
  restore = Restore{};
}
void crcAdd(uint32_t &crc, const uint8_t *p, size_t n) {
  for (size_t i=0; i<n; ++i) {
    crc ^= p[i];
    for (int b=0;b<8;++b) crc = (crc >> 1) ^ ((crc & 1) ? 0xedb88320u : 0);
  }
}
uint32_t read32(File &file) {
  uint8_t b[4];
  if (file.read(b, 4) != 4) return 0;
  return uint32_t(b[0]) | (uint32_t(b[1]) << 8) | (uint32_t(b[2]) << 16) | (uint32_t(b[3]) << 24);
}
void write32(File &file, uint32_t n) {
  uint8_t b[4] = {uint8_t(n), uint8_t(n >> 8), uint8_t(n >> 16), uint8_t(n >> 24)};
  file.write(b, 4);
}
uint32_t checksum(const uint8_t *p, uint32_t length) {
  uint32_t c = 0xffffffffu;
  for (uint32_t i = 0; i < length; i++) {
    c ^= p[i];
    for (int b = 0; b < 8; b++) c = (c >> 1) ^ ((c & 1) ? 0xedb88320u : 0);
  }
  return ~c;
}
String name(uint32_t id) {
  char path[40];
  snprintf(path, sizeof(path), "/emojipad/%08lX.bin", (unsigned long)id);
  return String(path);
}
}
#ifdef TOUCH_XPT2046
// Both consumers are synchronous on the Arduino task. Never create another
// SPIClass for GPIO11/12/13 or begin/end the bus for each touch.
static_assert(TOUCH_XPT2046_SCK == SDCARD_SCK && TOUCH_XPT2046_MISO == SDCARD_MISO &&
              TOUCH_XPT2046_MOSI == SDCARD_MOSI && TOUCH_XPT2046_CS != SDCARD_CS,
              "R touch/SD must share signals, not chip-selects");
SPIClass &sharedSpi() { return cardSPI; }
bool beginSharedSpi() {
  static bool ready = false;
  if (ready) return true;
  pinMode(TOUCH_XPT2046_CS, OUTPUT);
  digitalWrite(TOUCH_XPT2046_CS, HIGH);
  pinMode(SDCARD_CS, OUTPUT);
  digitalWrite(SDCARD_CS, HIGH);
  ready = cardSPI.begin(SDCARD_SCK, SDCARD_MISO, SDCARD_MOSI, SDCARD_CS);
  return ready;
}
#endif
void begin() {
  discardRestore();
  while (saveCount) releaseSave();
  mounted = false;
  resultRead = resultWrite = 0;
  absentCount = absentReplace = 0;
  cacheMissesSkipped = 0;
  stopScan(); clearRequested = false; clearRemoved = clearErrors = staleRemoved = 0;
  backupRecovered = backupRemoved = invalidHeaders = crcRejected = 0;
  corruptFilePending = false; corruptFileId = 0;
  Serial.println("SD diagnostic: SPI init GPIO12=SCK GPIO13=MISO GPIO11=MOSI GPIO10=CS, HSPI, 10MHz");
  pinMode(SDCARD_CS, OUTPUT);
  digitalWrite(SDCARD_CS, HIGH);
#ifdef TOUCH_XPT2046
  if (!beginSharedSpi()) { Serial.println("Shared SPI init failed"); return; }
#else
  cardSPI.begin(SDCARD_SCK, SDCARD_MISO, SDCARD_MOSI, SDCARD_CS);
#endif
  Serial.println("SD diagnostic: attempting FAT mount (no formatting)");
  if (!SD.begin(SDCARD_CS, cardSPI, SD_SPI_HZ)) {
    Serial.println("SD diagnostic: SD.begin failed (SPI/card/partition); caching disabled");
    return;
  }
  const uint8_t type = SD.cardType();
  if (type == CARD_NONE) {
    Serial.println("SD diagnostic: SD.begin succeeded but CARD_NONE; caching disabled");
    SD.end();
    return;
  }
  Serial.printf("SD diagnostic: detected type=%u capacity=%llu MiB\n",
                (unsigned)type, (unsigned long long)(SD.cardSize() / (1024ULL * 1024ULL)));
  if (!SD.exists(DIR) && !SD.mkdir(DIR)) {
    Serial.println("SD diagnostic: mounted but cannot create /emojipad; caching disabled");
    SD.end();
    return;
  }
  mounted = true;
  scanDir = SD.open(DIR);
  if (scanDir && scanDir.isDirectory()) scanMode = 1;
  else stopScan();
  Serial.printf("SD diagnostic: cache ready, filesystem %lu MiB, free %lu MiB\n",
                (unsigned long)capacityMiB(), (unsigned long)freeMiB());
}
bool available() { return mounted; }
bool idleForStats() { return mounted && !scanMode && !clearRequested && !saveCount && !restore.active && !corruptFilePending; }
bool idleForEmergencyStats() {
  return mounted && !scanMode && !clearRequested && !restore.active &&
         !corruptFilePending && (!saveCount || !activeSave().file);
}
uint32_t freeSpaceMiB() { return freeMiB(); }
bool clearing() { return clearRequested || scanMode == 2; }
uint32_t removedCount() { return clearRemoved; }
bool requestClear() {
  if (!mounted || clearing()) return false;
  // Never run during binary CDC. The next poll starts after RELEASE.
  clearRequested = true;
  ++statsVersion;
  return true;
}
uint32_t capacityMiB() { return mounted ? uint32_t(SD.totalBytes() / (1024 * 1024)) : 0; }
uint32_t freeMiB() { return mounted ? uint32_t((SD.totalBytes() - SD.usedBytes()) / (1024 * 1024)) : 0; }

bool info(uint32_t id, uint32_t &length, uint32_t &crc) {
  length = crc = 0;
  if (!mounted || knownAbsent(id)) { ++cacheMisses; return false; }
  File f = SD.open(name(id), FILE_READ);
  if (!f) { ++cacheMisses; rememberAbsent(id); return false; }
  if (f.size() >= 8) {
    length = read32(f);
    crc = read32(f);
  }
  const bool valid = length && length <= MAX_BYTES &&
                     f.size() == size_t(length) + 8;
  f.close();
  if (!valid) { ++cacheMisses; ++invalidHeaders; ++statsVersion; rememberAbsent(id); length = crc = 0; return false; }
  ++cacheHits;
  return true;
}

void cancel(uint32_t id) {
  if (restore.id == id && (restore.active || restore.ready)) discardRestore();
}

bool loadAsync(uint32_t id, uint8_t *&bytes, uint32_t &length, uint32_t &crc) {
  bytes = nullptr; length = crc = 0;
  if (!mounted || knownAbsent(id)) return false;
  if (restore.ready && restore.id == id) {
    bytes = restore.bytes;
    length = restore.length;
    crc = restore.expected;
    restore.bytes = nullptr;
    restore = Restore{};
    ++cacheRestored;
    return true;
  }
  // If an obsolete page was prefetched but never claimed, do not let its
  // completed buffer prevent other decks from loading indefinitely.
  if (restore.ready && (uint32_t)(millis() - restore.readySinceMs) >= 2000u)
    discardRestore();
  if (restore.active || restore.ready) return false;
  uint32_t len = 0, expected = 0;
  // Read only the header and allocate memory here, never the full image.
  if (!info(id, len, expected)) return false;
  File file = SD.open(name(id), FILE_READ);
  if (!file) { rememberAbsent(id); return false; }
  uint8_t *buffer = (uint8_t *)heap_caps_malloc(len, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
  if (!buffer) { file.close(); return false; }
  // Skip the 8-byte cache header for streaming file reads.
  if (!file.seek(8)) { file.close(); heap_caps_free(buffer); return false; }
  restore.file = file;
  restore.id = id; restore.length = len; restore.expected = expected;
  restore.offset = 0; restore.crc = 0xffffffffu;
  restore.bytes = buffer; restore.active = true;
  return false;
}

void poll() {
  scanOne();
  if (clearRequested || scanMode == 2) return;
  // One bounded cache write (4 KiB maximum) and read (4 KiB maximum) per
  // invocation. This function runs only when CDC binary mode is released.
  if (saveCount != 0) {
    const uint32_t started = millis();
    const uint32_t id = activeSave().id;
    const String finalPath = name(id);
    const String tempPath = finalPath + ".tmp";
    if (activeSave().phase == 1) {
      // Never remove the existing valid .bin before the replacement verifies.
      if (SD.exists(tempPath)) SD.remove(tempPath);
      activeSave().file = SD.open(tempPath, FILE_WRITE);
      if (!activeSave().file) { failSave("async/write-open-failed", started); return; }
      uint8_t header[8] = {uint8_t(activeSave().length), uint8_t(activeSave().length >> 8),
        uint8_t(activeSave().length >> 16), uint8_t(activeSave().length >> 24),
        uint8_t(activeSave().crc), uint8_t(activeSave().crc >> 8),
        uint8_t(activeSave().crc >> 16), uint8_t(activeSave().crc >> 24)};
      if (activeSave().file.write(header, sizeof(header)) != sizeof(header)) {
        failSave("async/write-header-failed", started); return;
      }
      activeSave().phase = 2;
      timed(id, "async/write-open", started);
    } else if (activeSave().phase == 2) {
#if defined(EMOJIPAD_SD_TEST_FAIL_ONCE) && EMOJIPAD_SD_TEST_FAIL_ONCE
      if (injectWriteFailure) {
        injectWriteFailure = false;
        Serial.printf("SD TEST: injecting one write failure for asset=%08lX\n", (unsigned long)id);
        failSave("async/injected-write-failed", started);
        return;
      }
#endif
      const size_t ask = min(uint32_t(4096), activeSave().length - activeSave().offset);
      const size_t count = activeSave().file.write(activeSave().bytes + activeSave().offset, ask);
      if (count != ask) { failSave("async/write-failed", started); return; }
      activeSave().offset += count;
      bytesWritten += count;
      if (activeSave().offset == activeSave().length) activeSave().phase = 3;
      timed(id, "async/write-chunk", started);
    } else if (activeSave().phase == 3) {
      activeSave().file.flush();
      activeSave().file.close();
      // Reopen and verify the *actual on-card bytes* before touching the old file.
      activeSave().file = SD.open(tempPath, FILE_READ);
      if (!activeSave().file || activeSave().file.size() != size_t(activeSave().length) + 8 ||
          read32(activeSave().file) != activeSave().length ||
          read32(activeSave().file) != activeSave().crc) {
        failSave("async/verify-header-failed", started); return;
      }
      activeSave().verifyOffset = 0;
      activeSave().verifyCrc = 0xffffffffu;
      activeSave().phase = 4;
      timed(id, "async/verify-open", started);
    } else if (activeSave().phase == 4) {
      // A 512-byte scratch buffer on the stack, independent of the PSRAM source.
      uint8_t verify[512];
      const size_t ask = min(uint32_t(sizeof(verify)), activeSave().length - activeSave().verifyOffset);
      const size_t count = activeSave().file.read(verify, ask);
      if (count != ask) { failSave("async/verify-read-failed", started); return; }
      crcAdd(activeSave().verifyCrc, verify, count);
      activeSave().verifyOffset += count;
      if (activeSave().verifyOffset == activeSave().length) {
        activeSave().file.close();
        if ((~activeSave().verifyCrc) != activeSave().crc) {
          ++crcRejected;
          failSave("async/verify-crc-failed", started); return;
        }
        activeSave().phase = 5;
      }
      timed(id, "async/verify-chunk", started);
    } else if (activeSave().phase == 5) {
      // FAT rename does not atomically replace an existing name. Preserve a
      // .bak until the replacement is installed, recoverable on the next boot.
      const String backupPath = finalPath + ".bak";
      bool oldMoved = false;
      if (SD.exists(finalPath)) {
        if (SD.exists(backupPath) && !SD.remove(backupPath)) {
          failSave("async/backup-clean-failed", started); return;
        }
        if (!SD.rename(finalPath, backupPath)) {
          failSave("async/backup-rename-failed", started); return;
        }
        oldMoved = true;
      }
      if (!SD.rename(tempPath, finalPath)) {
        // Restore the last known-good cache entry if installing fails.
        if (oldMoved && !SD.rename(backupPath, finalPath))
          Serial.printf("SD RECOVERY: backup retained for asset=%08lX; restore on next boot\n", (unsigned long)id);
        failSave("async/install-rename-failed", started);
        return;
      }
      if (oldMoved && !SD.remove(backupPath))
        Serial.printf("SD RECOVERY: stale backup for asset=%08lX; next boot cleans it\n", (unsigned long)id);
      forgetAbsent(id);
      ++writesCommitted;
      reportSave(id, activeSave().crc, true);
      releaseSave();
      timed(id, "async/verify+install", started);
    }
  }
  if (!restore.active) return;
  const uint32_t start = millis();
  const size_t n = restore.file.read(restore.bytes + restore.offset,
                                   min(uint32_t(4096), restore.length - restore.offset));
  if (!n) {
    const uint32_t id = restore.id;
    discardRestore();
    rememberAbsent(id); ++crcRejected; ++statsVersion;
    corruptFileId = id; corruptFilePending = true;
    timed(id, "async/read-failed", start);
    return;
  }
  crcAdd(restore.crc, restore.bytes + restore.offset, n);
  restore.offset += n;
  bytesRead += n;
  timed(restore.id, "async/read-chunk+crc", start);
  if (restore.offset == restore.length) {
    restore.file.close();
    if ((~restore.crc) != restore.expected) {
      const uint32_t id = restore.id;
      discardRestore();
      // Do not repeatedly re-read a corrupted asset every 200 ms.
      rememberAbsent(id);
      ++crcRejected; ++statsVersion;
      corruptFileId = id; corruptFilePending = true;
      timed(id, "async/crc-failed", start);
    } else {
      restore.active = false;
      restore.ready = true;
      restore.readySinceMs = millis();
    }
  }
}

bool canQueue() { return mounted && !clearing() && saveCount < SAVE_QUEUE; }
bool takeSaveResult(SaveResult &result) {
  if (resultRead == resultWrite) return false;
  result = results[resultRead];
  resultRead = (resultRead + 1) % 16;
  return true;
}
QueueResult store(uint32_t id, const uint8_t *data, uint32_t length, uint32_t crc) {
  if (!mounted || clearing() || !data || !length || length > MAX_BYTES) return QueueResult::Unavailable;
  // Live-image overlay patches and the benchmark are intentionally transient.
  if (id == 0x73000000u || id == 0x54455354u) return QueueResult::Unavailable;
  cancel(id);
  // Keep up to eight independent snapshots. Slots can be replaced or released
  // before their jobs flush, so holding the original pointers is unsafe.
  if (saveCount == SAVE_QUEUE) { ++writesSkipped; return QueueResult::Busy; }
  uint8_t *copy = (uint8_t *)heap_caps_malloc(length, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
  if (!copy) { ++writesFailed; return QueueResult::NoMemory; }
  memcpy(copy, data, length);
  SaveJob &newJob = saves[(saveHead + saveCount) % SAVE_QUEUE];
  newJob.bytes = copy;
  newJob.id = id;
  newJob.length = length;
  newJob.crc = crc;
  newJob.offset = 0;
  newJob.phase = 1;
  ++saveCount;
  ++writesQueued;
  return QueueResult::Queued;
}
void printDiagnostics() {
  // Limit serial output per iteration to keep UI responsive and avoid flooding.
  for (unsigned i = 0; i < 4 && eventRead != eventWrite; ++i) {
    const auto e = events[eventRead];
    eventRead = (eventRead + 1) % 32;
    Serial.printf("SD PERF: asset=%08lX stage=%s duration=%lu ms\n",
                  (unsigned long)e.asset, e.stage, (unsigned long)e.ms);
  }
  // Report when meaningful counters change; quiet when idle. An infrequent
  // heartbeat provides capacity information without flooding the serial log.
  static uint32_t lastStatsMs = 0;
  static uint32_t lastRestored=0,lastSaved=0,lastSkipped=0,lastFailed=0,lastVersion=0;
  const uint32_t now = millis();
  if (mounted && ((now - lastStatsMs >= 5000u &&
      (cacheRestored != lastRestored || writesCommitted != lastSaved ||
       writesSkipped != lastSkipped || writesFailed != lastFailed ||
       statsVersion != lastVersion)) || (now - lastStatsMs >= 300000u))) {
    lastStatsMs = now;
    lastRestored = cacheRestored; lastSaved = writesCommitted;
    lastSkipped = writesSkipped; lastFailed = writesFailed; lastVersion = statsVersion;
    Serial.printf("SD STATS: hits=%lu misses=%lu restored=%lu read=%llu KB queued=%lu saved=%lu skipped=%lu failed=%lu written=%llu KB free=%lu/%lu MiB stale_tmp=%lu backups_restored=%lu backups_cleaned=%lu bad_headers=%lu bad_crc=%lu clear_removed=%lu clear_errors=%lu clearing=%u\n",
      (unsigned long)cacheHits, (unsigned long)cacheMisses, (unsigned long)cacheRestored,
      (unsigned long long)(bytesRead / 1024), (unsigned long)writesQueued,
      (unsigned long)writesCommitted, (unsigned long)writesSkipped,
      (unsigned long)writesFailed, (unsigned long long)(bytesWritten / 1024),
      (unsigned long)freeMiB(), (unsigned long)capacityMiB(),
      (unsigned long)staleRemoved, (unsigned long)backupRecovered,
      (unsigned long)backupRemoved, (unsigned long)invalidHeaders, (unsigned long)crcRejected,
      (unsigned long)clearRemoved,
      (unsigned long)clearErrors, (unsigned)clearing());
  }
}
} // namespace sd_asset_cache
