#pragma once
#include <cstdint>
#include <cstring>
#include <map>
#include <set>
#include <string>
#include <algorithm>
#define FILE_READ "r"
#define FILE_WRITE "w"
#define FILE_APPEND "a"
struct File {
  std::string* data=nullptr;
  bool dir=false,fail=false;
  size_t pos=0;
  explicit operator bool()const{return data||dir;}
  bool isDirectory()const{return dir;}
  size_t size()const{return data?data->size():0;}
  size_t read(uint8_t* dst,size_t len){
    if(!data)return 0;
    len=std::min(len,data->size()-pos);
    memcpy(dst,data->data()+pos,len);pos+=len;return len;
  }
  size_t write(const uint8_t* src,size_t len){
    if(!data)return 0;
    if(fail)len/=2;
    data->append(reinterpret_cast<const char*>(src),len);return len;
  }
  void close(){}
  void flush(){}
};
struct FakeSD {
  std::set<std::string> dirs;
  std::map<std::string,std::string> files;
  bool fail=false;
  bool exists(const char* p){return dirs.count(p)||files.count(p);}
  bool mkdir(const char* p){dirs.insert(p);return true;}
  bool remove(const char* p){return files.erase(p)>0;}
  File open(const char* p,const char* mode){
    if(dirs.count(p))return {nullptr,true,false,0};
    if(!strcmp(mode,FILE_READ)){
      auto i=files.find(p);return i==files.end()?File{}:File{&i->second,false,false,0};
    }
    auto& out=files[p];if(!strcmp(mode,FILE_WRITE))out.clear();
    return {&out,false,fail,out.size()};
  }
};
inline FakeSD SD;
