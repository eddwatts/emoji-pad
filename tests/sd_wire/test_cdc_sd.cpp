#include <Arduino.h>
#include <cassert>
#include <cstdio>
#include <cstring>
#include "cdc_assets.h"
#include "sd_asset_cache.h"
#include "streamdeck.h"
// Exercise SD status for absent, mounted and full card.
static bool mounted=false;
static uint32_t free_mib=7000;
namespace sd_asset_cache {
bool available(){return mounted;} uint32_t capacityMiB(){return mounted?7500:0;} uint32_t freeSpaceMiB(){return mounted?free_mib:0;}
bool loadAsync(uint32_t,uint8_t*&,uint32_t&,uint32_t&){return false;}
bool info(uint32_t,uint32_t&,uint32_t&){return false;}
bool requestClear(){return false;} bool takeSaveResult(SaveResult&){return false;} bool canQueue(){return false;}
QueueResult store(uint32_t,const uint8_t*,uint32_t,uint32_t){return QueueResult::Unavailable;}
}
namespace streamdeck {
PatchResult setImagePatch(uint8_t,uint16_t,uint16_t,uint16_t,uint16_t,uint16_t,const uint8_t*,uint32_t){return PatchResult::Invalid;}
PatchResult clearImagePatch(uint8_t,uint16_t){return PatchResult::Invalid;}
}
FakeSerial Serial;
FakeEsp ESP;
uint32_t millis() {static uint32_t now=0;return ++now;}
static uint32_t u32(const uint8_t *p) {return (uint32_t)p[0]|(uint32_t)p[1]<<8|(uint32_t)p[2]<<16|(uint32_t)p[3]<<24;}
static void push32(std::vector<uint8_t>& v,uint32_t n){for(int i=0;i<4;i++)v.push_back((uint8_t)(n>>(8*i)));}
static uint32_t crc32(const std::vector<uint8_t>& data){uint32_t c=0xFFFFFFFF;for(uint8_t b:data){c^=b;for(int i=0;i<8;i++)c=(c>>1)^((c&1)?0xEDB88320UL:0);}return c^0xFFFFFFFF;}
static void send(uint8_t op, uint32_t seq,const std::vector<uint8_t>& p,uint32_t expectStatus=0){
 std::vector<uint8_t> packet={'E','P','D','1',op,1,0,0};push32(packet,seq);push32(packet,p.size());packet.insert(packet.end(),p.begin(),p.end());
 Serial.in.insert(Serial.in.end(),packet.begin(),packet.end());cdc_assets::poll();
 assert(Serial.out.size()==28);
 assert(memcmp(Serial.out.data(),"EPD1",4)==0);
 assert(Serial.out[4] == (op|0x80) && Serial.out[5]==1);
 assert(u32(Serial.out.data()+8)==seq && u32(Serial.out.data()+12)==12);
 assert(u32(Serial.out.data()+16)==expectStatus);
 if(op==0x18 && expectStatus==0) assert(u32(Serial.out.data()+20)==15 || u32(Serial.out.data()+20)==31);
 if(op==0x19 && expectStatus==0) { assert(u32(Serial.out.data()+20)==(mounted?1:0)); assert(u32(Serial.out.data()+24)==(mounted?7500:0)); }
 if(op==0x1a && expectStatus==0) { assert(u32(Serial.out.data()+20)==free_mib); assert(u32(Serial.out.data()+24)==7500); }
 Serial.out.clear();
}
int main(){
 cdc_assets::begin();send(1,1,{});assert(cdc_assets::claimed());send(0x18,1000,{});send(0x19,1001,{});send(0x1a,1002,{},1);
 mounted=true;send(0x19,1003,{});send(0x1a,1004,{});free_mib=0;send(0x1a,1005,{});mounted=false;
 std::vector<uint8_t> data(256*1024);for(size_t i=0;i<data.size();i++)data[i]=(uint8_t)(i*51u);
 std::vector<uint8_t> begin;push32(begin,0x54455354);push32(begin,data.size());push32(begin,crc32(data));send(0x10,2,begin);
 uint32_t seq=3;for(size_t i=0;i<data.size();i+=4096){std::vector<uint8_t> chunk;push32(chunk,i);chunk.insert(chunk.end(),data.begin()+i,data.begin()+i+4096);send(0x11,seq++,chunk);}
 send(0x12,seq++,{});assert(cdc_assets::bytesStored()==data.size());
 cdc_assets::AssetView asset{};assert(cdc_assets::getAsset(0x54455354,asset));
 assert(asset.length==data.size() && asset.crc==crc32(data) && !memcmp(asset.data,data.data(),data.size()));
 std::vector<uint8_t> query;push32(query,0x54455354);send(0x14,seq++,query);
 send(0x15,seq++,{});assert(!cdc_assets::claimed());
 // Replacement and failed CRC must not corrupt an existing slot.
 send(1,seq++,{});begin[8]^=0x01;send(0x10,seq++,begin);
 for(size_t i=0;i<data.size();i+=4096){std::vector<uint8_t> chunk;push32(chunk,i);chunk.insert(chunk.end(),data.begin()+i,data.begin()+i+4096);send(0x11,seq++,chunk);}
 send(0x12,seq++,{},4);assert(cdc_assets::bytesStored()==data.size());
 send(0x14,seq++,query);
 // Bad order should not advance sequence.
 send(0x10,seq++,begin);std::vector<uint8_t> bad;push32(bad,111);bad.push_back(42);send(0x11,seq++,bad,2);send(0x13,seq++,{});
 send(0x10,seq++,begin);send(0x15,seq++,{});
 send(1,seq++,{});send(0x10,seq++,begin);send(0x13,seq++,{});
 puts("CDC transport emulator PASS: SD absent, mounted, full; HELLO, 256KiB CHUNK/COMMIT, QUERY, RELEASE, CRC failure, invalid offset, ABORT");
}
