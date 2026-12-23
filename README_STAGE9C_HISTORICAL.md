# EmojiPad Rust Stage 9C — Page-aware sound effects cache

Studio and tray v0.9.2. Existing firmware (including 10.14C), sensor service,
deck files, trust, sync and USB identity remain unchanged.

## Upgrade

Save and exit Studio and both trays (old .NET tray should remain closed).
Leave the Rust sensor service running. Extract this source ZIP over your
existing Rust source folder, preserving existing target folders for incremental
builds. Build and launch:

```powershell
.\Build.ps1 -RefreshLocks
.\bin\EmojiPadRustTrayPreview.exe
```

Do not rerun migration on an already edited native library. The existing
approved profile remains valid, and new native Studio publications use the
existing validated auto-approval and verified sync workflow.

## Startup window fix

Stage 9A was observed with a normal-sized window marked maximised by Windows.
Explicit layout maximums now permit expansion beyond the normal preferred
size. A one-shot check verifies the native window bounds against the current
monitor work area after initial layout, restores/remaximises if necessary,
and attempts a measured work-area fallback. No continuous resize timer.
The taskbar remains visible by default; the Full screen toggle is still
available for borderless fullscreen. Embedded icons are unchanged.

## Soundboard

Select **sound** as the button action, browse to a local WAV/MP3 file, set
volume (0–100), apply changes and Publish deck. A **sound_stop** button stops
the current EmojiPad sound. Existing native decks which had unsupported
imported sound actions can be repaired by selecting each affected button,
checking its path/volume, applying and publishing. Fresh legacy imports
support these two actions; do not reimport existing native edits.

Playback uses Rodio 0.21.1 in the existing host-action worker, maintaining
the same verified, approved, synchronised session gate. No player process,
audio capture, network fetching or additional package dependencies.

### Audio cache (new)

- **Page properties > Cache sound effects**: enabled by default. Apply page
  properties and Publish deck to commit it. The exact approved profile
  carries the setting; the existing trusted Studio publication workflow applies
  it to the running tray. No reinstall or repeated legacy migration required.
- **Settings > Sound effects cache**: choose 10, 20, 30 (default), or 60 MiB.
  Apply immediately, even if the deck is not being edited. This is a shared
  limit on retained audio buffers, not the total process or Windows audio
  subsystem memory. There is no fixed allocation per button.
- On a verified deck page change or successful sync, warm the output only
  if the current page contains native sound bindings. Preload short clips
  as shared float PCM (up to 12 seconds per clip); otherwise try caching
  original encoded WAV/MP3 bytes. Clips which cannot fit are opened on demand.
  The first button press need not wait for all other sounds to preload; queued
  host actions cancel/retry preloading at bounded intervals.
- Exact duplicate paths share a single buffer. Changing to another sound
  page reuses matching paths and evicts others except a currently playing clip.
  Switching to a normal deck page drops unused cached buffers immediately.
  The output is released five seconds after playback finishes (or five seconds
  after leaving if nothing is playing). Cache-disabled pages still warm the
  audio output but stream from disk. Another sound replaces the previous clip.
- Page properties show live cache capacity/usage, distinct cached sounds and
  output readiness for the selected page, or shared usage when it is not active.
  The existing one-second Studio status timer reads the tray's existing
  diagnostic file. When Studio is closed it contributes no CPU or memory.
- Disconnection, disarm, approval loss, lock or sync invalidation clear the
  cache/output when the action worker processes the state change. Like 9B,
  a long-running host macro can defer cleanup while it occupies that worker.
  Failed output opens can be retried by pressing a sound button.
- Only fixed local files (128 MiB max, 10-minute maximum playback). The shared
  cache is a capacity budget, not a reservation; playing sources and audio
  drivers may retain short-lived additional buffers. Caching loads a snapshot
  of the sound; leave and re-enter a page to reload a changed non-shared file.
  Windows hardware audio buffering and output initialisation still affect
  latency; this needs real measurements.

**Firmware limitation:** existing firmware emits deck-page events, but not
transitions to the separate emoji, favourites or clicker views. The last known
deck remains the current audio page until another deck page is reported or the
session ends. Fix when firmware work resumes. Firmware and the Rust sensor
service are unchanged. On an already-connected device with no page report
yet, first verified deck sync or a deck button/page event seeds the state.

## Display power

Tray > Display power or Studio > Settings > Device display power:
- Follow Windows (default): request on/off in response to per-session Windows
  monitor power notifications; dimmed counts as on.
- Always on: keep the requested state on, ignoring those notifications.
- Manual — on / off: explicitly set the requested state.

Settings are persisted separately from deck data. Changes in Studio are
applied to the running tray without restart. The verified HID connection
sends the existing firmware command only when the desired state changes or
after reconnect, avoiding repeated off commands that defeat temporary touch
wake. Device link reports the most recent requested state, not actual
backlight telemetry. On lock/sleep, the pre-existing security behaviour
pauses the entire device session; firmware may restore the display after
heartbeat loss, so this release does not guarantee display-off throughout
a locked or sleeping session. Unknown Windows display state defaults to on.

## Acceptance (Windows / real pad)

- Close and reopen Studio; verify the window fills the work area instead of
  just displaying the restore icon. Restore, maximise, try the Full screen
  toggle and, if available, a second monitor/DPI.
- Check the correct title bar, taskbar and Explorer icons remain intact.
- Create a WAV and MP3 button, try different volumes, replacement, stop, and
  an inaccessible file. Verify no new player process appears.
- Test an imported sound action after explicit Apply + Publish.
- Switch display modes from tray and Studio; check manual off, temporary
  touch wake and manual on; then let Windows turn the monitor off while
  unlocked and wake it. Disconnect/reconnect; check standalone fallback.
- Test normal OBS, macros, emoji typing, automatic sync and Studio exit.
- Create two sound pages sharing a short WAV/MP3 plus different clips and
  a normal non-sound page. Check cache counter and usage, repeat sounds,
  switch between pages and back to normal; verify memory falls and output
  becomes idle after playback plus five seconds.
- Disable caching on a page; verify playback with zero retained cache except
  a previous in-flight clip. Change shared limit and confirm it applies without
  restarting the tray. Disconnect while playing and check sound stops.
- Compare idle tray and Studio memory, and tray memory during and after audio.

Portable source and scroll-geometry checks passed. The Rust/Windows build,
Slint rendering, audio output and actual hardware behaviour have not been
run in this environment. The earlier optional full firmware-source guard
had a pre-existing capability-string mismatch; the current display command
was checked directly against board.h/main.cpp in the available firmware
snapshot. Firmware is not modified.

Next: remaining parity (sound catalogue/preview, monitoring/editor features,
maintenance and verified updater/recovery), then installer, deferred firmware
prompt-mode change and measured optimisation.
