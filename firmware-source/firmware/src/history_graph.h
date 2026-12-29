#pragma once
#include <lvgl.h>
#include <stdio.h>
#include "history.h"
#include "graph_bins.h"
#include "telemetry_identity.h"
#include "temperature_units.h"

class HistoryGraph {
  static constexpr uint16_t PLOT_POINTS = 241;
  pcstats::History* history_=nullptr;
  lv_obj_t *root_=nullptr, *heading_=nullptr, *detail_=nullptr;
  lv_obj_t *chart_=nullptr, *maxLabel_=nullptr, *cursor_=nullptr;
  lv_chart_series_t* series_=nullptr;
  bool visible_=false;
  uint8_t sensor_=0;
  pcstats_units::TemperatureUnit unit_=pcstats_units::TemperatureUnit::Celsius;
  uint32_t rangeMs_ = 600000u; // Open at the last 10 minutes; recording still runs for 12h.
  lv_obj_t* rangeButtons_[6]{};
  lv_obj_t* tickLabels_[4]{};
  static constexpr uint32_t RANGES[6] = {600000u,1800000u,3600000u,10800000u,21600000u,43200000u};
  struct RangeClick { HistoryGraph* owner; uint8_t i; };
  RangeClick rangeClick_[6]{};
  static void rangeEvent(lv_event_t* e) {
    auto* r=static_cast<RangeClick*>(lv_event_get_user_data(e));
    if(r && r->owner) r->owner->setRange(r->i);
  }

  static const char* sensorName(uint8_t sensor) {
    static const char* names[]={"CPU TEMPERATURE","CPU LOAD","GPU TEMPERATURE",
                                "GPU LOAD","RAM USAGE","VRAM USAGE",
                                "GPU CABLE A","GPU CABLE B"};
    return names[sensor<8?sensor:0];
  }
  static void closeEvent(lv_event_t* event) {
    auto* self=static_cast<HistoryGraph*>(lv_event_get_user_data(event));
    if(self) self->hide();
  }
  static void graphEvent(lv_event_t* event) {
    auto* self=static_cast<HistoryGraph*>(lv_event_get_user_data(event));
    if(self) self->selectAt(lv_indev_active());
  }
  static void simpleLabel(lv_obj_t* obj, uint32_t color) {
    lv_obj_set_style_text_color(obj,lv_color_hex(color),0);
    lv_obj_set_style_text_font(obj,&lv_font_montserrat_14,0);
  }

