#pragma once
// Power-loss-tolerant, CRC-protected flash flight recorder. No Arduino dependency;
// unit tests run against a NOR-flash emulator. A new run is an atomic-ish
// generation switch in a freshly erased sector, not a bulk erase of the log.
#include <stdint.h>
#include <stddef.h>
#include <string.h>
#include <stdio.h>
#include "telemetry_protocol.h"

namespace pcstats {
constexpr size_t LOG_SECTOR_BYTES = 4096;
constexpr size_t LOG_MAX_SECTORS = 240; // ESP32-S3 N4R8 0xF0000 partition.
constexpr uint32_t LOG_MAGIC = 0x5053544Cu; // PSTL
constexpr uint32_t LOG_VERSION = 1;

enum LogKind : uint8_t { LOG_SAMPLE = 0, LOG_BOOT = 1, LOG_NEW_RUN = 2,
                          LOG_TELEMETRY_LOST = 3, LOG_TELEMETRY_RESUMED = 4,
                          LOG_CABLE_SAMPLE = 5, LOG_TIME_SYNC = 6,
                          LOG_CABLE_FAULT = 7, LOG_CABLE_GAP = 8 };

struct LogRecord {
  uint32_t uptimeMs;
  uint16_t values[6];
  uint8_t valid;
  uint8_t kind;
  uint16_t crc;
};
static_assert(sizeof(LogRecord) == 20, "Flash records must be 20 bytes");

struct LogSectorHeader {
  uint32_t magic;
  uint32_t version;
  uint32_t seq;
  uint32_t generation;
  uint8_t reserved[12];
  uint32_t crc;
};
static_assert(sizeof(LogSectorHeader) == 32, "Flash header must be 32 bytes");
constexpr size_t LOG_RECORDS_PER_SECTOR = (LOG_SECTOR_BYTES - sizeof(LogSectorHeader)) / sizeof(LogRecord);
constexpr size_t LOG_MAX_RECORDS = LOG_MAX_SECTORS * LOG_RECORDS_PER_SECTOR;
static_assert(LOG_RECORDS_PER_SECTOR == 203, "Check storage packing");

inline uint16_t logCrc16(const uint8_t* bytes, size_t count) {
  uint16_t crc = 0xffff;
  for (size_t i=0; i<count; ++i) {
    crc ^= uint16_t(bytes[i]) << 8;
    for (unsigned bit=0; bit<8; ++bit)
      crc = (crc & 0x8000u) ? uint16_t((crc << 1) ^ 0x1021u) : uint16_t(crc << 1);
  }
  return crc;
}
inline uint32_t logCrc32(const uint8_t* bytes, size_t count) {
  uint32_t crc = 0xffffffffu;
  for(size_t i=0;i<count;++i) {
    crc ^= bytes[i];
    for(unsigned bit=0;bit<8;++bit) crc = (crc >> 1) ^ (0xedb88320u & (0u - (crc & 1u)));
  }
  return ~crc;
}
inline bool logBlank(const void* data, size_t length) {
  const uint8_t* p = static_cast<const uint8_t*>(data);
  for(size_t i=0;i<length;++i) if(p[i]!=0xff) return false;
  return true;
}
inline void logSeal(LogRecord& row) {
  row.crc = logCrc16(reinterpret_cast<const uint8_t*>(&row),offsetof(LogRecord,crc));
}
inline bool logValid(const LogRecord& row) {
  return row.kind <= LOG_CABLE_GAP &&
         row.crc == logCrc16(reinterpret_cast<const uint8_t*>(&row),offsetof(LogRecord,crc));
}
inline void logSeal(LogSectorHeader& header) {
  header.crc=logCrc32(reinterpret_cast<const uint8_t*>(&header),offsetof(LogSectorHeader,crc));
}
inline bool logValid(const LogSectorHeader& header) {
  return header.magic==LOG_MAGIC && header.version==LOG_VERSION &&
         header.crc==logCrc32(reinterpret_cast<const uint8_t*>(&header),offsetof(LogSectorHeader,crc));
}
inline bool logAfter(uint32_t candidate, uint32_t previous) {
  return static_cast<int32_t>(candidate - previous)>0;
}

struct LogFlashRegion {
  virtual ~LogFlashRegion() = default;
  virtual size_t bytes() const = 0;
  virtual bool read(size_t offset, void* dest, size_t length) = 0;
  virtual bool write(size_t offset, const void* data, size_t length) = 0;
  virtual bool eraseSector(size_t sectorIndex) = 0;
};

struct LogSectorRef { uint32_t seq; uint16_t index; };

class PersistentLog {
  LogFlashRegion* region_ = nullptr;
  size_t sectorCount_ = 0;
  size_t active_ = 0;
  size_t activeRows_ = 0;
  uint32_t activeSeq_ = 0;
  uint32_t generation_ = 0;
  bool ready_ = false;
  bool writeable_ = false;
  alignas(4) uint8_t sectorBuf_[LOG_SECTOR_BYTES]{};

