#pragma once
#include <Arduino.h>
#include <lvgl.h>
#include "board.h"
#include "touch_calibration.h"

// R boards need raw XPT2046 coordinates calibrated to the actual glass. The
// four corner samples fit a full affine transform, so an incorrectly swapped
// or mirrored axis can be corrected without guessing build-time constants.
#if defined(PCSTATS_TOUCH_RESISTIVE)
  #include <SPI.h>
  #include <Preferences.h>
  #include <XPT2046_Touchscreen.h>
  #if defined(PCSTATS_TOUCH_CAPACITIVE)
    #error Only one touchscreen controller may be configured
  #endif
  #ifndef PCSTATS_R_MIN_X
    #define PCSTATS_R_MIN_X 200
  #endif
  #ifndef PCSTATS_R_MAX_X
    #define PCSTATS_R_MAX_X 3900
  #endif
  #ifndef PCSTATS_R_MIN_Y
    #define PCSTATS_R_MIN_Y 200
  #endif
  #ifndef PCSTATS_R_MAX_Y
    #define PCSTATS_R_MAX_Y 3900
  #endif
  #ifndef PCSTATS_R_ROTATION
    #define PCSTATS_R_ROTATION 1
  #endif
  #ifndef PCSTATS_R_SWAP_XY
    #define PCSTATS_R_SWAP_XY 0
  #endif
  #ifndef PCSTATS_R_INVERT_X
    #define PCSTATS_R_INVERT_X 0
  #endif
  #ifndef PCSTATS_R_INVERT_Y
    #define PCSTATS_R_INVERT_Y 0
  #endif
#elif defined(PCSTATS_TOUCH_CAPACITIVE)
  #include <Wire.h>
#endif

class StatsTouch {
  lv_indev_t* indev_=nullptr;
  lv_point_t last_{0,0};
  pcstats::RawTouchPoint lastRaw_{0,0};
#if defined(PCSTATS_TOUCH_RESISTIVE)
  SPIClass spi_{HSPI}; // SPI3, separate from the display QSPI host.
  XPT2046_Touchscreen resistive_{38,3};
  pcstats::TouchAffine matrix_{};
  bool calibrated_=false;
  bool calibrating_=false, awaitRelease_=false;
  uint8_t step_=0, samples_=0;
  int64_t accumX_=0, accumY_=0;
  pcstats::RawTouchPoint corners_[4]{};
  lv_obj_t *overlay_=nullptr, *title_=nullptr, *instructions_=nullptr;
  lv_obj_t *crossHorizontal_=nullptr, *crossVertical_=nullptr;
  static constexpr pcstats::ScreenTouchPoint TARGETS[4] = {
    {45,45},{435,45},{435,227},{45,227}
  };
  static int mapCoord(int32_t raw,int lo,int hi,int extent,bool invert) {
    if(hi<=lo) return 0;
    const int32_t scaled=(raw-lo)*int32_t(extent-1)/(hi-lo);
    const int value=int(constrain(scaled,0,int32_t(extent-1)));
    return invert?extent-1-value:value;
  }
  void drawCalibrationStep() {
    if(!overlay_ || step_>=4) return;
    lv_label_set_text_fmt(title_,"TOUCH CALIBRATION  %u / 4",unsigned(step_+1));
    lv_label_set_text(instructions_,"Touch the centre of +, then lift finger");
    const auto& target=TARGETS[step_];
    lv_obj_set_pos(crossHorizontal_,target.x-16,target.y-2);
    lv_obj_set_pos(crossVertical_,target.x-2,target.y-16);
  }
  void exitCalibration() {
    calibrating_=false; awaitRelease_=false;
    if(overlay_) { lv_obj_delete_async(overlay_); overlay_=nullptr; }
    title_=instructions_=crossHorizontal_=crossVertical_=nullptr;
  }
  bool storeCalibration(const pcstats::TouchAffine& next) {
    Preferences nvs;
    if(!nvs.begin("pcsttouch",false)) return false;
    const size_t n=nvs.putBytes("matrix",&next,sizeof(next));
    nvs.end();
    return n==sizeof(next);
  }
  void loadCalibration() {
    Preferences nvs;
    if(!nvs.begin("pcsttouch",true)) return;
    pcstats::TouchAffine candidate{};
    const bool ok=nvs.getBytesLength("matrix")==sizeof(candidate) &&
                  nvs.getBytes("matrix",&candidate,sizeof(candidate))==sizeof(candidate);
    nvs.end();
    if(ok && candidate.valid()) {matrix_=candidate;calibrated_=true;}
  }
#elif defined(PCSTATS_TOUCH_CAPACITIVE)
  static constexpr uint8_t ADDR=0x5D;
  static bool readRegister(uint16_t reg,uint8_t* dest,uint8_t len) {
    Wire.beginTransmission(ADDR);
    Wire.write(uint8_t(reg>>8)); Wire.write(uint8_t(reg));
    if(Wire.endTransmission(false)!=0) return false;
    if(Wire.requestFrom(ADDR,len)!=len) return false;
    for(uint8_t i=0;i<len;++i) dest[i]=uint8_t(Wire.read());
    return true;
  }
  static void clearStatus() {
    Wire.beginTransmission(ADDR);
    Wire.write(uint8_t(0x81)); Wire.write(uint8_t(0x4E)); Wire.write(uint8_t(0));
    Wire.endTransmission();
  }
#endif
  static void indevRead(lv_indev_t* indev,lv_indev_data_t* data) {
    auto* self=static_cast<StatsTouch*>(lv_indev_get_user_data(indev));
    if(!self) return;
    // While calibrating, we use the controller's raw coordinates and do not
    // send LVGL presses that might activate a gauge behind the overlay.
    const bool touched=!self->calibrating() && self->read();
    data->state=touched?LV_INDEV_STATE_PRESSED:LV_INDEV_STATE_RELEASED;
    data->point=self->last_;
  }

