# EmojiPad Rust Stage 9A — Native OBS controls and Windows icons

Studio and tray v0.9.0. Based on Stage 8C, with the same firmware, sensor
service, data paths, trust and publishing model. This is a staged parity
release, not yet full .NET feature parity.

## Upgrade

1. Save and close Studio. Exit the Rust tray from its menu. Keep the Rust
   sensor service running and the old .NET tray closed.
2. Extract this source archive over your existing Rust source folder as
   usual, preserving its existing target folders for incremental builds.
3. Run:

   ```powershell
   .\Build.ps1 -RefreshLocks
   .\bin\EmojiPadRustTrayPreview.exe
   ```

4. Open Studio from the tray. No reimport or re-pairing is required for an
   unchanged approved profile. Existing deck files are not replaced by the
   build. Fresh installations still use Stage 8B onboarding.

## Windows application icons

Both executables embed the supplied EmojiPad icon as a Windows PE resource.
The tray also embeds its amber and grey variants for connection state.
Studio sets its native small and large window icons as it opens. Explorer
and the taskbar should now show EmojiPad rather than a generic executable
icon. Windows may retain a cached old icon; a copy under a new filename
can help distinguish caching from resource embedding. The existing ICO
sidecars remain compatible. The pinned embed-resource dependency is build
only; Windows' resource compiler from the C++ Build Tools is required.

## OBS and media action editor

- Select Plugin / OBS for a button to choose a native command from the
  dropdown rather than manually typing its internal command name.
- Choose a scene slot or an exact live scene name. Manual target entry is
  still supported. Choose an actual audio input for mute controls.
- Media actions use a dropdown for the seven existing supported media keys.
- Use + OBS deck to add a new, editable auto-visible OBS page containing
  five scene slots, stream start/stop, and record start/stop. It does not
  replace an existing page. Save/publish using the existing verified
  device workflow. Review streaming actions before publishing.
- The live scene names and input names are obtained from the existing
  locally connected OBS WebSocket. The first 16 valid names of each kind
  are shown in the picker; other targets can be typed manually.
- The tray only connects to OBS when it has an approved profile with OBS
  actions and an existing OBS configuration. If needed, configure OBS
  with Configure-OBS.ps1 (see README_STAGE4.md) and publish a binding using
  a scene slot or manually entered target first.
- Scene-slot feedback on the hardware shows the current slot's live
  scene name in the existing state badge, with a green border for the
  active program scene. Names in the device badge are ASCII and capped at
  14 characters by the current feedback protocol; this does not replace
  full button artwork or baked labels. Recording, streaming and mute
  feedback remain intact. Scene changes refresh via events and the
  existing periodic 15-second refresh, including reorder operations.
- No new resident workers or periodic timers; catalogue updates are
  coalesced and Studio reads them on its existing timer while editing.

## Acceptance

- Verify Explorer icons for both EXEs and the Studio taskbar/title icon.
- Verify grey tray icon when disconnected, amber during connection/
  verification, and colour when connected. Check startup maximisation.
- Open an existing OBS page, check command dropdown and live scene/input
  pickers, including offline slot choices. Switch between scenes and check
  the active border and slot name. Reorder or rename a scene, allowing
  up to the next refresh. Test recording and mic mute (no live stream
  needed). OBS page should hide when the configured application closes.
- Create + OBS deck as a draft; inspect, save and publish only if desired.
  Test a media key binding and confirm normal hotkeys, macros, onboarding,
  automatic sync, the live system preview and tray exit still work.
- Check tray/Studio memory and CPU with the same workload as Stage 8C.

Portable source guards and autoscroll checks pass. The Windows MSVC/Slint
build, icon rendering and live OBS/device behaviour have not been run
here. An optional firmware-source cross-check against the available older
review firmware snapshot fails its pre-existing Stage 5 capability-string
guard in both Stage 8C and Stage 9A; firmware is unchanged in 9A.

## Next

Stage 9B: remaining first-party actions (including soundboard playback)
and display-power parity. After that: verified updater/recovery tools,
installer, firmware prompt-mode change, and measured final optimisation.
