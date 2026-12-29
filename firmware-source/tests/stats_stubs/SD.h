#pragma once
#include <cstdint>
#include <cstring>
#include <map>
#include <set>
#include <string>
#include <algorithm>
#include <vector>
#define FILE_READ "r"
#define FILE_WRITE "w"
#define FILE_APPEND "a"
inline size_t fakeSdWrites=0,fakeSdFlushes=0;
struct File {
  std::string* data=nullptr;
  bool dir=false,fail=false;
  size_t pos=0;
  std::string filename{};
  std::vector<std::pair<std::string,std::string*>> children{};
  size_t next=0;
  const char* name() const{return filename.c_str();}
  bool seek(size_t n){if(!data||n>data->size())return false;pos=n;return true;}
  int read(){return data&&pos<data->size()?uint8_t((*data)[pos++]):-1;}
  File openNextFile(){
    if(next>=children.size())return {};
    auto entry=children[next++];File f;f.data=entry.second;f.filename=entry.first;return f;
  }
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
    ++fakeSdWrites;
    if(fail)len/=2;
    data->append(reinterpret_cast<const char*>(src),len);return len;
  }
  void close(){}
  void flush(){++fakeSdFlushes;}
};
struct FakeSD {
  std::set<std::string> dirs;
  std::map<std::string,std::string> files;
  bool fail=false;
  bool exists(const char* p){return dirs.count(p)||files.count(p);}
  bool mkdir(const char* p){dirs.insert(p);return true;}
  bool remove(const char* p){return files.erase(p)>0;}
  File open(const char* p,const char* mode){
    if(dirs.count(p)){
      File d;d.dir=true;d.filename=p;
      std::string prefix=std::string(p)+"/";
      for(auto& entry:files)if(entry.first.find(prefix)==0&&entry.first.find('/',prefix.size())==std::string::npos)d.children.push_back({entry.first,&entry.second});
      return d;
    }
    if(!strcmp(mode,FILE_READ)){
      auto i=files.find(p);return i==files.end()?File{}:File{&i->second,false,false,0};
    }
    auto& out=files[p];if(!strcmp(mode,FILE_WRITE))out.clear();
    return {&out,false,fail,out.size()};
  }
};
inline FakeSD SD;
