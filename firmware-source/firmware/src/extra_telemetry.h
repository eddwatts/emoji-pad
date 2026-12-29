#pragma once
// Optional, backwards-compatible E5/E6/E7 messages on the existing EPTM
// 16-byte HID feature report. The six-reading E3 packet is unchanged.
#include <stdint.h>
#include <stddef.h>
#include <string.h>
#include "telemetry_protocol.h"
namespace pcstats_ext {
constexpr uint8_t HOST=0xE5, CLOCK=0xE6, CABLES=0xE7, VERSION=1;
constexpr size_t PACKET=16;
struct Hostname { char text[37]{}; };
class HostnameAssembler {
  Hostname name_{};
  uint8_t expected_=0, next_=0;
  uint32_t started_=0;
public:
  bool push(const uint8_t* p,size_t len,Hostname& done,uint32_t now=0) {
    if(!p||len!=PACKET||p[0]!=HOST||p[1]!=VERSION) return false;
    const uint8_t offset=p[2],total=p[3];
    if(total==0||total>36||offset>=total||offset%12!=0) return false;
    if(offset==0){name_=Hostname{};expected_=total;next_=0;started_=now;}
    if(expected_!=total||offset!=next_||uint32_t(now-started_)>=2000){expected_=0;return false;}
    const size_t count=(total-offset<12)?total-offset:12;
    for(size_t i=0;i<count;++i){
      const uint8_t c=p[4+i];
      if(c<33||c>126){expected_=0;return false;}
      name_.text[offset+i]=char(c);
    }
    next_+=count;
    if(next_!=total)return false;
    name_.text[total]=0;done=name_;expected_=0;return true;
  }
};
struct ClockSample { uint64_t epochMs=0; uint32_t received=0; };
inline bool readClock(const uint8_t* p,size_t len,ClockSample& out) {
  if(!p||len!=PACKET||p[0]!=CLOCK||p[1]!=VERSION) return false;
  uint64_t ms=0;
  for(unsigned i=0;i<8;++i)ms|=uint64_t(p[2+i])<<(i*8);
  if(ms<1577836800000ULL||ms>4102444800000ULL)return false; // 2020..2100 UTC
  out.epochMs=ms;return true;
}
struct CableSample { uint8_t valid=0; uint8_t sequence=0; uint16_t values[2]{}; uint32_t received=0; uint8_t faults=0; };
inline bool readCables(const uint8_t* p,size_t len,CableSample& out){
  if(!p||len!=PACKET||p[0]!=CABLES||p[1]!=VERSION||(p[2]&~3u))return false;
  CableSample next{};next.valid=p[2];next.sequence=p[3];next.faults=p[8];
  if((next.faults&~3u)||(next.valid&next.faults))return false;
  for(unsigned i=0;i<2;++i){
    const uint16_t x=uint16_t(p[4+2*i])|(uint16_t(p[5+2*i])<<8);
    if((next.valid&(1u<<i))&&x>1500)return false;
    next.values[i]=x;
  }
  out=next;return true;
}
inline bool fresh(uint32_t now,uint32_t then){return uint32_t(now-then)<5000u;}
// Apply the two optional channels independently; leave the six core values intact.
inline void applyCables(pad_telemetry::Sample& sample,const CableSample& cables,bool seen,uint32_t now) {
  sample.valid &= 0x3fu;
  sample.values[6]=sample.values[7]=0;
  if(!seen||!fresh(now,cables.received))return;
  for(unsigned i=0;i<2;++i)if(cables.valid&(1u<<i)){
    sample.valid|=uint8_t(1u<<(6+i));sample.values[6+i]=cables.values[i];
  }
}
} // namespace pcstats_ext
