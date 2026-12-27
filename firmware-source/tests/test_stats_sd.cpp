#include <cassert>
#include <string>
#include <algorithm>
// ESP-IDF/newlib exposes POSIX LINE_MAX via Arduino.h -> limits.h.
#include <limits.h>
#ifndef LINE_MAX
#define LINE_MAX 2048
#endif
#include "stats_sd_log.h"
static_assert(stats_sd::STATS_CSV_LINE_BYTES == 192, "CSV row capacity");
#include "history.h"
#include "temperature_units.h"

using namespace stats_sd;
static void scan(StatsSdLog& log){log.begin();for(unsigned i=0;i<SLOT_COUNT;++i)log.pump(0);assert(log.canReset());}
static std::string file(unsigned i){char p[64];snprintf(p,sizeof(p),"/emojipad-stats-v1/log%02u.csv",i);return p;}
static Row row(uint32_t ms){Row r{};r.ms=ms;r.utc=1700000000000ull+ms;r.sample.valid=0x81;r.sample.values[0]=423;r.sample.values[7]=375;return r;}
int main(){
  char buf[STATS_CSV_LINE_BYTES];
  auto r=row(123);
  assert(format(r,3,0xAB,buf,sizeof(buf)));
  assert(std::string(buf)=="3,000000AB,123,1700000000123,42.3,,,,,,,37.5\r\n");
  r.utc=0;r.sample.valid=0;
  assert(format(r,4,0,buf,sizeof(buf)));
  assert(std::string(buf)=="4,00000000,123,,,,,,,,,\r\n");
  uint32_t seq=0;assert(readSequence("4294967295,abc",seq)&&seq==UINT32_MAX);
  assert(!readSequence("4294967296,abc",seq)&&!readSequence("x,",seq));
  assert(newer(0,UINT32_MAX));assert(!newer(UINT32_MAX,0));
  Clock c;assert(!c.at(99));c.receive({1700000000000ull,UINT32_MAX-10});
  assert(c.at(9)==1700000000020ull);assert(c.at(130000)==0);c.clear();assert(!c.at(9));
  pad_telemetry::Sample core{};core.valid=0x3f;
  pcstats_ext::CableSample cable{};cable.valid=2;cable.received=100;cable.values[1]=411;
  mergeCables(core,cable,true,100);assert(core.valid==0xbf&&core.values[7]==411);
  mergeCables(core,cable,true,5099);assert(core.valid==0xbf&&core.values[7]==411);
  mergeCables(core,cable,true,5100);assert(core.valid==0x3f&&core.values[7]==0);
  cable.valid=1;cable.received=5100;cable.values[0]=371;
  mergeCables(core,cable,true,5100);assert(core.valid==0x7f&&core.values[6]==371&&core.values[7]==0);
  cable.valid=0;cable.received=5101;
  mergeCables(core,cable,true,5101);assert(core.valid==0x3f&&core.values[6]==0);
  cable.valid=3;cable.received=UINT32_MAX-10;
  mergeCables(core,cable,true,9);assert(core.valid==0xff);
  mergeCables(core,cable,true,4989);assert(core.valid==0x3f);
  mergeCables(core,cable,false,9);assert(core.valid==0x3f);
  using namespace pcstats_units;
  static_assert(displayTenths(371,TemperatureUnit::Fahrenheit)==988);
  static_assert(displayTenths(0,TemperatureUnit::Fahrenheit)==320);
  static_assert(displayTenths(2000,TemperatureUnit::Fahrenheit)==3920);
  static_assert(displayTenths(371,TemperatureUnit::Celsius)==371);
  static_assert(isTemperature(0)&&isTemperature(2)&&isTemperature(6)&&isTemperature(7));
  static_assert(!isTemperature(1)&&!isTemperature(3)&&!isTemperature(4)&&!isTemperature(5));
  // Display conversion is pure: raw history/SD values stay in Celsius.
  auto logged=row(100);
  (void)displayTenths(logged.sample.values[7],TemperatureUnit::Fahrenheit);
  assert(format(logged,1,0,buf,sizeof(buf))&&std::string(buf).find(",37.5\r\n")!=std::string::npos);
  mergeCables(logged.sample,cable,false,100);
  assert(format(logged,1,0,buf,sizeof(buf))&&std::string(buf).find(",37.5")==std::string::npos);
  pcstats_ext::HostnameAssembler name;pcstats_ext::Hostname out{};
  uint8_t a[16]={0xe5,1,0,13};memcpy(a+4,"ABCDEFGHIJKL",12);
  uint8_t b[16]={0xe5,1,12,13,'M'};
  assert(!name.push(b,16,out,1));assert(!name.push(a,16,out,2));assert(name.push(b,16,out,3));
  assert(std::string(out.text)=="ABCDEFGHIJKLM");
  assert(!name.push(a,16,out,4));assert(!name.push(b,16,out,2004));
  pcstats::History hist;pcstats::HistoryEntry entries[4]{};
  hist.attach(entries,4);assert(hist.record(row(0).sample,0));assert(!hist.record(row(1000).sample,1000));
  assert(hist.record(row(2000).sample,2000));assert(hist.size()==2);
  hist.expire(pcstats::HISTORY_WINDOW_MS+2001);assert(!hist.size());
  // No storage until the existing SD mount is made available by the caller.
  SD.files["/emojipad/asset.bin"]="do not touch";
  StatsSdLog log;log.record(row(0));assert(SD.files.size()==1);
  scan(log);
  for(unsigned i=0;i<8;++i)log.record(row(i*2000));
  log.pump(14000);assert(SD.files.count(file(0)));
  assert(SD.files[file(0)].find("1,00000065,0,")!=std::string::npos);
  assert(std::count(SD.files[file(0)].begin(),SD.files[file(0)].end(),'\n')==9);
  // Restart continues with a new segment and previous files survive.
  const auto before=SD.files[file(0)];
  StatsSdLog reboot;scan(reboot);reboot.record(row(0));reboot.pump(15000);
  assert(SD.files[file(0)]==before&&SD.files[file(1)].find("2,00000066,0,")!=std::string::npos);
  // 24-file circular limit: one active recording in each new half-hour.
  for(unsigned i=1;i<=24;++i){uint32_t ms=i*SEGMENT_MS;reboot.record(row(ms));reboot.pump(ms,true);}
  assert(SD.files.size()==25);
  assert(SD.files[file(1)].find("26,")!=std::string::npos);
  assert(SD.files["/emojipad/asset.bin"]=="do not touch");
  assert(reboot.requestReset());
  for(unsigned i=0;i<SLOT_COUNT;++i)reboot.pump(0);
  assert(reboot.canReset()&&SD.files.size()==1);
  // Existing foreign file occupying reserved name is never overwritten.
  SD.files[file(3)]="unrelated";
  StatsSdLog conflict;conflict.begin();for(unsigned i=0;i<SLOT_COUNT;++i)conflict.pump(0);
  assert(!conflict.canReset()&&std::string(conflict.label())=="SD error");
  assert(SD.files[file(3)]=="unrelated");
  SD.files.erase(file(3));
  StatsSdLog diskFail;scan(diskFail);diskFail.record(row(0));SD.fail=true;diskFail.pump(15000);
  assert(std::string(diskFail.label())=="SD error");
  // Buffer overflow during CDC/cache congestion is bounded, and indicated.
  SD.fail=false;StatsSdLog busy;scan(busy); // torn header is safely recovered
  for(unsigned i=0;i<100;++i)busy.record(row(i*2000));
  assert(std::string(busy.label())=="SD gaps");
  for(unsigned i=0;i<8;++i)busy.pump(200000,true);
  assert(std::count(SD.files[file(0)].begin(),SD.files[file(0)].end(),'\n')==33);
  puts("Stats SD/CSV, wrap, reset, protocol and bounded queue tests passed");
}