  bool read() {
#if defined(PCSTATS_TOUCH_RESISTIVE)
    if(!resistive_.touched()) return false;
    const TS_Point p=resistive_.getPoint();
    lastRaw_={p.x,p.y};
    if(calibrated_) {
      // Affine coordinates already refer to physical screen positions;
      // do not apply display flipping a second time.
      const auto mapped=matrix_.map(lastRaw_,LCD_W,LCD_H);
      last_.x=mapped.x; last_.y=mapped.y;
    } else {
      // Provisional fallback until the user completes four-point calibration.
      const int32_t rawX=PCSTATS_R_SWAP_XY?p.y:p.x;
      const int32_t rawY=PCSTATS_R_SWAP_XY?p.x:p.y;
      last_.x=mapCoord(rawX,PCSTATS_R_MIN_X,PCSTATS_R_MAX_X,LCD_W,PCSTATS_R_INVERT_X);
      last_.y=mapCoord(rawY,PCSTATS_R_MIN_Y,PCSTATS_R_MAX_Y,LCD_H,PCSTATS_R_INVERT_Y);
#if PCSTATS_ROTATION == 2
      last_.x=LCD_W-1-last_.x;
      last_.y=LCD_H-1-last_.y;
#endif
    }
    return true;
#elif defined(PCSTATS_TOUCH_CAPACITIVE)
    uint8_t status=0;
    if(!readRegister(0x814E,&status,1) || !(status&0x80)) return false;
    const uint8_t count=status&0x0F;
    if(!count || count>5) {clearStatus();return false;}
    uint8_t point[8]{};
    const bool good=readRegister(0x8150,point,sizeof(point));
    clearStatus();
    if(!good) return false;
    int32_t x=int32_t(point[1]) | int32_t(point[2])<<8;
    int32_t y=int32_t(point[3]) | int32_t(point[4])<<8;
#if PCSTATS_ROTATION == 2
    x=LCD_W-1-x; y=LCD_H-1-y;
#endif
    if(x<0 || x>=LCD_W || y<0 || y>=LCD_H) return false;
    lastRaw_={x,y}; last_.x=x; last_.y=y;
    return true;
#else
    return false;
#endif
  }

public:
  bool calibrated() const {
#if defined(PCSTATS_TOUCH_RESISTIVE)
    return calibrated_;
#else
    return false;
#endif
  }
  bool calibrating() const {
#if defined(PCSTATS_TOUCH_RESISTIVE)
    return calibrating_;
#else
    return false;
#endif
  }
  pcstats::RawTouchPoint lastRaw() const {return lastRaw_;}
  lv_point_t lastMapped() const {return last_;}

