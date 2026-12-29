#include "history.h"
#include <cassert>
#include <cstdio>
#include <initializer_list>
int main() {
  using namespace pcstats;
  HistoryEntry buffer[4]{};
  History h; h.attach(buffer, 4);
  pad_telemetry::Sample s{0x3f,1,{400,100,450,200,300,400}};
  h.record(s, 1000);
  h.record(s, 1800); // fast stream coalesced (800 ms)
  assert(h.size()==1 && h.at(0).ms==1800);
  s.valid=0x01; s.values[0]=420;
  h.record(s, 2800);
  HistoryHit hit{};
  assert(h.nearest(0,0,2800,hit) && hit.value==420 && hit.ageMs==0);
  assert(h.nearest(1,1000,2800,hit) && hit.value==100 && hit.ageMs==1000);
  assert(!h.nearest(1,0,2800,hit,500));
  h.record(s,3800); h.record(s,4800); h.record(s,5800);
  assert(h.size()==4 && h.at(0).ms==2800 && h.at(3).ms==5800);
  h.expire(5800+HISTORY_WINDOW_MS+1);
  assert(h.size()==0);
  // Clock wrap with a 12-hour window.
  h.record(s, UINT32_MAX-3000);
  h.record(s, UINT32_MAX-1000);
  h.record(s, 1000);
  assert(h.size()==3);
  assert(h.nearest(0,0,1000,hit) && hit.value==420);
  h.expire(2000);
  assert(h.size()==3);
  h.expire(HISTORY_WINDOW_MS+5000);
  assert(h.size()==0);
  History b; HistoryEntry flood[4]{}; b.attach(flood,4);
  for(uint32_t t=0;t<=2500;t+=100) b.record(s,t);
  assert(b.size()==3 && b.at(0).ms==800 && b.at(1).ms==1700 && b.at(2).ms==2500);
  History jitter; HistoryEntry jitterBuffer[6]{}; jitter.attach(jitterBuffer,6);
  for(uint32_t t: {0u,999u,1998u,2997u,3996u}) assert(jitter.record(s,t));
  assert(jitter.size()==5);
  puts("History coalescing, fast-stream sampling, ring overwrite, selection, missing sensors and wrap passed");
}
