#pragma once
#include <map>
#include <vector>
#include <string>
#include <cstring>
#include <cstdint>
#include <cstddef>
class Preferences {
  std::map<std::string, std::vector<uint8_t>> data;
public:
  size_t getBytesLength(const char *key) { return data.count(key) ? data[key].size() : 0; }
  size_t getBytes(const char *key, void *dst, size_t size) { auto it=data.find(key); if(it==data.end()||it->second.size()!=size)return 0; memcpy(dst,it->second.data(),size); return size; }
  size_t putBytes(const char *key, const void *src, size_t size) { auto p=(const uint8_t *)src; data[key]=std::vector<uint8_t>(p,p+size); return size; }
  uint32_t getUInt(const char *key, uint32_t def=0) { uint32_t v; auto it=data.find(key); if(it==data.end()||it->second.size()!=4)return def; memcpy(&v,it->second.data(),4);return v; }
  size_t putUInt(const char *key, uint32_t v) { return putBytes(key,&v,4); }
  bool getBool(const char *,bool def=false) { return def; }
  bool isKey(const char *key) { return data.count(key)>0; }
  bool remove(const char *key) { return data.erase(key)>0; }
};
