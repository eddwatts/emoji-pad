#pragma once
#include <stdint.h>
#include <stdlib.h>

// Raw 12-bit samples at the four visible inset targets: TL, TR, BR, BL.
// Fit a signed two-axis transform; discover swapped and reversed axes rather
// than assume a panel's ADC orientation. Reject inconsistent corner taps.
namespace resistive_calibration {
constexpr int width=480, height=272, margin=24;
constexpr int tx[4]={margin,width-1-margin,width-1-margin,margin};
constexpr int ty[4]={margin,margin,height-1-margin,height-1-margin};
struct Raw { uint16_t x,y; };
struct Fit { bool swap=false; int32_t left=0,right=0,top=0,bottom=0; };
inline int32_t axis(const Raw &p,bool y){return y?p.y:p.x;}
inline int32_t project(int32_t input,int32_t start,int32_t end,int32_t extent){
  return margin+(input-start)*(extent-1-2*margin)/(end-start);
}
inline int32_t clamp(int32_t p,int32_t max){return p<0?0:p>max?max:p;}
inline bool fit(const Raw (&p)[4],Fit &out){
  for(const auto &v:p) if(v.x>4095||v.y>4095) return false;
  Fit f;
  const int32_t horizontalX=(int32_t(p[1].x)+p[2].x-p[0].x-p[3].x)/2;
  const int32_t horizontalY=(int32_t(p[1].y)+p[2].y-p[0].y-p[3].y)/2;
  f.swap=abs(horizontalY)>abs(horizontalX);
  f.left=(axis(p[0],f.swap)+axis(p[3],f.swap))/2;
  f.right=(axis(p[1],f.swap)+axis(p[2],f.swap))/2;
  f.top=(axis(p[0],!f.swap)+axis(p[1],!f.swap))/2;
  f.bottom=(axis(p[2],!f.swap)+axis(p[3],!f.swap))/2;
  if(abs(f.right-f.left)<1000||abs(f.bottom-f.top)<1000) return false;
  for(int i=0;i<4;++i){
    if(abs(project(axis(p[i],f.swap),f.left,f.right,width)-tx[i])>25||
       abs(project(axis(p[i],!f.swap),f.top,f.bottom,height)-ty[i])>25) return false;
  }
  out=f;return true;
}
inline Raw map(const Fit &f,Raw p){
  return {uint16_t(clamp(project(axis(p,f.swap),f.left,f.right,width),width-1)),
          uint16_t(clamp(project(axis(p,!f.swap),f.top,f.bottom,height),height-1))};
}
inline uint16_t median5(uint16_t (&v)[5]){
  for(int i=1;i<5;++i){uint16_t key=v[i];int j=i;while(j>0&&v[j-1]>key){v[j]=v[j-1];--j;}v[j]=key;}
  return v[2];
}
}
