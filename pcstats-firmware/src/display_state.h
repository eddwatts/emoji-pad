#pragma once
#include "telemetry_protocol.h"

namespace pcstats {
// Independent of USB mount state: VBUS can remain on after the PC shuts down.
// Any well-formed telemetry packet proves the service is alive, even if every
// sensor is unavailable. Only fresh valid measurements may appear on screen.
enum class Phase { Waiting, Live, Lost, Asleep };
constexpr uint32_t STANDBY_MS = 15000;

class DisplayState {
  uint32_t last_ = 0;
  bool received_ = false;
  Phase phase_ = Phase::Waiting;
  pad_telemetry::Sample sample_{};

public:
  explicit DisplayState(uint32_t boot) : last_(boot) {}

  void receive(const pad_telemetry::Sample& sample, uint32_t received) {
    sample_ = sample;
    last_ = received;
    received_ = true;
    phase_ = Phase::Live;
  }

  Phase poll(uint32_t now) {
    // Latch standby until another actual packet arrives, including across
    // millis() rollover after a very long period without the host.
    if (phase_ == Phase::Asleep) return phase_;
    const auto elapsed = uint32_t(now - last_);
    if (elapsed >= STANDBY_MS) phase_ = Phase::Asleep;
    else if (received_ && elapsed >= pad_telemetry::TIMEOUT_MS) phase_ = Phase::Lost;
    return phase_;
  }

  bool usable(unsigned i) const {
    return i < 6 && phase_ == Phase::Live && (sample_.valid & (1u << i));
  }
  uint16_t value(unsigned i) const { return usable(i) ? sample_.values[i] : 0; }
  bool hasSensors() const { return phase_ == Phase::Live && sample_.valid != 0; }
};

}
