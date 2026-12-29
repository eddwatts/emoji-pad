#pragma once
#include "stats_log_format.h"
namespace stats_daily {
constexpr char HEADER[]="segment,boot,uptime_ms,utc_epoch_ms,cpu_temp_c,cpu_load_pct,gpu_temp_c,gpu_load_pct,ram_pct,vram_pct,gpu_cable_a_c,gpu_cable_b_c,event,event_value\r\n";
constexpr uint32_t MAX_BYTES=16u*1024u*1024u;
constexpr uint32_t FIRST_DAY=18262, LAST_DAY=47482;
enum Event:uint8_t { Sample, Lost, Resumed, CableFault, CableClear, GapWarning, GapClear };
struct Row { stats_sd::Row reading{}; Event event=Sample; uint16_t detail=0; };
inline bool validDay(uint32_t day){return day==0||(day>=FIRST_DAY&&day<=LAST_DAY);}
inline uint32_t dayOf(uint64_t utc){uint64_t d=utc/86400000ULL;return d>=FIRST_DAY&&d<=LAST_DAY?uint32_t(d):0;}
inline bool retention(uint32_t n){return n==1||n==7||n==30;}
inline bool expired(uint32_t day,uint32_t today,uint32_t days){return day&&validDay(day)&&today&&validDay(today)&&retention(days)&&today>=day&&today-day>=days;}
inline bool parseName(const char* name,uint32_t& day){
  if(!name)return false;
  const char* p=strrchr(name,'/');name=p?p+1:name;
  if(strlen(name)!=12||strncmp(name,"day",3)||strcmp(name+8,".csv"))return false;
  uint32_t d=0;for(unsigned i=3;i<8;++i){if(name[i]<'0'||name[i]>'9')return false;d=d*10+unsigned(name[i]-'0');}
  if(!validDay(d))return false;
  day=d;return true;
}
inline size_t format(const Row& row,uint32_t boot,char* out,size_t cap){
  size_t n=stats_sd::format(row.reading,dayOf(row.reading.utc),boot,out,cap);if(n<2)return 0;
  const char* events[]={"sample","telemetry_lost","telemetry_resumed","cable_fault","cable_clear","cable_gap_warning","cable_gap_clear"};
  if(unsigned(row.event)>=sizeof(events)/sizeof(*events))return 0;
  int add=snprintf(out+n-2,cap-n+2,",%s,%u\r\n",events[row.event],unsigned(row.detail));
  return add>0&&size_t(add)<cap-n+2?n-2+size_t(add):0;
}
}
