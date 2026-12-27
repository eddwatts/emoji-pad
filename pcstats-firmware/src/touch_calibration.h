#pragma once
// Four-corner affine calibration of raw resistive touch samples to display
// coordinates. Pure C++ so the coordinate maths can be tested on a PC.
#include <stdint.h>
#include <stddef.h>
#include <math.h>
#include <stdlib.h>

namespace pcstats {
struct RawTouchPoint { int32_t x, y; };
struct ScreenTouchPoint { int16_t x, y; };

// Store an integrity-checked blob in the ESP32's existing NVS partition.
struct TouchAffine {
  static constexpr uint32_t MAGIC = 0x54434131u; // TCA1
  uint32_t magic = MAGIC;
  float ax = 0, bx = 0, cx = 0;
  float ay = 0, by = 0, cy = 0;
  uint32_t checksum = 0;

  static uint32_t crc(const TouchAffine& value) {
    const uint8_t* p = reinterpret_cast<const uint8_t*>(&value);
    uint32_t hash = 2166136261u;
    for(size_t i=0; i<offsetof(TouchAffine, checksum); ++i)
      hash = (hash ^ p[i]) * 16777619u;
    return hash;
  }
  bool valid() const {
    return magic==MAGIC && checksum==crc(*this) &&
      isfinite(ax) && isfinite(bx) && isfinite(cx) &&
      isfinite(ay) && isfinite(by) && isfinite(cy);
  }
  ScreenTouchPoint map(RawTouchPoint p, int width, int height) const {
    const float x = (ax * p.x + bx * p.y) / 4096.0f + cx;
    const float y = (ay * p.x + by * p.y) / 4096.0f + cy;
    int32_t xi = static_cast<int32_t>(lroundf(x));
    int32_t yi = static_cast<int32_t>(lroundf(y));
    if(xi<0) xi=0;
    if(xi>=width) xi=width-1;
    if(yi<0) yi=0;
    if(yi>=height) yi=height-1;
    return {static_cast<int16_t>(xi),static_cast<int16_t>(yi)};
  }

  // Solve a two-dimensional affine fit using four touch samples. This handles
  // reversed axes, swapped axes, and a small amount of panel skew.
  static bool solve3(const double normal[3][3], const double rhs[3], double result[3]) {
    double a[3][4]{};
    for(int r=0;r<3;++r) {
      for(int c=0;c<3;++c) a[r][c]=normal[r][c];
      a[r][3]=rhs[r];
    }
    for(int col=0;col<3;++col) {
      int pivot=col;
      for(int r=col+1;r<3;++r)
        if(fabs(a[r][col])>fabs(a[pivot][col])) pivot=r;
      if(fabs(a[pivot][col])<1e-8) return false;
      if(pivot!=col) for(int c=col;c<4;++c) {
        const double tmp=a[pivot][c]; a[pivot][c]=a[col][c]; a[col][c]=tmp;
      }
      const double scale=a[col][col];
      for(int c=col;c<4;++c) a[col][c]/=scale;
      for(int r=0;r<3;++r) if(r!=col) {
        const double f=a[r][col];
        for(int c=col;c<4;++c) a[r][c]-=f*a[col][c];
      }
    }
    for(int r=0;r<3;++r) result[r]=a[r][3];
    return true;
  }
  static bool fit(const RawTouchPoint raw[4], const ScreenTouchPoint target[4],
                  TouchAffine& out) {
    double a[3][3]{}, bX[3]{}, bY[3]{};
    for(int i=0;i<4;++i) {
      if(raw[i].x<0 || raw[i].x>4095 || raw[i].y<0 || raw[i].y>4095) return false;
      const double v[3] = { raw[i].x/4096.0, raw[i].y/4096.0, 1.0 };
      for(int r=0;r<3;++r) {
        bX[r]+=v[r]*target[i].x;
        bY[r]+=v[r]*target[i].y;
        for(int c=0;c<3;++c) a[r][c]+=v[r]*v[c];
      }
    }
    double x[3]{}, y[3]{};
    if(!solve3(a,bX,x) || !solve3(a,bY,y)) return false;
    TouchAffine candidate{};
    candidate.ax=float(x[0]); candidate.bx=float(x[1]); candidate.cx=float(x[2]);
    candidate.ay=float(y[0]); candidate.by=float(y[1]); candidate.cy=float(y[2]);
    candidate.checksum=crc(candidate);
    if(!candidate.valid()) return false;
    for(int i=0;i<4;++i) {
      const auto p=candidate.map(raw[i],480,272);
      if(abs(int(p.x)-int(target[i].x))>22 || abs(int(p.y)-int(target[i].y))>22)
        return false;
    }
    out=candidate;
    return true;
  }
};
static_assert(sizeof(TouchAffine)==32,"Persisted touch calibration format changed");
} // namespace pcstats
