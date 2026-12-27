# EmojiPad 0.11.11 / firmware 10.17.3 — stats history and temperature units

This source update builds on 0.11.10 / 10.17.2 (compiled, flashed and live
stats page verified by the project owner; SD recording still to be physically
tested). The shared sensor service source is the supplied **0.3.8 BuildFix
CableStale** version, retaining its Windows FILETIME/CRLF fixes. The bundled
standalone PC Stats firmware is the supplied **0.6.1** source with the
integration corrections described below. Tray and Studio logic are unchanged;
the desktop version metadata and installer payload generation have been updated.

## New in this revision

- Full pad C/R: tap the °C/°F button beside New run on the stats screen to
  switch all temperature gauges (CPU/GPU, optional cable A/B), chart scales
  and selected historic values. The selection is stored in the existing
  emojipad NVS namespace under statsUnit. Defaults to Celsius.
- Dedicated N/R/C PC Stats: use its supplied USB CDC commands `fahrenheit`,
  `celsius` or `units` (115200 nominal, DTR, newline terminator). Unit
  preference remains persistent via its existing pcstatsui/unit NVS key.
- Celsius is still the sole wire and storage format: no change to thermal
  warning thresholds, historical values, CSV field names, logs or partition
  layouts. A unit switch never resets recording.
- The service no longer forwards an optional cable reading after five seconds
  since receiving it from Mini IPMI. Display firmware independently expires
  E7 after five seconds since its last report; a newly received invalid bit
  clears that channel immediately on the next main-loop pass. Each visible
  cable button follows its own valid bit. The GPU heading uses the freed space.
  The normal host sampling cadence and the two independent timeout layers
  mean the time from a physical cable disconnect to visible disappearance
  need not be exactly five seconds.
- Both firmware variants apply the same optional-channel validity rule before
  recording and rendering, zeroing the now-invalid in-memory slots but never
  displaying or logging them as a valid zero. The standalone update also
  applies E7-only changes without waiting for a new E3 frame and clears a
  selected graph reading on a unit change.

## On the full EmojiPad (C and R)

- The telemetry tab appears only while core host readings are live, as before.
- The regular 40 px page-navigation bar stays visible. The stats page shows
  the hostname (when sent), the existing CPU/GPU model names, vendor colours,
  all six original gauges and optional GPU cable temperatures. Cable A/B
  buttons are independently hidden when the corresponding sensor is missing,
  invalid or stale. Optional metadata expires.
- Tap a gauge or cable button: graph defaults to 10 minutes. Choose 10m, 30m,
  1h, 3h, 6h or 12h, tap the plot for the nearest retained value, and close with
  X. The normal page navigation also closes the graph. Graphs update at most
  every five seconds while visible.
- The compact PSRAM graph ring records while you use any page; it is limited to
  **21,601 samples / 518,424 bytes (~506 KiB)**, with a two-second minimum
  sampling interval. If PSRAM cannot supply the ring, try a 10-minute ring
  instead (7,224 bytes); if that also fails, live telemetry and SD recording
  continue. Graph memory is allocated only after a live telemetry frame.
- The on-screen graph is for the current ESP32 boot; past boots' CSV rows
  remain available on the card. No historical rows are fabricated.
- New run asks for confirmation. With a ready SD log, it clears only the
  recognised stats log files and RAM history. With no ready logger, it clears
  only RAM history. Decks, emoji favourites, settings, assets and macros are
  unaffected. Export before clearing.

## SD logging

The full firmware uses the existing mounted SD filesystem, with a new separate
directory at the root of the card:

    /emojipad-stats-v1/log00.csv
    /emojipad-stats-v1/log01.csv
    ...
    /emojipad-stats-v1/log23.csv

No new partition, no internal flash telemetry journal, no reformat and no
second SD mount. The original /emojipad cache and its maintenance routine
remain separate. Recording is automatic when valid host readings arrive.
The SD log is a 24-segment circular recording (up to 900 readings or 30
minutes per segment, approximately 12 hours of continuous sampling).
A new segment is started after reboot, so frequent reboots or long pauses
can shorten the amount of active recording retained. Older segments are
replaced in sequence. This is a bounded recording, not an exact rolling
wall-clock deletion policy. At typical two-second cadence it uses only a
few MiB; the strict CSV line-size bound is under 4.2 MB of row data.

