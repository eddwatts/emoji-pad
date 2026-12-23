#include <limits.h>
#ifndef NAME_MAX
#define NAME_MAX 255
#endif
#include "telemetry_identity.h"
#include <cassert>
#include <cstdio>
using namespace pad_telemetry;
int main(){
    IdentityAssembler assembler;
    Identity id{};
    uint8_t slot=99;
    // Same frame vector as the Rust codec, excluding Windows report ID.
    const uint8_t first[]={228,1,0,2,0,15,65,77,68,32,82,121,122,101,110,32};
    const uint8_t last[]={228,1,0,2,10,15,53,57,48,48,88,0,0,0,0,0};
    const uint8_t gpu[]={228,1,1,3,0,6,'N','V','I','D','I','A',0,0,0,0};
    assert(!assembler.push(last,16,100,slot,id));
    assert(!assembler.push(first,16,100,slot,id));
    assert(assembler.push(gpu,16,101,slot,id) && slot==1 && id.vendor==Nvidia && !strcmp(id.name,"NVIDIA"));
    assert(assembler.push(last,16,102,slot,id) && slot==0 && id.vendor==Amd && !strcmp(id.name,"AMD Ryzen 5900X"));
    assert(!assembler.push(last,16,103,slot,id));
    assert(!assembler.push(first,15,110,slot,id));
    assert(!assembler.push(first,16,120,slot,id));
    assert(!assembler.push(last,16,2120,slot,id));
    uint8_t bad[16];memcpy(bad,gpu,16);bad[15]=1;
    assert(!assembler.push(bad,16,130,slot,id));
    memcpy(bad,gpu,16);bad[6]=31;
    assert(!assembler.push(bad,16,130,slot,id));
    memcpy(bad,gpu,16);bad[2]=0;
    assert(!assembler.push(bad,16,130,slot,id));
    memcpy(bad,gpu,16);bad[5]=81;
    assert(!assembler.push(bad,16,130,slot,id));
    memcpy(bad,gpu,16);bad[2]=2;
    assert(!assembler.push(bad,16,130,slot,id));
    uint8_t empty[16]={228,1,1,0,0,0};
    assert(assembler.push(empty,16,140,slot,id) && slot==1 && id.vendor==Unknown && !id.name[0]);
    for(unsigned offset=0;offset<80;offset+=10){
        uint8_t chunk[16]={228,1,1,1,uint8_t(offset),80};
        memset(chunk+6,'X',10);
        assert(assembler.push(chunk,16,200+offset,slot,id)==(offset==70));
    }
    assert(slot==1 && id.vendor==Intel && strlen(id.name)==80);
    Identities names;
    assert(names.receive(1,id,UINT32_MAX-5));
    assert(!names.receive(1,id,10));
    assert(!names.expire(125009));assert(names.get(1).vendor==Intel);
    assert(names.expire(125010));assert(names.get(1).vendor==Unknown && !names.get(1).name[0]);
    assert(color(Intel)==0x409CFF && color(Amd)==0xF06464 && color(Nvidia)==0x76CF45);
    Sample sample{};assert(!decode(first,16,sample));
    puts("Identity framing, concurrent slots, limits, ordering, expiry, colours passed");
}
