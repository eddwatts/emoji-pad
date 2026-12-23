> **Historical development notes.** The old .NET deck exporter and migration scripts described here have been removed from the public source. Use the root README for native setup and publishing.

> Historical development instructions. Replace YOUR_DEVICE_SERIAL with your own verified physical serial and use the current executable names in the main README.

# EmojiPad Rust — Stage 5A Deck library & native CDC visibility v0.5

This is a migration/test build, not yet the full native Studio editor. It adds
multiple imported decks and automatic Show/Hide/Auto page visibility, using the
existing Stage 10.14C/10.15 firmware. The Rust sensor service, firmware, PC
Mini-IPMI, OBS configuration, and original .NET deck files are unchanged.

## What is included

- Studio imports and displays every existing deck in its saved order, including
  hidden decks, with the rendered 480x232 preview, buttons and stable page IDs.
- Save Show / Hide / Auto and the application's EXE (basename or full path) in
  a separate Rust visibility file; move deck order with up/down. At least one
  Show page must remain. These settings do not change the original .NET data.
- One-time .NET 10 migration console tool reuses Stage 10.15's actual renderer,
  navigation icons, and XML-to-EMAC compiler. It exports verified image and
  SDP3/SDP4 manifest assets, copies the original deck definitions, and preserves
  firmware-local macros. No .NET process is needed in normal Rust operation.
- Native Rust tray matches the CDC interface to the physical USB parent of the
  already verified HID device; requires exactly one matching interface, opens
  exclusively, never guesses COM numbers, and never sends bootloader commands.
- Binary EPD1 upload uses bounded request/reply timeouts, 4096-byte acknowledged
  chunks, CRC and length verification. Only mismatched assets are sent; SDIX v2
  (including navigation icons) is written last. Firmware SD persistence is
  asynchronous; successful sync is verified cache metadata, not a durable SD
  write guarantee.
- The separate CDC worker checks application names only if Auto pages exist,
  roughly every 2 seconds while enabled, and opens CDC only when the visible/
  resident/order plan changes or a device reconnects. Existing HID heartbeat
  continues; host action dispatch is suspended and approval temporarily revoked
  during each actual transfer. An interrupted transfer requires fresh approval.
- Existing Stage 4 OBS connection and feedback are unchanged. Auto uses the
  same process-name semantics as the old .NET tray (OBS normally obs64.exe).
  The OBS page is visible when its configured process runs; authenticated OBS
  connection state is shown separately. No command is replayed after reconnect.
- Stage 4a PowerShell null-backup fix included in both scripts.

## First test on Windows (normal non-admin PowerShell)

1. Keep the Stage 4 binaries and original .NET installation as rollback.
   Exit both trays and Studio. Leave the Rust sensor service installed/running.
2. Extract this ZIP into a new folder. Unblock the downloaded scripts if you
   have reviewed and trust them.
3. Build (requires your existing stable Rust MSVC toolchain):
   ```powershell
   .\Build.ps1
   ```
4. One-time artwork migration (requires the .NET 10 SDK/desktop runtime on your
   development PC, not on the running tray):
   ```powershell
   .\Export-DeckAssets.ps1 -Serial 'YOUR_DEVICE_SERIAL'
   ```
   Substitute another verified EmojiPad serial if required. Do not run the old
   tray during export. Script compiles the migration tool, revokes the old
   approval, reimports the host action profile including hidden pages (review
   all of these), and exports existing assets. Prior Rust action profile and
   export are backed up. Re-export replaces the Rust visibility/order sidecar
   with defaults from the original .NET deck library; prior export is backed up.
   If export fails, don't enable sync; paste the error.
5. Start:
   ```powershell
   .\bin\EmojiPadRustTrayPreview.exe
   ```
   Device connection starts automatically. Review the new actions-v3.json
   and confirm its page/button mappings correspond to the exported library.
   Press **Approve imported host actions** in the tray menu, then **Enable
   automatic deck sync**, and accept the confirmation. For this preview CDC
   sync is intentionally enabled per tray run, not silently at startup.
   The remembered action approval is separate.
