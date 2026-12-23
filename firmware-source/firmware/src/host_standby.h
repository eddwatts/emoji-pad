#pragma once
#include <stdint.h>

// Monotonic, rollover-safe backlight policy; no USB or display dependencies.
// A pad attached to a working USB host before its first tray heartbeat remains
// usable while pairing. Once linked, physical USB alone does not prove the
// host application is alive (some motherboards keep VBUS on after shutdown).
class HostStandby {
  bool started_=false, seen_=false, asleep_=false, enabled_=true;
  uint32_t last_=0;
public:
  static constexpr uint32_t timeoutMs=15000;
  bool asleep() const {return asleep_;}
  bool enabled() const {return enabled_;}
  void configure(bool enabled){enabled_=enabled;}
  void heartbeat(uint32_t now){seen_=true;last_=now;}
  bool poll(uint32_t now,bool usb,bool heartbeatOnline,bool maintenance) {
    if(!started_){started_=true;last_=now;}
    const bool usable=maintenance || (usb && (heartbeatOnline || !seen_));
    if(usable) last_=now;
    const bool next=enabled_ && !usable && uint32_t(now-last_)>=timeoutMs;
    bool changed=next!=asleep_;asleep_=next;return changed;
  }
};
