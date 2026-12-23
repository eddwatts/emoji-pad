#include "board.h"
#ifdef TOUCH_XPT2046
#include "safe_touch.h"
#include "sd_asset_cache.h"
#include "resistive_calibration.h"
#include <Arduino_GFX_Library.h>
#include <SPI.h>
#include <Preferences.h>

namespace {
using namespace resistive_calibration;
Fit calibration;
bool ready=false;
uint32_t rejected=0;
// XPT2046 command byte: 12-bit differential conversion, power-down/PENIRQ
// between conversions; two following bytes contain the 12-bit result.
uint16_t adc(SPIClass &spi,uint8_t cmd){
  spi.transfer(cmd);
  uint16_t value=uint16_t(spi.transfer(0))<<8;
  value|=spi.transfer(0);
  return (value>>3)&0x0fff;
}
bool rawSample(Raw &p){
  if(digitalRead(TOUCH_XPT2046_INT)!=LOW) return false;
  SPIClass &spi=sd_asset_cache::sharedSpi();
  // Main task only; an SD operation always finishes its transaction first.
  // The SD card remains deselected for the whole touch transaction.
  digitalWrite(SDCARD_CS,HIGH);
  spi.beginTransaction(SPISettings(2000000,MSBFIRST,SPI_MODE0));
  digitalWrite(TOUCH_XPT2046_CS,LOW);
  uint16_t xs[5],ys[5];
  static_assert(TOUCH_XPT2046_SAMPLES==5,"median filter size");
  (void)adc(spi,0xD0); // discard first conversion after changing device
  bool ok=true;
  for(int i=0;i<TOUCH_XPT2046_SAMPLES;++i){
    uint16_t z1=adc(spi,0xB0),z2=adc(spi,0xC0);
    xs[i]=adc(spi,0xD0);
    ys[i]=adc(spi,0x90);
    // Reject open/shorted or low-pressure readings, not just coordinates.
    int pressure=int(z1)+4095-int(z2);
    if(z1==0||z2==4095||z2<z1||pressure<300||pressure>3800) ok=false;
  }
  digitalWrite(TOUCH_XPT2046_CS,HIGH);
  spi.endTransaction();
  delayMicroseconds(10); // allow PENIRQ to settle after the last conversion
  if(!ok||digitalRead(TOUCH_XPT2046_INT)!=LOW){++rejected;return false;}
  p={median5(xs),median5(ys)};
  return true;
}
void message(Arduino_GFX &gfx,const char *line1,const char *line2){
  gfx.fillScreen(0x0000);
  gfx.setTextColor(0xffff);
  gfx.setTextSize(2);
  gfx.setCursor(24,105);gfx.print(line1);
  gfx.setCursor(24,135);gfx.print(line2);
}
bool capture(Arduino_GFX &gfx,int i,Raw &point){
  message(gfx,"Resistive touch calibration","Press and hold the cross");
  gfx.drawLine(tx[i]-10,ty[i],tx[i]+10,ty[i],0xffff);
  gfx.drawLine(tx[i],ty[i]-10,tx[i],ty[i]+10,0xffff);
  const uint32_t start=millis();
  uint8_t released=0,stable=0;uint32_t sx=0,sy=0;Raw first{};
  bool armed=false;
  while(millis()-start<15000){
    Raw p{};
    const bool down=rawSample(p);
    if(!armed){
      if(!down&&digitalRead(TOUCH_XPT2046_INT)==HIGH){
        if(++released>=3) armed=true;
      }else released=0;
    }else if(down){
      if(!stable||abs(int(p.x)-int(first.x))>100||abs(int(p.y)-int(first.y))>100){
        first=p;stable=0;sx=sy=0;
      }
      sx+=p.x;sy+=p.y;
      if(++stable>=6){point={uint16_t(sx/stable),uint16_t(sy/stable)};return true;}
    }else{stable=0;sx=sy=0;}
    delay(20);
  }
  return false;
}
}
namespace safe_touch {
void beginResistive(Arduino_GFX &gfx){
  ready=false;
  pinMode(TOUCH_XPT2046_INT,INPUT_PULLUP);
  if(!sd_asset_cache::beginSharedSpi()){
    Serial.println("XPT2046 shared SPI unavailable");return;
  }
  // The LCD has already been cleared; only R shows this commissioning screen.
  // No normal LVGL input or keyboard/mouse actions are dispatched here.
  Raw points[4]{};
  Preferences nvs;
  const bool opened=nvs.begin("ep-touch-r",false);
  bool saved=opened&&nvs.getBytesLength("corners-v1")==sizeof(points)&&
             nvs.getBytes("corners-v1",points,sizeof(points))==sizeof(points)&&fit(points,calibration);
  digitalWrite(LCD_BL,HIGH);
  if(saved){
    message(gfx,"JC4827W543R","Hold BOOT now to recalibrate");
    const uint32_t start=millis();
    bool requested=false;
    while(millis()-start<1500){
      if(digitalRead(BOOT_BTN)==LOW){requested=true;break;}
      delay(20);
    }
    if(!requested){ready=true;nvs.end();gfx.fillScreen(0);digitalWrite(LCD_BL,LOW);return;}
  }
  Raw fresh[4]{};
  bool valid=true;
  for(int i=0;i<4;++i) if(!capture(gfx,i,fresh[i])){valid=false;break;}
  Fit next;
  if(valid&&fit(fresh,next)){
    calibration=next;
    // Wait for deliberate release from the last target, so calibration cannot
    // accidentally activate the first normal UI button.
    uint8_t released=0;
    const uint32_t start=millis();
    while(millis()-start<5000&&released<3){
      if(digitalRead(TOUCH_XPT2046_INT)==HIGH)++released;else released=0;
      delay(20);
    }
    if(released>=3){
      ready=true;
      if(!opened||nvs.putBytes("corners-v1",fresh,sizeof(fresh))!=sizeof(fresh))
        Serial.println("XPT2046 calibration valid this boot, NVS save failed");
      message(gfx,"Touch calibrated","Starting EmojiPad");
    }
  }
  if(!ready){
    // Preserve previous NVS calibration and do not dispatch any touches this boot.
    // On a new board repeat calibration by rebooting; on a previously calibrated
    // board reboot to restore the last known good result.
    message(gfx,"Calibration not accepted","Restart to try again");
    Serial.println("XPT2046 calibration failed; input disabled until restart");
  }
  if(opened)nvs.end();
  delay(1300);
  gfx.fillScreen(0);digitalWrite(LCD_BL,LOW);
}
void read(Touch &touch){
  touch.touches=0;touch.isTouched=false;
  if(!ready)return;
  Raw raw{};
  if(!rawSample(raw))return;
  Raw xy=map(calibration,raw);
  touch.points[0].x=xy.x;touch.points[0].y=xy.y;
  touch.touches=1;touch.isTouched=true;
}
uint32_t i2cErrors(){return 0;}
uint32_t invalidCounts(){return rejected;}
}
#endif
