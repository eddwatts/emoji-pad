#pragma once
#include <Arduino.h>
#include "USBHID.h"
#include "freertos/FreeRTOS.h"
#include "freertos/queue.h"
#include "telemetry_identity.h"
#include <string.h>

// A separate Windows top-level HID collection, sharing the original HID interface
// and EP0, with no input/output reports and no CDC access. Only this report ID
// is routed here. Never call LVGL or wait for the main loop from the USB task.
class PadTelemetryHID final : public USBHIDDevice {
 public:
  struct Frame { pad_telemetry::Sample sample; uint32_t received; };
  struct IdentityFrame { pad_telemetry::Identity identity; uint32_t received; };
  PadTelemetryHID() { USBHID::addDevice(this, sizeof(descriptor)); }
  bool begin() {
    queue_=xQueueCreate(1,sizeof(Frame));
    if(!queue_) return false;
    // If optional metadata allocation fails, keep the original readings.
    names_[0]=xQueueCreate(1,sizeof(IdentityFrame));
    names_[1]=xQueueCreate(1,sizeof(IdentityFrame));
    return true;
  }
  bool namesSupported() const { return names_[0] && names_[1]; }
  bool takeIdentity(unsigned slot,IdentityFrame& f) {
    return slot<2 && names_[slot] && xQueueReceive(names_[slot],&f,0)==pdTRUE;
  }
  bool take(Frame& f) { return queue_ && xQueueReceive(queue_,&f,0)==pdTRUE; }
  uint16_t _onGetDescriptor(uint8_t *dst) override {
    memcpy(dst,descriptor,sizeof(descriptor)); return sizeof(descriptor);
  }
  uint16_t _onGetFeature(uint8_t id,uint8_t *dst,uint16_t len) override {
    if(id!=pad_telemetry::REPORT_ID || !dst || len<pad_telemetry::LENGTH) return 0;
    memset(dst,0,pad_telemetry::LENGTH);
    dst[0]=pad_telemetry::TYPE; dst[1]=pad_telemetry::VERSION;
    dst[2]='E'; dst[3]='P'; dst[4]='T'; dst[5]='M'; // capability only
    // Advertise compiled protocol support even during early USB enumeration.
    dst[6]=pad_telemetry::IDENTITY_CAP; dst[7]=pad_telemetry::IDENTITY_VERSION;
    return pad_telemetry::LENGTH;
  }
  void _onSetFeature(uint8_t id,const uint8_t *src,uint16_t len) override {
    if(id!=pad_telemetry::REPORT_ID || !queue_ || !src || len!=pad_telemetry::LENGTH) return;
    if(src[0]==pad_telemetry::IDENTITY_TYPE) {
      if(!namesSupported()) return;
      IdentityFrame identity{}; uint8_t slot=0;
      identity.received=millis();
      if(assembler_.push(src,len,identity.received,slot,identity.identity)) xQueueOverwrite(names_[slot],&identity);
      return;
    }
    Frame f{};
    if(!pad_telemetry::decode(src,len,f.sample)) return;
    f.received=millis(); xQueueOverwrite(queue_,&f);
  }
 private:
  // Usage page FF00, application usage 51, report 21, 16-byte feature only.
  static constexpr uint8_t descriptor[]={0x06,0x00,0xff,0x09,0x51,0xa1,0x01,
    0x85,pad_telemetry::REPORT_ID,0x09,0x52,0x15,0x00,0x26,0xff,0x00,
    0x75,0x08,0x95,pad_telemetry::LENGTH,0xb1,0x02,0xc0};
  QueueHandle_t queue_=nullptr;
  QueueHandle_t names_[2]={};
  pad_telemetry::IdentityAssembler assembler_;
};
