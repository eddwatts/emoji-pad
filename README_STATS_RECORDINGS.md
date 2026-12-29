# EmojiPad recordings — firmware 10.17.5 / Windows 0.11.12 source preview

Full EmojiPad C/R only. Shared PCStatsSensorService stays at **0.3.10**.
PC Stats Display, PC Mini IPMI and the display-only firmware mirror are unchanged.

## Changes

- Preserve the on-device PSRAM graph windows (10m/30m/1h/3h/6h/12h), line-only plots,
  temperature peak-preserving bins and temperature units. Tolerate 100 ms of
  sampling jitter without losing the 12h time window: the ring now holds
  22,737 slots (~533 KiB) at its fastest sampling interval, up from 21,601.
- Optional GPU cable A/B temperatures follow E7 valid/fault bits independently.
  Faults show red; a persistent imbalance shows orange with an exclamation mark.
  Default absolute difference threshold 15 C; a user-calibrated baseline sets
  max(15 C, baseline + 8 C), with 10-second persistence and 3 C hysteresis.
  This is advisory only, never a thermal shutdown or IPMI control.
- Automatic 2-second nominal SD telemetry recording (1.9s minimum), buffered
  for 60 seconds from the oldest unwritten sample. Combine up to 32 rows
  into a single bounded 4 KiB append; flush and close once per batch. Normal
  traffic should need roughly one append per minute (about 1,440 per day,
  rather than ~5,760 at the old 15-second schedule). A busy/large backlog
  may need multiple appends, and UTC midnight switches to a different file.
  The existing 256-row queue is retained, with an additional 4 KiB staging
  buffer to reduce individual SD write calls.
- A six-second core telemetry timeout marks the PC unavailable. Telemetry
  loss/resume, cable faults/clears and cable difference warnings/clears
  record separate event rows and latch an emergency flush, draining the
  complete buffer across multiple batches and day boundaries. Explicit
  invalid telemetry may trigger loss sooner. No repeated samples or
  repeated empty writes while disconnected. The same emergency behaviour
  applies when the queue reaches its high-water mark.
- While independently powered, a PC crash or shutdown therefore preserves
  the buffered readings preceding it, provided SD is present/writable.
  A pad power loss can lose the last minute (or longer if SD access was
  deferred). Faults during binary CDC transfer may write between commands
  when no cache file is open; otherwise they remain latched until safe.
  No retention deletion or reset during a CDC recording snapshot.
- A firmware update requests buffer drainage, with a bounded five-second
  maximum wait before normal ROM bootloader entry. A failed/busy SD card
  must not leave firmware recovery stuck.
- Separate directory /emojipad-stats-v2: one CSV per **UTC calendar day** (day
  number since 1970 in filename), one bounded day00000.csv for unsynchronised
  data. UTC anchors expire after 125s; no clock means no automatic age pruning.
- Retention options 1, 7 (default), 30 calendar dates including today: not
  rolling 24-hour intervals. The selection is persistent via NVS statsDays.
  Only valid recognised daily files older than the selected number of days
  are pruned, one removal per loop, using a fresh PC UTC time anchor.
  Unsynchronised CSV is capped at 16 MiB and not age-pruned. Each daily file
  is likewise capped at 16 MiB. A limit or full SD may result in gaps.
- CSVs record boot ID, uptime, UTC milliseconds (blank when unknown), six core
  readings and two cable readings, plus event and event_value. Values are
  Celsius and percent, regardless of screen units. In event_value, cable
  fault/clear values are the resulting fault mask (A=1, B=2), cable gap values
  are tenths Celsius, other events use zero. Segment is the UTC day number.
- Legacy /emojipad-stats-v1/logNN.csv files remain untouched even by New run
  and are readable directly from the SD card. They are not listed in Studio.
  New run clears RAM and validated v2 files only, after confirmation. No
  formatting, no partition changes, no new SD mount, no alteration of decks.

## Studio Recordings

1. Update the full C/R pad with application-only firmware 10.17.5. Do not
   erase the card or flash settings merely to upgrade.
2. Exit Studio and Tray, then rebuild both at 0.11.12; leave service running.
3. Connect and verify the pad using Tray as usual. Open Studio > Recordings >
   Refresh recordings. Pick a UTC date (or Unsynchronised), then Download CSV.
   Open folder opens %LOCALAPPDATA%\EmojiPadRustPreview\stats-history.
