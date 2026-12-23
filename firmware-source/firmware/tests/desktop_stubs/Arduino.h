#pragma once
#include <cstdint>
#include <cstddef>
#include <cstdlib>
#include <cstring>
extern uint32_t simulatedMillis;
inline uint32_t millis() { return simulatedMillis; }