 public:
  explicit HistoryGraph(pcstats::History& h):history_(&h) {}
  bool visible() const { return visible_; }
  void setUnit(pcstats_units::TemperatureUnit next) {
    if(unit_!=next){unit_=next;if(visible_)refresh(lastIds_,millis());}
  }
  void build(lv_obj_t* parent) {
    root_=lv_obj_create(parent);
    lv_obj_set_pos(root_,0,0); lv_obj_set_size(root_,480,232);
    lv_obj_set_style_radius(root_,0,0);
    lv_obj_set_style_border_width(root_,0,0);
    lv_obj_set_style_pad_all(root_,0,0);
    lv_obj_set_scrollable(root_,false);
    lv_obj_set_style_bg_color(root_,lv_color_hex(0x151923),0);
    lv_obj_set_style_bg_opa(root_,LV_OPA_COVER,0);

    heading_=lv_label_create(root_);
    lv_obj_set_pos(heading_,12,7);
    lv_obj_set_width(heading_,385);
    simpleLabel(heading_,0xE4EBF5);
    lv_label_set_text(heading_,"HISTORY");

    auto* close=lv_button_create(root_);
    lv_obj_set_pos(close,432,3); lv_obj_set_size(close,42,31);
    lv_obj_set_style_bg_color(close,lv_color_hex(0x394355),0);
    lv_obj_set_style_radius(close,7,0);
    auto* x=lv_label_create(close);
    lv_label_set_text(x,"X"); lv_obj_center(x);
    lv_obj_add_event_cb(close,closeEvent,LV_EVENT_CLICKED,this);

    maxLabel_=lv_label_create(root_);
    lv_obj_set_pos(maxLabel_,9,26);
    simpleLabel(maxLabel_,0x9EADBE);
    lv_label_set_text(maxLabel_,"120 C");

    chart_=lv_chart_create(root_);
    lv_obj_set_pos(chart_,27,43);
    lv_obj_set_size(chart_,438,112);
    lv_obj_set_style_radius(chart_,5,0);
    lv_obj_set_style_bg_color(chart_,lv_color_hex(0x222A39),0);
    lv_obj_set_style_bg_opa(chart_,LV_OPA_COVER,0);
    lv_obj_set_style_border_width(chart_,0,0);
    lv_obj_set_style_pad_all(chart_,5,0);
    lv_chart_set_type(chart_,LV_CHART_TYPE_LINE);
    // LVGL 9.6: sample markers are INDICATOR, series lines are ITEMS.
    // A zero marker size removes circles without removing the plotted line.
    lv_obj_set_style_size(chart_,0,0,LV_PART_INDICATOR);
    lv_obj_set_style_line_width(chart_,2,LV_PART_ITEMS);
    lv_chart_set_point_count(chart_,PLOT_POINTS);
    lv_chart_set_div_line_count(chart_,4,4);
    lv_chart_set_axis_range(chart_,LV_CHART_AXIS_PRIMARY_Y,0,1200);
    series_=lv_chart_add_series(chart_,lv_color_hex(0x8797AA),LV_CHART_AXIS_PRIMARY_Y);
    lv_obj_set_clickable(chart_,true);
    lv_obj_add_event_cb(chart_,graphEvent,LV_EVENT_CLICKED,this);

    cursor_=lv_obj_create(root_);
    lv_obj_set_size(cursor_,2,112);
    lv_obj_set_style_radius(cursor_,0,0);
    lv_obj_set_style_border_width(cursor_,0,0);
    lv_obj_set_style_pad_all(cursor_,0,0);
    lv_obj_set_style_bg_color(cursor_,lv_color_hex(0xF4CC72),0);
    lv_obj_set_style_bg_opa(cursor_,LV_OPA_COVER,0);
    lv_obj_set_clickable(cursor_,false);
    lv_obj_add_flag(cursor_,LV_OBJ_FLAG_HIDDEN);

    for(unsigned i=0;i<4;++i) {
      tickLabels_[i]=lv_label_create(root_);
      simpleLabel(tickLabels_[i],0x9EADBE);
      lv_obj_set_pos(tickLabels_[i],i==0?26:(i==3?439:26+int(i)*138),157);
    }
    const char* ranges[]={"10m","30m","1h","3h","6h","12h"};
    for(unsigned i=0;i<6;++i) {
      auto* b=lv_button_create(root_); rangeButtons_[i]=b;
      lv_obj_set_pos(b,16+int(i)*76,176); lv_obj_set_size(b,70,26);
      lv_obj_set_style_radius(b,5,0);
      auto* label=lv_label_create(b);
      lv_label_set_text(label,ranges[i]); lv_obj_center(label);
      rangeClick_[i]={this,static_cast<uint8_t>(i)};
      lv_obj_add_event_cb(b,rangeEvent,LV_EVENT_CLICKED,&rangeClick_[i]);
    }

    detail_=lv_label_create(root_);
    lv_obj_set_pos(detail_,12,209);
    lv_obj_set_width(detail_,456);
    simpleLabel(detail_,0xE4EBF5);
    lv_label_set_text(detail_,"Tap a point for its value and elapsed time");
    updateRanges();
    lv_obj_add_flag(root_,LV_OBJ_FLAG_HIDDEN);
  }

  void updateRanges() {
    char text[32];
    for(unsigned i=0;i<6;++i) lv_obj_set_style_bg_color(rangeButtons_[i],
      lv_color_hex(RANGES[i]==rangeMs_?0x2878C8:0x394355),0);
    const uint32_t m=rangeMs_/60000u;
    for(unsigned i=0;i<3;++i) {
      const uint32_t mins=m*(3-i)/3;
      if(mins>=60 && mins%60==0) snprintf(text,sizeof(text),"-%luh",(unsigned long)(mins/60));
      else snprintf(text,sizeof(text),"-%lum",(unsigned long)mins);
      lv_label_set_text(tickLabels_[i],text);
    }
    lv_label_set_text(tickLabels_[3],"Now");
  }
  void setRange(uint8_t index) {
    if(index>=6) return;
    rangeMs_=RANGES[index];
    lv_obj_add_flag(cursor_,LV_OBJ_FLAG_HIDDEN);
    lv_label_set_text(detail_,"Tap graph to inspect a reading");
    updateRanges();
    if(visible_) refresh(lastIds_,millis());
  }
  pad_telemetry::Identities lastIds_{};