  bool readHeader(size_t sector, LogSectorHeader& header) const {
    if (!region_ || sector >= sectorCount_) return false;
    return region_->read(sector*LOG_SECTOR_BYTES,&header,sizeof(header)) && logValid(header);
  }
  bool rotate(uint32_t nextGeneration) {
    const size_t next = ready_ ? (active_ + 1) % sectorCount_ : 0;
    const uint32_t seq = ready_ ? activeSeq_ + 1 : 1;
    if(!region_->eraseSector(next)) return false;
    LogSectorHeader header{};
    header.magic=LOG_MAGIC; header.version=LOG_VERSION;
    header.seq=seq; header.generation=nextGeneration;
    logSeal(header);
    if(!region_->write(next*LOG_SECTOR_BYTES,&header,sizeof(header))) return false;
    active_=next;
    activeSeq_=seq;
    generation_=nextGeneration;
    activeRows_=0;
    ready_=true;
    writeable_=true;
    return true;
  }

 public:
  bool begin(LogFlashRegion& partition) {
    region_=&partition;
    sectorCount_=region_->bytes()/LOG_SECTOR_BYTES;
    ready_=false; writeable_=false;
    if (!sectorCount_ || sectorCount_>LOG_MAX_SECTORS ||
        (region_->bytes()%LOG_SECTOR_BYTES)) return false;
    LogSectorHeader newest{};
    for(size_t index=0; index<sectorCount_; ++index) {
      LogSectorHeader header{};
      if(readHeader(index,header) && (!ready_ || logAfter(header.seq,newest.seq))) {
        newest=header;
        active_=index;
        ready_=true;
      }
    }
    if(!ready_) return rotate(1);
    activeSeq_=newest.seq;
    generation_=newest.generation;
    if(!readSector(active_)) return false;
    activeRows_=0;
    writeable_=true;
    for(;activeRows_<LOG_RECORDS_PER_SECTOR;++activeRows_) {
      const size_t offset=sizeof(LogSectorHeader)+activeRows_*sizeof(LogRecord);
      LogRecord row{};
      memcpy(&row,sectorBuf_+offset,sizeof(row));
      if(logBlank(&row,sizeof(row))) break;
      if(!logValid(row)) {
        // Torn flash write: never program over this slot; use next sector.
        writeable_=false;
        break;
      }
    }
    return true;
  }
  bool ready() const { return ready_; }
  // Recover after a torn/failed record by rotating into another sector; never
  // program a partially written slot again. Caller rate-limits failed retries.
  bool recover() {
    if(!ready_ || !region_) return false;
    return writeable_ ? true : rotate(generation_);
  }
  uint32_t generation() const { return generation_; }
  size_t sectorCount() const { return sectorCount_; }
  size_t maximumRecords() const { return sectorCount_*LOG_RECORDS_PER_SECTOR; }
  bool readSector(size_t sector) {
    return region_ && sector<sectorCount_ &&
           region_->read(sector*LOG_SECTOR_BYTES,sectorBuf_,LOG_SECTOR_BYTES);
  }
  // Read-only scratch buffer is owned by this object. Only call on loop thread.
  const uint8_t* sectorBuffer() const { return sectorBuf_; }
  bool newRun(uint32_t uptimeMs) {
    if(!region_ || !sectorCount_) return false;
    const uint32_t nextGeneration=generation_+1;
    if(!rotate(nextGeneration)) return false;
    return event(LOG_NEW_RUN,uptimeMs,0);
  }
  bool append(const LogRecord& unsealed) {
    if(!ready_) return false;
    if(!writeable_ || activeRows_>=LOG_RECORDS_PER_SECTOR) {
      if(!rotate(generation_)) { writeable_=false; return false; }
    }
    LogRecord row=unsealed;
    logSeal(row);
    const size_t offset=active_*LOG_SECTOR_BYTES +
                        sizeof(LogSectorHeader) + activeRows_*sizeof(LogRecord);
    if(!region_->write(offset,&row,sizeof(row))) {
      // Protect previous valid records if the write was torn.
      writeable_=false;
      return false;
    }
    ++activeRows_;
    return true;
  }
  bool event(LogKind kind, uint32_t ms, uint16_t reason) {
    LogRecord row{};
    row.uptimeMs=ms;
    row.kind=kind;
    row.values[0]=reason; // ESP-IDF reset reason for LOG_BOOT only.
    return append(row);
  }
  bool boot(uint32_t ms, uint16_t resetReason) { return event(LOG_BOOT,ms,resetReason); }
  bool sample(const pad_telemetry::Sample& sample, uint32_t ms) {
    LogRecord row{};
    row.kind=LOG_SAMPLE;
    row.uptimeMs=ms;
    row.valid=sample.valid;
    for(unsigned i=0;i<6;++i) row.values[i]=sample.values[i];
    return append(row);
  }

