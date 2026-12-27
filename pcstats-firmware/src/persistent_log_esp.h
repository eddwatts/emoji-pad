#pragma once
#include <esp_partition.h>
#include "persistent_log.h"

class EspLogPartition : public pcstats::LogFlashRegion {
  const esp_partition_t* partition_ = nullptr;
public:
  bool begin() {
    // Custom subtype in a dedicated partition table; never use NVS/OTA/app.
    partition_ = esp_partition_find_first(ESP_PARTITION_TYPE_DATA,
        static_cast<esp_partition_subtype_t>(0x40),"pcstats");
    return partition_ && partition_->size == 0x0F0000;
  }
  size_t bytes() const override { return partition_ ? partition_->size : 0; }
  bool read(size_t offset, void* dest, size_t length) override {
    return partition_ && offset+length<=partition_->size &&
           esp_partition_read(partition_,offset,dest,length)==ESP_OK;
  }
  bool write(size_t offset, const void* data, size_t length) override {
    return partition_ && offset+length<=partition_->size &&
           esp_partition_write(partition_,offset,data,length)==ESP_OK;
  }
  bool eraseSector(size_t index) override {
    return partition_ && (index+1)*pcstats::LOG_SECTOR_BYTES<=partition_->size &&
           esp_partition_erase_range(partition_,index*pcstats::LOG_SECTOR_BYTES,
                                      pcstats::LOG_SECTOR_BYTES)==ESP_OK;
  }
};
