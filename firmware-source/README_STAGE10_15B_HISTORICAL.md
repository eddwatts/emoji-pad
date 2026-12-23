# EmojiPad firmware 10.15B — macro prompts and visible page reporting

**Firmware source and build tooling, not a precompiled release.**

Built on the tested 10.15A firmware. Changes:

- EMAC v4: prompts with an explicit default and long-press policy use that
  default on a tap. Hold and release the deck button to ask for an override
  for this run only. Always-prompt blocks continue asking on each run.
  Prompts without a default continue asking. EMAC v1–v3 still execute as
  before. CDC CAPABILITIES advertises the new EMAC v4 capability bit.
- A deck page event reports the page actually visible to the user; page zero
  means no visible deck (emoji, favourites, clicker, status, display off or
  unloaded deck). Reports are deduplicated; a failed send is retried and
  a reconnect requests the current state.
- Rust Stage 10B (0.10.3) is the matching tray and Studio release. It supports
  EMAC v4, explicit upgrade of existing saved long-press sources and the
  new visible-page event. Earlier clients do not acquire these features
  merely by flashing firmware.
- No board, partition, bootloader, SD storage layout or sensor service changes.

## Build an .epfw package on Windows

Extract to a new directory. From its root, run:

```powershell
.\Build-FirmwarePackage.ps1
```

PlatformIO must be installed (the VS Code PlatformIO installation is detected
in the usual user directory even if pio is not on PATH). Python 3.8+ is required.
The build uses the existing pinned board configuration under firmware/.
It compiles only, without attempting upload, and creates:

    releases\EmojiPad-JC4827W543C-10.15B.epfw

Alternatively, build in VS Code by opening the firmware/ folder as a PlatformIO
project and clicking Build, then package the existing output:

```powershell
.\Build-FirmwarePackage.ps1 -PackageOnly
```

Cross-platform equivalent: python Build-FirmwarePackage.py (or pass
--package-only). If needed, use -PlatformIO with the path to platformio.exe
or -Python with the path to your Python executable.
The output version is automatically read from firmware/include/firmware_build.h
and must appear in the compiled application. An oversized application, invalid
layout or stale build stops packaging. A failed attempt preserves an existing
valid package, so don't mistake it for a freshly produced one.

The package contains only firmware.bin, partitions.bin (for comparison, **not**
flashing), and a manifest with exact board/layout, version and SHA-256 hashes.
No bootloader or merged flash image is packaged. The packaging script uses the
same validation code as the Rust Stage 10A's existing verified flash helper.
Checksums detect corruption or changes, but do not authenticate a publisher;
use only your own locally compiled or otherwise trusted packages.

## Storage

- Internal flash: 4 MiB.
- Single application partition: 3 MiB (3,145,728 bytes), offset 0x10000.
- PSRAM: 8 MiB, volatile working memory, not persistent firmware storage.
- SD card: optional, independent deck/cache storage. Existing CDC SD_STATUS
  (0x19) gives availability and total MiB and SD_CAPACITY (0x1A) gives free and
  total MiB when mounted. It contributes no space to the flash application
  limit, and is not reformatted, erased or written by the firmware updater.
  Stage 10A's package builder reports actual application binary size and
  remaining app partition space; live SD display belongs in Studio diagnostics
  using the existing CDC commands, not in the release package.

## Test with the Rust Stage 10B updater

1. Confirm the 10.15A (or other supported baseline) pad connects normally,
   then choose Device link > Firmware update / verify in Stage 10B Studio.
2. Select the newly built .epfw and check the board, serial and versions.
3. Select **No (verify-only)** first. It should reboot into ROM, check physical
   MAC, 4 MiB flash and matching partition table, then restart the existing
   firmware without writing flash. Record maintenance log and confirm the pad
   and sensor service still work. If validation fails, stop; do not flash.
4. Only when that works, repeat with **Yes (flash)**. Do not remove power or USB
   during the update. It writes/verifies only the app partition. There is no
   automatic rollback because the layout has a single app slot.
5. Check Studio shows firmware **10.15B**, the same USB serial and a new build
   timestamp. Verify deck pages and cached assets, local macros, telemetry,
   emoji typing, favourites and host-action resumption.
6. Keep a trusted original PlatformIO release/recovery method for the correct
   board in case a power or USB interruption requires manual recovery.

## Feature acceptance after flashing

- With Rust Stage 10B installed, open Device link and select **Upgrade saved
  long-press macros** if you already have saved macro sources with this option.
  Review the draft and publish the deck normally. No existing macro is silently
  converted. Newly assigned/edited macros use the extended format when the
  verified paired board supports it.
- Test a macro containing a long-mode numeric prompt with default 3. Tap:
  it should run with 3. Hold then release: it should ask; choose 5 and confirm.
  Tap again: it should run with 3. Try always, yes/no and choice prompts too.
- Test soundboard page warm-up and then switch to emoji/favourites/status or
  turn the display off. The tray should release unused cached sounds, and
  allow already-playing sounds to finish. Returning to the deck warms it again.
- Reconnect USB and publish a deck while a non-deck view is displayed; Studio
  must not report a cached/synced page as the actual visible soundboard.

## Tests

Run `python updater/test_make_package.py` and
`python updater/test_verified_flash.py` (synthetic images and mocked chip).
The inherited portable firmware regression tests can be run on a Linux
or WSL machine with a C++17 compiler: tests/run_test.sh,
tests/run_deck_test.sh, tests/run_macro_test.sh, tests/run_swipe_test.sh,
tests/run_telemetry_test.sh, tests/run_view_test.sh. No test fixture is a suitable flashable image.

The real PlatformIO firmware compile and actual device update must be performed
with the ESP32-S3 toolchain and physical hardware; no compiled image is included.
