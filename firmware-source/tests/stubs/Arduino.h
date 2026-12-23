#pragma once
#include <cstdint>
#include <cstddef>
#include <algorithm>
#include <deque>
#include <vector>
#include <cstdlib>
using std::min;
uint32_t millis();
struct FakeSerial {
 template<class... Args> void printf(const char*, Args...) {}
 std::deque<uint8_t> in;
 std::vector<uint8_t> out;
 size_t setRxBufferSize(size_t n) { return n; }
 int available() { return (int)in.size(); }
 size_t read(uint8_t *p,size_t n) { n=min(n,in.size()); for(size_t i=0;i<n;i++){p[i]=in.front();in.pop_front();} return n; }
 size_t write(const uint8_t *p,size_t n){out.insert(out.end(),p,p+n);return n;}
};
extern FakeSerial Serial;
struct FakeEsp { uint32_t getFreePsram() {return 6*1024*1024;} };
extern FakeEsp ESP;
