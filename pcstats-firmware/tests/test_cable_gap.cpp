#include "cable_gap.h"
#include <cassert>
#include <cstdio>
int main(){
  using pcstats::CableGap;
  CableGap gap; pad_telemetry::Sample s{};
  assert(gap.threshold()==150 && !gap.warning());
  s.valid=0xc0;s.values[6]=530;s.values[7]=330;
  gap.update(s,true,1000);gap.update(s,true,8000);
  assert(!gap.warning());
  gap.update(s,true,11001);
  assert(gap.warning() && gap.gap()==200);
  s.values[6]=350;gap.update(s,true,12000);
  assert(!gap.warning());
  gap.baseline(100);assert(gap.threshold()==180);
  s.values[6]=530;gap.update(s,true,15000);
  gap.update(s,true,26001);assert(gap.warning());
  s.valid=0;gap.update(s,true,27000);assert(!gap.warning());
  puts("PASS cable gap threshold, baseline, sustained alert and unavailable reset");
}