  bool sampleCables(const pad_telemetry::Sample& sample,uint32_t ms){
    if(!(sample.valid&0xc0))return true; // No Mini IPMI: keep six-channel size.
    LogRecord row{};row.kind=LOG_CABLE_SAMPLE;row.uptimeMs=ms;
    row.valid=uint8_t(sample.valid>>6)&3;
    row.values[0]=sample.values[6];row.values[1]=sample.values[7];
    return append(row);
  }
  bool timeSync(uint32_t ms,uint64_t epochMs){
    if(epochMs<1577836800000ULL||epochMs>4102444800000ULL)return false;
    LogRecord row{};row.kind=LOG_TIME_SYNC;row.uptimeMs=ms;
    for(unsigned i=0;i<4;++i)row.values[i]=uint16_t(epochMs>>(16*i));
    return append(row);
  }

  // Ordered list of sectors in the current logical run. No old-run data leaks
  // into exports after the New Run generation switch, even after power loss.
  size_t snapshotSectors(LogSectorRef* refs, size_t capacity) {
    if(!ready_ || capacity<sectorCount_) return 0;
    size_t count=0;
    for(size_t i=0;i<sectorCount_;++i) {
      LogSectorHeader header{};
      if(readHeader(i,header) && header.generation==generation_)
        refs[count++]={header.seq,static_cast<uint16_t>(i)};
    }
    for(size_t i=1;i<count;++i) {
      const LogSectorRef item=refs[i];
      size_t j=i;
      while(j && logAfter(refs[j-1].seq,item.seq)) { refs[j]=refs[j-1]; --j; }
      refs[j]=item;
    }
    return count;
  }
};

// Allocated in PSRAM, populated incrementally one sector per UI loop.
// Reading a sector after it was overwritten is detected, not silently exported.
class PersistentSnapshot {
  PersistentLog* log_=nullptr;
  LogRecord* destination_=nullptr;
  size_t capacity_=0, count_=0;
  LogSectorRef sectors_[LOG_MAX_SECTORS]{};
  size_t sectorCount_=0, nextSector_=0;
  uint32_t generation_=0;
  bool loading_=false, complete_=false, failed_=false;

 public:
  static constexpr size_t MAX_LINE=224;
  static constexpr const char* HEADER =
      "run,boot,event,uptime_ms,reset_reason,cpu_temp_c,cpu_load_pct,gpu_temp_c,gpu_load_pct,ram_pct,vram_pct,gpu_cable_a_c,gpu_cable_b_c,utc_epoch_ms\r\n";
  void attach(LogRecord* dest, size_t capacity) { destination_=dest; capacity_=capacity; }
  bool begin(PersistentLog& journal) {
    if(!journal.ready() || !destination_ || capacity_<journal.maximumRecords()) return false;
    log_=&journal; count_=0; nextSector_=0;
    loading_=true; complete_=false; failed_=false;
    generation_=journal.generation();
    sectorCount_=journal.snapshotSectors(sectors_,LOG_MAX_SECTORS);
    if(!sectorCount_) { loading_=false; complete_=true; }
    return true;
  }
  bool loading() const { return loading_; }
  bool ready() const { return complete_ && !failed_; }
  bool failed() const { return failed_; }
  size_t rowCount() const { return count_; }
  size_t lineCount() const { return count_+2; } // header, rows, completion marker
  uint32_t generation() const { return generation_; }

  void pump(size_t sectorBudget=2) {
    if(!loading_ || !log_) return;
    while(sectorBudget-- && nextSector_<sectorCount_) {
      const auto& sector=sectors_[nextSector_++];
      if(!log_->readSector(sector.index)) { failed_=true; break; }
      const auto* raw=log_->sectorBuffer();
      LogSectorHeader header{};
      memcpy(&header,raw,sizeof(header));
      if(!logValid(header) || header.seq!=sector.seq || header.generation!=generation_) {
        failed_=true; break; // A wrap overwrote a sector mid-export.
      }
      for(size_t pos=0;pos<LOG_RECORDS_PER_SECTOR;++pos) {
        LogRecord row{};
        memcpy(&row,raw+sizeof(header)+pos*sizeof(row),sizeof(row));
        if(logBlank(&row,sizeof(row)) || !logValid(row)) break;
        if(count_>=capacity_) { failed_=true; break; }
        destination_[count_++]=row;
      }
      if(failed_) break;
    }
    if(failed_ || nextSector_==sectorCount_) {
      loading_=false; complete_=!failed_;
    }
  }
  const LogRecord& at(size_t i) const { return destination_[i]; }

