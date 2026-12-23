# EmojiPad Rust Stage 6C — automatic startup sync and macro library (v0.6.2)

Update both Studio and tray. No firmware flash or sensor-service change.
This is the next incremental build towards .NET feature parity; the user
has reported Stage 6B working, with continued physical testing needed.

## Upgrade

Exit the existing Rust tray and Studio once to replace the executables.
Keep the .NET tray closed and leave the Rust sensor service running.
Extract this archive over your Rust source folder (or into a fresh folder).
In the folder containing Build.ps1:

```powershell
.\Build.ps1 -RefreshLocks
.\bin\EmojiPadRustTrayPreview.exe
```

Run the tray as an ordinary, non-elevated user. Both components must be rebuilt.
Do **not** re-run the .NET migration tools if your native deck is already working.
The new per-user pause marker defaults to missing (sync enabled), including when
upgrading from Stage 6B. Existing approvals and deck data are reused unchanged.
The old enable-only flag cannot distinguish a new install from an intentional
pause; this version starts enabled and remembers future pauses separately.

## Everyday use

- Connect your pad. The tray discovers it, verifies identity, restores its exact
  remembered approval (if any) and syncs the approved deck automatically.
- If the first approval is missing, choose **Approve host actions…** once.
- Edit a deck in Studio, apply changes and click **Publish deck**. The running
  tray syncs trusted publications without a restart or repeated approval.
- Check Device link for the result and wait for sync to finish before touching
  the pad. Matching CDC assets are skipped.
- Close Studio when finished. Tray, OBS and Rust sensor service remain running.

### Tray menu

The ordinary connected menu shows connection/sync status, Open EmojiPad Studio,
Disconnect EmojiPad, Advanced, and Exit EmojiPad. Approval is offered when
needed, not after every edit. When paused, Resume automatic sync appears in
the primary menu.

Advanced retains Pause automatic sync, temporary emoji-only mode, and
Stop actions / forget approval. Pausing is remembered across launches. The
explicit stop/revoke control disarms actions, revokes trust and pauses sync.
To recover, review the current profile, approve it and resume sync. A failed
or interrupted active transfer also pauses sync and disarms actions; it is
not silently retried with new approval. Pausing/resuming cannot initiate a
transfer during another publication or sync.

The automatic-sync switch is not an approval bypass. The paired serial,
exact profile, trusted Studio publication receipt, ordinary unlocked Windows
session and verified asset checks from Stage 6B still apply (see README_STAGE6B.md).
A new device, fresh import or untrusted profile needs review. Firmware-local
macros still execute on the device; a host pause is not a firmware kill switch.

## Native saved macro library

In Studio's Macro editor, choose the desired deck button. The existing XML
editor now includes a saved-macro dropdown, Load, Refresh, a library name
field, Save, Delete, Export XML, and the existing Choose saved macro file
picker for importing older XML files.

- Create/edit valid XML, type a name, Save. The compiler validates the
  source before saving. Replacing a named macro requires confirmation.
- Choose a library entry and Load to put its XML into the editor.
- Choose saved macro… opens the legacy XML picker. Importing does not
  run or assign the macro. Save it to the new library if desired.
- Export XML… saves a reusable validated UTF-8 XML file through the Windows
  Save As dialog. Delete removes only the selected library entry.
- Use for button → Apply button changes → Publish deck to assign it.
  A deck stores a copy, so changing/deleting a saved macro does not silently
  alter previously published or assigned buttons.

Library location: %LOCALAPPDATA%\EmojiPadRustPreview\macro-library-v1.
Supported names: 1–64 ASCII letters, digits, spaces, hyphens, underscores.
Up to 512 named macros; original .NET macro files are never migrated or
overwritten automatically. UTF-8 and BOM UTF-16 imports are accepted,
subject to the existing compiler's limits. The visual block editor, recorder,
debugger and starter library are not yet ported.

## Test checklist

- [ ] Launch tray with no device; grey icon and Waiting for EmojiPad.
- [ ] Plug in the previously approved device; no sync-enable click needed.
- [ ] Verify Device link sync completes; emoji, keyboard action, launcher,
      OBS and live telemetry still work.
- [ ] Publish a label change and then a harmless text/macro change while the
      tray remains open. Verify successfully synced without another approval.
- [ ] Pause in Advanced, restart tray, confirm paused. Resume in main menu.
- [ ] Disconnect/reconnect and check unchanged pages are skipped.
- [ ] Revoke once using Advanced; no auto-arming after reconnect. Review,
      approve and resume sync to restore ordinary operation.
- [ ] Save a new named macro, load it, overwrite after confirmation,
      export/import it, assign it, publish, and run in Notepad.
- [ ] Delete the library entry and verify the already-assigned macro remains.
- [ ] Close Studio and record tray + service idle resource usage.

No new crates, service processes or runtimes were added. Source guards and
firmware protocol checks are run in the authoring workspace; the Windows Rust
unit tests (including new pause and macro library tests), GUI compilation and
hardware checklist need to run on the target Windows computer.