6. Open Studio > Device link. Wait for Deck sync: N visible / N cached, ...
   The first sync may take longer if legacy/dynamic artwork differs. Avoid
   touching the pad until done. Then open Deck library and select different
   pages in the drop-down, including OBS.

## Hardware regression checklist

- With OBS closed, its Auto tab should be absent. Start OBS (ordinary
  obs64.exe), wait for the process check, then verify that the pad reveals the
  page and Studio says OBS Connected. If OBS is connected but the page is
  missing, check the deck's visibility and configured Auto EXE in Studio.
- Test scene switches and recording; close OBS, check page disappears. If on
  the OBS page when OBS exits, the configured always-visible page is chosen.
- Reopen OBS: expect unchanged page assets skipped; the SDIX index alone
  normally transfers, unless an asset is missing/changed.
- Change a deck's Show/Hide/Auto rule in Studio; save; verify correct physical
  page visibility, order, and at least one Show page. Restore original rules.
- Test standalone firmware keyboard macro and ordinary host buttons AFTER
  sync completes. Test nested/hold macros already stored on the pad.
- Close Studio: auto visibility must continue. Replug device, check automatic
  HID reconnect and CDC sync while enabled. Confirm PC Control and EmojiPad
  telemetry still work. Test unplug or disable during sync only after normal
  testing: actions must disarm, no automatic partial transfer resume.
- Test Rust tray exit and restart. Device reconnects automatically; CDC sync
  needs explicit enable again. If sync fails, the tray reports the error and
  disables sync; re-export or restore known-good .NET sync before approving
  actions again. Keep both trays mutually exclusive.
- Measure 60 seconds with Studio closed, both with OBS closed and open:
  ```powershell
  .\Measure-Resources.ps1 -Seconds 60 -Label stage5-idle
  ```

## Files and limitations

All migrated files are under %LOCALAPPDATA%\EmojiPadRustPreview\deck-v5
(bundle.json, legacy-library.json, per-page images/manifests/previews,
visibility.json when edited). actions-v3.json stays beside that directory.
The tray checks the exact approved action-profile SHA-256, validates asset
checksums/manifest identity before upload, and refuses ambiguity. Consent is
not a security boundary against a different program already executing as the
same Windows user. The migration tool uses the original image paths; missing
artwork or invalid macro XML aborts the export. It never flashes firmware,
clears the SD cache, runs plugins, or launches the imported actions.

The original library allows 32 pages, with 16 resident pages on the device;
visible pages are prioritised, inactive Auto pages preloaded where possible.
No cache eviction is implemented; if PSRAM is exhausted, stop/reconnect and
check the original cache configuration. No second EmojiPad support.

Stage 5A does not yet support new/deleted buttons, layout/label/icon changes,
native XML/EMAC editing, arbitrary application launch compatibility, dynamic
OBS scene label rendering, soundboard or optional JS plugin execution. Those
are next migration tasks. The old macro editor in Studio remains the independent
sample editor; it cannot modify imported firmware macros. Use the old .NET deck
editor (while Rust tray closed), then re-export if button/artwork/macro content
must change. Do not edit the action map manually while using an exported bundle.

## Validation

Portable source guards, firmware protocol comparison, and x64 ABI
cross-checks are supplied in tests/verify_source.py. Rust unit tests include
EPD1 frame/CRC, SDIX v2, manifest CRC and visibility rules, plus Stage 4 action/
OBS tests. This environment has no Rust compiler, .NET SDK, Windows or
connected hardware; these Rust and .NET builds and the USB tests must run on
the target Windows computer. Build.ps1 runs native Rust unit tests before
building the release executables. A first-run build error is possible; report
the exact error rather than trying unverified device writes.
