#include "extra_telemetry.h"
#include <cassert>
#include <cstring>
#include <cstdio>
int main(){using namespace pcstats_ext;
 HostnameAssembler a;Hostname out{};
 uint8_t p[16]={HOST,VERSION,0,13,'G','A','M','I','N','G','-','D','E','S','K','T'};
 assert(!a.push(p,16,out));p[2]=12;p[4]='O';
 assert(a.push(p,16,out));assert(strcmp(out.text,"GAMING-DESKTO")==0);
 uint8_t t[16]={CLOCK,VERSION};uint64_t millis=1760000000123ULL;
 for(int i=0;i<8;++i)t[2+i]=uint8_t(millis>>(i*8));
 ClockSample clock{};assert(readClock(t,16,clock)&&clock.epochMs==millis);
 uint8_t c[16]={CABLES,VERSION,3,19,0x72,0x01,0x90,0x01};
 CableSample cables{};assert(readCables(c,16,cables));
 assert(cables.valid==3&&cables.values[0]==370&&cables.values[1]==400);
 c[8]=2;assert(!readCables(c,16,cables)); // invalid active/fault overlap
 c[2]=1;assert(readCables(c,16,cables)&&cables.faults==2);
 c[4]=0xff;c[5]=0x7f;assert(!readCables(c,16,cables));
 puts("Optional host, clock and cable metadata passed");
}
