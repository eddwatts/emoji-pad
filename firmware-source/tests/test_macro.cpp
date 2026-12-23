#include "macro_vm.h"
#include "deck_protocol.h"
#include <vector>
#include <array>
#include <cassert>
#include <cstdio>
using namespace macro_vm;
static void p32(uint8_t*p,uint32_t v){for(int i=0;i<4;++i)p[i]=v>>(8*i);}
static std::vector<uint8_t> make(std::initializer_list<std::array<uint8_t,8>> steps){
 std::vector<uint8_t> v(HEADER); memcpy(v.data(),"EMAC",4);v[4]=1;
 for(auto s:steps)v.insert(v.end(),s.begin(),s.end());
 p32(v.data()+8,v.size());p32(v.data()+12,crc32(v.data()+HEADER,v.size()-HEADER));return v;
}
struct Mock:Sink {
 std::vector<uint8_t> keys;
 int downs=0,ups=0,mouse=0,moves=0,releases=0;bool held=false,fail=false;
 bool keyEvent(uint8_t k,bool d) override { if(fail)return false; if(d){++downs;keys.push_back(k);}else ++ups;held=d;return true; }
 void mouseEvent(uint8_t,bool) override {++mouse;}
 void move(int8_t,int8_t,int8_t) override {++moves;}
 void releaseAll() override {++releases;held=false;}
};
int main(){
 auto v=make({{Repeat,0,0,0,3},{Down,4},{Delay,0,0,0,30},{Up,4},{MouseDown,1},{Move,10,255,1},{MouseUp,1},{EndRepeat}});
 assert(valid(v.data(),v.size()));Engine e;Mock s;assert(e.start(v.data(),v.size(),0));
 assert(!e.start(v.data(),v.size(),0));e.tick(39,s);assert(s.downs==0);
 for(uint32_t t=40;t<2000;t++)e.tick(t,s);
 assert(!e.running() && s.downs==3 && s.ups==3 && s.mouse==6 && s.moves==3 && s.releases==1 && !s.held);
 auto hold=make({{Down,4},{Delay,0,0,0,200},{Up,4}});assert(e.start(hold.data(),hold.size(),0));e.tick(40,s);assert(s.held);e.stop(s);assert(!s.held && s.releases==2);e.stop(s);assert(s.releases==2);
 assert(e.start(hold.data(),hold.size(),UINT32_MAX-20));e.tick(19,s);assert(s.held);e.stop(s);
 assert(e.start(hold.data(),hold.size(),0));s.fail=true;e.tick(40,s);assert(!e.running() && !s.held);s.fail=false;
 assert(e.start(hold.data(),hold.size(),0));e.tick(40,s);e.tick(3600000,s);assert(!e.running() && !s.held);
 auto bad=v;bad.back()^=1;assert(!valid(bad.data(),bad.size()));
 auto unbalanced=make({{EndRepeat}});assert(!valid(unbalanced.data(),unbalanced.size()));
 auto invalidKey=make({{Down,0}});assert(!valid(invalidKey.data(),invalidKey.size()));
 auto tooDeep=make({{Repeat,0,0,0,1},{Repeat,0,0,0,1},{Repeat,0,0,0,1},{Repeat,0,0,0,1},{Repeat,0,0,0,1},{EndRepeat},{EndRepeat},{EndRepeat},{EndRepeat},{EndRepeat}});assert(!valid(tooDeep.data(),tooDeep.size()));
 auto emptyRepeat=make({{Repeat,0,0,0,0},{EndRepeat}});assert(!valid(emptyRepeat.data(),emptyRepeat.size()));
 // SDP4 manifest references exact embedded macro offset; CRC and size must match.
 std::vector<uint8_t> page(88);memcpy(page.data(),"SDP4",4);page[4]=4;page[5]=1;p32(page.data()+8,deck_proto::pageImageId(3));memcpy(page.data()+16,"Macro",5);page[44]=3;
 page[48]=1;page[54]=100;page[56]=80;page[82]=deck_proto::LOCAL_MACRO;p32(page.data()+83,88);
 page.insert(page.end(),v.begin(),v.end());deck_proto::Manifest m{};
 assert(deck_proto::decode(page.data(),page.size(),m));assert(m.buttons[0].macroOffset==88);
 auto invalid=page;invalid[83]=89;assert(!deck_proto::decode(invalid.data(),invalid.size(),m));
 invalid=page;invalid.back()^=1;assert(!deck_proto::decode(invalid.data(),invalid.size(),m));
 invalid=page;invalid.push_back(0);assert(!deck_proto::decode(invalid.data(),invalid.size(),m));
 invalid=page;invalid[82]=0;assert(!deck_proto::decode(invalid.data(),invalid.size(),m));
 invalid=page;invalid[3]='3';invalid[4]=3;assert(!deck_proto::decode(invalid.data(),invalid.size(),m));
 // v2: prompt -> variable repeat -> nested if/else and arithmetic. All input stays local.
 auto advanced=make({{Prompt,0,0,0,3},{Set,1,0,0,0},{Repeat,0,0,1},
   {Add,1,0,0,1},{If,1,2,0,2},{Down,4},{Up,4},{Else},{Down,5},{Up,5},{EndIf},{EndRepeat}});
 advanced[4]=2; assert(valid(advanced.data(),advanced.size()));
 Engine b; Mock m2; assert(b.start(advanced.data(),advanced.size(),0)); b.tick(40,m2);
 assert(b.waiting() && b.defaultNumber()==3 && m2.releases==1); b.tick(1000,m2); assert(m2.downs==0);
 assert(!b.answer(10001,1000));assert(b.answer(3,1000));assert(!b.waiting());
 for(uint32_t t=1000;t<2500;++t)b.tick(t,m2);
 assert(!b.running() && m2.downs==3 && m2.ups==3 && m2.releases==2);
 // True/false branches, skip zero repeats, skip an already-satisfied until, break from nested if.
 auto flow=make({{Set,0,0,0,0},{Repeat,0,0,1},{Down,4},{EndRepeat},
   {Until,0,0,0,0},{Down,4},{EndUntil},
   {Until,0,5,0,9},{Add,0,0,0,1},{If,0,0,0,3},{Break},{EndIf},{Down,5},{Up,5},{EndUntil},
   {If,0,0,0,3},{Down,6},{Up,6},{Else},{Down,7},{Up,7},{EndIf}});
 flow[4]=2; assert(valid(flow.data(),flow.size())); Mock mf; assert(b.start(flow.data(),flow.size(),0));
 for(uint32_t t=0;t<2000;++t)b.tick(t,mf);
 assert(!b.running() && mf.downs==3 && mf.ups==3 && mf.keys==std::vector<uint8_t>({5,5,6}));
 // Arithmetic and signed operands: (10-20)*2/-4=5, plus another variable, random 0..0.
 auto math=make({{Set,0,0,0,10},{Sub,0,0,0,20},{Mul,0,0,0,2},{Div,0,0,0,252,255,255,255},
   {Set,1,0,1},{Add,1,0,1},{Random,2,0,0,0},{If,1,0,0,10},{If,2,0,0,0},{Down,8},{Up,8},{EndIf},{EndIf},
   {Set,3,0,0,20},{Delay,0,0,4}});
 math[4]=2; Mock mm; assert(b.start(math.data(),math.size(),0));for(uint32_t t=0;t<2000;++t)b.tick(t,mm);
 assert(!b.running() && !b.error() && mm.keys==std::vector<uint8_t>({8}));
 auto divzero=make({{Div,0}});divzero[4]=2; assert(b.start(divzero.data(),divzero.size(),0)); b.tick(40,mm);assert(!b.running() && b.error());
 auto overflow=make({{Set,0,0,0,255,255,255,127},{Add,0,0,0,1}});overflow[4]=2;assert(b.start(overflow.data(),overflow.size(),0));b.tick(40,mm);b.tick(48,mm);assert(!b.running()&&b.error());
 auto invalidCount=make({{Set,0,0,0,17,39,0,0},{Repeat,0,0,1},{Down,4},{EndRepeat}});invalidCount[4]=2;assert(b.start(invalidCount.data(),invalidCount.size(),0));b.tick(40,mm);b.tick(48,mm);assert(!b.running()&&b.error());
 auto toggle=make({{Down,4},{Up,4}});toggle[4]=2;toggle[5]=1;Mock mt;assert(b.start(toggle.data(),toggle.size(),0));for(uint32_t t=0;t<500;++t)b.tick(t,mt);assert(b.running()&&mt.downs>1);b.stop(mt);assert(!b.running()&&!mt.held);
 assert(b.start(advanced.data(),advanced.size(),0));b.tick(40,mt);b.stop(mt);assert(!b.waiting()&&!b.answer(1,100));
 assert(b.start(advanced.data(),advanced.size(),0));b.tick(40,mt);b.tick(3600000,mt);assert(!b.running()&&!b.waiting());
 auto v1Advanced=advanced;v1Advanced[4]=1;assert(!valid(v1Advanced.data(),v1Advanced.size()));
 for(auto malformed:{make({{Else}}),make({{If},{Else},{Else},{EndIf}}),make({{Until},{EndRepeat}}),make({{Break}}),make({{Set,16}}),make({{Set,0,0,17}}),make({{Prompt,0,0,0,17,39}})}) { malformed[4]=2; assert(!valid(malformed.data(),malformed.size())); }
 // v2 payload embedded in a normal SDP4 page remains valid.
 page.resize(88);page.insert(page.end(),advanced.begin(),advanced.end());assert(deck_proto::decode(page.data(),page.size(),m));
 // V3 prompt with title and two choices, followed by condition, plus hold cancellation.
 auto choice=make({{Prompt,0,2,2,1},{PromptText,'P','i','c','k','|','A','|'},{PromptText,'B',0},
   {If,0,0,0,2},{Down,5},{Up,5},{Else},{Down,4},{Up,4},{EndIf}});
 choice[4]=3; assert(valid(choice.data(),choice.size()));Mock mc;assert(b.start(choice.data(),choice.size(),0));b.tick(40,mc);
 assert(b.waiting()&&b.choiceMode()==2&&!strcmp(b.promptTitle(),"Pick")&&!strcmp(b.promptChoice(1),"A")&&!strcmp(b.promptChoice(2),"B"));
 assert(!b.answer(0,50)&&!b.answer(3,50)&&b.answer(2,50));for(uint32_t t=50;t<500;++t)b.tick(t,mc);assert(mc.keys==std::vector<uint8_t>({5}));
 auto yes=make({{Prompt,0,1,1,1},{PromptText,'O','K','?',0}});yes[4]=3;assert(b.start(yes.data(),yes.size(),0));b.tick(40,mc);assert(b.choiceMode()==1&&!b.answer(2,50)&&b.answer(0,50));b.stop(mc);
 auto v3hold=hold;v3hold[4]=3;v3hold[5]=2;assert(b.start(v3hold.data(),v3hold.size(),0));b.tick(40,mc);assert(b.holdMode()&&mc.held);b.stop(mc);assert(!mc.held);
 choice[5]=2;assert(!valid(choice.data(),choice.size()));choice[5]=0;choice[4]=2;assert(!valid(choice.data(),choice.size()));
 // v4: store default without a prompt; long press asks for this run only.
 auto defaults=make({{PromptDefault,0,0,0,3},{Repeat,0,0,1},{Down,4},{Up,4},{EndRepeat}});
 defaults[4]=4;assert(valid(defaults.data(),defaults.size()));assert(hasDefaultPrompt(defaults.data(),defaults.size()));
 Mock tap;assert(b.start(defaults.data(),defaults.size(),0));for(uint32_t t=0;t<1000;++t){b.tick(t,tap);assert(!b.waiting());}
 assert(!b.running()&&tap.downs==3);
 Mock longTap;assert(b.start(defaults.data(),defaults.size(),0,true));b.tick(40,longTap);assert(b.waiting()&&b.defaultNumber()==3);
 assert(b.answer(5,50));for(uint32_t t=50;t<1000;++t)b.tick(t,longTap);assert(!b.running()&&longTap.downs==5);
 Mock again;assert(b.start(defaults.data(),defaults.size(),0));for(uint32_t t=0;t<1000;++t)b.tick(t,again);assert(again.downs==3);
 auto mixed=make({{PromptDefault,0,2,2,2},{PromptText,'P','i','c','k','|','A','|'},{PromptText,'B',0},{Prompt,1,0,0,7},{If,0,0,0,2},{Down,6},{Up,6},{EndIf}});
 mixed[4]=4;assert(valid(mixed.data(),mixed.size()));
 Mock mix;assert(b.start(mixed.data(),mixed.size(),0));for(uint32_t t=0;t<100;++t)b.tick(t,mix);
 assert(b.waiting()&&b.defaultNumber()==7);assert(b.answer(7,100));for(uint32_t t=100;t<1000;++t)b.tick(t,mix);assert(mix.keys==std::vector<uint8_t>({6}));
 auto binary=yes;binary[4]=4;binary[HEADER]=PromptDefault;p32(binary.data()+12,crc32(binary.data()+HEADER,binary.size()-HEADER));
 assert(b.start(binary.data(),binary.size(),0,true));b.tick(40,mix);assert(b.waiting()&&b.choiceMode()==1);assert(b.answer(0,50));b.stop(mix);
 auto legacy=defaults;legacy[4]=3;assert(!valid(legacy.data(),legacy.size()));
 auto invalidHold=defaults;invalidHold[5]=2;assert(!valid(invalidHold.data(),invalidHold.size()));
 assert(!hasDefaultPrompt(advanced.data(),advanced.size()));
 page.resize(88);page.insert(page.end(),defaults.begin(),defaults.end());assert(deck_proto::decode(page.data(),page.size(),m));
 puts("EMAC v4 PASS: defaults, one-run override, mixed prompts, choice payload, legacy/hold rejection");
 puts("EMAC v3 PASS: prompt labels, choices, bounded answers, hold flag, prompt/hold incompatibility");
 puts("EMAC v2 PASS: numeric prompt, branching, nested break, variables, arithmetic, random, variable delay, repeat/toggle, overflow, limits, malformed structures, SDP4");
 puts("EMAC interpreter + SDP4 integration PASS: repeats, timing, cancellation, rollover, HID failure, runtime cap, CRC, offsets, legacy rejection");
}