  bool startCalibration(lv_obj_t* parent) {
#if defined(PCSTATS_TOUCH_RESISTIVE)
    if(calibrating_ || !parent) return false;
    calibrating_=true; awaitRelease_=true;
    step_=samples_=0; accumX_=accumY_=0;
    overlay_=lv_obj_create(parent);
    lv_obj_remove_style_all(overlay_);
    lv_obj_set_pos(overlay_,0,0); lv_obj_set_size(overlay_,LCD_W,LCD_H);
    lv_obj_set_scrollable(overlay_,false);
    lv_obj_set_style_bg_color(overlay_,lv_color_hex(0x101925),0);
    lv_obj_set_style_bg_opa(overlay_,LV_OPA_COVER,0);
    title_=lv_label_create(overlay_);
    lv_obj_set_style_text_color(title_,lv_color_hex(0xFFFFFF),0);
    lv_obj_set_pos(title_,130,106);
    instructions_=lv_label_create(overlay_);
    lv_obj_set_style_text_color(instructions_,lv_color_hex(0xCFDCEC),0);
    lv_obj_set_pos(instructions_,82,136);
    crossHorizontal_=lv_obj_create(overlay_);
    crossVertical_=lv_obj_create(overlay_);
    for(auto* bar : {crossHorizontal_,crossVertical_}) {
      lv_obj_remove_style_all(bar);
      lv_obj_set_style_bg_color(bar,lv_color_hex(0xFBCB57),0);
      lv_obj_set_style_bg_opa(bar,LV_OPA_COVER,0);
    }
    lv_obj_set_size(crossHorizontal_,32,4);
    lv_obj_set_size(crossVertical_,4,32);
    drawCalibrationStep();
    lv_obj_move_foreground(overlay_);
    return true;
#else
    (void)parent;
    return false;
#endif
  }
  void cancelCalibration() {
#if defined(PCSTATS_TOUCH_RESISTIVE)
    if(calibrating_) exitCalibration();
#endif
  }
  bool clearCalibration() {
#if defined(PCSTATS_TOUCH_RESISTIVE)
    if(calibrating_) return false;
    Preferences nvs;
    if(!nvs.begin("pcsttouch",false)) return false;
    const bool ok=nvs.remove("matrix");
    nvs.end();
    if(ok) calibrated_=false;
    return ok;
#else
    return false;
#endif
  }
  void pollCalibration() {
#if defined(PCSTATS_TOUCH_RESISTIVE)
    if(!calibrating_) return;
    if(resistive_.touched()) {
      if(!awaitRelease_ && samples_<48) {
        const TS_Point p=resistive_.getPoint();
        if(p.x>0 && p.x<4096 && p.y>0 && p.y<4096) {
          accumX_+=p.x; accumY_+=p.y; ++samples_;
          lastRaw_={p.x,p.y};
        }
      }
      return;
    }
    // Always require a release between targets. This also prevents the tap
    // that opened CAL from being counted as the first calibration point.
    if(awaitRelease_) {awaitRelease_=false; return;}
    if(samples_>=2) {
      corners_[step_]={int32_t(accumX_/samples_),int32_t(accumY_/samples_)};
      ++step_;
      if(step_==4) {
        pcstats::TouchAffine next{};
        if(pcstats::TouchAffine::fit(corners_,TARGETS,next) && storeCalibration(next)) {
          matrix_=next; calibrated_=true;
          exitCalibration();
          return;
        }
        // Reject a bad four-corner fit (or failed NVS save) rather than
        // making touch worse. Restart the calibration without losing old data.
        step_=0;
        drawCalibrationStep();
        lv_label_set_text(instructions_,"Poor fit / save failed. Retry all 4 targets");
      } else {
        drawCalibrationStep();
      }
      awaitRelease_=true;
    }
    samples_=0; accumX_=accumY_=0;
#endif
  }

  bool begin(lv_display_t* display) {
#if defined(PCSTATS_TOUCH_RESISTIVE)
    if(!resistive_.begin(spi_)) return false;
    spi_.end();
    spi_.begin(12,13,11,38); // SCK, MISO, MOSI, CS
    resistive_.setRotation(PCSTATS_R_ROTATION);
    loadCalibration();
#elif defined(PCSTATS_TOUCH_CAPACITIVE)
    pinMode(38,OUTPUT); pinMode(3,OUTPUT);
    digitalWrite(3,LOW);
    digitalWrite(38,LOW); delay(15);
    digitalWrite(38,HIGH); delay(60);
    pinMode(3,INPUT);
    Wire.begin(8,4,400000);
    Wire.beginTransmission(ADDR);
    if(Wire.endTransmission()!=0) return false;
#else
    (void)display;
    return true;
#endif
#if defined(PCSTATS_TOUCH_RESISTIVE) || defined(PCSTATS_TOUCH_CAPACITIVE)
    indev_=lv_indev_create();
    if(!indev_) return false;
    lv_indev_set_type(indev_,LV_INDEV_TYPE_POINTER);
    lv_indev_set_display(indev_,display);
    lv_indev_set_user_data(indev_,this);
    lv_indev_set_read_cb(indev_,indevRead);
#endif
    return true;
  }
};
