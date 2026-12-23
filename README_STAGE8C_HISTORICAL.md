# EmojiPad Rust Stage 8C — Loop palette and window startup

Studio v0.8.3. Tray remains v0.8.2. No firmware, sensor service, data
migration, or dependency changes.

## Upgrade from Stage 8B

1. Save edits and close Studio (not the tray or Rust sensor service).
2. Extract this archive over the existing Rust source folder.
3. Run:

```powershell
.\Build-Studio.ps1 -RefreshLock
```

4. Reopen Studio through the running tray. Future builds of this version can
   omit -RefreshLock.

For a fresh installation or upgrade from before Stage 8B, use Build.ps1
-RefreshLocks with both Studio and tray closed. See
README_STAGE8B_HISTORICAL.md for setup and onboarding details.

## Changes

- Control contains If, If AND, If OR, Loop (repeat), Loop until, Break loop
  and Call macro. Timing now contains Delay only.
- All seven Control entries have visible selectable buttons. The loop
  types use the same coral accents, nested drag/drop and Add inside
  behaviour as before. Their XML tags remain repeat and until.
- Startup shows the native window first, requests maximisation and checks
  the actual Windows window state once on the event loop. A Win32 fallback
  only operates on the current process's window. This is maximised work-area
  mode, not borderless fullscreen.
- Full screen toggle, window restoration, macro recording, safe shutdown,
  onboarding and automatic sync remain available. No recurring timer is
  added for maximisation.

## Acceptance checks

1. Open Studio from the tray with no Studio process already running. It
   should open maximised (title bar and taskbar retained); restore, resize,
   close, and reopen. Test native fullscreen toggle both ways.
2. Open Macro editor / Blocks / Control. Verify all seven types are shown,
   including the final Call macro entry. Add Loop (repeat) and change its
   count; select the loop, add a Tap key inside it, and validate.
3. Add a Set variable followed by Loop until and a nested Add and/or Break
   loop. Verify nesting and validation. Existing macro XML is unchanged.
4. Verify that recording, simulation and the Stage 8B pairing path still work.

Portable source guards and autoscroll checks are included. The Windows Rust
build and live maximise, recording, and device tests must be performed on
Windows; no claims of a verified Windows execution are made here.
