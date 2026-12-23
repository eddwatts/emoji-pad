> **Historical development notes.** The old .NET deck exporter and migration scripts described here have been removed from the public source. Use the root README for native setup and publishing.

# EmojiPad Rust Stage 6B — live deck publishing (v0.6.1)

This is an incremental source update over the hardware-tested Rust Stage 6A
macro editor. The tray, Studio and shared publication code must be updated
together. No firmware flash or sensor-service change is needed.

## Upgrade once

Close the Rust tray and Studio to replace their executables. The old .NET tray
must remain closed; leave the Rust sensor service running. Extract into the
existing Rust source folder (the folder containing Build.ps1) or a fresh one.
Existing Cargo targets can be reused if upgrading in place.

```powershell
.\Build.ps1 -RefreshLocks
.\bin\EmojiPadRustTrayPreview.exe
```

Use ordinary, non-elevated PowerShell for running the tray. The first build
refreshes Cargo.lock for the two version changes and Studio's direct zeroize
dependency. Subsequent builds use .\Build.ps1 without -RefreshLocks.
If you already migrated the .NET library, **do not run Export-DeckAssets.ps1
or Import-DeckActions.ps1 again**. They are migration tools, not routine updates.

## Setup automatic sync once

1. Connect the verified EmojiPad. If its exact action profile is already
   remembered, no approval is needed. Otherwise review and use **Approve host
   actions** once.
2. Choose **Enable automatic deck sync** once from the tray menu. This also
   authorises trusted Studio publications for the existing approved device.
   It is remembered across tray exits, reboots and USB reconnects.
3. Open Studio. Wait for the Device link to show the first successful sync.

## Normal editing

1. Open Studio, edit a page/button/macro, and apply the fields to the draft.
2. Click **Publish deck**. No tray restart and no second approval dialog.
3. Device link shows the live transfer. Wait until the sync finishes before
   touching the pad or testing the new button.
4. The tray scans the committed bundle roughly every two seconds. Only changed
   ESP32 assets are uploaded; CRC-matching assets are skipped, including SDIX
   when its contents are unchanged. All resident assets are verified.
5. After a successful sync the new exact host action profile is remembered.
   Closing Studio does not stop the tray, OBS, or sensor service.

If the worker is transferring a previous update, Studio may ask you to try
publishing again shortly. Your draft is retained. This avoids racing asset
uploads. You can publish offline as well: if the previous exact profile was
approved, the most recent Studio publication can inherit that approval when
the same device reconnects and automatic sync is enabled.

## Decisions / safety

- Original .NET files and firmware are untouched. Each publication retains
  an old bundle and matching actions backup in the existing local Rust data
  folder. Use Restore-DeckBackup.ps1 only with both trays and Studio closed.
- A named Windows mutex serialises publishing and CDC transfer, and a
  capability marker prevents publishing alongside an older Rust tray.
- Studio creates a current-user DPAPI receipt tying the previously approved
  action checksum, exact new action checksum, new bundle SHA-256 and device
  serial together. An offline chain is possible only while its base approval
  still exists. A receipt alone cannot approve anything.
- The tray validates the approved profile, bundle and SHA/CRC page assets,
  then pauses host actions during transfer. It deletes remembered approval
  before USB writes; failure, interruption or cancellation requires manual
  review and reapproval. An ordinary unlocked user session is still required.
- Cancel / forget host approval revokes consent and disables automatic sync.
  A fresh import, restored backup or different USB serial needs review.
  Unexpected replacement of a known live bundle requires manual review.
  This is local consent, not protection from malware under the same Windows
  account. The legacy v4 approval itself binds the action file and serial
  (not the whole bundle); migration/restore utilities revoke it.
- The tray continues to use a tiny native event loop. No new service,
  IPC server, extra background process, Node runtime or GUI in the tray.
  The existing CDC worker polls the small bundle metadata; idle does not
  open the COM port or write assets when the plan and revision are unchanged.
- Firmware-local macros are handled by the ESP32. The existing firmware
  prevents starting/continuing them while CDC is claimed. Avoid touch input
  during the transfer; do not assume the Windows host gate controls all
  local firmware functions. No new firmware acknowledgement of GUI repaint
  is added; the existing short post-sync button holdoff is retained.

## Regression checklist

- [ ] Build tests and release executables.
- [ ] Confirm exact remembered host profile restores after upgrading.
- [ ] Enable automatic deck sync once; wait for Device link success.
- [ ] Change only a label or picture on one page, apply and publish with
      tray running: changed artwork/manifest uploaded, other assets skipped.
- [ ] Change a harmless text or Notepad launch button, apply/publish, wait
      for sync, test in Notepad without reapproving or restarting.
- [ ] Assign/edit a firmware-local macro and publish; test after sync.
- [ ] Publish twice quickly, waiting for an in-progress sync if necessary.
- [ ] Close Studio; tray and telemetry keep working.
- [ ] Disconnect and reconnect the pad; verified sync and approval restore.
- [ ] Close/reopen tray; automatic sync preference is remembered.
- [ ] With pad disconnected, publish a draft, then reconnect; repeat offline
      publication to check receipt chaining.
- [ ] On a spare test page, interrupt sync with unplug; check host actions
      disarm and explicit reapproval is necessary before further sync.
- [ ] Cancel / forget approval and publish again: no automatic rearming.
- [ ] Confirm OBS detection and actions, telemetry and idle memory.

Source guards / ABI checks run in the authoring workspace. Native Rust
compilation, DPAPI tests, Windows operation and physical hardware regression
must be run on the target machine. Stage 6A's compound macro XML test
fixture includes the corrected value2 attribute.
