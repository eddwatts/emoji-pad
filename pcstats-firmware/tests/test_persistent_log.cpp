#include "persistent_log.h"
#include <cassert>
#include <cstdio>
#include <cstring>
#include <string>
#include <fstream>
#include <vector>

struct MockFlash : pcstats::LogFlashRegion {
  std::vector<uint8_t> flash;
  int partialNextWrite = -1;
  size_t erased = 0;
  explicit MockFlash(size_t sectors) : flash(sectors * pcstats::LOG_SECTOR_BYTES, 0xff) {}
  size_t bytes() const override { return flash.size(); }
  bool read(size_t offset, void* dest, size_t length) override {
    if (offset+length > flash.size()) return false;
    memcpy(dest,flash.data()+offset,length);
    return true;
  }
  bool write(size_t offset, const void* data, size_t length) override {
    if(offset+length > flash.size()) return false;
    size_t writing=length;
    if(partialNextWrite>=0) { writing=static_cast<size_t>(partialNextWrite); partialNextWrite=-1; }
    const auto* bytes=static_cast<const uint8_t*>(data);
    for(size_t i=0;i<writing;++i) {
      if((flash[offset+i] & bytes[i]) != bytes[i]) return false;
      flash[offset+i] &= bytes[i];
    }
    return writing==length;
  }
  bool eraseSector(size_t index) override {
    if((index+1)*pcstats::LOG_SECTOR_BYTES>flash.size()) return false;
    memset(flash.data()+index*pcstats::LOG_SECTOR_BYTES,0xff,pcstats::LOG_SECTOR_BYTES);
    ++erased;
    return true;
  }
};
using namespace pcstats;
static pad_telemetry::Sample sample(unsigned v) {
  pad_telemetry::Sample data{};
  data.valid=0x25;
  for(auto& reading:data.values) reading=uint16_t(v%1000);
  return data;
}
static std::string format(const PersistentSnapshot& snap,size_t i,uint32_t& boot) {
  char line[PersistentSnapshot::MAX_LINE]{};
  const size_t count=snap.formatLine(i,boot,line,sizeof(line));
  assert(count>0 && line[count-2]=='\r' && line[count-1]=='\n');
  return std::string(line,count);
}
static void gather(PersistentLog& log, PersistentSnapshot& snap, std::vector<LogRecord>& buffer) {
  snap.attach(buffer.data(),buffer.size());
  assert(snap.begin(log));
  for(size_t i=0; snap.loading() && i<log.sectorCount()+1; ++i) snap.pump(1);
  assert(snap.ready() && !snap.failed());
}
int main(int argc, char** argv) {
  static_assert(LOG_MAX_RECORDS==48720,"960KiB should store more than 12h at 1Hz");
  // New optional warning types must survive reboot in the unchanged 20-byte
  // journal and remain intelligible in the original 14-column CSV.
  MockFlash warningsRegion(2);
  PersistentLog warningLog;assert(warningLog.begin(warningsRegion));
  assert(warningLog.event(LOG_CABLE_FAULT,5000,1));
  assert(warningLog.event(LOG_CABLE_GAP,16000,200));
  PersistentLog warningRecovered;assert(warningRecovered.begin(warningsRegion));
  std::vector<LogRecord> warningRows(2*LOG_RECORDS_PER_SECTOR);
  PersistentSnapshot warningCsv;gather(warningRecovered,warningCsv,warningRows);
  assert(warningCsv.rowCount()==2);
  uint32_t warningBoot=0;
  assert(format(warningCsv,1,warningBoot).find("cable_fault")!=std::string::npos);
  assert(format(warningCsv,2,warningBoot).find("cable_gap_warning")!=std::string::npos);
  MockFlash region(4);
  PersistentLog first;
  assert(first.begin(region));
  assert(first.generation()==1);
  assert(first.boot(120,9));
  assert(first.sample(sample(579),1000));
  assert(first.sample(sample(581),2000));
  assert(first.event(LOG_TELEMETRY_LOST,8000,0));
  assert(first.event(LOG_TELEMETRY_RESUMED,12000,0));
  std::vector<LogRecord> copy(4*LOG_RECORDS_PER_SECTOR);
  PersistentSnapshot csv;
  gather(first,csv,copy);
  assert(csv.rowCount()==5);
  uint32_t bootNo=0;
  assert(format(csv,0,bootNo)==PersistentSnapshot::HEADER);
  assert(format(csv,1,bootNo)=="1,1,boot,120,9,,,,,,,,,\r\n");
  assert(format(csv,2,bootNo)=="1,1,sample,1000,,57.9,,57.9,,,57.9,,,\r\n");
  assert(format(csv,3,bootNo)=="1,1,sample,2000,,58.1,,58.1,,,58.1,,,\r\n");
  assert(format(csv,4,bootNo)=="1,1,telemetry_lost,8000,,,,,,,,,,\r\n");
  assert(format(csv,5,bootNo)=="1,1,telemetry_resumed,12000,,,,,,,,,,\r\n");
  assert(format(csv,6,bootNo)=="1,1,export_end,,,,,,,,,,,\r\n");
  // Recreate the logger to simulate power loss: old data must still be visible.
  PersistentLog reboot;
  assert(reboot.begin(region));
  assert(reboot.boot(10,3));
  assert(reboot.sample(sample(630),50));
  gather(reboot,csv,copy);
  assert(csv.rowCount()==7);
  bootNo=0;
  for(size_t i=0;i<7;++i) format(csv,i+1,bootNo);
  assert(bootNo==2);
  // A torn record must NOT be overwritten in place on next boot.
  region.partialNextWrite=8;
  assert(!reboot.sample(sample(640),100));
  // The running device can now recover by rotating after a failed write.
  assert(reboot.recover());
  assert(reboot.recover()); // no second flash sector erased once healthy
  assert(reboot.sample(sample(650),120));
  PersistentLog afterTorn;
  assert(afterTorn.begin(region));
  assert(afterTorn.boot(40,7));
  assert(afterTorn.sample(sample(710),110));
  gather(afterTorn,csv,copy);
  assert(csv.rowCount()==10); // 7 valid + recovered reading + new boot + new reading.
  bootNo=0;
  for(size_t i=0;i<csv.rowCount();++i) format(csv,i+1,bootNo);
  assert(bootNo==3);
  // New run is a generation switch; old records are intentionally ignored.
  assert(afterTorn.newRun(200));
  assert(afterTorn.generation()==2);
  assert(afterTorn.sample(sample(777),210));
  gather(afterTorn,csv,copy);
  assert(csv.rowCount()==2);
  bootNo=0;
  assert(format(csv,1,bootNo)=="2,0,new_run,200,,,,,,,,,,\r\n");
  assert(format(csv,2,bootNo)=="2,0,sample,210,,77.7,,77.7,,,77.7,,,\r\n");
  // A power cut after the new run's sector header commits must not restore old run.
  PersistentLog afterRunReboot;
  assert(afterRunReboot.begin(region));
  assert(afterRunReboot.generation()==2);
  assert(afterRunReboot.boot(15,1));
  gather(afterRunReboot,csv,copy);
  assert(csv.rowCount()==3);

  // Power loss while writing the NEW RUN sector header must preserve old run.
  MockFlash interrupted(4);
  PersistentLog prior;
  assert(prior.begin(interrupted));
  assert(prior.boot(10,1));
  assert(prior.sample(sample(123),1000));
  interrupted.partialNextWrite=8; // Header write after erase is torn.
  assert(!prior.newRun(2000));
  PersistentLog recovered;
  assert(recovered.begin(interrupted));
  assert(recovered.generation()==1);
  assert(recovered.boot(12,9));
  PersistentSnapshot recoveredCsv;
  std::vector<LogRecord> small(4*LOG_RECORDS_PER_SECTOR);
  gather(recovered,recoveredCsv,small);
  assert(recoveredCsv.rowCount()==3);
  // Several full flash-ring cycles; every slot is bounded, CRC-valid, ordered.
  MockFlash many(240);
  PersistentLog rolling;
  assert(rolling.begin(many));
  assert(rolling.boot(1,1));
  for(unsigned i=0;i<LOG_MAX_RECORDS*2+145;++i) {
    assert(rolling.sample(sample(i),uint32_t(i*1000u)));
  }
  std::vector<LogRecord> bigCopy(LOG_MAX_RECORDS);
  PersistentSnapshot bigCsv;
  gather(rolling,bigCsv,bigCopy);
  assert(bigCsv.rowCount()<=LOG_MAX_RECORDS);
  assert(bigCsv.rowCount()>43200); // At least 12 hours at one report per second.
  assert(bigCsv.at(bigCsv.rowCount()-1).uptimeMs==uint32_t((LOG_MAX_RECORDS*2+144u)*1000u));
  for(size_t i=0;i<bigCsv.rowCount();++i) assert(logValid(bigCsv.at(i)));
  assert(many.erased>240);
  // Export snapshot does not change when subsequent flash samples arrive.
  const LogRecord frozen=bigCsv.at(0);
  assert(rolling.sample(sample(56),99882233));
  assert(memcmp(&frozen,&bigCsv.at(0),sizeof(frozen))==0);
  // Version-one flash record compatibility: append optional cable values and
  // UTC anchors as extra 20-byte records, preserving earlier data verbatim.
  MockFlash extendedFlash(4);
  PersistentLog extended;
  assert(extended.begin(extendedFlash));
  assert(extended.boot(100,3));
  constexpr uint64_t clockEpoch=1760000000123ULL;
  assert(extended.timeSync(500,clockEpoch));
  auto extra=sample(375);
  extra.valid|=0xc0;
  extra.values[6]=375;extra.values[7]=412;
  assert(extended.sample(extra,1000));
  assert(extended.sampleCables(extra,1000));
  // Include the new status events in the real firmware-generated fixture
  // used by the Windows CSV exporter tests.
  assert(extended.event(LOG_CABLE_FAULT,2000,1));
  assert(extended.event(LOG_CABLE_GAP,12000,200));
  PersistentSnapshot extendedCsv;
  std::vector<LogRecord> extendedCopy(4*LOG_RECORDS_PER_SECTOR);
  gather(extended,extendedCsv,extendedCopy);
  uint32_t extendedBoot=0;
  format(extendedCsv,0,extendedBoot);
  format(extendedCsv,1,extendedBoot); // Advance boot number before testing subsequent rows.
  assert(extendedCsv.rowCount()==6);
  assert(format(extendedCsv,3,extendedBoot).find(",37.5,41.2,1760000000623\r\n")!=std::string::npos);
  assert(format(extendedCsv,4,extendedBoot).find(",37.5,41.2,1760000000623\r\n")!=std::string::npos);
  assert(format(extendedCsv,5,extendedBoot)=="1,1,cable_fault,2000,,,,,,,,,,1760000001623\r\n");
  assert(format(extendedCsv,6,extendedBoot)=="1,1,cable_gap_warning,12000,,,,,,,,,,1760000011623\r\n");
  if(argc==3 && std::string(argv[1])=="--fixture") {
    std::ofstream out(argv[2],std::ios::binary);
    assert(out.good());
    uint32_t csvBoot=0;
    for(size_t i=0;i<extendedCsv.lineCount();++i)
      out<<format(extendedCsv,i,csvBoot);
    out.close();
    assert(out.good());
  }
  puts("Flash journal CRC, power-cut recovery, UTC anchors, optional GPU cable records and CSV passed");
}