  // bootNumber is caller-owned state, incremented while streaming oldest first.
  size_t formatLine(size_t index, uint32_t& bootNumber, char* dest, size_t length) const {
    if(!ready() || !dest || length<MAX_LINE || index>=lineCount()) return 0;
    if(index==0) {
      const int n=snprintf(dest,length,"%s",HEADER);
      return n>0 && size_t(n)<length?size_t(n):0;
    }
    if(index==count_+1) {
      // This final, valid CSV row lets a downloader reject truncated exports.
      const int n=snprintf(dest,length,"%lu,%lu,export_end,,,,,,,,,,,\r\n",
          (unsigned long)generation_,(unsigned long)bootNumber);
      return n>0 && size_t(n)<length?size_t(n):0;
    }
    const LogRecord& r=destination_[index-1];
    if(r.kind==LOG_BOOT) ++bootNumber;
    const char* type=r.kind==LOG_SAMPLE?"sample":
       r.kind==LOG_BOOT?"boot":r.kind==LOG_NEW_RUN?"new_run":
       r.kind==LOG_TELEMETRY_LOST?"telemetry_lost":
       r.kind==LOG_TELEMETRY_RESUMED?"telemetry_resumed":
       r.kind==LOG_CABLE_SAMPLE?"cable_sample":
       r.kind==LOG_TIME_SYNC?"time_sync":
       r.kind==LOG_CABLE_FAULT?"cable_fault":"cable_gap_warning";
    const int wrote=snprintf(dest,length,"%lu,%lu,%s,%lu,",
        (unsigned long)generation_,(unsigned long)bootNumber,type,(unsigned long)r.uptimeMs);
    if(wrote<=0 || size_t(wrote)>=length) return 0;
    size_t n=size_t(wrote);
    if(r.kind==LOG_BOOT) {
      const int w=snprintf(dest+n,length-n,"%u",unsigned(r.values[0]));
      if(w<=0 || size_t(w)>=length-n) return 0;
      n+=size_t(w);
    }
    for(unsigned i=0;i<6;++i) {
      int w;
      if(r.kind==LOG_SAMPLE && (r.valid&(1u<<i)))
        w=snprintf(dest+n,length-n,",%u.%u",unsigned(r.values[i]/10),unsigned(r.values[i]%10));
      else w=snprintf(dest+n,length-n,",");
      if(w<=0 || size_t(w)>=length-n) return 0;
      n+=size_t(w);
    }
    // Each original sample can carry the two cable values in a separate
    // adjacent flash record without changing the v1 20-byte record layout.
    const LogRecord* c=nullptr;
    if(r.kind==LOG_CABLE_SAMPLE)c=&r;
    else if(r.kind==LOG_SAMPLE && index<count_){
      const LogRecord& following=destination_[index];
      if(following.kind==LOG_CABLE_SAMPLE && following.uptimeMs==r.uptimeMs)c=&following;
    }
    for(unsigned i=0;i<2;++i){
      int w;
      if(c && (c->valid&(1u<<i))){
        const auto v=c->values[i];
        w=snprintf(dest+n,length-n,",%u.%u",unsigned(v/10),unsigned(v%10));
      }else w=snprintf(dest+n,length-n,",");
      if(w<=0 || size_t(w)>=length-n)return 0;
      n+=size_t(w);
    }
    // The newest UTC anchor in this boot determines the absolute time. Old
    // logs, and records before the first sync, leave this cell blank.
    bool haveClock=false;uint64_t epochMs=0;
    size_t scan=index-1;
    for(size_t count=0;count<300 && scan<count_;++count){
      const LogRecord& past=destination_[scan];
      if(past.kind==LOG_TIME_SYNC){
        uint64_t anchor=0;
        for(unsigned k=0;k<4;++k)anchor|=uint64_t(past.values[k])<<(16*k);
        // Only interpolate from a past anchor in the same boot.
        if(uint32_t(r.uptimeMs-past.uptimeMs)<0x80000000u){
          epochMs=anchor+uint32_t(r.uptimeMs-past.uptimeMs);haveClock=true;
        }
        break;
      }
      if(past.kind==LOG_BOOT)break;
      if(scan==0)break;
      --scan;
    }
    int w=haveClock?snprintf(dest+n,length-n,",%llu",static_cast<unsigned long long>(epochMs)):
                    snprintf(dest+n,length-n,",");
    if(w<=0||size_t(w)>=length-n)return 0;
    n+=size_t(w);
    if(length-n<3) return 0;
    dest[n++]='\r'; dest[n++]='\n'; dest[n]=0;
    return n;
  }
};
} // namespace pcstats
