#pragma once
#include <lvgl.h>
#include "telemetry_identity.h"
#include "temperature_units.h"

class StatusDashboard {
  lv_obj_t *root_=nullptr, *titles_[2]{}, *values_[6]{}, *arcs_[6]{},*cableText_[2]{},*cableButtons_[2]{};
  pad_telemetry::Identity shownNames_[2]{};
  bool first_=true, shownValid_[6]{};
  pcstats_units::TemperatureUnit unit_=pcstats_units::TemperatureUnit::Celsius;
  int rootWidth_=480, rowHeight_=123;
  uint8_t shownCableMask_=0, shownCableFaults_=0;
  bool shownCableGap_=false;
  uint16_t shownValues_[6]{};
  uint16_t previousCableValue_[2]{};
  bool previousCableValid_[2]{},previousCableFault_[2]{};
  uint32_t shownColors_[6]{};
  using TapCallback = void (*)(uint8_t);
  TapCallback onTap_=nullptr;
  struct TapTarget { StatusDashboard* owner; uint8_t sensor; };
  TapTarget tapTargets_[8]{};
  static void tapped(lv_event_t* e) {
    auto* target=static_cast<TapTarget*>(lv_event_get_user_data(e));
    if(target && target->owner->onTap_) target->owner->onTap_(target->sensor);
  }

  static void card(lv_obj_t* o,uint32_t color) {
    lv_obj_remove_style_all(o);
    lv_obj_set_scrollable(o,false);
    lv_obj_set_style_bg_opa(o,LV_OPA_COVER,0);
    lv_obj_set_style_bg_color(o,lv_color_hex(color),0);
  }
public:
  void setTapCallback(TapCallback cb) { onTap_=cb; }
  void setUnit(pcstats_units::TemperatureUnit next) {if(unit_!=next){unit_=next;first_=true;}}
  lv_obj_t* build(lv_obj_t* parent,int y,int width,int height) {
    root_=lv_obj_create(parent); card(root_,0x151923);
    lv_obj_set_pos(root_,0,y); lv_obj_set_size(root_,width,height);
    const int rowH=height/2, cellW=width/3, headerH=20, cellH=rowH-headerH-5;
    rootWidth_=width;rowHeight_=rowH;
    const int arcSize=cellH-20; // 71px on pad, ~79px on display
    const int positions[]={0,1,3,4,2,5};
    const char* captions[]={"CPU TEMP","CPU LOAD","GPU TEMP","GPU LOAD","RAM","VRAM"};
    for(int row=0;row<2;++row) {
      auto* name=lv_label_create(root_); titles_[row]=name;
      lv_obj_set_pos(name,7,row*rowH+2); lv_obj_set_width(name,row==0?width-14:width-204);
      lv_label_set_long_mode(name,LV_LABEL_LONG_DOT);
      lv_obj_set_style_text_font(name,&lv_font_montserrat_14,0);
      lv_obj_set_style_text_color(name,lv_color_hex(pad_telemetry::color(pad_telemetry::Unknown)),0);
      lv_label_set_text(name,row==0?"CPU":"GPU");
    }
    for(unsigned i=0;i<2;++i){
      auto* b=lv_button_create(root_); cableButtons_[i]=b;
      lv_obj_set_pos(b,width-198+int(i)*100,rowH+1);
      lv_obj_set_size(b,96,19);
      lv_obj_set_style_pad_all(b,1,0);
      lv_obj_set_style_bg_color(b,lv_color_hex(0x394355),0);
      lv_obj_set_style_radius(b,3,0);
      auto* t=lv_label_create(b); cableText_[i]=t;
      lv_obj_set_style_text_font(t,&lv_font_montserrat_14,0);
      lv_label_set_text(t,"");lv_obj_center(t);
      lv_obj_add_flag(b,LV_OBJ_FLAG_HIDDEN); // Optional readings never occupy space when absent.
      tapTargets_[6+i]={this,static_cast<uint8_t>(6+i)};
      lv_obj_add_event_cb(b,tapped,LV_EVENT_CLICKED,&tapTargets_[6+i]);
    }
    for(int i=0;i<6;++i) {
      const int p=positions[i];
      auto* c=lv_obj_create(root_); card(c,0x222A39);
      lv_obj_set_pos(c,(p%3)*cellW+3,(p/3)*rowH+headerH);
      lv_obj_set_size(c,cellW-6,cellH);
      lv_obj_set_style_radius(c,8,0);
      tapTargets_[i]={this,static_cast<uint8_t>(i)};
      lv_obj_set_clickable(c,true);
      lv_obj_add_event_cb(c,tapped,LV_EVENT_CLICKED,&tapTargets_[i]);
      auto* caption=lv_label_create(c);
      lv_label_set_text(caption,captions[i]);
      lv_obj_set_style_text_font(caption,&lv_font_montserrat_14,0);
      lv_obj_set_style_text_color(caption,lv_color_hex(0xC6D0DF),0);
      lv_obj_align(caption,LV_ALIGN_TOP_MID,0,2);
      auto* g=lv_arc_create(c); arcs_[i]=g;
      lv_obj_set_size(g,arcSize,arcSize); lv_obj_align(g,LV_ALIGN_BOTTOM_MID,0,-1);
      lv_arc_set_rotation(g,135); lv_arc_set_bg_angles(g,0,270);
      lv_arc_set_range(g,0,1000); lv_arc_set_value(g,0);
      lv_obj_remove_style(g,nullptr,LV_PART_KNOB); lv_obj_set_clickable(g,false);
      lv_obj_set_style_arc_width(g,7,LV_PART_MAIN); lv_obj_set_style_arc_width(g,7,LV_PART_INDICATOR);
      lv_obj_set_style_arc_color(g,lv_color_hex(0x394355),LV_PART_MAIN);
      lv_obj_set_style_arc_color(g,lv_color_hex(0x536070),LV_PART_INDICATOR);
      auto* v=lv_label_create(c); values_[i]=v; lv_label_set_text(v,"N/A");
      // Smaller type on the pad preserves the existing 40px navigation bar.
      lv_obj_set_style_text_font(v,&lv_font_montserrat_16,0);
      lv_obj_set_style_text_color(v,lv_color_hex(0xFFFFFF),0);
      lv_obj_align(v,LV_ALIGN_BOTTOM_MID,0,-(arcSize/2-10));
    }
    return root_;
  }

