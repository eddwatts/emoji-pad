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
#include "cable_gap.h"
#include "temperature_units.h"

using namespace stats_sd;
static void scan(StatsSdLog& log){log.begin();assert(log.canReset());}
static std::string file(uint32_t day){char p[64];snprintf(p,sizeof(p),"/emojipad-stats-v2/day%05u.csv",day);return p;}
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
  // Daily UTC file, legacy protection, event rows, and bounded exports.
  const uint32_t day=stats_daily::dayOf(row(0).utc);
  assert(day==19675&&stats_daily::dayOf(0)==0);
  uint32_t parsed=0;
  assert(stats_daily::parseName(file(day).c_str(),parsed)&&parsed==day);
  assert(!stats_daily::parseName("day99999.csv",parsed));
  assert(!stats_daily::parseName("day00001.csv",parsed));
  assert(!stats_daily::parseName("anything.csv",parsed));
  assert(stats_daily::expired(day,day+7,7)&&!stats_daily::expired(day,day+6,7)&&!stats_daily::expired(0,day+7,7));
  SD.files["/emojipad/asset.bin"]="do not touch";
  SD.files["/emojipad-stats-v1/log00.csv"]="legacy";
  StatsSdLog log;log.record({row(0)});assert(SD.files.size()==2);
  scan(log);log.setToday(day);
  const size_t writes0=fakeSdWrites,flushes0=fakeSdFlushes;
  for(unsigned i=0;i<30;++i){
    log.record({row(i*2000)});log.pump(i*2000);
    assert(!SD.files.count(file(day))&&log.pending()==i+1);
  }
  log.pump(59999);assert(fakeSdWrites==writes0&&fakeSdFlushes==flushes0);
  log.pump(60000);assert(SD.files.count(file(day))&&log.pending()==0);
  assert(fakeSdWrites==writes0+1&&fakeSdFlushes==flushes0+1);
  assert(SD.files[file(day)].find(",sample,0\r\n")!=std::string::npos);
  assert(std::count(SD.files[file(day)].begin(),SD.files[file(day)].end(),'\n')==31);
  // Lost at exactly the existing six-second freshness threshold: the loss
  // record forces an early, single write with all previously buffered rows.
  static_assert(pad_telemetry::TIMEOUT_MS==6000,"Unexpected telemetry timeout");
  uint32_t last=62000;
  log.record({row(last)});log.pump(last);
  assert(pad_telemetry::fresh(last+5999,last,true));
  assert(!pad_telemetry::fresh(last+6000,last,true));
  auto lost=row(last+6000);lost.sample.valid=0;
  log.record({lost,stats_daily::Lost,0});
  assert(log.emergencyPending());
  log.pump(lost.ms,false,false); // claimed CDC, only append, never prune
  assert(log.pending()==0&&!log.emergencyPending()&&fakeSdWrites==writes0+2);
  assert(SD.files[file(day)].find(",telemetry_lost,0\r\n")!=std::string::npos);
  for(unsigned i=0;i<5;++i)log.pump(lost.ms+i*1000,true);
  assert(fakeSdWrites==writes0+2&&fakeSdFlushes==flushes0+2);
  // Fault / warning / recovered / clear transitions all flush without force.
  for(auto event:{stats_daily::CableFault,stats_daily::GapWarning,stats_daily::Resumed,stats_daily::CableClear,stats_daily::GapClear}){
    const size_t beforeWrites=fakeSdWrites;
    auto r=row(last+8000);log.record({r});log.record({r,event,1});
    assert(log.emergencyPending());
    log.pump(r.ms,false,false);
    assert(log.pending()==0&&fakeSdWrites==beforeWrites+1);
  }
  // Wrap-safe 60-second interval (millis overflows during the wait).
  const uint32_t nearWrap=UINT32_MAX-30000;
  auto wrap=row(0);wrap.ms=nearWrap;wrap.utc=uint64_t(day+2)*86400000ULL;
  log.record({wrap});log.pump(nearWrap+59999u);
  assert(!SD.files.count(file(day+2)));
  log.pump(nearWrap+60000u);assert(SD.files.count(file(day+2)));
  // A manually requested flush drains the whole backlog over bounded batches.
  for(unsigned i=0;i<70;++i)log.record({row(100000+i*2000)});
  log.requestFlush();log.pump(240000,false,false);
  assert(log.pending()>0&&log.emergencyPending());
  for(unsigned i=0;i<4&&log.pending();++i)log.pump(240000,false,false);
  assert(!log.pending()&&!log.emergencyPending());
  // During same UTC day following reboot, append with a different boot ID.
  const auto before=SD.files[file(day)];
  StatsSdLog reboot;scan(reboot);reboot.setToday(day);
  reboot.record({row(100),stats_daily::CableFault,1});reboot.pump(15000,true);
  assert(SD.files[file(day)].find(before)==0);
  assert(SD.files[file(day)].find(",cable_fault,1\r\n")!=std::string::npos);
  uint32_t bytes=0;assert(reboot.size(day,bytes)&&bytes==SD.files[file(day)].size());
  uint8_t buffer[64];assert(reboot.read(day,0,buffer,sizeof(buffer)));
  assert(!memcmp(buffer,stats_daily::HEADER,sizeof(buffer)));
  assert(!reboot.read(day,bytes,buffer,1));
  uint32_t days[64];size_t count=0;assert(reboot.list(days,64,count)&&count==2&&days[0]==day&&days[1]==day+2);
  // Exactly midnight switches files; the new day does not overwrite yesterday.
  auto midnight=row(101);midnight.utc=uint64_t(day+1)*86400000ULL;
  reboot.setToday(day+1);reboot.record({midnight});reboot.pump(15000,true);
  assert(SD.files.count(file(day+1))&&SD.files.count(file(day)));
  // The UTC clock may return to the original day in this emulator.
  reboot.setToday(day);
  // Unsynchronised file remains separate and is not automatically deleted.
  auto noTime=row(200);noTime.utc=0;
  reboot.record({noTime,stats_daily::Lost,0});reboot.pump(200,true);
  assert(SD.files.count(file(0)));
  // Prune only known, validated files with fresh UTC.
  SD.files[file(day-1)]=stats_daily::HEADER;
  SD.files[file(day-2)]="unrelated";
  reboot.setDays(1);reboot.setToday(0);reboot.pump(200,true);
  assert(SD.files.count(file(day-1)));
  reboot.setToday(day);reboot.pump(200,true);reboot.pump(201,true);
  assert(!SD.files.count(file(day-1))&&SD.files[file(day-2)]=="unrelated");
  assert(SD.files.count(file(day))&&SD.files.count(file(0)));
  assert(reboot.requestReset());
  for(unsigned i=0;i<5;++i)reboot.pump(0);
  assert(reboot.canReset()&&!SD.files.count(file(day))&&!SD.files.count(file(day+1))&&!SD.files.count(file(0)));
  assert(SD.files["/emojipad/asset.bin"]=="do not touch"&&SD.files["/emojipad-stats-v1/log00.csv"]=="legacy");
  assert(SD.files[file(day-2)]=="unrelated");
  // Existing foreign or torn file is never overwritten.
  SD.files[file(day)]="unrelated";
  StatsSdLog conflict;scan(conflict);conflict.record({row(0)});conflict.pump(15000,true);
  assert(std::string(conflict.label())=="SD error"&&SD.files[file(day)]=="unrelated");
  SD.files.erase(file(day));
  StatsSdLog diskFail;scan(diskFail);diskFail.record({row(0)});SD.fail=true;diskFail.pump(15000,true);
  assert(std::string(diskFail.label())=="SD error");
  SD.fail=false;SD.files.erase(file(day));
  StatsSdLog busy;scan(busy);
  for(unsigned i=0;i<300;++i)busy.record({row(i*2000)});
  assert(std::string(busy.label())=="SD gaps");
  busy.record({row(600001),stats_daily::Lost,0});
  for(unsigned i=0;i<33;++i)busy.pump(600000,true);
  assert(std::count(SD.files[file(day)].begin(),SD.files[file(day)].end(),'\n')==257);
  assert(SD.files[file(day)].find(",telemetry_lost,0\r\n")!=std::string::npos);
  // An emergency flush spanning midnight must drain both files without
  // waiting another sixty seconds, and must not prune during a CDC claim.
  StatsSdLog split;scan(split);split.setDays(1);split.setToday(day+4);
  // Retain two same-day rows under the 7-day policy, then make yesterday
  // expired immediately before a CDC snapshot (the file itself stays).
  split.setDays(7);
  auto aDay=row(1000);aDay.utc=uint64_t(day+4)*86400000ULL-2000;
  auto bDay=row(3000);bDay.utc=uint64_t(day+4)*86400000ULL;
  split.record({aDay});split.record({bDay,stats_daily::CableFault,1});
  split.pump(3000,false,false);assert(split.pending()==1&&split.emergencyPending());
  split.pump(3001,false,false);assert(!split.pending()&&!split.emergencyPending());
  assert(SD.files.count(file(day+3))&&SD.files.count(file(day+4)));
  assert(SD.files[file(day+4)].find(",cable_fault,1\r\n")!=std::string::npos);
  split.setDays(1);
  split.pump(3002,false,false);assert(SD.files.count(file(day+3)));
  // Cable fault masks and advisory baseline/debounce.
  pcstats_ext::CableSample decoded{};
  uint8_t pkt[16]={0xe7,1,2,0,0,0,200,0,1};assert(pcstats_ext::readCables(pkt,16,decoded)&&decoded.faults==1);
  pkt[2]=3;assert(!pcstats_ext::readCables(pkt,16,decoded));pkt[2]=2;pkt[8]=4;assert(!pcstats_ext::readCables(pkt,16,decoded));
  pcstats::CableGap gap;pad_telemetry::Sample g{};g.valid=0xc0;g.values[6]=450;g.values[7]=250;
  gap.update(g,true,100);gap.update(g,true,10100);assert(gap.warning());
  gap.baseline(200);gap.update(g,true,10101);assert(!gap.warning()&&gap.threshold()==280);
  puts("Daily SD: 60s single-write batching, 6s loss, emergency events, UTC, retention, wrap, queue and legacy protection passed");
}
