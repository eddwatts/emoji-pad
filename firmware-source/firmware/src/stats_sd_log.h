#pragma once
#include <Arduino.h>
#include <SD.h>
#include <esp_system.h>
#include "stats_daily_format.h"

// All methods called on the Arduino loop, never from a second SD owner.
// Daily files are independent of asset cache and legacy v1 recordings.
class StatsSdLog {
  using Row=stats_daily::Row;
  static constexpr const char* DIR="/emojipad-stats-v2";
  // 60 seconds of nominal two-second samples fits in one 32-row batch.
  // Keep the larger queue to tolerate temporarily busy SD/CDC operations.
  static constexpr unsigned QUEUE=256,BATCH=32,HIGH_WATER=QUEUE-BATCH;
  static constexpr uint32_t FLUSH_MS=60000u;
  static constexpr size_t BATCH_BYTES=4096;
  enum class State { Waiting, Ready, Resetting, Failed };
  State state_=State::Waiting;
  Row rows_[QUEUE]{};
  uint8_t writeBuffer_[BATCH_BYTES]{};
  unsigned head_=0,count_=0;
  uint32_t boot_=0,queuedAt_=0,dropped_=0,today_=0;
  uint8_t days_=7;
  bool prune_=false,limited_=false,drain_=false,emergency_=false;
  void path(uint32_t day,char* out,size_t cap) const {snprintf(out,cap,"%s/day%05lu.csv",DIR,(unsigned long)day);}
  void clearDrain(){drain_=emergency_=false;}
  void pop(unsigned n){
    head_=(head_+n)%QUEUE;count_-=n;
    if(count_)queuedAt_=rows_[head_].reading.ms;else clearDrain();
  }
  void fail(){state_=State::Failed;count_=0;head_=0;clearDrain();}
  bool header(File& f) const {
    char hdr[sizeof(stats_daily::HEADER)-1];
    return f&&!f.isDirectory()&&f.size()>=sizeof(hdr)&&f.seek(0)&&f.read(reinterpret_cast<uint8_t*>(hdr),sizeof(hdr))==sizeof(hdr)&&!memcmp(hdr,stats_daily::HEADER,sizeof(hdr));
  }
  bool removeDay(uint32_t day){
    char name[48];path(day,name,sizeof(name));
    File f=SD.open(name,FILE_READ);bool ok=header(f);f.close();
    return ok&&SD.remove(name);
  }
  // At most one removal per pump. Never delete unknown files / v1 logs.
  bool cleanup(bool reset){
    File dir=SD.open(DIR,FILE_READ);if(!dir||!dir.isDirectory()){dir.close();fail();return false;}
    uint32_t remove=UINT32_MAX;
    for(File f=dir.openNextFile();f;f=dir.openNextFile()){
      uint32_t d;
      if(!f.isDirectory()&&stats_daily::parseName(f.name(),d)&&(reset||stats_daily::expired(d,today_,days_))&&header(f)){
        remove=d;f.close();break;
      }
      f.close();
    }
    dir.close();
    if(remove!=UINT32_MAX){if(!removeDay(remove))fail();return true;}
    return false;
  }
public:
  void begin(){
    if(state_!=State::Waiting)return;
    boot_=esp_random();
    if(!SD.exists(DIR)&&!SD.mkdir(DIR)){fail();return;}
    state_=State::Ready;
  }
  bool canRecord() const {return state_==State::Ready;}
  bool canBrowse() const {return state_==State::Ready||state_==State::Failed;}
  bool canReset() const {return canBrowse();}
  uint8_t days() const{return days_;}
  void setDays(uint8_t n){if(stats_daily::retention(n)){days_=n;prune_=true;}}
  void setToday(uint32_t day){if(today_!=day){today_=day;prune_=true;}}
  const char* label() const {
    switch(state_){
      case State::Waiting:return "RAM only";
      case State::Resetting:return "SD reset";
      case State::Failed:return "SD error";
      case State::Ready:return limited_?"SD limit":dropped_?"SD gaps":"SD log";
    }return "";
  }
  unsigned pending() const{return count_;}
  bool emergencyPending() const{return count_&&emergency_;}
  void requestFlush(){if(count_){drain_=emergency_=true;}}
  void record(const Row& row){
    if(!canRecord())return;
    const bool event=row.event!=stats_daily::Sample;
    if(count_==QUEUE){
      ++dropped_;
      // Prefer preserving the newest fault/loss transition if the SD queue is
      // already full. An ordinary sample cannot evict an earlier event.
      if(!event){requestFlush();return;}
      pop(1);
    }
    if(!count_)queuedAt_=row.reading.ms;
    rows_[(head_+count_)%QUEUE]=row;++count_;
    // Fault, gap, loss, recovery and clear transitions all commit promptly.
    // High-water drainage prevents an avoidable queue overflow.
    if(event||count_>=HIGH_WATER)requestFlush();
  }
  bool requestReset(){
    if(!canReset())return false;
    state_=State::Resetting;count_=0;head_=0;clearDrain();return true;
  }
  // bounded directory result: refuse an incomplete listing.
  bool list(uint32_t* out,size_t max,size_t& count){
    count=0;if(!canBrowse())return false;
    File dir=SD.open(DIR,FILE_READ);if(!dir||!dir.isDirectory()){dir.close();return false;}
    for(File f=dir.openNextFile();f;f=dir.openNextFile()){
      uint32_t d;if(!f.isDirectory()&&stats_daily::parseName(f.name(),d)&&header(f)){
        if(count==max){f.close();dir.close();return false;}out[count++]=d;
      }f.close();
    }dir.close();return true;
  }
  bool size(uint32_t day,uint32_t& bytes){
    bytes=0;if(!canBrowse()||!stats_daily::validDay(day))return false;
    char name[48];path(day,name,sizeof(name));if(!SD.exists(name))return true;
    File f=SD.open(name,FILE_READ);bool ok=header(f)&&f.size()<=stats_daily::MAX_BYTES;
    if(ok)bytes=f.size();
    f.close();return ok;
  }
  bool read(uint32_t day,uint32_t offset,uint8_t* out,uint32_t len){
    uint32_t bytes;if(!size(day,bytes)||offset>bytes||len>bytes-offset||!len||len>4096)return false;
    char name[48];path(day,name,sizeof(name));File f=SD.open(name,FILE_READ);
    bool ok=f&&f.seek(offset)&&f.read(out,len)==len;f.close();return ok;
  }
  // A claimed CDC session may permit emergency append-only writes between
  // commands, but must never prune/reset files while an export snapshot exists.
  void pump(uint32_t now,bool flush=false,bool allowMaintenance=true){
    if(state_==State::Resetting){
      if(allowMaintenance&&!cleanup(true)&&state_!=State::Failed){state_=State::Ready;dropped_=0;limited_=false;}
      return;
    }
    if(state_!=State::Ready)return;
    if(flush)requestFlush();
    if(count_&&uint32_t(now-queuedAt_)>=FLUSH_MS)drain_=true;
    // Finish a timed/emergency drain before lower-priority retention work.
    // No deletion without a fresh UTC anchor. Unsynchronised rows never age out.
    if(!count_||!drain_){
      if(allowMaintenance&&prune_&&today_){if(cleanup(false))return;prune_=false;}
      return;
    }
    uint32_t day=stats_daily::dayOf(rows_[head_].reading.utc);
    if(stats_daily::expired(day,today_,days_)){pop(1);return;}
    char name[48];path(day,name,sizeof(name));bool exists=SD.exists(name);
    size_t savedBytes=0;
    if(exists){
      File r=SD.open(name,FILE_READ);bool ok=header(r);
      if(ok)savedBytes=r.size();
      if(ok&&savedBytes>=stats_daily::MAX_BYTES-stats_sd::STATS_CSV_LINE_BYTES){
        r.close();limited_=true;pop(1);return;
      }
      // Preserve a damaged or interrupted file exactly; do not append corrupt rows.
      if(ok)ok=r.seek(savedBytes-1)&&r.read()=='\n';
      r.close();if(!ok){fail();return;}
    }
    // Assemble multiple rows (and new-file header) before opening for append.
    // This avoids a separate File.write() and size()/stat for each reading.
    size_t used=0;
    if(!exists){used=sizeof(stats_daily::HEADER)-1;memcpy(writeBuffer_,stats_daily::HEADER,used);}
    unsigned n=0;
    while(n<count_&&n<BATCH){
      const Row& row=rows_[(head_+n)%QUEUE];
      if(stats_daily::dayOf(row.reading.utc)!=day)break;
      char line[stats_sd::STATS_CSV_LINE_BYTES];
      size_t len=stats_daily::format(row,boot_,line,sizeof(line));
      if(!len){fail();return;}
      if(savedBytes+used+len>stats_daily::MAX_BYTES){
        limited_=true;
        if(!n){pop(1);return;}
        break;
      }
      if(used+len>sizeof(writeBuffer_))break;
      memcpy(writeBuffer_+used,line,len);used+=len;++n;
    }
    if(!n){fail();return;}
    File f=SD.open(name,FILE_APPEND);if(!f){fail();return;}
    const bool ok=f.write(writeBuffer_,used)==used;
    f.flush();f.close();
    if(!ok){fail();return;}
    // Do not forget queued rows until the complete batch has been written.
    // Drain stays latched across multiple batches / UTC day boundaries.
    pop(n);
  }
};
