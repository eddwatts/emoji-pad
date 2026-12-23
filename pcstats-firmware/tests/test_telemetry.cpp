#include "telemetry_protocol.h"
#include <cassert>
#include <cstdio>
int main() {
 using namespace pad_telemetry;
 uint8_t p[LENGTH]={TYPE,VERSION,0x3f,42,0x1c,0x02,0xe6,0,0xe0,1,0x68,1,0xbc,1,0x7c,1};
 Sample s{}; assert(decode(p,sizeof(p),s));assert(s.valid==63 && s.sequence==42);
 assert(s.values[0]==540 && s.values[1]==230 && s.values[2]==480 && s.values[3]==360 && s.values[4]==444 && s.values[5]==380);
 assert(!decode(p,LENGTH-1,s));p[1]=2;assert(!decode(p,LENGTH,s));p[1]=VERSION;
 p[2]=0xff;assert(!decode(p,LENGTH,s));p[2]=63;p[7]=4;assert(!decode(p,LENGTH,s));p[7]=0;
 p[2]=1;p[7]=255;assert(decode(p,LENGTH,s) && s.valid==1);p[2]=0;assert(decode(p,LENGTH,s));
 assert(!fresh(0,0,false));assert(fresh(5999,0,true));assert(!fresh(6000,0,true));
 assert(fresh(50,UINT32_MAX-100,true));assert(!fresh(6000,UINT32_MAX-100,true));
 puts("Telemetry decode, invalid frames, missing sensors and rollover/timeout passed");
}
