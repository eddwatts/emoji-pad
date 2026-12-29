#include "temperature_units.h"
#include "extra_telemetry.h"
#include <cassert>
#include <cstdio>
int main(){
 using namespace pcstats_units;
 static_assert(displayTenths(0,TemperatureUnit::Celsius)==0);
 static_assert(displayTenths(0,TemperatureUnit::Fahrenheit)==320);
 static_assert(displayTenths(1000,TemperatureUnit::Fahrenheit)==2120);
 static_assert(displayTenths(371,TemperatureUnit::Fahrenheit)==988); // 37.1 C -> 98.8 F
 static_assert(displayTenths(400,TemperatureUnit::Celsius)==400);
 static_assert(isTemperature(0)&&isTemperature(2)&&isTemperature(6)&&isTemperature(7));
 static_assert(!isTemperature(1)&&!isTemperature(3)&&!isTemperature(4)&&!isTemperature(5));
 assert(pcstats_ext::fresh(4999,0));
 assert(!pcstats_ext::fresh(5000,0));
 assert(!pcstats_ext::fresh(5001,0));
 assert(pcstats_ext::fresh(50,0xFFFFFFC0u)); // uint32 millis rollover
 puts("Display-only units and cable freshness passed");
}
