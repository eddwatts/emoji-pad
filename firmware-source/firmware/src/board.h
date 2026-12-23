#pragma once
// ---- Guition JC4827W543 C / R pinout ----
// Confirmed against two independent sources: Arduino_GFX's ESP32_4827A043_QSPI profile
// and the ESPHome device page (devices.esphome.io/devices/guition-jc4827543c).
// Display NV3041A 480x272 IPS on QSPI
#define LCD_CS    45
#define LCD_SCK   47
#define LCD_D0    21
#define LCD_D1    48
#define LCD_D2    40
#define LCD_D3    39
#define LCD_BL     1
#define LCD_QSPI_HZ 40000000  // Arduino_GFX default; ESPHome runs this panel at 20 MHz — drop to that if you see noise
#define LCD_W    480
#define LCD_H    272

#if defined(EMOJIPAD_BOARD_C) && defined(EMOJIPAD_BOARD_R)
#error Select exactly one EmojiPad board
#endif
#ifdef EMOJIPAD_BOARD_R
// XPT2046 resistive, on the SAME SPI signals as the microSD socket.
#define TOUCH_XPT2046 1
#define TOUCH_XPT2046_SCK 12
#define TOUCH_XPT2046_MISO 13
#define TOUCH_XPT2046_MOSI 11
#define TOUCH_XPT2046_CS 38
#define TOUCH_XPT2046_INT 3
// No fixed rotation or raw range: four physical screen targets determine both.
#define TOUCH_XPT2046_SAMPLES 5
#else
// Touch GT911 on I2C (C variant), address 0x5D
#define TP_SDA     8
#define TP_SCL     4
#define TP_INT     3
#define TP_RST    38
#endif

// Arduino_GFX rotation 0 writes MADCTL 0xC0, the same as ESPHome's init. ESPHome then rotates the
// display 180 in software AND mirrors touch X+Y, which cancel out — so raw touch should line up here.
// If you mount it the other way up (gfx rotation 2), set both INVERT flags.
// Uncomment DEBUG_TOUCH, tap the corners and watch serial to work out which you need.
#define TP_SWAP_XY  0
#define TP_INVERT_X 0
#define TP_INVERT_Y 0
// #define DEBUG_TOUCH
// #define DEBUG_TIMING   // print page redraw time over serial on every page change

#define BOOT_BTN   0   // physical panic stop for the clicker (active low)

// ---- Host protocol (vendor HID, 63-byte payloads) ----
// Mirror of tray/EmojiPadTray/Protocol.cs — change both together.
#define PROTO_REPORT_LEN   63
// device -> host
#define MSG_FAV_INFO        0x07  // [type,ver,flags,count(u16),taps(u32),checksum(u32)]
#define MSG_FAV_CHUNK       0x08  // [type,ver,start(u16),n,checksum(u32),entries(6*n)]
#define MSG_FAV_ACK         0x09  // [type,ver,opcode,status,received(u16)]
#define MSG_FAV_GET_INFO    0x84  // [type,'I']
#define MSG_FAV_GET_CHUNK   0x85  // [type,start(u16)]
#define MSG_DISPLAY_POWER   0x87  // [type,0=off/1=on,'D','P']; command is event-driven
#define MSG_FAV_RESTORE     0x86  // [type,'B'/'D'/'C'/'X',data...] (only on explicit host sync)
#define MSG_DIAG_REPLY      0x06 // [type,version,resetReason,previous stage,current stage,flags,u32 fields]
#define MSG_DIAG_QUERY      0x83 // [83,D,I,A,G] host requests boot report
#define MSG_DECK_PAGE_SELECTED 0x05 // [0x05, page ID] visible deck -> tray; 0 = no visible deck
#define MSG_DECK_BUTTON    0x04  // [0x04, page (u8), button (u16 LE), event=1] + padding
#define MSG_EMOJI          0x02  // [0x02, n, cp0 (u32 LE), cp1 ...]
// host -> device, sent every 500 ms as a heartbeat
#define MSG_ENTER_BOOTLOADER 0xE0 // [E0, B,O,O,T, A5] software ROM-download request (maintenance only)
#define MSG_BUTTON_FEEDBACK 0x82 // [0x82, page, button(u16), state, length, tag<=14]
#define MSG_HOST_STATE     0x81  // [0x81, clickAllowed, maxCps*10 (u16 LE), flags]
#define HOST_FLAG_CLICKER  0x01  // parent has enabled the Mouse (auto-clicker) tab in the tray app
#define HOST_TIMEOUT_MS    3000

// TF microSD slot (SPI, independent of LCD QSPI bus; shared with R touch)
#define SDCARD_CS 10
#define SDCARD_SCK 12
#define SDCARD_MOSI 11
#define SDCARD_MISO 13
