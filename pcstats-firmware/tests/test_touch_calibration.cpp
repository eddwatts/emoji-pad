#include "touch_calibration.h"
#include <assert.h>
#include <stdio.h>

using namespace pcstats;
static constexpr ScreenTouchPoint target[4] = {
  {45,45},{435,45},{435,227},{45,227}
};

static void check(RawTouchPoint const (&raw)[4], RawTouchPoint middle) {
  TouchAffine fit{};
  assert(TouchAffine::fit(raw,target,fit));
  assert(fit.valid());
  for(unsigned i=0;i<4;++i) {
    const auto point=fit.map(raw[i],480,272);
    assert(abs(point.x-target[i].x)<=1);
    assert(abs(point.y-target[i].y)<=1);
  }
  const auto center=fit.map(middle,480,272);
  assert(abs(center.x-240)<=2);
  assert(abs(center.y-136)<=2);
  fit.cx=123; // Check persisted blob detects corrupted coefficients.
  assert(!fit.valid());
}
int main() {
  RawTouchPoint normal[4]{};
  RawTouchPoint inverted[4]{};
  RawTouchPoint swapped[4]{};
  for(int i=0;i<4;++i) {
    normal[i]={200+target[i].x*7,230+target[i].y*13};
    inverted[i]={3900-target[i].x*7,3800-target[i].y*13};
    swapped[i]={200+target[i].y*12,100+target[i].x*8};
  }
  check(normal,{200+240*7,230+136*13});
  check(inverted,{3900-240*7,3800-136*13});
  check(swapped,{200+136*12,100+240*8});
  RawTouchPoint degenerate[4] = {{2000,2000},{2000,2000},{2000,2000},{2000,2000}};
  TouchAffine rejected{};
  assert(!TouchAffine::fit(degenerate,target,rejected));
  puts("touch affine calibration OK (normal, mirrored, swapped, corrupt, invalid)");
}
