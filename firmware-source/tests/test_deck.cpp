#include "deck_protocol.h"
#include <cassert>
#include <cstring>
#include <vector>
#include <cstdio>
using namespace deck_proto;
static void p16(uint8_t* p, unsigned v) { p[0]=v; p[1]=v>>8; }
static void p32(uint8_t* p, unsigned v) { for(int i=0;i<4;++i) p[i]=(uint8_t)(v>>(8*i)); }
static std::vector<uint8_t> makeV2(int count) {
  std::vector<uint8_t> data(V2_HEADER_BYTES+count*V2_BUTTON_BYTES);
  memcpy(data.data(),"SDP2",4); data[4]=2; data[5]=count;
  p32(data.data()+8,BACKGROUND_ID);
  memcpy(data.data()+16,"Home",4);
  data[44]=2;
  for(int i=0;i<count;++i) {
    uint8_t *b=data.data()+V2_HEADER_BYTES+i*V2_BUTTON_BYTES;
    p16(b,i+1); p16(b+2,10+(i%4)*120); p16(b+4,12+(i/4)*116);
    p16(b+6,100); p16(b+8,92); p32(b+12,iconId(i)); p32(b+16,0xAABBCCDD+i);
  }
  return data;
}
int main() {
  Manifest m{};
  auto v2=makeV2(8);
  assert(decode(v2.data(),v2.size(),m));
  assert(m.count==8 && m.pageId==2 && strcmp(m.name,"Home")==0);
  assert(m.buttons[7].id==8 && m.buttons[7].assetId==iconId(7));
  auto v2_12=makeV2(12);
  // 92px rows do not fit three across: geometry still gets rejected.
  assert(!decode(v2_12.data(),v2_12.size(),m));
  auto v2_24=makeV2(24);
  // Make a compact 8-column x 3-row layout; 24 icons is the new limit.
  for (int i=0;i<24;++i) {
    uint8_t *b=v2_24.data()+V2_HEADER_BYTES+i*V2_BUTTON_BYTES;
    p16(b+2, 6+(i%8)*59);
    p16(b+4, 7+(i/8)*75);
    p16(b+6, 53);
    p16(b+8, 68);
  }
  assert(decode(v2_24.data(),v2_24.size(),m));
  assert(m.count==24 && m.buttons[23].id==24);
  // Oversized manifest counts must be rejected before accessing the button array.
  v2_24[5]=25;
  assert(!decode(v2_24.data(),v2_24.size(),m));
  v2_24[5]=24;
  v2[44]=0; assert(!decode(v2.data(),v2.size(),m)); v2[44]=2;
  p16(v2.data()+V2_HEADER_BYTES+V2_BUTTON_BYTES,1); // duplicate ID
  assert(!decode(v2.data(),v2.size(),m));
  p16(v2.data()+V2_HEADER_BYTES+V2_BUTTON_BYTES,2);
  p16(v2.data()+V2_HEADER_BYTES+6,481); assert(!decode(v2.data(),v2.size(),m));
  p16(v2.data()+V2_HEADER_BYTES+6,100);
  assert(decode(v2.data(),v2.size(),m));
  assert(!decode(v2.data(),v2.size()-1,m));
  // Milestone-1 legacy format still works.
  std::vector<uint8_t> v1(V1_MANIFEST_BYTES);
  memcpy(v1.data(),"SDP1",4); v1[4]=1; v1[5]=6;
  memcpy(v1.data()+12,"Home",4);
  for(int i=0;i<6;++i) {
    uint8_t *b=v1.data()+40+i*16;
    p16(b,i+1); p16(b+2,28+(i%3)*160); p16(b+4,12+(i/3)*116);
    p16(b+6,104); p16(b+8,92);
  }
  assert(decode(v1.data(),v1.size(),m));
  assert(m.count==6 && m.pageId==1 && m.buttons[2].assetId==iconId(2));
  uint8_t dest[6*4*2] = {}; uint8_t src[2*2*2]={1,2,3,4,5,6,7,8};
  assert(blit565(dest,6,4,src,2,2,2,1));
  assert(dest[(1*6+2)*2]==1 && dest[(2*6+3)*2+1]==8);
  assert(!blit565(dest,6,4,src,2,2,5,1));
  // Invalid selected page must not mutate the last accepted output.
  static Index index{};
  uint8_t ix[]={ 'S','D','I','X',1,2,1,0,1,2 };
  assert(decodeIndex(ix,sizeof(ix),index));
  assert(index.count==2 && index.selectedPage==1 && index.pages[1]==2);
  ix[6]=3;
  assert(!decodeIndex(ix,sizeof(ix),index));
  assert(index.count==2 && index.selectedPage==1 && index.pages[1]==2);
  puts("Deck SDP1/SDP2 + layout + RGB565 bounds tests passed");
}
