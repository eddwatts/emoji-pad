# Full EmojiPad firmware — current 10.17.1 (C and R)

Both builds share the numeric 10.17.1 release with distinct board markers and the same 4 MiB / 8 MiB target configuration. Use the current [root README](../README.md) and [numeric firmware guidance](../README_STAGE11G_NUMERIC_FIRMWARE.md). Build both app-only packages from this folder using `.\Build-FirmwarePackage.ps1 -Board Both`; they are named EmojiPad-JC4827W543C-10.17.1.epfw and EmojiPad-JC4827W543R-10.17.1.epfw. The root factory build generates the installer-ready factory and update packages. The notes below describe the historical 10.16B generation; use current version numbers and package names.

# EmojiPad firmware 10.16B — dual JC4827W543 boards with host-loss standby

One source tree, two separate PlatformIO firmware targets. Both retain the
10.15B feature set (EMAC v4, visible-page reporting, USB HID/CDC, telemetry,
SD cache, macro engine and display power management). The existing capacitive
touch path is unchanged. No changes to the flash partition layout.

| Physical board | Touch | Environment | Running version |
|---|---|---|---|
| JC4827W543C | GT911 capacitive, I2C | jc4827w543c (default) | 10.16B |
| JC4827W543R | XPT2046 resistive, SPI | jc4827w543r | 10.16B-R |

Both build profiles target the **4 MiB flash / 8 MiB octal PSRAM ESP32-S3**
variant with NV3041A 480x272 QSPI display. Check your physical board/module
before first upload; other flash/PSRAM configurations need their own target.

The 10.16B status page displays hardware names and vendor-coloured gauges when
paired with sensor service 0.3.4 or newer. Older services remain compatible
with numeric telemetry, using neutral colours. See the parent Stage 11E README.

## Build both (Windows)

Extract into a fresh directory, then:

```powershell
.\Build-FirmwarePackage.ps1 -Board Both
```

Or build just the resistive model:

```powershell
.\Build-FirmwarePackage.ps1 -Board R
```

Default without arguments is C. PlatformIO must be installed; the script also
finds the usual PlatformIO VS Code installation. It builds only, never uploads,
and writes the separate validated files:

- `releases\EmojiPad-JC4827W543C-10.16B.epfw`
- `releases\EmojiPad-JC4827W543R-10.16B-R.epfw`

Use `-PackageOnly -Board R` to package an already compiled R environment.
Python equivalent: `python Build-FirmwarePackage.py --board Both`.
`-Output` is only allowed for a single board. A stale or wrong-target image is
rejected; a failed build can leave a previous valid package in place.
The Arduino CLI script remains C-only; use PlatformIO for R.

## First flash of the new R board

For a factory/other firmware device, use full PlatformIO commissioning
(upload, not app-only .epfw). Disconnect the existing C pad so it cannot be
mistaken for the target. Identify the new board's COM port, and if needed enter
ROM mode using its BOOT/reset controls. From the firmware directory:

```powershell
pio run -e jc4827w543r -t upload --upload-port COMx
```

Replace COMx with the actual R board's ROM COM port. This assumes the module
and partition layout above. A full commissioning upload can replace existing
firmware/partitions; back up any needed data first. Do not select the C target
for R, or vice versa. If using the VS Code PlatformIO project tasks, select
the task under **jc4827w543r**, not the default C target.

On first R boot, the LCD displays four inset crosses in order. Use a finger
or blunt stylus, press and hold each cross until it advances, then release
before the next cross. The calibration detects raw-axis reversal and swapping
automatically, maps to screen pixels, rejects inconsistent taps and saves the
four raw corners in NVS. It is separate from the rest of EmojiPad settings.
If invalid or interrupted, restart and retry; touch is disabled on the failed
boot instead of executing wrongly located button taps. Existing calibrated R
boards display a short 1.5 second commissioning message on restart. To redo
calibration, hold the physical BOOT button **after that message appears**,
not during reset (which can enter ROM). Release after the first cross appears.
Software 180-degree screen flip is applied after calibration.

During calibration normal deck actions are not active. Complete calibration
before testing USB connection; the host may time out and retry while initial
calibration is in progress.

## R hardware and implementation

| Signal | GPIO |
|---|---:|
| XPT2046 SCK | 12 |
| XPT2046 MISO | 13 |
| XPT2046 MOSI | 11 |
| XPT2046 CS | 38 |
| XPT2046 PENIRQ | 3 |
| microSD CS | 10 |

Touch shares the existing microSD HSPI instance and its data/clock wires.
LCD QSPI is independent. Both chip selects are initialized high before the
shared bus starts. The R driver uses a 2 MHz SPI transaction, active-low IRQ,
five-sample median and pressure validation. It's idle without a pen press;
the short sample window was chosen instead of the reference's 50 samples to
prioritize interactive response. There is no extra task or touch library,
and no 50-sample delay imposed on the C path. Single-touch only.

Reference: https://github.com/profi-max/JC4827W543_4.3inch_ESP32S3_board

## Normal updates

Use the matching Rust Stage 10D1 (0.10.6) tray, Studio and rebuilt standalone
updater helper. The old 10D host/helper should not be used for R maintenance.
Normal maintenance validates the running firmware's board identity against
manifest and embedded image board marker before reboot. R also requires the
R-specific bootloader command. ROM mode itself cannot identify touch hardware:
manual recovery requires checking the physical board label. ROM MAC, chip,
flash size and exact partitions are checked as before. Only the app slot is
written; NVS and SD are preserved. No automatic rollback. A checksum is not
a publisher signature. Use only your own trusted builds.

A first R calibration may take more than the post-flash verification deadline;
finish calibration and reconnect to inspect the running version if the update
reports that it cannot verify the running app. No automatic retry.

## Acceptance tests (physical devices)

- First R boot without SD, then with SD: calibrate, check every corner, all
  edges and centre, swipe, tap and hold; restart and check saved calibration.
- Test the 180-degree flip, wake-only touch and BOOT recalibration; no
  accidental deck/keyboard actions on calibration or wake.
- Sync a deck with icons and macros, watch SD capacity, reads/writes and
  visibly check touch during cache restore. Check no SD corruption or display
  glitches. Use a spare SD card for the first hardware test.
- Test telemetry, emoji, page events and EMAC v4 prompts on C and R.
- In new Studio verify both firmware variants, and try selecting the wrong
  package: it must refuse before reboot. Verify-only with the correct
  package, then flash only when satisfied.
- Check the original C board with the default build: no calibration screen.
- Compare CPU/memory and firmware size on your normal Windows/PlatformIO
  build; no full ESP32 build or physical verification has been performed here.

Portable tests: existing firmware test scripts plus run_resistive_test.sh
and Python updater tests. See README_STAGE10_15B_HISTORICAL.md for earlier
feature acceptance and storage details.