  bool render(const pad_telemetry::Sample& sample,const pad_telemetry::Identities& ids,bool live,
              uint8_t cableFaults=0,bool cableGapWarning=false) {
    using namespace pad_telemetry;
    bool dirty=first_;
    const Identity empty{};
    const Identity &cpu=live?ids.get(0):empty, &gpu=live?ids.get(1):empty;
    const Identity* names[]={&cpu,&gpu};
    for(unsigned row=0;row<2;++row) {
      const Identity& n=*names[row];
      if(first_ || !(shownNames_[row]==n)) {
        shownNames_[row]=n;
        const char* type=row==0?"CPU":"GPU";
        if(n.name[0])lv_label_set_text_fmt(titles_[row],"%s: %s",type,n.name);
        else lv_label_set_text(titles_[row],type);
        lv_obj_set_style_text_color(titles_[row],lv_color_hex(color(n.vendor)),0);
        dirty=true;
      }
    }
    for(unsigned i=0;i<6;++i) {
      const bool valid=live && (sample.valid&(1u<<i));
      const uint16_t v=valid?sample.values[i]:0;
      const bool temperature=i==0 || i==2;
      const auto vendor=(i==0 || i==1 || i==4)?cpu.vendor:gpu.vendor;
      const uint32_t tint=valid?color(vendor):0x536070;
      if(!first_ && shownValid_[i]==valid && shownValues_[i]==v && shownColors_[i]==tint) continue;
      shownValid_[i]=valid; shownValues_[i]=v; shownColors_[i]=tint; dirty=true;
      if(valid){
        const uint16_t shown=temperature?pcstats_units::displayTenths(v,unit_):v;
        lv_label_set_text_fmt(values_[i],"%u.%u%s",unsigned(shown/10),unsigned(shown%10),
                              temperature?(unit_==pcstats_units::TemperatureUnit::Celsius?" C":" F"):"%");
      }
      else lv_label_set_text(values_[i],"N/A");
      // Retain readable thermal warning thresholds without overriding brand colour.
      const uint32_t text=valid&&temperature?(v>=850?0xFF7474:v>=700?0xE9B65B:0xFFFFFF):0xFFFFFF;
      lv_obj_set_style_text_color(values_[i],lv_color_hex(text),0);
      lv_obj_set_style_arc_color(arcs_[i],lv_color_hex(tint),LV_PART_INDICATOR);
      lv_arc_set_value(arcs_[i],valid?(v<1000?v:1000):0);
    }
    const uint8_t shownCableMask=live?uint8_t(((sample.valid>>6)&0x03u)|(cableFaults&3u)):0;
    if(first_ || shownCableMask!=shownCableMask_){
      shownCableMask_=shownCableMask;
      const int number=(shownCableMask&1u)+((shownCableMask>>1)&1u);
      int nextX=rootWidth_-number*100;
      for(unsigned i=0;i<2;++i){
        if(shownCableMask&(1u<<i)){
          lv_obj_set_pos(cableButtons_[i],nextX,rowHeight_+1);
          nextX+=100;
        }
      }
      lv_obj_set_width(titles_[1],rootWidth_-number*100-14);
      dirty=true;
    }
    const bool gapChanged=first_||shownCableGap_!=cableGapWarning;
    shownCableGap_=cableGapWarning;
    for(unsigned i=0;i<2;++i){
      const bool available=live&&(sample.valid&(1u<<(6+i)));
      const bool fault=live&&(cableFaults&(1u<<i));
      const uint16_t v=available?sample.values[6+i]:0;
      const bool changed=first_||available!=previousCableValid_[i]||
                         fault!=previousCableFault_[i]||v!=previousCableValue_[i]||gapChanged;
      if(changed){
        previousCableValid_[i]=available;previousCableFault_[i]=fault;previousCableValue_[i]=v;
        lv_obj_set_style_bg_color(cableButtons_[i],
             lv_color_hex(fault?0xA3212B:(cableGapWarning?0x9D541B:0x394355)),0);
        if(fault){
          lv_label_set_text_fmt(cableText_[i],"%c FAULT",char('A'+i));
          lv_obj_remove_flag(cableButtons_[i],LV_OBJ_FLAG_HIDDEN);
        } else if(available){
          const uint16_t shown=pcstats_units::displayTenths(v,unit_);
          lv_label_set_text_fmt(cableText_[i],"%c %u.%u%c",char('A'+i),
                                unsigned(shown/10),unsigned(shown%10),pcstats_units::symbol(unit_));
          lv_obj_remove_flag(cableButtons_[i],LV_OBJ_FLAG_HIDDEN);
        } else lv_obj_add_flag(cableButtons_[i],LV_OBJ_FLAG_HIDDEN);
        dirty=true;
      }
    }
    first_=false;return dirty;
  }
};
