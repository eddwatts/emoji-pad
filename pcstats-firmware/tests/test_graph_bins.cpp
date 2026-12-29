#include "graph_bins.h"
#include <cassert>
#include <cstdio>
int main() {
  constexpr int32_t EMPTY=-32768;
  int32_t temp=EMPTY,load=EMPTY;
  // 3-minute screen bin at 12 hours, 20-second spike in the middle.
  for(int second=0;second<180;++second) {
    const int32_t v=(second>=80 && second<100)?960:520;
    temp=pcstats::chartBin(temp,v,true,EMPTY);
    load=pcstats::chartBin(load,v,false,EMPTY);
  }
  assert(temp==960); // peak is visible even after the spike has ended
  assert(load==520); // load graphs still show the newest value
  assert(pcstats::chartBin(EMPTY,42,true,EMPTY)==42);
  puts("Temperature peak preserved across a 3-minute graph bin");
}
