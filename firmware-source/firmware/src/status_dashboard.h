#pragma once
#include <lvgl.h>
#include "telemetry_identity.h"

class StatusDashboard {
  lv_obj_t *root_=nullptr, *titles_[2]{}, *values_[6]{}, *arcs_[6]{};
  pad_telemetry::Identity shownNames_[2]{};
  bool first_=true, shownValid_[6]{};
  uint16_t shownValues_[6]{};
  uint32_t shownColors_[6]{};

  static void card(lv_obj_t* o,uint32_t color) {
    lv_obj_remove_style_all(o);
    lv_obj_set_scrollable(o,false);
    lv_obj_set_style_bg_opa(o,LV_OPA_COVER,0);
    lv_obj_set_style_bg_color(o,lv_color_hex(color),0);
  }
public:
  lv_obj_t* build(lv_obj_t* parent,int y,int width,int height) {
    root_=lv_obj_create(parent); card(root_,0x151923);
    lv_obj_set_pos(root_,0,y); lv_obj_set_size(root_,width,height);
    const int rowH=height/2, cellW=width/3, headerH=20, cellH=rowH-headerH-5;
    const int arcSize=cellH-20; // 71px on pad, ~79px on display
    const int positions[]={0,1,3,4,2,5};
    const char* captions[]={"CPU TEMP","CPU LOAD","GPU TEMP","GPU LOAD","RAM","VRAM"};
    for(int row=0;row<2;++row) {
      auto* name=lv_label_create(root_); titles_[row]=name;
      lv_obj_set_pos(name,7,row*rowH+2); lv_obj_set_width(name,width-14);
      lv_label_set_long_mode(name,LV_LABEL_LONG_DOT);
      lv_obj_set_style_text_font(name,&lv_font_montserrat_14,0);
      lv_obj_set_style_text_color(name,lv_color_hex(pad_telemetry::color(pad_telemetry::Unknown)),0);
      lv_label_set_text(name,row==0?"CPU":"GPU");
    }
    for(int i=0;i<6;++i) {
      const int p=positions[i];
      auto* c=lv_obj_create(root_); card(c,0x222A39);
      lv_obj_set_pos(c,(p%3)*cellW+3,(p/3)*rowH+headerH);
      lv_obj_set_size(c,cellW-6,cellH);
      lv_obj_set_style_radius(c,8,0);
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

  bool render(const pad_telemetry::Sample& sample,const pad_telemetry::Identities& ids,bool live) {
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
      if(valid)lv_label_set_text_fmt(values_[i],"%u.%u%s",unsigned(v/10),unsigned(v%10),temperature?" C":"%");
      else lv_label_set_text(values_[i],"N/A");
      // Retain readable thermal warning thresholds without overriding brand colour.
      const uint32_t text=valid&&temperature?(v>=850?0xFF7474:v>=700?0xE9B65B:0xFFFFFF):0xFFFFFF;
      lv_obj_set_style_text_color(values_[i],lv_color_hex(text),0);
      lv_obj_set_style_arc_color(arcs_[i],lv_color_hex(tint),LV_PART_INDICATOR);
      lv_arc_set_value(arcs_[i],valid?(v<1000?v:1000):0);
    }
    first_=false; return dirty;
  }
};
