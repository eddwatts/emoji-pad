#include <cassert>
#include <cstdint>
#include "../firmware-source/firmware/src/host_standby.h"
int main(){
    HostStandby h;
    // Fresh pad with usable USB but no tray yet: stays awake for first pairing.
    assert(!h.poll(100,true,false,false));
    assert(!h.poll(50000,true,false,false));
    h.heartbeat(50000);
    assert(!h.poll(50000,true,true,false));
    assert(!h.poll(52999,true,true,false));
    // VBUS and USB still available, but heartbeat has disappeared.
    assert(!h.poll(67998,true,false,false));
    assert(h.poll(67999,true,false,false)&&h.asleep());
    assert(!h.poll(80000,true,false,false));
    h.heartbeat(81000);
    assert(h.poll(81000,true,true,false)&&!h.asleep());
    // USB suspend, power only, touch wake is managed separately by the UI.
    assert(!h.poll(95999,false,false,false));
    assert(h.poll(96000,false,false,false)&&h.asleep());
    // Maintenance resets timeout.
    assert(h.poll(97000,false,false,true)&&!h.asleep());
    assert(!h.poll(111999,false,false,false));
    assert(h.poll(112000,false,false,false)&&h.asleep());
    h.configure(false);
    assert(h.poll(112001,false,false,false)&&!h.asleep());
    assert(!h.poll(200000,false,false,false));
    // Cold boot on power-only supply, followed by usable bus.
    HostStandby cold;
    cold.poll(1,false,false,false);
    assert(cold.poll(15001,false,false,false)&&cold.asleep());
    assert(cold.poll(15002,true,false,false)&&!cold.asleep());
    // uint32_t millis rollover.
    HostStandby wrap;
    wrap.poll(UINT32_MAX-1000,false,false,false);
    assert(!wrap.poll(13998,false,false,false));
    assert(wrap.poll(13999,false,false,false)&&wrap.asleep());
}
