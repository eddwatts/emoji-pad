#pragma once
#include <stdint.h>
#include <stddef.h>

namespace pad_telemetry {
constexpr uint8_t REPORT_ID = 0x21;
constexpr uint8_t TYPE = 0xE3, VERSION = 1;
constexpr size_t LENGTH = 16;
constexpr uint32_t TIMEOUT_MS = 6000;
struct Sample { uint8_t valid=0, sequence=0; uint16_t values[6]={}; };
inline bool decode(const uint8_t* p, size_t len, Sample& out) {
  if (!p || len != LENGTH || p[0]!=TYPE || p[1]!=VERSION || (p[2]&0xc0)) return false;
  Sample next{}; next.valid=p[2]; next.sequence=p[3];
  for (unsigned i=0;i<6;++i) {
    uint16_t raw=uint16_t(p[4+i*2]) | (uint16_t(p[5+i*2])<<8);
    const bool temp=i==0 || i==2;
    if ((next.valid&(1u<<i)) && raw > (temp?2000:1000)) return false;
    next.values[i]=raw;
  }
  out=next; return true;
}
inline bool fresh(uint32_t now, uint32_t received, bool seen) { return seen && uint32_t(now-received)<TIMEOUT_MS; }
}
