# EmojiPad Rust Stage 9B — Window geometry, soundboard and display power

Studio and tray v0.9.1. Existing firmware (including 10.14C), sensor service,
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

Playback uses Rodio 0.21.1 (only WAV/MP3 and playback support) in the tray's
existing host-action worker. The audio output stream is opened on demand
and released when the clip is finished/stopped or permission is lost.
A new clip replaces the previous clip. The same approved, synced, verified
session gate is used, without requiring a focused application for sounds.
Host macro execution shares the worker; it can delay audio cleanup while
the worker is occupied. No player subprocess or audio capture is used.
For this build, audio is limited to absolute fixed-local-drive WAV/MP3 paths,
128 MiB per file and 10 minutes of playback per clip; UNC/URL paths are
not supported. Paths are checked again at playback. No network sound
catalogue or Studio playback preview yet. The new decoder may increase
EXE size and active memory; idle resource measurements are still required.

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
