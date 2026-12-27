#pragma once
#include <stdint.h>
namespace pcstats_units {
enum class TemperatureUnit : uint8_t { Celsius=0, Fahrenheit=1 };
constexpr bool isTemperature(unsigned channel) {
  return channel==0 || channel==2 || channel==6 || channel==7;
}
// Source measurements and CSVs are always tenths of a degree Celsius.
// Round to the nearest tenth Fahrenheit, using unsigned math up to 200 C.
constexpr uint16_t displayTenths(uint16_t tenthsC, TemperatureUnit unit) {
  return unit==TemperatureUnit::Celsius ? tenthsC
       : uint16_t(320u + ((uint32_t(tenthsC)*9u+2u)/5u));
}
constexpr char symbol(TemperatureUnit unit) {
  return unit==TemperatureUnit::Celsius ? 'C' : 'F';
}
} // namespace pcstats_units
