> **V1 repository note:** PC Stats remains version 0.2.0. Use the current 0.3.6 sensor service supplied by the [main EmojiPad project](../README.md); it retains the 0.3.4 identity and multi-display capability described below. Use Service only setup when no full pad is needed. The hardware-specific display-only flashing instructions still apply. N-board physical validation is pending.

# EmojiPad PC Stats — v0.2.0 (display-only firmware)

A third firmware flavour alongside the full C and R versions, based on the
working 10.16A/10.16A-R firmware with the Stage 11E telemetry identity update. This is a **separate
PlatformIO project**, not an overlay or replacement for that source tree.

## What it does

Boots directly to the six system status gauges on the full 480×272 panel:
CPU temperature, CPU load, RAM usage, GPU temperature, GPU load and VRAM use.
CPU and GPU model names are shown above the two rows. Intel is blue, AMD
is red and NVIDIA is green; unidentified adapters use grey. CPU/RAM and
GPU/VRAM gauges share their respective vendor colours. Temperature warning
numbers remain amber/red, independently of vendor colour. No navigation, touch,
emoji, keyboard/mouse emulation, macro engine, Stream Deck protocol, SD card,
Wi-Fi, Bluetooth, preferences, or calibration is used. All rendering is on
the ESP32. No video stream or desktop extension.

The Rust sensor service 0.3.4 provides the original numeric feature-only
USB HID frames, plus optional hardware identities. The older service 0.3.3
works with numeric values alone. No tray, Studio, OBS,
device approval, profile, or SD assets need to be installed/loaded for this
display to work. The service may already be installed through the full suite;
update to 0.3.4 from the companion Stage 11E source for names/colours
and simultaneous displays, then simply leave it running. Driver selection remains entirely on the PC
(PawnIO when configured/available, otherwise the existing driver-free path).
Windows' own HID driver is sufficient for the display itself.

| Board | Touch hardware | Target |
|---|---|---|
| JC4827W543N | None | pcstats |
| JC4827W543R | XPT2046 (ignored) | pcstats |
| JC4827W543C | GT911 (ignored) | pcstats |

One binary for all three, **provided the board has the same NV3041A 480×272
QSPI LCD, GPIO layout and ESP32-S3 N4R8 (4 MiB flash / 8 MiB octal PSRAM)**.
The 10.16A display pins/clock, LVGL 9.6.0, Arduino_GFX 1.6.9 and pioarduino
55.03.312 platform are reused. N/R/C label alone is not a guarantee that
a different hardware revision has the same display controller. Verify your
module/PCB revision, especially the untested N board.

## Build on Windows

Extract the ZIP to a new folder. Open PowerShell in the folder containing
platformio.ini. With PlatformIO installed (VS Code is fine):

```powershell
Unblock-File .\Build-PCStats.ps1
.\Build-PCStats.ps1
```

This discovers the same PlatformIO installation used by full EmojiPad and
**builds only**. It prints the exact firmware.bin byte size. Standard
PlatformIO CLI equivalent: `pio run -e pcstats`. Build for an upside-down
mounting using `-Flipped` or environment `pcstats_flipped`. There is no
touch-based rotation setting. The output is in the corresponding .pio/build/
directory. The normal 3 MiB app partition layout is retained to avoid needless
layout changes when converting a board.

## First flash / return to full firmware

No normal runtime USB COM port, no tray maintenance protocol and no
software-triggered bootloader are exposed by this firmware. This is a
deliberate reduction of functionality and USB attack surface. Use physical
ROM download mode for **every** upload.

1. Build before flashing. Disconnect other ESP32 boards (including Mini-IPMI)
   to avoid confusing the ports. Stop any process using the target board's ROM
   COM port. Keep the sensor service running if it uses the tested safe
   registered-device-only configuration (`mini_ipmi_enroll=false`).
2. On the target board hold BOOT, briefly press/release RST (or connect power
   while holding BOOT), then release BOOT. Identify its ROM COM port in Device
   Manager. Do not guess, and do not use a port belonging to PC Control.
3. Use the actual ROM port in place of COM12 (example):
   ```powershell
   .\Build-PCStats.ps1 -UploadPort COM12
   ```
   Or `pio run -e pcstats -t upload --upload-port COM12`.
   For an inverted mounting include `-Flipped` when uploading.
4. Reset normally (BOOT released) or unplug/reconnect after completion. The
   display enumerates as a vendor HID device named EmojiPadPCStats, not as a
   keyboard, mouse or COM port. Windows may take a few seconds to discover it.