Each CSV has the same header and numeric segment ID; use segment IDs rather
than filenames to order segments. Rows include a boot ID, monotonic
uptime_ms, UTC Unix epoch milliseconds when the 0.3.8 service supplies a
recent clock, and all eight readings. Unavailable fields and unsynchronised
UTC are empty. Values are decimal °C or percentage. No filenames or CSV
strings come from the PC hostname.

The logger scans one reserved slot each loop, queues at most 32 records,
writes up to eight at once (normally about 15 seconds), and closes the file
before returning. SD operations are deferred while binary CDC transfers or
asset-cache operations are active. SD I/O is synchronous at the card driver
level, so actual operation latencies must be tested; this is not a guarantee
against a bad card stalling. Long transfers can fill the queue and cause
gaps. The last pending batch may be lost when physical power is removed.
A torn final row may need discarding; an unexpected header is never
overwritten. Cards should not be hot-swapped. A card error disables recording
for this boot rather than repeatedly retrying at touch/display expense.

Header status:
- RAM only: no mounted SD logger (live readings and in-session graphs work).
- SD scan: checking the reserved log slots.
- SD log: recording enabled.
- SD gaps: samples dropped while storage was busy.
- SD reset: confirmed reset is in progress.
- SD error: storage unavailable or unexpected file; check the card after
  safely removing power. Ordinary pad functions should keep working.

## Read/export the logs

Power the pad off and copy the folder from the card. Each segment is an
ordinary CSV file; you can open it in Excel. Use the segment column for
chronological order. There is deliberately no new serial getcsv command
on the **full** firmware: that COM interface is already shared with the
binary deck uploader and debug output. The standalone PC Stats 0.6.1
still uses its existing getcsv command and flash log.

## Build/test

If the 0.3.8 service already runs on your computer, no desktop rebuild is
required to test the full firmware. From the extracted project root in
PowerShell:

    .\firmware-source\Build-FirmwarePackage.ps1 -Board C

Use R for the resistive board or Both for both, and wait for a successful
new package. The output folder is firmware-source/releases. In the existing
Studio, use **Device link → Firmware update / verify** to select the matching
10.17.3 .epfw file. Do not flash a C package to an R board or vice versa.
App-only firmware update uses the same partition layout as 10.17.1.

For the complete Windows installer (full suite version 0.11.11), build in a
fresh source checkout:

    .\Build-Installer.ps1 -RefreshLocks -ReleaseRepo 'eddwatts/emoji-pad'

Run the resulting installer as you did previously, then open Studio and
accept the bundled firmware update. An already-installed standalone PC Stats
Sensor Service has its own installer ownership. The full EmojiPad installer
intentionally refuses to take over a service installed in another project's
directory. If you already use that 0.3.8 service, use the firmware-only path
above for testing; don't install two copies of the service.

## Build correction (10.17.2)

The SD CSV row buffer constant is named `STATS_CSV_LINE_BYTES` to avoid the
ESP-IDF/newlib `LINE_MAX` macro. The portable logger test now includes
limits.h and ensures that macro is present before including the logger. That correction is retained in this revision.

## Verification

Portable tests: firmware-source/tests/run_stats_test.sh exercises CSV rows,
rotation/reboot, bounded queue, confirmed reset, unrelated-file protection,
power-cut header recovery, UTC expiry/wrap, optional metadata and PSRAM
history. The previous portable full-pad firmware test scripts and standalone
PC Stats tests also run on the host. Python source-level installer and
integration guards were updated for the new release identifiers.

**Not verified here:** Windows MSVC cargo build, Inno Setup installer build,
PlatformIO C/R/N ESP32 target builds and physical USB/touch/SD performance.
Do not publish this as a tested release until those checks pass.

Recommended hardware test:
1. Flash the matching C/R 10.17.3 update without erasing SD or settings.
2. Verify old firmware and new service still work, then verify new firmware
   works with both service generations (optional fields with 0.3.7 or 0.3.8).
3. Tap each core gauge and both optional cable buttons where fitted; check
   graph ranges, swipe/navigation, macros, and normal emoji operation.
4. Return to another deck; wait 30–60 seconds, reopen the status graphs.
5. Verify UTC column, all channels, missing data, and the new SD folder.
6. Test deck publish while logging, service restart, USB reconnect,
   shutdown/wake, and New run confirmation. Check logs after power removal.
7. Switch C/F on the pad, check every temperature and chart, then reboot and verify the selection persists. CSV columns/values must remain Celsius. Test both cable channels individually, explicit invalidation, service/Mini IPMI loss, and recovery.
8. Verify absent/failed SD leaves live readings responsive; test C and R,
   review build flash size and runtime PSRAM headroom before release.
