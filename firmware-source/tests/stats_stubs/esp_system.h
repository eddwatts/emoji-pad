#pragma once
#include <stdint.h>
inline uint32_t esp_random(){static uint32_t v=100;return ++v;}
