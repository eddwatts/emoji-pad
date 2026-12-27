#pragma once
#include <Arduino.h>
#include <SD.h>
#include <esp_system.h>
#include "stats_log_format.h"

// Only called from the Arduino loop, using the already mounted SD filesystem.
// Independent path from /emojipad asset cache. No mount, format or recursive
// removal. Keep file handles local, batch small writes, yield to CDC/cache IO.
class StatsSdLog {
  using Row=stats_sd::Row;
  static constexpr const char* DIR="/emojipad-stats-v1";
  static constexpr unsigned QUEUE=32, BATCH=8;
  enum class State { Waiting, Scanning, Ready, Resetting, Failed };
  State state_=State::Waiting;
  Row rows_[QUEUE]{};
  unsigned head_=0,count_=0,scan_=0,slot_=0,segmentRows_=0;
  uint32_t sequence_=0,boot_=0,segmentStart_=0,queuedAt_=0,dropped_=0;
  bool found_=false,active_=false,known_[stats_sd::SLOT_COUNT]{};
  void path(unsigned slot,char* out,size_t cap) const {
    snprintf(out,cap,"%s/log%02u.csv",DIR,slot);
  }
  void fail(){state_=State::Failed;count_=0;head_=0;active_=false;}
  // One slot at a time. Refuse to alter any file with an unexpected header.
  bool inspect(unsigned i) {
    char name[48];path(i,name,sizeof(name));
    if(!SD.exists(name))return true;
    File f=SD.open(name,FILE_READ);
    if(!f||f.isDirectory()){f.close();return false;}
    if(f.size()==0){f.close();known_[i]=true;return true;}
    char hdr[sizeof(stats_sd::HEADER)]{};
    const size_t n=f.read(reinterpret_cast<uint8_t*>(hdr),sizeof(hdr)-1);
    if(memcmp(hdr,stats_sd::HEADER,n)!=0){f.close();return false;}
    if(n!=sizeof(hdr)-1){
      // Interrupted creation: recover only a matching header prefix, never
      // an unrelated file. A short read of a larger file is an IO error.
      const bool partial=n==f.size() && n>=8;
      f.close();known_[i]=partial;return partial;
    }
    char prefix[16]{};
    f.read(reinterpret_cast<uint8_t*>(prefix),sizeof(prefix)-1);
    f.close();
    known_[i]=true;
    uint32_t seq=0;
    if(stats_sd::readSequence(prefix,seq)&&(!found_||stats_sd::newer(seq,sequence_))){
      found_=true;sequence_=seq;slot_=i;
    }
    return true;
  }
public:
  void begin(){
    if(state_!=State::Waiting)return;
    boot_=esp_random();
    if(!SD.exists(DIR)&&!SD.mkdir(DIR)){fail();return;}
    state_=State::Scanning;
  }
  bool canRecord() const {return state_==State::Scanning||state_==State::Ready||state_==State::Resetting;}
  bool canReset() const {return state_==State::Ready;}
  const char* label() const {
    switch(state_){
      case State::Waiting:return "RAM only";
      case State::Scanning:return "SD scan";
      case State::Resetting:return "SD reset";
      case State::Failed:return "SD error";
      case State::Ready:return dropped_?"SD gaps":"SD log";
    }
    return "";
  }
  void record(const Row& row){
    if(!canRecord())return;
    if(state_==State::Resetting)return; // recording resumes after confirmed reset
    if(count_==QUEUE){++dropped_;return;}
    if(!count_)queuedAt_=row.ms;
    rows_[(head_+count_)%QUEUE]=row;
    ++count_;
  }
  bool requestReset(){
    if(!canReset())return false;
    state_=State::Resetting;scan_=0;count_=0;head_=0;active_=false;
    return true;
  }
  void pump(uint32_t now,bool flush=false){
    if(state_==State::Scanning){
      if(!inspect(scan_)){fail();return;}
      if(++scan_==stats_sd::SLOT_COUNT)state_=State::Ready;
      return;
    }
    if(state_==State::Resetting){
      char name[48];path(scan_,name,sizeof(name));
      if(known_[scan_]&&SD.exists(name)&&!SD.remove(name)){fail();return;}
      known_[scan_]=false;
      if(++scan_==stats_sd::SLOT_COUNT){
        state_=State::Ready;sequence_=0;found_=false;dropped_=0;
      }
      return;
    }
    if(state_!=State::Ready||!count_||(!flush&&count_<BATCH&&uint32_t(now-queuedAt_)<15000u))return;
    const Row& first=rows_[head_];
    const bool start=!active_||stats_sd::rotate(segmentRows_,segmentStart_,first.ms);
    if(start){
      slot_=found_?(slot_+1)%stats_sd::SLOT_COUNT:0;
      ++sequence_;found_=true;segmentStart_=first.ms;segmentRows_=0;active_=true;
    }
    char name[48];path(slot_,name,sizeof(name));
    // Refuse to overwrite a file not seen during the fixed-slot scan.
    if(start&&SD.exists(name)&&!known_[slot_]){fail();return;}
    File f=SD.open(name,start?FILE_WRITE:FILE_APPEND);
    if(!f){fail();return;}
    bool ok=true;
    if(start){
      const size_t bytes=sizeof(stats_sd::HEADER)-1;
      ok=f.write(reinterpret_cast<const uint8_t*>(stats_sd::HEADER),bytes)==bytes;
    }
    // Up to eight CSV records, <2KiB. Close/flush before returning to the UI.
    unsigned n=0;
    while(ok&&count_&&n<BATCH){
      const Row& row=rows_[head_];
      if(stats_sd::rotate(segmentRows_,segmentStart_,row.ms))break;
      char line[stats_sd::STATS_CSV_LINE_BYTES];
      size_t len=stats_sd::format(row,sequence_,boot_,line,sizeof(line));
      ok=len&&f.write(reinterpret_cast<const uint8_t*>(line),len)==len;
      if(ok){head_=(head_+1)%QUEUE;--count_;++segmentRows_;++n;}
    }
    f.flush();f.close();
    if(!ok){fail();return;}
    known_[slot_]=true;
    if(count_)queuedAt_=rows_[head_].ms;
  }
};
