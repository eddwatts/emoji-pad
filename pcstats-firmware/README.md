# PC Stats Display v0.6.3-preview.2 — graphs, touch calibration and persistent flight recorder

**Source update** based on the v0.5.1 build-fix package. The original six-reading HID packet remains unchanged. Three optional metadata messages (hostname, UTC, cable temperatures) require the updated Rust service. The existing USB HID + CDC composite device and all six gauges remain.

## Changes in v0.6.3-preview.2

- Correct LVGL 9.6 chart styling: hide all individual sample circles using
  LV_PART_INDICATOR, and retain a 2-pixel LV_PART_ITEMS series line.
  Tap-to-inspect retains the selected raw reading and vertical cursor.
- Includes the v0.6.3 cable-fault indication, advisory cable-imbalance warning,
  calibration, peak-preserving temperature bins, nominal 1 Hz jitter tolerance,
  and flash-journal recovery/CSV export improvements. Use PCStatsSensorService
  0.3.10 for current optional metadata.
- Partition layout and existing log record size are unchanged. Export existing
  CSV history before updating; older firmware does not recognise the new cable
  fault/gap event kinds. Physical graph rendering still needs testing.

The standalone firmware repository is the canonical source:
[PC Stats Display](https://github.com/eddwatts/PC-Stats-Display).
See its [current optional telemetry protocol](https://github.com/eddwatts/PC-Stats-Display/blob/main/docs/OPTIONAL_TELEMETRY_PROTOCOL.md).

## Changes in v0.6.2

- Replace the top-left PC STATUS heading with the Windows hostname when available. Status and NEW RUN/CAL controls now share the top-right header.
- Show optional Mini IPMI GPU cable A/B temperatures in two small GPU-row buttons; tap either to open its 10-minute to 12-hour history graph. The buttons are hidden individually until a valid reading is received, and vanish when telemetry is stale (5 seconds).
- Host sends optional E5 hostname, E6 UTC milliseconds and E7 two-channel cable data over the existing HID feature report ID. The six standard E3 readings are unchanged.
- The dedicated flash journal retains version-one 20-byte records. Cable readings are recorded as separate 20-byte records at approximately 15-second intervals (rather than doubling every 1-second write). UTC is written as a time-anchor record approximately every 60 seconds.
- `getcsv` appends `gpu_cable_a_c`, `gpu_cable_b_c`, and `utc_epoch_ms` columns. The UTC field is empty until the service supplies a valid clock. Older flash records remain readable.
- A missing Mini IPMI or disabled/stale temperature sensor hides its cable button and produces blank cable CSV fields, not zero temperatures. Since v0.6.3, configured faulty sensors instead show a FAULT indicator. Mini IPMI protection remains independent.


- **Fix wrongly selected gauge on JC4827W543R:** the original six gauge
  IDs and their on-screen positions were correct in code, but the resistive
  XPT2046 calibration was only provisional. A mismapped touch coordinate can
  click a *different card* (for example CPU TEMP can open VRAM). We have
  added a **CAL** button to the main screen and an independent `calibrate`
  USB CDC command. Four calibration targets at top-left, top-right,
  bottom-right, bottom-left fit a full affine transform. The fit can correct
  reversed/swapped touch axes and mild skew. On successful completion the
  calibration is saved to the existing ESP32 NVS partition and restored on
  reboot. If the computed fit is poor, old calibration is kept and the wizard
  requests another pass. No PC Rust service changes are necessary.
- **Graph opens showing the last 10 minutes.** The buttons now offer
  **10m, 30m, 1h, 3h, 6h, 12h**. This is only a *viewing range*;
  the 12-hour PSRAM history and ~13.5-hour flash circular log are unchanged.
- `getcsv` still returns the entire persistent journal, including past boots,
  irrespective of the graph range. A new export or new run is not triggered
  by opening a graph.
- Added host-side calibration tests for normal, mirrored and swapped axes,
  invalid input and corruption, plus syntax checks of the touch code for
  all three R/C/N configurations.

### First-time resistive calibration

1. Flash the **R** firmware (`.\Build-PCStats.ps1 -Board R -UploadPort COM12`, replacing COM12).
2. Tap **CAL** in the top bar. If calibration errors prevent reaching it,
   open the ESP32 **run-mode COM port** and send `calibrate` followed by Enter.
3. Touch each yellow `+` in the order shown, **holding it briefly and lifting
   your finger between targets**. For best accuracy use a stylus.
4. Return to the main display and verify that each of the six gauges opens
   the corresponding graph. Calibration is stored in NVS and survives resets.

Additional USB CDC commands (not during a CSV export):

- `touchinfo` — report whether calibration is stored, and the *last seen*
  raw X/Y and mapped screen X/Y. Useful if a tap still selects the wrong card.
- `cancelcal` — cancel the current wizard without changing saved calibration.
- `touchreset confirm` — remove the saved calibration and restore provisional
  mapping. Recalibrate after changing display orientation.

The N/no-touch and C/capacitive touch logic are preserved. If the resistive
controller itself returns intermittent bad data, calibration may not fix it;
`touchinfo` can help diagnose the remaining problem. **Calibration has not
been verified on physical hardware.**

## Build fix in v0.5.1

- Renamed the internal telemetry identity constants from `NAME_MAX` / `NAME_CHUNK` to `IDENTITY_NAME_MAX` / `IDENTITY_NAME_CHUNK`. Recent toolchains define `NAME_MAX` in their system limits headers, which caused the error `expected unqualified-id before numeric constant` in `src/telemetry_identity.h`.
- No changes to the sensor packet format, USB interfaces, persistent flash journal, touch graph, or COM commands.
- The `USB_VID` / `USB_PID` redefinition and LVGL deprecated-function messages in the supplied build log are warnings, not the cause of the build failure. This patch does not change USB enumeration configuration.

## What is new

- **12 hours in PSRAM** at up to 1 sample/second: 43,201 timestamped samples x 24 bytes = **1,036,824 bytes**. Sensors keep recording while the graph is open. Reports spaced less than 900 ms apart are coalesced to tolerate nominal 1 Hz scheduling jitter. No PC-side changes.
- **Touch graphs** on R (XPT2046 resistive) and C (GT911 capacitive): tap a gauge, choose **10m, 30m, 1h, 3h, 6h, 12h**, tap the chart to inspect a real reading, tap the upper-right **X** to return. The 12-hour graph uses 241 display points (3 minutes per bin), but point inspection searches the original 1-second samples. Full graph refresh is limited to once every five seconds to preserve responsiveness.
- **Power-loss-tolerant circular log** in a dedicated **960 KiB flash partition**. Each sensor snapshot is recorded in a compact 20-byte entry with a CRC16 checksum, and each 4 KiB sector has a sequence-numbered CRC32 header. The partition holds up to **48,720** records, equivalent to approximately **13.5 hours at 1 Hz** for base readings alone; the optional cable and UTC records use some additional space, with cable writes rate-limited to ~15 seconds. Older sectors are erased and reused automatically; no bulk erases during ordinary operation.
- A **telemetry_lost** marker is recorded when incoming reports time out and a **telemetry_resumed** marker appears when they return. This is useful for distinguishing a PC-service hang/restart from an ESP32 reboot. A **BOOT event** is written on ESP32 startup, including the ESP32's numeric reset reason (`esp_reset_reason()`). Data from before an ESP32 reboot/power cut is retained in flash. Corrupted or partially written records are rejected at recovery, which skips a torn tail rather than rewriting it.
- A **NEW RUN** button on the R/C main screen asks for confirmation before starting a fresh logical recording. Old-generation records are *hidden* immediately and reused as flash wraps; no 960 KiB wipe or long frozen display. **Export your old data first**. On the N/no-touch board, use the serial command `newrun confirm` instead.
- `getcsv` now exports **the persistent flash log**, including previous boots, rather than only the current boot's RAM ring. It uses an ~951 KiB PSRAM snapshot assembled in small steps while the HID/UI remain active, and ends with an **`export_end` CSV row** so the Windows downloader can reject incomplete captures.

## IMPORTANT: flash partition and existing files

This uses an ESP32-S3 **N4R8: 4 MB flash, 8 MB PSRAM**. The application stays at **0x10000, size 0x300000** (the same location/size as `huge_app.csv`). The former **SPIFFS** region at **0x310000–0x3FFFFF** is relabelled `pcstats` with a private data subtype (`0x40`).

**Logging WILL overwrite any previous filesystem data in that area.** Back up anything you need before flashing. If you switch back to the full EmojiPad firmware, restore its original partition table/filesystem as needed. Do not use this build on a different flash-size module or on a device whose 0x310000 region must be preserved. This software does **not** automatically back up or preserve an existing SPIFFS partition.

The `partitions.csv` file is supplied with the project and is selected by PlatformIO. A firmware-only upload that does not also update the board's partition table will disable persistent logging (and display `FLASH LOG ERROR`). **Use the provided PlatformIO build/upload workflow**, not an app-only OTA update. Flashing is an explicit action; building does not upload.

## Why use a raw flash journal?

Logging 1 sample/second would be expensive for NVS or repeated file rewrites. This journal writes each 20-byte sample once and erases a sector only when the ring advances. At full 1 Hz, a sector is erased approximately once every 13.5 hours (around 650 erase cycles per sector per year), **not once per sample**. Actual flash lifetime depends on the chip, environment, and whether other firmware writes to the same area. Not a substitute for a backup.

If power fails *during* a 20-byte write, only that incomplete entry is at risk; already committed records remain readable. An ESP32 reset reason can help distinguish watchdog, brownout or software resets. **A crash may not leave a final crash marker**, because the processor can stop before another write; look at the last sample followed by the next boot event.

## Timestamp limitations after a reboot

The logger records ESP32 uptime and boot markers. When the service sends UTC anchors, `getcsv` reconstructs `utc_epoch_ms` for readings on the **same boot**. Unsynchronised readings have blank UTC cells. It cannot measure how long power was absent between boots, nor infer missing samples during an outage. See `docs/OPTIONAL_TELEMETRY_PROTOCOL.md`.

## CSV export

The composite USB device still exposes HID telemetry and a separate CDC serial COM port. Open the **run-mode** COM port at nominal 115200 baud, DTR enabled, send `getcsv` followed by CR or LF. It sends only a CSV header, record rows and a final `export_end` row. Example:

```csv
run,boot,event,uptime_ms,reset_reason,cpu_temp_c,cpu_load_pct,gpu_temp_c,gpu_load_pct,ram_pct,vram_pct,gpu_cable_a_c,gpu_cable_b_c,utc_epoch_ms
1,1,boot,120,1,,,,,,,,,
1,1,sample,1000,,53.4,18.0,42.1,6.3,37.2,20.1,,,
1,2,boot,60,9,,,,,,,,,
1,2,sample,900,,48.0,3.0,39.5,1.0,36.0,19.5,,,
1,2,export_end,,,,,,,,,,,
```

Values are one decimal place (temperatures °C, percentages for others). Missing sensor values are empty fields; boot/new-run/telemetry event/export-end rows have blank sensor fields. `reset_reason` is the numeric ESP-IDF enum result; for example, 1 means power-on reset and 9 brownout in the usual ESP32 IDF enum. Verify codes against the version of ESP-IDF on your build when diagnosing unusual resets.

### Windows downloader

```powershell
.\Export-PCStatsCsv.ps1 -Port COM12 -OutputPath .\PCStats_Incident.csv
```

It validates the full CSV structure and the `export_end` marker before saving. A physically disconnected or frozen device will not generate a misleading “successful” CSV. The existing Rust sensor service needs no change, although Windows may assign a new COM number when the USB composite device re-enumerates.

### Starting a new recording

On R/C touch models, tap **NEW RUN → NEW RUN** on the confirmation dialog. This hides the previous run; export first. If you have a non-touch N model, send:

```text
newrun confirm
```

The COM port replies `OK NEW_RUN` or an error. Don't request a new run during an active CSV export. New Run changes the journal generation; it **does not securely erase** old physical flash contents and is not a privacy wipe.

## Build targets

| Board | Controller | Build |
| --- | --- | --- |
| JC4827W543N | no touch | `./Build-PCStats.ps1 -Board N` |
| JC4827W543R | XPT2046 | `./Build-PCStats.ps1 -Board R` |
| JC4827W543C | GT911 | `./Build-PCStats.ps1 -Board C` |

Add `-Flipped` for 180° orientation. Or use `pio run -e pcstats_r` with your PlatformIO/pioarduino toolchain. Upload explicitly by passing `-UploadPort COMxx` to the script and putting **this board** (not Mini-IPMI) into ROM boot mode. On R boards the fallback mapping remains provisional until the one-time **CAL** wizard is completed (see `src/touch_input.h`).

## Testing and caveats

Run `sh tests/run_tests.sh` to execute portable C++ tests. The new flash tests emulate NOR erase/program semantics, reboot from saved bytes, a torn write, reset reason markers, starting a new generation, and wrap-around after more than 97,000 samples. These **host-side tests passed**, including the four-corner touch maths. No ESP32 PlatformIO toolchain or physical R/C/N display was available in this environment, so the actual embedded binary, power-cut behaviour, LVGL touch interactions, and Windows USB CDC export are **not hardware-verified**. Test the intended R/C board and export an actual CSV before trusting the log for incident diagnosis.

**If the flash log reports `FLASH LOG ERROR`, data is not being durably recorded.** Do not assume the stored logs are complete. We have intentionally not altered your PC sensor-service code, VID/PID, E3 sensor packets, E4 identity packets, or USB HID configuration.

## Temperature units (display only)

PC Stats uses **Celsius by default**. To change the displayed unit, connect to the
PC Stats **USB CDC serial port** (not Mini IPMI's) and send one line:

```text
fahrenheit
```

Return to Celsius with `celsius`; query the saved setting using `units`.
The response is `OK FAHRENHEIT`, `OK CELSIUS`, or `UNITS ...`.
The preference is stored in ESP32 NVS and survives reboot.
The CPU, GPU and available GPU cable temperatures, including their graph labels,
use the selected unit. All readings transmitted by the service, safety checks,
flash records, and CSV fields (`*_c`) remain in **0.1 degrees Celsius**.
`getcsv` continues to return pure CSV unaffected by the unit setting.
The service and display invalidate optional cable readings after **5 seconds**
without a fresh Mini IPMI measurement; unavailable cable buttons do not appear; a fresh configured sensor fault is shown explicitly.
