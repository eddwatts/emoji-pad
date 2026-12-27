#pragma once
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include "telemetry_protocol.h"
#include "extra_telemetry.h"

namespace stats_sd {
constexpr unsigned SLOT_COUNT=24;
constexpr uint32_t SEGMENT_MS=30u*60u*1000u;
constexpr unsigned SEGMENT_ROWS=900; // 2s cadence, approx. 30 minutes
constexpr size_t STATS_CSV_LINE_BYTES=192;
constexpr char HEADER[]="segment,boot,uptime_ms,utc_epoch_ms,cpu_temp_c,cpu_load_pct,gpu_temp_c,gpu_load_pct,ram_pct,vram_pct,gpu_cable_a_c,gpu_cable_b_c\r\n";

struct Row {
  uint32_t ms=0;
  uint64_t utc=0;
  pad_telemetry::Sample sample{};
};
struct Clock {
  pcstats_ext::ClockSample anchor{};
  bool known=false;
  void receive(const pcstats_ext::ClockSample& next) {anchor=next;known=true;}
  void clear() {known=false;}
  uint64_t at(uint32_t now) const {
    const uint32_t age=now-anchor.received;
    // Permit a missed 60-second refresh, but never invent a stale absolute time.
    return known && age<=125000u ? anchor.epochMs+age : 0;
  }
};
inline void mergeCables(pad_telemetry::Sample& sample,const pcstats_ext::CableSample& cables,bool seen,uint32_t now) {
  pcstats_ext::applyCables(sample,cables,seen,now);
}
inline bool newer(uint32_t a,uint32_t b){return int32_t(a-b)>0;}
inline bool rotate(unsigned rows,uint32_t started,uint32_t now){
  return rows>=SEGMENT_ROWS || (rows && uint32_t(now-started)>=SEGMENT_MS);
}
// Only accept the exact CSV header and a numeric sequence prefix. A torn first
// row is treated as empty; subsequent writes always start a new segment.
inline bool readSequence(const char* line,uint32_t& out){
  if(!line || *line<'0'||*line>'9')return false;
  uint64_t x=0;
  unsigned digits=0;
  while(*line>='0'&&*line<='9'){
    if(++digits>10)return false;
    x=x*10+unsigned(*line++-'0');
  }
  if(*line!=','||x>UINT32_MAX)return false;
  out=uint32_t(x);return true;
}
inline size_t format(const Row& row,uint32_t segment,uint32_t boot,char* out,size_t cap){
  if(!out||cap<STATS_CSV_LINE_BYTES)return 0;
  int n=snprintf(out,cap,"%lu,%08lX,%lu,", (unsigned long)segment,(unsigned long)boot,(unsigned long)row.ms);
  if(n<0||size_t(n)>=cap)return 0;
  size_t used=size_t(n);
  if(row.utc){
    n=snprintf(out+used,cap-used,"%llu",(unsigned long long)row.utc);
    if(n<0||size_t(n)>=cap-used)return 0;
    used+=size_t(n);
  }
  for(unsigned i=0;i<8;++i){
    unsigned v=row.sample.values[i];
    n=(row.sample.valid&(1u<<i))?snprintf(out+used,cap-used,",%u.%u",v/10,v%10):snprintf(out+used,cap-used,",");
    if(n<0||size_t(n)>=cap-used)return 0;
    used+=size_t(n);
  }
  if(cap-used<3)return 0;
  out[used++]='\r';out[used++]='\n';out[used]=0;
  return used;
}
}