4. Choose SD retention and Apply retention. Reductions require confirmation.
   Give the device time to prune and refresh the list again. Expand retention
   before data ages out; a longer selection cannot recover deleted files.
5. Calibrate/clear the cable baseline on the same page. Calibrate with both
   sensors live, healthy and thermally stable.

Studio does not independently open a COM port. Requests carry the verified
connection epoch and are serialized by the existing Tray CDC worker and
publication lock. A new firmware capability bit gates history operations.
Old firmware responds safely as unsupported; no new service required.
The updated firmware advertises explicit flush support; Studio flushes before Refresh recordings or Download CSV. Earlier 10.17.5 previews without this capability can still export committed rows. The binary replies include length and CRC32 per chunk. Downloads are bounded
to 16 MiB / 240 seconds; only a complete, header- and row-validated file ending at a row
boundary is renamed from .partial to .csv. Files have unique names rather
than overwriting previous downloads. During transfer, firmware queues new
rows (256 max); telemetry continues on HID. Normal timed writes resume after
release; emergency append-only writes are allowed between commands if no cache
file is open. The exported size is captured after the explicit flush, so the
download is a stable prefix of the day file even if more rows are appended
afterwards. A busy SD cache may require retrying Refresh/Download.

Power-loss or write errors: a conflicting header or incomplete last row is
not silently overwritten; the logger indicates SD error. Valid files can
still be listed and downloaded; a malformed or incomplete row is rejected by the
download verifier. Keep the original card or copy it before using New run.
The downloader validates CSV column count, date, numeric fields, event names and transport CRCs.

## Build and validate locally

Application source and host tests only: no release firmware, no installer
binary here. From C:\pc-mini-ipmi\github\rel\EmojiPad after applying the source:

    .\tools\Update-RecordingRelease.ps1
    .\firmware-source\Build-FirmwarePackage.ps1 -WebFlash
    .\Build.ps1 -RefreshLocks

The WebFlash switch uses your existing modified build wrapper and
ESP32-Web-Flasher-Live checkout; stages but does not publish. Test first.
The version helper changes only existing installer version/stamp strings.
For a full installer instead of the local bin executables, use:

    .\Build-Installer.ps1 -RefreshLocks -ReleaseRepo eddwatts/emoji-pad -SensorServiceRoot "C:\pc-mini-ipmi\github\rel\PC-Stats-SensorService"

Do not use -ReusePayload on this revision. Verify git diff before commit;
Cargo.lock changes are expected after refreshing locks. Keep your existing
shared-service and WebFlash wrapper changes. Your source README may still
need the version numbers/recording link updated; the project-specific notes
above supersede the old v1 history section.

Host firmware tests executed here: sixty-second batching/write counts, six-second loss transition, emergency draining, wrap, date boundaries, legacy preservation, stats/CSV and graph bins, EPD1 CDC emulator
(including history list/read, CRC, bounds, invalid retention), macro,
deck, identity, resistive, telemetry, swipe and view tests. Actual ESP32 C/R
target builds and Rust MSVC/Slint/Windows installer builds were not available
in this workspace and must be run locally.

## Physical acceptance tests before publishing

- C/R flash and boot, EmojiPad/deck/macros and status page unchanged; 12h graph
  scale with no dots, normal telemetry and cable freshness.
- Record a few minutes, refresh Studio, download today, compare CSV to display.
  Verify previous exports are not overwritten; open folder works.
- Record for 59 seconds and check no ordinary append; after 60 seconds check that the buffer commits. Before the next minute, stop the telemetry service while keeping the independently powered pad alive: the CSV should flush on the six-second loss transition, then record recovery. Observe loss/resume CSV events;
  induce a known disconnected cable sensor or safe temperature difference,
  observe red fault or orange advisory. Do not deliberately overheat hardware.
- Update retention to 30, reboot, verify persistence; reduce to 1 only with
  expendable recordings. Verify older v2 files are removed, legacy and asset
  files unchanged. Test on a card with an actual midnight boundary.
- Download while changing pad pages; verify no deck or HID corruption and
  logging resumes. Unplug during export: no completed CSV should appear.
  Test a full day download for throughput/timeout, and test card removal.
- Test full firmware, installer packaging and subsequent application-only
  updates before publishing via the existing WebFlash -Publish workflow.