  void show(uint8_t sensor, const pad_telemetry::Identities& ids, uint32_t now) {
    if(!root_ || sensor>=8) return;
    visible_=true; sensor_=sensor; rangeMs_=RANGES[0];updateRanges();
    lv_label_set_text(heading_,sensorName(sensor_));
    lv_label_set_text(detail_,"Tap graph to inspect a reading");
    lv_obj_add_flag(cursor_,LV_OBJ_FLAG_HIDDEN);
    lv_obj_remove_flag(root_,LV_OBJ_FLAG_HIDDEN);
    lv_obj_move_foreground(root_);
    refresh(ids,now);
  }
  void hide() {
    visible_=false;
    if(root_) lv_obj_add_flag(root_,LV_OBJ_FLAG_HIDDEN);
  }
  void refresh(const pad_telemetry::Identities& ids, uint32_t now) {
    if(!visible_ || !history_) return;
    lastIds_=ids;
    if(!lv_obj_has_flag(cursor_,LV_OBJ_FLAG_HIDDEN)){
      lv_obj_add_flag(cursor_,LV_OBJ_FLAG_HIDDEN);
      lv_label_set_text(detail_,"Tap graph to inspect a reading");
    }
    history_->expire(now);
    const bool temp=pcstats_units::isTemperature(sensor_);
    uint32_t high=temp?1200u:1000u;
    int32_t* y=lv_chart_get_series_y_array(chart_,series_);
    if(!y) return;
    for(unsigned i=0;i<PLOT_POINTS;++i) y[i]=LV_CHART_POINT_NONE;
    const auto& id=ids.get(sensor_==0||sensor_==1||sensor_==4 ? 0 : 1);
    lv_chart_set_series_color(chart_,series_,lv_color_hex(pad_telemetry::color(id.vendor)));
    for(size_t i=0;i<history_->size();++i) {
      const auto& entry=history_->at(i);
      const uint32_t age=uint32_t(now-entry.ms);
      if(age>rangeMs_ || !(entry.valid&(1u<<sensor_))) continue;
      // 241 display bins: up to 3 minutes/bin at 12h; raw readings retained.
      const unsigned point=unsigned((uint64_t(rangeMs_-age)*(PLOT_POINTS-1)) / rangeMs_);
      const int32_t next=temp?pcstats_units::displayTenths(entry.values[sensor_],unit_):entry.values[sensor_];
      // Match the standalone graph: retain temperature peaks in display bins.
      y[point]=pcstats::chartBin(y[point],next,temp,LV_CHART_POINT_NONE);
      if(temp && entry.values[sensor_]>high) high=entry.values[sensor_];
    }
    if(temp) high=((high+199)/200)*200; // integer 20 C grid steps
    if(temp && unit_==pcstats_units::TemperatureUnit::Fahrenheit){
      const uint32_t converted=pcstats_units::displayTenths(uint16_t(high),unit_);
      const uint32_t upper=((converted+199)/200)*200;
      lv_chart_set_axis_range(chart_,LV_CHART_AXIS_PRIMARY_Y,320,int32_t(upper));
      lv_label_set_text_fmt(maxLabel_,"%u F",unsigned(upper/10));
    }else{
      lv_chart_set_axis_range(chart_,LV_CHART_AXIS_PRIMARY_Y,0,int32_t(high));
      lv_label_set_text_fmt(maxLabel_,"%u%s",unsigned(high/10),temp?" C":"%");
    }
    lv_chart_refresh(chart_);
    if(!history_->ready())lv_label_set_text(detail_,"History memory unavailable");
    else if(history_->capacity()<pcstats::HISTORY_CAPACITY)lv_label_set_text(detail_,"Low memory: 10-minute graph history");
  }

  void selectAt(lv_indev_t* indev) {
    if(!visible_ || !indev || !history_) return;
    lv_point_t pressed{}; lv_indev_get_point(indev,&pressed);
    lv_area_t area{}; lv_obj_get_coords(chart_,&area);
    const int left=area.x1+5, right=area.x2-5;
    if(right<=left) return;
    const int x=pressed.x<left?left:(pressed.x>right?right:pressed.x);
    const uint32_t desiredAge=uint32_t((uint64_t(right-x)*rangeMs_)/uint32_t(right-left));
    pcstats::HistoryHit hit{};
    if(!history_->nearest(sensor_,desiredAge,millis(),hit,rangeMs_/(PLOT_POINTS-1)+15000u) || hit.ageMs>rangeMs_) {
      lv_label_set_text(detail_,"No reading near that time");
      lv_obj_add_flag(cursor_,LV_OBJ_FLAG_HIDDEN);
      return;
    }
    const bool temp=pcstats_units::isTemperature(sensor_);
    const unsigned seconds=hit.ageMs/1000;
    const uint16_t value=temp?pcstats_units::displayTenths(hit.value,unit_):hit.value;
    lv_label_set_text_fmt(detail_,"%u.%u%s  |  %um %02us ago",unsigned(value/10),
                          unsigned(value%10),temp?(unit_==pcstats_units::TemperatureUnit::Celsius?" C":" F"):"%",
                          seconds/60,seconds%60);
    const uint32_t graphicalAge=hit.ageMs>rangeMs_?rangeMs_:hit.ageMs;
    const int cursorX=left + int(uint64_t(rangeMs_-graphicalAge)*uint32_t(right-left)/rangeMs_);
    lv_obj_set_pos(cursor_,cursorX-1,43);
    lv_obj_remove_flag(cursor_,LV_OBJ_FLAG_HIDDEN);
  }
};