5. To go back to the full EmojiPad, enter ROM mode again and upload the
   original **matching C or R** full firmware with PlatformIO or the original
   verified board-specific factory image. Do not use the ordinary app-only
   .epfw updater on PC Stats because there is no board-ID/bootloader handshake.

The full commissioning upload writes the normal bootloader/partitions/app
layout. Back up any existing board data before converting. It is not an
erase-all operation, and the display firmware doesn't mount or write the SD
card, but this is not a guarantee of preserving previous factory settings.
No .epfw/.epfactory package or installer change is provided in this preview.
No precompiled binary is provided; compile locally first.

## Operation

- Waiting for sensor service: initial boot and up to 15 seconds without data.
- Live: gauges display real current values. Missing readings show N/A; a valid
  zero is not treated as missing. RAM/VRAM are percentages, matching the
  existing firmware. No invented or extrapolated sensor values.
- Telemetry disconnected: after 6 seconds without a well-formed report, the
  gauges clear to N/A.
- Standby: after 15 seconds without a report, turn off the LCD backlight, even
  if USB power stays on when Windows shuts down or sleeps.
- Resume: the next fresh report restores the screen automatically, with no
  touch or tray interaction. A well-formed all-unavailable report still
  indicates a live service, and shows "No sensors available".

The one-slot queue replaces old readings with the newest report. The main
loop checks its queue every 50 ms; it redraws only changed values/state and
does no rendering with the backlight off. No separate display refresh task,
animations or image cache are created. The small LVGL UI shares the previous
working PSRAM allocator and DMA display transfer path. Total flash/RAM
savings need to be measured on the built firmware, not assumed.

## Service compatibility and limitations

The original E3 v1 numeric protocol is unchanged: usage page FF00 / usage
51, report ID 21 (hex), feature length 16 bytes (17 with report ID), and
EPTM capability. No input/output reports. The optional E4 v1 metadata
extension is negotiated by N/1 in the capability response and delivers
bounded CPU/GPU names and vendor codes. Names are sent on connection or
change and refreshed every 60 seconds, without extra sensor sampling.
Metadata does not count as a heartbeat. Old-service compatibility is
preserved; without fresh names, titles are CPU/GPU and arcs are neutral.

The prototype retains PID 81E1 and VID 303A. A formally allocated or
authorised USB VID/PID must be settled before public distribution.

Service 0.3.4 broadcasts the same snapshot to up to eight verified HID
telemetry collections, so a normal EmojiPad and PC Stats can coexist.
The older 0.3.3 service supports only one HID collection at a time.
Mini-IPMI can continue on its registered separate serial connection.
Use 0.3.4 from the full Stage 11E archive (sensor-service directory).
No tray/Studio process is required for the dedicated display.

No network graphs, fan speeds or other extra numerical sensor values
are added in this update.

## Test checklist

1. Start with one C or R board and no SD card, using its native USB port.
   Confirm the six gauges occupy the screen with no tabs or calibration.
2. With all tray/Studio processes closed, start the updated Rust sensor
   service (`emojipad=true`). Check that the readings match its live host
   sensor data. Test GPU/temperature unavailable behaviour where applicable.
3. Stop only the sensor service. At about 6 seconds check readings clear;
   at about 15 seconds confirm the backlight actually goes off.
4. Restart the service, then suspend/resume Windows and test a shutdown with
   USB standby power. Confirm display wakes on the next packet.
5. Plug/unplug the device with service running; repeat on the other R/C
   model and on N hardware when available. No touch calibration should run.
6. Test CPU/GPU names and colours; plug in a normal EmojiPad alongside PC
   Stats and verify both update independently with service 0.3.4.
7. In the PlatformIO output record RAM/flash usage and confirm no SD card is
   required. In Windows check that the sensor service is the only EmojiPad
   process needed; record memory/CPU alongside the original suite.

Portable C++ tests:
```sh
sh tests/run_tests.sh
```
These cover the original packet parser, sensor validity, stale readings,
startup, sleep/wake and clock wrap, bounded identity assembly and vendor
colours. PlatformIO ESP32 compilation and
real-board USB enumeration/LCD testing still need to be performed.

Hardware reference: https://www.guition.com/icms/upload/fb081940d6fc11f09850077a33e1404f/FTPData/UEditor/file/2026121/1768961095791/JC4827W543%20Specifications-EN.pdf
Known LCD pinout: https://devices.esphome.io/devices/guition-jc4827543c/
