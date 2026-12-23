# Stage 11A — high-priority idle efficiency

Rust tray/Studio/installer **0.11.0**, sensor service **0.3.2**. Based on Stage
10E. This is a source release: Windows compilation and device testing remain
required. The embedded 10.15C firmware source (JC4827W543C and JC4827W543R)
and verified flash helper have not changed. No flash or SD reset is required
for an existing working pad.

## Changes

1. The service's former repeated 100 ms sleeps now use counted condition
   signals, woken by stop, suspend/resume and demand transitions. A completely
   idle sampler checks health/worker state every 10 seconds rather than every
   2 seconds; an incoming GET or verified device wakes it immediately.
   During demand, the configured 1–3 second telemetry interval is retained.
2. The legacy local read-only pipe accepts with one overlapped operation, not
   a 500 ms polling loop. Client reads and writes remain bounded, GET/GET\r\n
   are still the only allowed requests, and the same ACL and remote-client
   rejection remain. Timeout/shutdown cancels and drains I/O before its
   memory is released. A client that stops responding cannot hold the pipe
   forever. First telemetry waits use a snapshot notification instead of
   a 100 ms loop.
3. Service PnP notifications (HID and COM interface classes) wake discovery
   on arrival/removal. Registration precedes initial discovery. The HID
   discovery fallback is 30 seconds when notification registration succeeds,
   4 seconds if unavailable or verification fails. Actual feature writes
   retain their existing interval and trigger reconnection when they fail.
   Mini-IPMI still checks the registry on a 4-second tick while disconnected,
   but avoids repeated full enumeration when the registered device is absent
   until a notification or 30-second scan deadline (rounded to the next
   check). Failed verification/open attempts retain their short retries.
   No generic COM probe is added, no shared stale identity cache, and the
   restricted ROM policy/HELLO/exclusion checks remain.
4. A cancellable directory watch on the user-data parent sees atomic deck
   replacement and visibility changes. Unrelated status-file events are
   filtered. Unchanged bundle/visibility metadata is cached across the
   existing 2-second control ticks, with a lightweight file metadata check
   and full refresh every 30 seconds. If the watcher fails, the old periodic
   full-read behavior resumes until it can be reopened. The publication mutex,
   serial verification, exact action digest, existing DPAPI receipt/approval
   chain and per-asset CRC/SHA checks are retained. Every actual transfer or
   re-arm via sync re-reads the bundle and visibility under the mutex before
   validating the actions. The watcher is not a new trust mechanism.
   Auto visibility still checks processes on the control tick. The watcher
   uses one 16 KiB buffer while connected and no new worker thread.

No changes to the 500 ms firmware control heartbeat, native OBS behavior,
audio cache, sensor backends, PawnIO policy, telemetry protocol, local macros,
factory flashing or board support. Further GPU/OBS/renderer work is deferred.

## Build and upgrade

Finish testing the Stage 10E factory flash first if it is already building.
Keep that known-working folder and installer. Extract Stage 11A to a **new**
directory. Exit the old tray and Studio, leaving the installed service
running until the installer performs the upgrade.

If the previous Stage 10E build produced both valid factory packages
in its bin\Firmware directory, reuse them instead of recompiling firmware:

    Get-ChildItem -Recurse -Filter *.ps1 | Unblock-File
    .\Build-Installer.ps1 -FactoryImages 'C:\path\to\Stage10E\bin\Firmware'

The existing packages are validated against the unchanged board/version
metadata and the packaged updater before the installer is built. Otherwise
use .\Build-Installer.ps1 to build firmware as before. The output is
installer\output\EmojiPad-Rust-Setup-0.11.0-win-x64.exe.
Run it from normal Explorer. The existing A/B service upgrade/rollback,
optional default-on PawnIO and all three apps remain.

To compile only the tray and sensor service for an isolated test:

    .\Build.ps1 -TrayOnly
    .\sensor-service\Build.ps1

Those commands only build sources; they do NOT replace an installed service.
Use the unified installer for normal service upgrades. The existing elevated
sensor-service\Test-Service.ps1 console test stops/restarts the installed
service temporarily; use the existing approved modules/config for a fair
test and do not start both services at once. Console mode intentionally prints
samples and is not an accurate resident-service benchmark.

## Test before moving on

- Build with tests enabled. New Windows Rust tests include the counted
  signal (pre-wait notification, timeout, broadcast), x64 FFI layouts,
  malformed notifications, relevant/unrelated paths, and atomic directory
  replacement with a live watcher.
- Open Studio System monitor: verify existing values and normal refresh
  with or without PawnIO installed. After closing Studio, run
  .\sensor-service\Test-PipeRecovery.ps1 in ordinary PowerShell. It tests
  valid/split GET, malformed command rejection, idle-client expiry and
  reconnect. Stop and restart the installed service separately via Services
  while idle; repeat with an open monitor. Verify normal recovery.
- With tray closed, unplug/replug EmojiPad, then do the same with the
  registered PC Control board including a different USB socket. Verify both
  continue to receive telemetry; no unknown COM should be opened.
- Test sleep/wake with both attached, then standalone service.
- Publish a button change and a visibility-only change with the tray running.
  Check auto-sync and remembered approval. Open/close OBS so its Auto page
  appears/disappears. Verify SD refresh still works with auto-sync paused.
  Repeat rapid publish/edit, unplug during transfer and reconnect. Test
  that a copied/untrusted profile is not automatically approved.
- If any test fails, retain logs and return to the previous installer/source;
  no firmware downgrade is necessary.

## Benchmark

Task Manager can round near-zero CPU to 0%. Measure both the original 10E
and 11A on the same machine, using the same firmware, active deck, driver and
peripherals. Wait at least 2 minutes after closing Studio or disconnecting
devices before an idle test. Run from an appropriately privileged PowerShell
if needed to read service process statistics; the tray still runs as an
ordinary user.

    .\Measure-Resources.ps1 -Seconds 180 -Interval 2 -Label Stage10E-idle
    .\Measure-Resources.ps1 -Seconds 180 -Interval 2 -Label Stage11A-idle

The updated script also records CPU milliseconds per wall-clock second
across all cores (not rounded to percent of total machine capacity), total
CPU seconds, memory, threads and handles. For the 10E comparison, use this
same measurement script with the old installed apps running. Run again
connected with normal deck, then Studio System monitor open, then OBS
active. Do not run the service pipe test during the measurements. CSVs are
written alongside the script. Compare CPU and private/working memory, not
just raw executable sizes. No claimed measured speedup until these tests.

## Validation performed here

Portable repository source guards and the Stage 11A structural/ABI guards
are run before packaging. This environment lacks Rust/MSVC and a Windows
device, so it cannot run Windows Rust tests, compile binaries, measure
power/CPU, or test real PnP/overlapped I/O. Treat the source release as a
test candidate, not a verified production update.
