#pragma once
#include "telemetry_protocol.h"
#include <string.h>

namespace pad_telemetry {
// Same HID report ID, length and capability prefix; E4 is an optional
// typed extension negotiated by the host via the N/1 capability bytes.
constexpr uint8_t IDENTITY_TYPE = 0xe4, IDENTITY_VERSION = 1;
constexpr uint8_t IDENTITY_CAP = 'N';
constexpr size_t IDENTITY_NAME_MAX = 80, IDENTITY_NAME_CHUNK = 10;
constexpr uint32_t IDENTITY_LEASE_MS = 125000;
enum Vendor : uint8_t { Unknown=0, Intel=1, Amd=2, Nvidia=3 };
constexpr uint32_t color(Vendor v) {
  return v==Intel ? 0x409CFF : v==Amd ? 0xF06464 :
         v==Nvidia ? 0x76CF45 : 0x8797AA;
}
constexpr bool validVendor(uint8_t target, uint8_t v) {
  return target < 2 && v <= Nvidia && !(target==0 && v==Nvidia);
}
struct Identity {
  Vendor vendor=Unknown;
  char name[IDENTITY_NAME_MAX+1]={};
  bool operator==(const Identity& other) const {
    return vendor==other.vendor && strcmp(name,other.name)==0;
  }
};

// Each slot has its own bounded assembly state; a complete name is published
// atomically, and cannot displace a numeric sample or the other identity.
class IdentityAssembler {
  struct Partial {
    Identity value{};
    uint8_t total=0, next=0;
    uint32_t started=0;
    bool active=false;
  } parts_[2];
public:
  bool push(const uint8_t* p,size_t len,uint32_t now,uint8_t& target,Identity& out) {
    if(!p || len!=LENGTH || p[0]!=IDENTITY_TYPE || p[1]!=IDENTITY_VERSION || !validVendor(p[2],p[3])) return false;
    const uint8_t slot=p[2], offset=p[4], total=p[5];
    if(total>IDENTITY_NAME_MAX || offset>total || (offset && offset>=total) || offset%IDENTITY_NAME_CHUNK) return false;
    const size_t remaining=size_t(total-offset);
    const size_t count=remaining<IDENTITY_NAME_CHUNK ? remaining : IDENTITY_NAME_CHUNK;
    for(size_t i=0;i<IDENTITY_NAME_CHUNK;++i) {
      if(i<count ? (p[6+i]<32 || p[6+i]>126) : (p[6+i]!=0)) return false;
    }
    auto& part=parts_[slot];
    if(offset==0) {
      part=Partial{};
      part.active=true; part.started=now; part.total=total; part.value.vendor=Vendor(p[3]);
    }
    if(!part.active || uint32_t(now-part.started)>=2000 || part.next!=offset || part.total!=total || part.value.vendor!=p[3]) {
      part.active=false; return false;
    }
    memcpy(part.value.name+offset,p+6,count);
    part.next=offset+count;
    if(part.next!=total) return false;
    part.value.name[total]=0; part.active=false;
    target=slot; out=part.value;
    return true;
  }
};

class Identities {
  struct Entry { Identity value{}; uint32_t received=0; bool seen=false; } entries_[2];
public:
  bool receive(unsigned slot,const Identity& value,uint32_t received) {
    if(slot>=2) return false;
    auto& e=entries_[slot];
    const bool changed=!e.seen || !(e.value==value);
    e.value=value; e.received=received; e.seen=true; return changed;
  }
  bool expire(uint32_t now) {
    bool changed=false;
    for(auto& e:entries_) if(e.seen && uint32_t(now-e.received)>=IDENTITY_LEASE_MS) {
      e=Entry{}; changed=true;
    }
    return changed;
  }
  const Identity& get(unsigned slot) const {return entries_[slot<2?slot:0].value;}
};
}
