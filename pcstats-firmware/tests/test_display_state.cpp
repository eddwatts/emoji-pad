#include "display_state.h"
#include <cassert>
#include <cstdio>

int main() {
  using namespace pcstats;
  using pad_telemetry::Sample;
  DisplayState s(100);
  assert(s.poll(100) == Phase::Waiting && !s.usable(0));
  assert(s.poll(15099) == Phase::Waiting);
  assert(s.poll(15100) == Phase::Asleep);
  assert(s.poll(100) == Phase::Asleep); // latched even after clock wraps

  Sample full{0x3f, 8, {425, 0, 800, 1000, 250, 150}};
  s.receive(full, 20000);
  assert(s.poll(20000) == Phase::Live && s.hasSensors());
  assert(s.usable(1) && s.value(1) == 0); // zero load, not unavailable
  assert(s.value(2) == 800 && s.value(3) == 1000);
  assert(s.poll(25999) == Phase::Live);
  assert(s.poll(26000) == Phase::Lost);
  assert(!s.hasSensors() && !s.usable(0) && s.value(0) == 0);
  assert(s.poll(34999) == Phase::Lost);
  assert(s.poll(35000) == Phase::Asleep);

  Sample noSensors{};
  s.receive(noSensors, 35001);
  assert(s.poll(35001) == Phase::Live && !s.hasSensors() && !s.usable(0));
  s.receive(noSensors, 45000);
  assert(s.poll(45000) == Phase::Live);
  assert(s.poll(51000) == Phase::Lost);

  Sample partial{0x0a, 9, {999, 0, 888, 777, 666, 555}};
  s.receive(partial, UINT32_MAX - 100);
  assert(s.poll(50) == Phase::Live);
  assert(!s.usable(0) && s.usable(1) && s.value(1) == 0);
  assert(!s.usable(2) && s.value(3) == 777 && !s.usable(6));
  assert(s.poll(5900) == Phase::Lost);
  assert(s.poll(14900) == Phase::Asleep);
  puts("Waiting, live, unavailable, timeout, standby, wake, zero and rollover passed");
}
