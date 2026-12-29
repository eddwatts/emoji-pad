#include "cdc_assets.h"
#include "streamdeck.h"
#include "sd_asset_cache.h"
#include "stats_history_api.h"
#include <esp_heap_caps.h>
#include <string.h>

namespace cdc_assets {
namespace {
constexpr uint32_t MAGIC = 0x31445045; // bytes 'E','P','D','1', little endian
constexpr uint8_t VERSION = 1;
constexpr size_t HEADER_BYTES = 16;
constexpr size_t CHUNK_BYTES = 4096;
constexpr size_t MAX_PAYLOAD = CHUNK_BYTES + 4; // 4 byte offset + chunk
constexpr uint32_t MAX_ASSET_BYTES = 1024 * 1024;
constexpr size_t SLOTS = 72; // 16 cached pages * 2 assets + index + legacy/test assets
constexpr uint32_t FRAME_TIMEOUT_MS = 2000;
// Abandoned CDC sessions must not indefinitely suppress SD persistence.
constexpr uint32_t CLAIM_TIMEOUT_MS = 60000;

// Replies: same opcode with bit 7 set, 12-byte payload [status, value, extra].
enum Status : uint32_t { OK = 0, BAD_STATE = 1, BAD_ARGUMENT = 2,
                         NO_MEMORY = 3, BAD_CRC = 4, TOO_LARGE = 5,
                         UNKNOWN_COMMAND = 6 };
enum Op : uint8_t { HELLO = 1, BEGIN = 0x10, CHUNK = 0x11,
                    COMMIT = 0x12, ABORT = 0x13, QUERY = 0x14 };
struct Slot {
  uint32_t id = 0; uint8_t *bytes = nullptr; uint32_t length = 0; uint32_t crc = 0;
  bool persistPending = false, persistInFlight = false;
  uint8_t persistAttempts = 0; // 1 initial + 5 retries, queue-full waits do not count
  uint32_t persistDueMs = 0;
};
static Slot slots[SLOTS];
static bool binaryMode = false;
static uint8_t header[HEADER_BYTES];
static uint8_t payload[MAX_PAYLOAD];
static uint32_t headerUsed = 0, payloadUsed = 0, expectedPayload = 0;
static uint32_t lastRxMs = 0;
static uint8_t *pending = nullptr;
static uint32_t pendingId = 0, pendingLen = 0, pendingCrc = 0, received = 0;
static uint32_t storedBytes = 0;
static constexpr uint8_t MAX_SAVE_ATTEMPTS = 6;
static bool persistentAsset(uint32_t id) {
  return id != 0x73000000u && id != 0x54455354u;
}
static void scheduleRetry(Slot &slot) {
  if (slot.persistAttempts >= MAX_SAVE_ATTEMPTS) {
    Serial.printf("SD RETRY: GIVE UP asset=%08lX crc=%08lX after %u attempts; PSRAM intact\n",
                  (unsigned long)slot.id, (unsigned long)slot.crc, (unsigned)slot.persistAttempts);
    slot.persistPending = false;
    return;
  }
  const uint32_t delayMs = 250u << min(uint8_t(slot.persistAttempts), uint8_t(4));
  slot.persistDueMs = millis() + delayMs;
  slot.persistPending = true;
}
static void handleSaveResult(const sd_asset_cache::SaveResult &result) {
  for (auto &slot : slots) {
    if (!slot.bytes || slot.id != result.id || slot.crc != result.crc || !slot.persistInFlight) continue;
    slot.persistInFlight = false;
    if (result.saved) {
      slot.persistPending = false;
      Serial.printf("SD RETRY: SAVED asset=%08lX attempts=%u\n",
                    (unsigned long)slot.id, (unsigned)slot.persistAttempts);
    } else {
      Serial.printf("SD RETRY: WRITE FAILED asset=%08lX attempt=%u/%u\n",
                    (unsigned long)slot.id, (unsigned)slot.persistAttempts, (unsigned)MAX_SAVE_ATTEMPTS);
      scheduleRetry(slot);
    }
    return;
  }
}

static uint32_t u32(const uint8_t *p) {
  return uint32_t(p[0]) | uint32_t(p[1]) << 8 |
         uint32_t(p[2]) << 16 | uint32_t(p[3]) << 24;
}
static void put32(uint8_t *p, uint32_t v) {
  p[0] = v; p[1] = v >> 8; p[2] = v >> 16; p[3] = v >> 24;
}
static uint32_t crc32(const uint8_t *bytes, uint32_t length) {
  uint32_t crc = 0xFFFFFFFF;
  for (uint32_t i = 0; i < length; i++) {
    crc ^= bytes[i];
    for (int j = 0; j < 8; j++)
      crc = (crc >> 1) ^ ((crc & 1) ? 0xEDB88320UL : 0);
  }
  return crc ^ 0xFFFFFFFF;
}
static void reply(uint8_t opcode, uint32_t seq, Status status, uint32_t value = 0, uint32_t extra = 0) {
  uint8_t frame[HEADER_BYTES + 12];
  put32(frame, MAGIC);
  frame[4] = opcode | 0x80;
  frame[5] = VERSION;
  frame[6] = frame[7] = 0;
  put32(frame + 8, seq);
  put32(frame + 12, 12);
  put32(frame + 16, status);
  put32(frame + 20, value);
  put32(frame + 24, extra);
  Serial.write(frame, sizeof(frame));
}
static void replyData(uint8_t op,uint32_t seq,const uint8_t* data,uint32_t bytes){
  uint8_t frame[HEADER_BYTES+12];
  put32(frame,MAGIC);frame[4]=op|0x80;frame[5]=VERSION;frame[6]=frame[7]=0;
  put32(frame+8,seq);put32(frame+12,12+bytes);put32(frame+16,OK);
  put32(frame+20,bytes);put32(frame+24,crc32(data,bytes));
  if(Serial.write(frame,sizeof(frame))==sizeof(frame)&&bytes)Serial.write(data,bytes);
}
static void cancelPending() {
  if (pending) heap_caps_free(pending);
  pending = nullptr;
  pendingLen = received = pendingId = pendingCrc = 0;
}
static Slot *findSlot(uint32_t id) {
  for (auto &slot : slots) if (slot.bytes && slot.id == id) return &slot;
  return nullptr;
}
static Slot *freeSlot();
static Slot *restoreSlot(uint32_t id) {
  Slot *slot = findSlot(id);
  if (slot) return slot;
  slot = freeSlot();
  if (!slot) return nullptr;
  uint8_t *data = nullptr;
  uint32_t len = 0, crc = 0;
  if (!sd_asset_cache::loadAsync(id, data, len, crc)) return nullptr;
  slot->id = id; slot->bytes = data; slot->length = len; slot->crc = crc;
  storedBytes += len;
  return slot;
}
static Slot *freeSlot() {
  for (auto &slot : slots) if (!slot.bytes) return &slot;
  return nullptr;
}
static void handle(uint8_t op, uint32_t seq, const uint8_t *p, uint32_t n) {
  if (op == HELLO) {
    if (n) { reply(op, seq, BAD_ARGUMENT); return; }
    // Only after this point does USB CDC stop carrying human-readable logs.
    // HELLO begins a fresh transfer session. Retain committed slots, but
    // discard a partial asset left by a crashed/disconnected host.
    cancelPending();
    binaryMode = true;
    reply(op, seq, OK, ESP.getFreePsram(), MAX_ASSET_BYTES);
    return;
  }
  if (!binaryMode) return;
  if (op == BEGIN) {
    if (n != 12) { reply(op, seq, BAD_ARGUMENT); return; }
    uint32_t id = u32(p), len = u32(p + 4), crc = u32(p + 8);
    if (!len || len > MAX_ASSET_BYTES) { reply(op, seq, TOO_LARGE, MAX_ASSET_BYTES); return; }
    if (pending) { reply(op, seq, BAD_STATE); return; }
    if (!findSlot(id) && !freeSlot()) { reply(op, seq, NO_MEMORY); return; }
    pending = (uint8_t *)heap_caps_malloc(len, MALLOC_CAP_SPIRAM | MALLOC_CAP_8BIT);
    if (!pending) { reply(op, seq, NO_MEMORY); return; }
    pendingId = id; pendingLen = len; pendingCrc = crc; received = 0;
    reply(op, seq, OK, len, ESP.getFreePsram());
  } else if (op == CHUNK) {
    if (!pending) { reply(op, seq, BAD_STATE); return; }
    if (n <= 4 || u32(p) != received || n - 4 > pendingLen - received) {
      reply(op, seq, BAD_ARGUMENT, received); return;
    }
    memcpy(pending + received, p + 4, n - 4);
    received += n - 4;
    reply(op, seq, OK, received);
  } else if (op == COMMIT) {
    if (n || !pending || received != pendingLen) { reply(op, seq, BAD_STATE, received); return; }
    const uint32_t calculated = crc32(pending, pendingLen);
    if (calculated != pendingCrc) {
      reply(op, seq, BAD_CRC, calculated);
      cancelPending();
      return;
    }
    Slot *slot = findSlot(pendingId);
    if (!slot) slot = freeSlot();
    if (!slot) { reply(op, seq, NO_MEMORY); cancelPending(); return; }
    if (slot->bytes) {
      storedBytes -= slot->length;
      heap_caps_free(slot->bytes);
    }
    slot->id = pendingId; slot->bytes = pending;
    slot->length = pendingLen; slot->crc = calculated;
    storedBytes += pendingLen;
    pending = nullptr; pendingLen = received = pendingId = pendingCrc = 0;
    // USB COMMIT acknowledges a PSRAM asset, not durable SD storage.
    // Queue saturation is automatically recovered from this existing PSRAM
    // copy after RELEASE, without requesting the same 223 KB over USB again.
    slot->persistPending = persistentAsset(slot->id) && sd_asset_cache::available();
    slot->persistInFlight = false;
    slot->persistAttempts = 0;
    slot->persistDueMs = millis();
    reply(op, seq, OK, slot->length, slot->crc);
  } else if (op == ABORT) {
    if (n) { reply(op, seq, BAD_ARGUMENT); return; }
    cancelPending();
    reply(op, seq, OK);
  } else if (op == 0x15) { // RELEASE: restore CDC diagnostics after test
    if (n) { reply(op, seq, BAD_ARGUMENT); return; }
    cancelPending();
    reply(op, seq, OK);
    binaryMode = false;
  } else if (op == QUERY) {
    if (n != 4) { reply(op, seq, BAD_ARGUMENT); return; }
    const uint32_t id = u32(p);
    const Slot *slot = findSlot(id);
    uint32_t len = 0, crc = 0;
    if (slot) reply(op, seq, OK, slot->length, slot->crc);
    else if (sd_asset_cache::info(id, len, crc)) reply(op, seq, OK, len, crc);
    else reply(op, seq, BAD_STATE);
  } else if (op == 0x19) { // SD_STATUS: availability, capacity MiB, free MiB
    if (n) { reply(op, seq, BAD_ARGUMENT); return; }
    reply(op, seq, OK, sd_asset_cache::available() ? 1 : 0,
          sd_asset_cache::capacityMiB());
  } else if (op == 0x1A) { // SD_CAPACITY: free MiB, total MiB
    if (n) { reply(op, seq, BAD_ARGUMENT); return; }
    if (!sd_asset_cache::available()) { reply(op, seq, BAD_STATE); return; }
    reply(op, seq, OK, sd_asset_cache::freeSpaceMiB(), sd_asset_cache::capacityMiB());
  } else if (op == 0x1B) { // SD_CLEAR: explicit user-confirmed maintenance operation
    if (n) { reply(op, seq, BAD_ARGUMENT); return; }
    if (!sd_asset_cache::requestClear()) { reply(op, seq, BAD_STATE); return; }
    // A user-requested clear must not be undone by automatic retries.
    for (auto &slot : slots) { slot.persistPending = false; slot.persistInFlight = false; }
    reply(op, seq, OK);
  } else if (op == 0x18) { // CAPABILITIES, bit 0 = overlays, bit 1 = SDP4 local macros, bit 2 = EMAC v2, bit 3 = EMAC v3, bit 4 = EMAC v4, bit 5 = daily history, bit 6 = explicit history flush
    if (n) { reply(op, seq, BAD_ARGUMENT); return; }
    reply(op, seq, OK, 127, 256 * 1024);
  } else if (op == 0x16) { // APPLY_PATCH: u32 asset, u8 page, u16 button,x,y,w,h
    if (n != 15) { reply(op, seq, BAD_ARGUMENT); return; }
    const uint32_t asset = u32(p);
    if (asset != 0x73000000u) { reply(op, seq, BAD_ARGUMENT); return; }
    Slot *slot = findSlot(asset);
    if (!slot) { reply(op, seq, BAD_STATE); return; }
    auto u16=[](const uint8_t *q)->uint16_t { return uint16_t(q[0]) | (uint16_t(q[1])<<8); };
    auto result = streamdeck::setImagePatch(p[4],u16(p+5),u16(p+7),u16(p+9),
                                            u16(p+11),u16(p+13),slot->bytes,slot->length);
    if (result == streamdeck::PatchResult::Ok) {
      const uint32_t size=slot->length;
      storedBytes-=slot->length; heap_caps_free(slot->bytes); *slot=Slot{};
      reply(op,seq,OK,size);
    } else reply(op,seq,result == streamdeck::PatchResult::NoMemory ? NO_MEMORY : BAD_ARGUMENT);
  } else if (op == 0x17) { // CLEAR_PATCH: u8 page, u16 button
    if (n != 3) { reply(op, seq, BAD_ARGUMENT); return; }
    uint16_t button=uint16_t(p[1]) | (uint16_t(p[2])<<8);
    auto result=streamdeck::clearImagePatch(p[0],button);
    reply(op,seq,result == streamdeck::PatchResult::Ok ? OK : BAD_ARGUMENT);
  } else if(op==0x25){
    if(pending||n!=4||u32(p)>1){reply(op,seq,BAD_ARGUMENT);return;}
    reply(op,seq,statsBaseline(u32(p)!=0)?OK:BAD_STATE);
  } else if((op>=0x20&&op<=0x24)||op==0x26){
    if(pending||!sd_asset_cache::idleForStats()||!statsHistory().canBrowse()){
      reply(op,seq,BAD_STATE);return;
    }
    auto& log=statsHistory();
    if(op==0x26&&n==0){
      // Bound each command to one append; the tray repeats until the
      // buffer is empty. No retention deletion during a recording read.
      const bool hadRows=log.pending()!=0;
      log.pump(millis(),true,false);
      if(hadRows&&!log.canRecord()){reply(op,seq,BAD_STATE);return;}
      reply(op,seq,OK,log.pending());return;
    }
    if(op==0x20&&n==0){reply(op,seq,OK,log.days());return;}
    if(op==0x21&&n==0){
      uint32_t days[64];size_t count=0;
      if(!log.list(days,64,count)){reply(op,seq,BAD_STATE);return;}
      uint8_t data[sizeof(days)];for(size_t i=0;i<count;++i)put32(data+4*i,days[i]);
      replyData(op,seq,data,count*4);return;
    }
    if(op==0x22&&n==4){
      uint32_t bytes;if(log.size(u32(p),bytes))reply(op,seq,OK,bytes);else reply(op,seq,BAD_STATE);return;
    }
    if(op==0x23&&n==12){
      uint32_t len=u32(p+8);static uint8_t data[4096];
      if(!len||len>sizeof(data)){reply(op,seq,BAD_ARGUMENT);return;}
      if(log.read(u32(p),u32(p+4),data,len))replyData(op,seq,data,len);else reply(op,seq,BAD_STATE);return;
    }
    if(op==0x24&&n==4){reply(op,seq,statsRetention(u32(p))?OK:BAD_ARGUMENT);return;}
    reply(op,seq,BAD_ARGUMENT);
  } else {
    reply(op, seq, UNKNOWN_COMMAND);
  }
}
static void resetParser() {
  headerUsed = payloadUsed = expectedPayload = 0;
}
static void feed(uint8_t byte) {
  lastRxMs = millis();
  if (headerUsed < 4) {
    constexpr uint8_t prefix[] = {'E','P','D','1'};
    if (byte != prefix[headerUsed]) {
      headerUsed = byte == prefix[0] ? 1 : 0;
      if (headerUsed) header[0] = byte;
      return;
    }
    header[headerUsed++] = byte;
    return;
  }
  if (headerUsed < HEADER_BYTES) {
    header[headerUsed++] = byte;
    if (headerUsed == HEADER_BYTES) {
      expectedPayload = u32(header + 12);
      if (header[5] != VERSION || header[6] || header[7] || expectedPayload > MAX_PAYLOAD) {
        // Malformed input: reset and wait for the next magic prefix.
        resetParser();
      } else if (!expectedPayload) {
        handle(header[4], u32(header + 8), nullptr, 0);
        resetParser();
      }
    }
    return;
  }
  payload[payloadUsed++] = byte;
  if (payloadUsed == expectedPayload) {
    handle(header[4], u32(header + 8), payload, expectedPayload);
    resetParser();
  }
}
} // namespace

void begin() {
  // CDC on boot begins before setup; grow its small default 256-byte queue.
  // The uploader waits for ACKs, so at most one chunk is in flight.
  Serial.setRxBufferSize(8192);
}
void poll() {
  if (headerUsed && (uint32_t)(millis() - lastRxMs) > FRAME_TIMEOUT_MS)
    resetParser();
  if (binaryMode && (uint32_t)(millis() - lastRxMs) >= CLAIM_TIMEOUT_MS) {
    cancelPending();
    resetParser();
    binaryMode = false;
  }
  // The budget bounds work in the LVGL loop. Host sends at most one 4096-byte
  // chunk at a time and waits for its ACK, preventing unbounded queue growth.
  uint8_t buf[256];
  size_t budget = 8192;
  while (budget && Serial.available() > 0) {
    const size_t available = (size_t)Serial.available();
    const size_t ask = min(sizeof(buf), min(budget, available));
    const size_t got = Serial.read(buf, ask);
    if (!got) break;
    for (size_t i = 0; i < got; ++i) feed(buf[i]);
    budget -= got;
  }
}
void servicePersistence() {
  if (binaryMode) return; // never log into a binary CDC stream
  sd_asset_cache::SaveResult completed;
  while (sd_asset_cache::takeSaveResult(completed)) handleSaveResult(completed);
  if (!sd_asset_cache::canQueue()) return; // queue saturation is not a failed attempt
  // Admit at most one job per loop; selected page was uploaded first by tray.
  for (auto &slot : slots) {
    if (!slot.bytes || !slot.persistPending || slot.persistInFlight) continue;
    if ((int32_t)(millis() - slot.persistDueMs) < 0) continue;
    if (slot.persistAttempts >= MAX_SAVE_ATTEMPTS) { slot.persistPending = false; continue; }
    auto queued = sd_asset_cache::store(slot.id, slot.bytes, slot.length, slot.crc);
    if (queued == sd_asset_cache::QueueResult::Queued) {
      ++slot.persistAttempts;
      slot.persistPending = false;
      slot.persistInFlight = true;
      if (slot.persistAttempts > 1)
        Serial.printf("SD RETRY: REQUEUED asset=%08lX attempt=%u/%u\n",
                      (unsigned long)slot.id, (unsigned)slot.persistAttempts, (unsigned)MAX_SAVE_ATTEMPTS);
    } else if (queued == sd_asset_cache::QueueResult::NoMemory) {
      ++slot.persistAttempts;
      Serial.printf("SD RETRY: NO MEMORY asset=%08lX attempt=%u/%u\n",
                    (unsigned long)slot.id, (unsigned)slot.persistAttempts, (unsigned)MAX_SAVE_ATTEMPTS);
      scheduleRetry(slot);
    } else if (queued == sd_asset_cache::QueueResult::Unavailable) {
      slot.persistPending = false;
    } else {
      slot.persistDueMs = millis() + 250;
    }
    return;
  }
}
bool claimed() { return binaryMode; }
uint32_t bytesStored() { return storedBytes; }
bool getAsset(uint32_t id, AssetView &out) {
  const Slot *slot = restoreSlot(id);
  if (!slot) return false;
  out = {slot->bytes, slot->length, slot->crc};
  return true;
}
} // namespace cdc_assets
