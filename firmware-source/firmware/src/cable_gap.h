#pragma once
#include <stdint.h>
#include "telemetry_protocol.h"

namespace pcstats {
// Optional advisory warning only. This never commands or overrides Mini IPMI.
// Baseline is a deliberately measured absolute A/B difference (tenths C).
class CableGap {
  uint16_t baseline_=0xffff, gap_=0;
  uint32_t startedAt_=0;
  bool warning_=false;
 public:
  void baseline(uint16_t tenths){baseline_=tenths;startedAt_=0;warning_=false;}
  uint16_t baseline() const{return baseline_;}
  uint16_t gap() const{return gap_;}
  uint16_t threshold() const{
    // Uncalibrated: 15 C. Calibrated: at least 15 C, or baseline + 8 C.
    const uint32_t calibrated=baseline_==0xffff?0:uint32_t(baseline_)+80u;
    return uint16_t(calibrated>150? (calibrated>1500?1500:calibrated) : 150);
  }
  bool warning() const{return warning_;}
  void update(const pad_telemetry::Sample& s,bool live,uint32_t now){
    if(!live || (s.valid&0xc0u)!=0xc0u){
      gap_=0;startedAt_=0;warning_=false;return;
    }
    const int32_t a=s.values[6],b=s.values[7];
    gap_=uint16_t(a>b?a-b:b-a);
    const uint16_t limit=threshold();
    if(gap_>=limit){
      if(!startedAt_)startedAt_=now?now:1;
      if(uint32_t(now-startedAt_)>=10000u)warning_=true;
    }else{
      startedAt_=0;
      if(gap_+30u<limit)warning_=false; // 3 C hysteresis
    }
  }
};
} // namespace pcstats
