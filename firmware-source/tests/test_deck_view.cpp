#include "deck_view_report.h"
#include <cassert>
#include <cstdio>
#include <vector>
using namespace deck_view_report;
int main(){
  assert(visiblePage(true,false,true,2,true,9)==9);
  assert(visiblePage(false,false,true,2,true,9)==0);
  assert(visiblePage(true,true,true,2,true,9)==0);
  assert(visiblePage(true,false,false,2,true,9)==0);
  assert(visiblePage(true,false,true,1,true,9)==0);
  assert(visiblePage(true,false,true,2,false,9)==0);
  Reporter r;std::vector<uint8_t> got;bool ok=true;unsigned attempts=0;
  auto send=[&](uint8_t page){++attempts;if(ok)got.push_back(page);return ok;};
  r.poll(false,9,0,send);r.poll(true,9,1,send);r.poll(true,9,2,send);
  r.poll(true,0,3,send);r.poll(true,0,4,send);r.poll(true,9,5,send);
  assert((got==std::vector<uint8_t>{9,0,9}));
  r.reset();r.poll(true,9,6,send);assert(got.size()==4);
  ok=false;r.poll(true,0,7,send);auto before=attempts;r.poll(true,0,8,send);assert(attempts==before);
  ok=true;r.poll(true,0,57,send);assert(got.back()==0);
  r.poll(false,0,58,send);r.poll(true,0,59,send);assert(got.size()==6);
  r.reset();ok=false;r.poll(true,2,UINT32_MAX-20,send);before=attempts;r.poll(true,2,3,send);assert(attempts==before);
  ok=true;r.poll(true,2,30,send);assert(got.back()==2);
  puts("Visible deck reporter PASS: entry, exit, reconnect, duplicate suppression, retry and rollover");
}
