#pragma once
#include <stdint.h>

namespace pcstats {
// Temperature charts retain the maximum reading in a screen bin; non-
// temperature charts deliberately retain the latest reading.
inline int32_t chartBin(int32_t prior, int32_t next, bool temperature, int32_t noPoint) {
  if(!temperature || prior==noPoint) return next;
  return next>prior ? next : prior;
}
}
