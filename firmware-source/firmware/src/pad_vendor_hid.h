#pragma once

// EmojiPad vendor HID transport, compatible with Arduino-ESP32 3.3.12's
// USBHIDVendor wire descriptor. Unlike USBHIDVendor, its output callback never
// posts a blocking event to the shared Arduino USB event queue.
// Derived from the interface/descriptor structure of Espressif's
// Apache-2.0-licensed USBHIDVendor implementation.
#include <Arduino.h>
#include "USBHID.h"
#include "freertos/FreeRTOS.h"
#include "freertos/queue.h"
#include <string.h>

class PadVendorHID final : public USBHIDDevice {
 public:
  static constexpr uint8_t kReportLength = 63;
  static constexpr size_t kQueueDepth = 32;

  PadVendorHID() {
    // Registration must occur before USB enumerates.
    hid_.addDevice(this, 46);
  }

  bool begin() {
    if (!reports_) reports_ = xQueueCreate(kQueueDepth, sizeof(Report));
    if (!reports_) return false;
    hid_.begin();
    return true;
  }

  // Compatibility with the previous byte-buffer setup call: the queue now
  // stores whole reports, so partial/unaligned data can never be consumed.
  size_t setRxBufferSize(size_t requestedBytes) {
    return requestedBytes <= kQueueDepth * kReportLength
               ? kQueueDepth * kReportLength : 0;
  }

  int available() const {
    return reports_ ? static_cast<int>(uxQueueMessagesWaiting(reports_) * kReportLength) : 0;
  }

  size_t read(uint8_t *dst, size_t length) {
    if (!reports_ || !dst || length != kReportLength) return 0;
    Report report{};
    if (xQueueReceive(reports_, &report, 0) != pdTRUE) return 0;
    memcpy(dst, report.bytes, kReportLength);
    return kReportLength;
  }

  size_t write(const uint8_t *src, size_t length) {
    if (!src || !length) return 0;
    size_t sent = 0;
    while (sent < length) {
      uint8_t output[kReportLength] = {};
      const size_t chunk = (length - sent < kReportLength) ? length - sent : kReportLength;
      memcpy(output, src + sent, chunk);
      if (!hid_.SendReport(HID_REPORT_ID_VENDOR, output, kReportLength)) break;
      sent += chunk;
    }
    return sent;
  }

  uint32_t droppedReports() const { return dropped_; }

  uint16_t _onGetDescriptor(uint8_t *dst) override {
    // Byte-for-byte identical to USBHIDVendor's report descriptor for
    // 63-byte Input, Output, and Feature reports, report ID 6, usage FF00:01.
    // Keep the same macro-expanded descriptor layout as the Arduino core.
    // HID_REPORT_ID expands to an optional fragment that already ends with a
    // separator; placing another literal comma after it breaks compilation.
    static const uint8_t descriptor[] = {
        HID_USAGE_PAGE_N(HID_USAGE_PAGE_VENDOR, 2),
        HID_USAGE(0x01), HID_COLLECTION(HID_COLLECTION_APPLICATION),
        HID_REPORT_ID(HID_REPORT_ID_VENDOR)
        HID_USAGE(0x02), HID_LOGICAL_MIN(0x00), HID_LOGICAL_MAX(0xff),
        HID_REPORT_SIZE(8), HID_REPORT_COUNT(kReportLength),
        HID_INPUT(HID_DATA | HID_VARIABLE | HID_ABSOLUTE),
        HID_USAGE(0x03), HID_LOGICAL_MIN(0x00), HID_LOGICAL_MAX(0xff),
        HID_REPORT_SIZE(8), HID_REPORT_COUNT(kReportLength),
        HID_OUTPUT(HID_DATA | HID_VARIABLE | HID_ABSOLUTE),
        HID_USAGE(0x04), HID_LOGICAL_MIN(0x00), HID_LOGICAL_MAX(0xff),
        HID_REPORT_SIZE(8), HID_REPORT_COUNT(kReportLength),
        HID_FEATURE(HID_DATA | HID_VARIABLE | HID_ABSOLUTE),
        HID_COLLECTION_END,
    };
    static_assert(sizeof(descriptor) == 46, "Vendor descriptor must remain compatible");
    memcpy(dst, descriptor, sizeof(descriptor));
    return sizeof(descriptor);
  }

  uint16_t _onGetFeature(uint8_t reportId, uint8_t *dst, uint16_t len) override {
    if (reportId != HID_REPORT_ID_VENDOR || !dst) return 0;
    if (len > sizeof(feature_)) len = sizeof(feature_);
    memcpy(dst, feature_, len);
    return len;
  }

  void _onSetFeature(uint8_t reportId, const uint8_t *src, uint16_t len) override {
    if (reportId != HID_REPORT_ID_VENDOR || !src) return;
    if (len > sizeof(feature_)) len = sizeof(feature_);
    memcpy(feature_, src, len);
  }

  void _onOutput(uint8_t reportId, const uint8_t *src, uint16_t len) override {
    if (reportId != HID_REPORT_ID_VENDOR || !src || !reports_) return;
    // The existing host protocol sends one complete 63-byte report per write.
    // A truncated report must be discarded, not merged with the next report.
    if (len != kReportLength) { ++dropped_; return; }
    Report report{};
    memcpy(report.bytes, src, kReportLength);
    if (xQueueSend(reports_, &report, 0) != pdTRUE) ++dropped_;
  }

 private:
  struct Report { uint8_t bytes[kReportLength]; };
  USBHID hid_;
  QueueHandle_t reports_ = nullptr;
  uint8_t feature_[64] = {};
  volatile uint32_t dropped_ = 0;
};
