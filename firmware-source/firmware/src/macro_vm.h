#pragma once
#include <stdint.h>
#include <stddef.h>
#include <string.h>
#include <limits.h>

// EMAC v1–v4: 16-byte header, 8-byte instructions, little endian.
// v2 adds structured control flow, 16 signed integer slots and numeric prompts.
namespace macro_vm {
constexpr size_t MAX_BYTES=16384, HEADER=16, STEP=8;
constexpr unsigned VARS=16, MAX_DEPTH=4;
enum Op : uint8_t { Down=1, Up, MouseDown, MouseUp, Move, Delay, Repeat, EndRepeat,
  Set, Add, Sub, Mul, Div, Random, If, Else, EndIf, Until, EndUntil, Break, Prompt, PromptText, PromptDefault };
inline uint32_t u32(const uint8_t *p) { return uint32_t(p[0]) | uint32_t(p[1])<<8 | uint32_t(p[2])<<16 | uint32_t(p[3])<<24; }
inline uint32_t crc32(const uint8_t *p,size_t n) {
  uint32_t c=~uint32_t(0); while(n--) { c^=*p++; for(int j=0;j<8;j++) c=(c>>1)^((c&1)?0xedb88320u:0u); } return ~c;
}
inline bool key(uint8_t k) { return (k>=4 && k<=0x73) || (k>=0xe0 && k<=0xe7); }
inline bool operand(uint8_t c,uint32_t v) { return c<=VARS && (!c || !v); }
inline bool valid(const uint8_t *p,size_t n) {
  if(!p || n<HEADER+STEP || n>MAX_BYTES || memcmp(p,"EMAC",4) || (p[4]<1 || p[4]>4) || p[5]>(p[4]>=3?2:p[4]==2?1:0) || p[6] || p[7] || u32(p+8)!=n || (n-HEADER)%STEP || crc32(p+HEADER,n-HEADER)!=u32(p+12)) return false;
  uint8_t stack[MAX_DEPTH]{}; unsigned depth=0;
  for(size_t i=HEADER;i<n;i+=STEP) {
    const auto s=p+i; uint32_t v=u32(s+4); bool zero=!s[1]&&!s[2]&&!s[3]&&!v;
    if(p[4]==1 && (s[0]>EndRepeat || ((s[0]==Delay || s[0]==Repeat) && s[3]))) return false;
    switch(s[0]) {
      case Down: case Up: if(!key(s[1])||s[2]||s[3]||v) return false; break;
      case MouseDown: case MouseUp: if((s[1]!=1&&s[1]!=2&&s[1]!=4)||s[2]||s[3]||v) return false; break;
      case Move: if(v||s[1]==128||s[2]==128||s[3]==128) return false; break;
      case Delay: if(s[1]||s[2]||!operand(s[3],v)||(!s[3]&&v>600000)) return false; break;
      case Repeat: if(s[1]||s[2]||!operand(s[3],v)||(!s[3]&&(!v||v>10000))||depth==MAX_DEPTH) return false; stack[depth++]=Repeat; break;
      case EndRepeat: if(!zero||!depth||stack[depth-1]!=Repeat) return false; --depth; break;
      case Set: case Add: case Sub: case Mul: case Div: case Random:
        if(s[1]>=VARS||s[2]||!operand(s[3],v)) return false;
        break;
      case If: case Until:
        if(s[1]>=VARS||s[2]>5||!operand(s[3],v)||depth==MAX_DEPTH) return false;
        stack[depth++]=s[0]; break;
      case Else: if(!zero||!depth||stack[depth-1]!=If) return false; stack[depth-1]=Else; break;
      case EndIf: if(!zero||!depth||(stack[depth-1]!=If&&stack[depth-1]!=Else)) return false; --depth; break;
      case EndUntil: if(!zero||!depth||stack[depth-1]!=Until) return false; --depth; break;
      case Break: { bool found=false; for(unsigned j=0;j<depth;++j) if(stack[j]==Repeat||stack[j]==Until) found=true; if(!zero||!found) return false; break; }
      case Prompt: case PromptDefault: {
        if(s[0]==PromptDefault && p[4]<4)return false;
        if(s[1]>=VARS || p[5]==2 || (p[4]<3 && (s[2]||s[3])) || s[2]>4 || s[3]>16 || (s[2] && s[2]<2 && v>1) || (s[2]>=2 && (v<1||v>s[2])) || (!s[2]&&v>10000)) return false;
        if(s[3]) {
          if(i+STEP*(1+s[3])>n) return false;
          unsigned separators=0; bool end=false; unsigned segment=0;
          for(unsigned k=1;k<=s[3];++k) {
            const auto *t=s+k*STEP; if(t[0]!=PromptText)return false;
            for(unsigned j=1;j<STEP;++j) {
              uint8_t ch=t[j]; if(!ch){if(!end && !segment)return false;end=true;continue;}
              if(end||ch<32||ch>126)return false;
              if(ch=='|'){if(!segment)return false;++separators;segment=0;}else if(++segment>36)return false;
            }
          }
          if(!end || separators!=(s[2]>=2?s[2]:0))return false;
          i+=STEP*s[3];
        } else if(s[2]>=2)return false;
        break;
      }
      default: return false;
    }
  }
  return depth==0;
}
inline bool hasDefaultPrompt(const uint8_t *p,size_t n) {
  if(!valid(p,n))return false;
  for(size_t i=HEADER;i<n;i+=STEP) if(p[i]==PromptDefault)return true;
  return false;
}
struct Sink {
  virtual bool keyEvent(uint8_t k,bool down)=0;
  virtual void mouseEvent(uint8_t b,bool down)=0;
  virtual void move(int8_t x,int8_t y,int8_t wheel)=0;
  virtual void releaseAll()=0;
  virtual ~Sink()=default;
};
class Engine {
  const uint8_t *data=nullptr; size_t len=0,pc=0;
  uint32_t due=0,started=0,steps=0,rng=1;
  struct Loop { size_t begin,end; uint32_t remaining; } loops[MAX_DEPTH]{};
  unsigned depth=0; int32_t vars[VARS]{}; int promptSlot=-1; uint32_t promptDefault=0; uint8_t promptMode=0; char promptText[113]{};
  const char *fault=nullptr; bool overridePrompts=false;
  int32_t value(const uint8_t *s) const { return s[3]?vars[s[3]-1]:int32_t(u32(s+4)); }
  bool condition(const uint8_t *s) const {
    int32_t a=vars[s[1]],b=value(s);
    switch(s[2]) {case 0:return a==b;case 1:return a!=b;case 2:return a<b;case 3:return a<=b;case 4:return a>b;default:return a>=b;}
  }
  // Input has already passed structural validation. Find the next matching boundary.
  size_t boundary(size_t from,bool allowElse=false) const {
    unsigned nested=0;
    for(size_t i=from;i<len;i+=STEP) {
      uint8_t op=data[i];
      if(op==Repeat||op==If||op==Until) ++nested;
      else if(op==EndRepeat||op==EndIf||op==EndUntil) { if(!nested)return i; --nested; }
      else if(op==Else && !nested && allowElse) return i;
    }
    return len;
  }
  void fail(Sink &s,const char *why) { fault=why; stop(s); }
public:
  bool running() const { return data!=nullptr; }
  bool waiting() const { return running()&&promptSlot>=0; }
  uint32_t defaultNumber() const { return promptDefault; }
  uint8_t choiceMode() const { return promptMode; }
  const char *promptTitle() const { return promptText; }
  const char *promptChoice(unsigned i) const { const char *p=promptText; while(i--){p+=strlen(p)+1;}return p; }
  bool holdMode() const { return running() && data[5]==2; }
  const char *error() const { return fault; }
  bool answer(uint32_t n,uint32_t now) { if(!waiting()||(!promptMode && n>10000)||(promptMode==1 && n>1)||(promptMode>=2 && (n<1||n>promptMode)))return false; vars[promptSlot]=int32_t(n);promptSlot=-1;due=now+40;return true; }
  bool start(const uint8_t *p,size_t n,uint32_t now,bool askDefaults=false) {
    if(running()||!valid(p,n))return false;
    overridePrompts=askDefaults;data=p;len=n;pc=HEADER;depth=0;steps=0;started=now;due=now+40;promptSlot=-1;fault=nullptr;memset(vars,0,sizeof vars);rng=now|1;return true;
  }
  void stop(Sink &s) { if(running()){data=nullptr;promptSlot=-1;s.releaseAll();} }
  void tick(uint32_t now,Sink &s) {
    if(!running())return;
    if(now-started>=3600000u||steps>=1000000u){fail(s,"Macro limit reached");return;}
    if(waiting()||int32_t(now-due)<0)return;
    if(pc>=len) { if(data[5]) { pc=HEADER; depth=0;s.releaseAll();due=now+40; } else stop(s);return; }
    const auto p=data+pc;pc+=STEP;++steps;due=now+8;
    int32_t v=(p[0]==Delay||p[0]==Repeat||(p[0]>=Set&&p[0]<=Random))?value(p):0;
    switch(p[0]) {
      case Down: case Up: if(!s.keyEvent(p[1],p[0]==Down))fail(s,"Keyboard not ready");break;
      case MouseDown: case MouseUp:s.mouseEvent(p[1],p[0]==MouseDown);break;
      case Move:s.move(int8_t(p[1]),int8_t(p[2]),int8_t(p[3]));break;
      case Delay:if(v<0||v>600000)fail(s,"Delay out of range");else due=now+uint32_t(v);break;
      case Repeat: { if(v<0||v>10000){fail(s,"Repeat out of range");break;}size_t end=boundary(pc);if(!v)pc=end+STEP;else loops[depth++]={pc,end,uint32_t(v)};break; }
      case EndRepeat:if(--loops[depth-1].remaining)pc=loops[depth-1].begin;else --depth;break;
      case Set:vars[p[1]]=v;break;
      case Add: case Sub: case Mul: case Div: {
        int64_t a=vars[p[1]],b=v,r=0;
        if(p[0]==Add)r=a+b;else if(p[0]==Sub)r=a-b;else if(p[0]==Mul)r=a*b;else {if(!b){fail(s,"Division by zero");break;}r=a/b;}
        if(r<INT32_MIN||r>INT32_MAX)fail(s,"Integer overflow");else vars[p[1]]=int32_t(r);break;
      }
      case Random:if(v<0){fail(s,"Random maximum negative");break;}rng^=rng<<13;rng^=rng>>17;rng^=rng<<5;vars[p[1]]=int32_t(rng%(uint32_t(v)+1u));break;
      case If:if(!condition(p))pc=boundary(pc,true)+STEP;break;
      case Else:pc=boundary(pc)+STEP;break;
      case EndIf:break;
      case Until: {size_t end=boundary(pc);if(condition(p))pc=end+STEP;else loops[depth++]={pc-STEP,end,0};break;}
      case EndUntil:pc=loops[--depth].begin;break;
      case Break:pc=loops[--depth].end+STEP;break;
      case Prompt: case PromptDefault:{s.releaseAll();promptSlot=p[1];promptDefault=u32(p+4);promptMode=p[2];
        if(p[0]==PromptDefault && !overridePrompts){vars[promptSlot]=int32_t(promptDefault);promptSlot=-1;pc+=STEP*p[3];break;}
        memset(promptText,0,sizeof promptText); unsigned j=0;
        for(unsigned k=0;k<p[3];++k) {for(unsigned a=1;a<STEP;++a){char ch=char(data[pc+a]);promptText[j++]=ch=='|'?0:ch;}pc+=STEP;}
        break;}
      default:fail(s,"Invalid instruction");break;
    }
  }
};
}
