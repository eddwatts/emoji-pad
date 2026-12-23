#include "../src/deck_protocol.h"
#include <cassert>
#include <cstring>
#include <cstdio>
#include <vector>
using namespace deck_proto;
static void put16(uint8_t *p, unsigned v) { p[0]=v; p[1]=v>>8; }
static void put32(uint8_t *p, uint32_t v) { for(int i=0;i<4;i++) p[i]=(uint8_t)(v>>(8*i)); }
int main() {
  for(int n : {0,6,18,24}) {
    std::vector<uint8_t> raw(V3_HEADER_BYTES + n*V3_BUTTON_BYTES);
    memcpy(raw.data(), "SDP3",4); raw[4]=3; raw[5]=n;
    put32(raw.data()+8,pageImageId(7)); put32(raw.data()+12,0xABCDEF01);
    memcpy(raw.data()+16,"Soundboard",10); raw[44]=7;
    for(int i=0;i<n;i++) {
      uint8_t *b=raw.data()+V3_HEADER_BYTES+i*V3_BUTTON_BYTES;
      put16(b,i+1);put16(b+2,(i%8)*58);put16(b+4,(i/8)*70);
      put16(b+6,50);put16(b+8,60);
      memcpy(b+10,"Play",5); b[34]=(i % 2 == 0) ? (LABEL_ON_DEVICE | LABEL_CENTER) : LABEL_ON_DEVICE;
    }
    Manifest m;
    assert(decode(raw.data(),raw.size(),m));
    assert(m.count==n && m.flat && m.pageId==7 && m.backgroundId==pageImageId(7));
    if(n) { assert((m.buttons[0].flags & LABEL_CENTER) != 0);
            if(n>1) assert((m.buttons[1].flags & LABEL_CENTER) == 0); }
    if(n) { auto bad=raw; bad[V3_HEADER_BYTES+34]=0x80; assert(!decode(bad.data(),bad.size(),m));
             bad=raw; bad[V3_HEADER_BYTES+34]=LABEL_CENTER; assert(!decode(bad.data(),bad.size(),m));
             bad=raw;put16(bad.data()+V3_HEADER_BYTES+6,500);assert(!decode(bad.data(),bad.size(),m)); }
    raw.pop_back();assert(!decode(raw.data(),raw.size(),m));
  }
  for(int n : {1,2,16}) {
    std::vector<uint8_t> bytes(8+n);
    memcpy(bytes.data(),"SDIX",4); bytes[4]=1;bytes[5]=n;bytes[6]=2;
    for(int i=0;i<n;i++)bytes[8+i]=i+2;
    Index idx;assert(decodeIndex(bytes.data(),bytes.size(),idx));
    assert(idx.count==n && idx.selectedPage==2);
    if(n>1){bytes[9]=2;assert(!decodeIndex(bytes.data(),bytes.size(),idx));}
  }
  // Navigation index v2 carries the per-deck icon in one atomic asset.
  {
    constexpr int entry = 2 + NAV_ICON_BYTES;
    std::vector<uint8_t> bytes(8 + 2 * entry);
    memcpy(bytes.data(), "SDIX", 4);
    bytes[4] = 2; bytes[5] = 2; bytes[6] = 3;
    bytes[8] = 3; bytes[9] = NAV_ICON;
    bytes[8 + 2] = 0xAB;
    bytes[8 + entry] = 4; bytes[8 + entry + 1] = NAV_BOTH;
    Index idx;
    assert(decodeIndex(bytes.data(), bytes.size(), idx));
    assert(idx.selectedPage == 3 && idx.display[0] == NAV_ICON && idx.icons[0][0] == 0xAB);
    assert(idx.display[1] == NAV_BOTH && idx.pages[1] == 4);
    auto broken = bytes; broken[9] = 4; assert(!decodeIndex(broken.data(), broken.size(), idx));
    broken = bytes; broken[8 + entry] = 3; assert(!decodeIndex(broken.data(), broken.size(), idx));
    broken = bytes; broken.pop_back(); assert(!decodeIndex(broken.data(), broken.size(), idx));
  }
  uint8_t img[4]={1,2,3,4},target[32]={};
  assert(blit565(target,4,4,img,2,1,1,2));
  assert(target[(2*4+1)*2]==1 && target[(2*4+2)*2+1]==4);
  assert(!blit565(target,4,4,img,2,1,4,2));
  puts("SDP3 0/6/18/24 zones, index ordering, bounds, centre/bottom text flags: PASS");
}
