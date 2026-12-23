> **Historical development notes.** The old .NET deck exporter and migration scripts described here have been removed from the public source. Use the root README for native setup and publishing.

# EmojiPad Rust Stage 5B — native deck editor (v0.5.1)

Incremental build from the hardware-tested Stage 5A. Firmware 10.14C/10.15,
Rust sensor service, PC Control, native OBS transport and direct HID telemetry
remain unchanged. This is a source preview; Windows compilation and physical
editor/sync regression are required.

## Build and upgrade

1. Exit Rust tray and Studio; leave sensor service running. The .NET tray must
   remain closed. Keep the previous Stage 5A program folder and original .NET
   configuration.
2. Extract into a **new** folder, open ordinary PowerShell (unblock trusted
   downloaded scripts if required), then:

   ```powershell
   .\Build.ps1
   .\bin\EmojiPadRustTrayPreview.exe
   ```

3. Open Studio from the tray. **Do not run Export-DeckAssets.ps1 again** if
   Stage 5A migration already succeeded. Stage 5B reads the existing bundle,
   action map and visibility rules in place. Initial migration from legacy .NET
   only is still available using the original Stage 5A-style exporter.
4. Existing HID connection, approved profile and visibility-only CDC sync work as
   before. Approve and enable sync if needed.

## Editor

- Select a page from the list, create/duplicate/delete pages, move their order.
- Click a button in the actual page preview or choose it from the list.
- Drag a button's hit rectangle to move it. Geometry fields permit exact
  position and dimensions. New overlapping hit targets are refused on movement
  and new buttons are placed in available free space.
- Create/duplicate/delete buttons; edit label, classic/image style, local image
  path (browse), position, size, and action/value.
- Native supported actions: none, text, shortcut (hotkey), local EXE launch,
  notepad, HTTP/HTTPS URL, media keys, and native OBS plugin commands. OBS
  fields accept plugin ID obs, supported command and target (e.g. scene.select,
  @scene:1 or a scene name; record.toggle with empty target). Existing
  unsupported imported actions are retained but not made executable.
- Set page name, background colour, local background image and Show/Hide/Auto.
  If no draft edits exist, visibility-only and page order changes still save
  immediately (Stage 5A behaviour).
- Apply button/page fields before changing selection. Drag, page/button
  operations and applied artwork/action changes stay in an in-memory draft.
  Unapplied text fields are not saved; Discard draft reloads published files.
  Closing Studio warns if applied, unpublished edits remain.
- Existing device-local macro bytes and XML are preserved, including copies.
  The sample macro editor is still only a sample; this stage does not compile
  new local macros or allow editing their XML. The actual native compiler and
  full macro editor remain Stage 6.

## Publish + hardware sync

1. After making your draft, **exit the Rust tray from its menu**. Old .NET tray
   must remain closed. Keep Studio and the sensor service running.
2. Press **Publish deck** in Studio. Review the confirmation. Studio checks
   both trays are gone, holds the Rust tray's single-instance mutex and
   validates the new source/actions before publishing. It creates a backup of
   the old bundle and matching host action file. Original .NET files untouched.
3. Restart the **Stage 5B** Rust tray. Review
   `%LOCALAPPDATA%\EmojiPadRustPreview\actions-v3.json`.
   Use **Approve imported host actions**, then **Enable automatic deck sync**.
   Do not operate the pad until the Device link reports sync complete.
4. Once a native publication exists, host deck actions are withheld on every
   fresh USB session until the matching cache is verified; this is intentional.
   Emoji-only input may still work. Enable automatic sync each tray run;
   reconnects in that run automatically sync. Firmware-local macros can still
   run in firmware independently; don't use the pad during sync.
5. Do not start an older tray executable against edited Rust files (it lacks the
   new gate). Roll back with the matching files and re-sync via 5B first.
   Old import/export scripts in earlier packages should not be used again
   unless deliberately reverting. Stage 5B scripts refuse to overwrite native
   edits.

## Architecture

Native Rust Studio renders edited pages to 480×232 RGB565 and PNG preview
using image and fontdue; the tray never links the image/font dependencies.
Untouched pages keep the original bytes exactly. Edited pages may differ
slightly in appearance from GDI+ (font, rounded border, image interpolation).
Text labels on edited pages are baked into the image; missing font glyphs,
long-label trimming, navigation icon editing/extraction and exact .NET visual
parity remain to refine. Original nav icons are retained on existing/duplicated
pages; new pages default to text navigation. Image paths refer to local files;
unsupported formats or missing art abort the draft apply or publish rather
than replace assets silently. No new .NET tool invocation after migration.

SDP3/SDP4 manifests retain stable page/button IDs and exact binary EMAC programs
from the original export. Duplicate buttons/pages receive unused IDs where
applicable. New manifests regenerate internal CRC and page image CRC. Rust
tray only uploads changed assets or the page index via the Stage 5A verified
CDC path. A new action approval is mandatory after publication. The guard
`native-edited.guard` stays in place even after successful sync so old cached
artwork cannot select a newly approved host action before reconnect verification.
Not a security boundary against another process executing as the same user.

## Hardware checklist

- [ ] Open Studio with current 5A library; all imported pages and macros show.
- [ ] Test existing OBS, keyboard shortcuts, standalone firmware macros, sensor
      telemetry and automatic page visibility before publishing anything.
- [ ] Add a page called Rust Test. Add button; set action text, value Hello!,
      choose label and optional image, apply. Try moving/resizing in preview.
- [ ] Add Notepad button or duplicate a text action; try delete, rename,
      background, page order and visibility.
- [ ] Exit tray; publish, then restart, approve actions and enable sync.
- [ ] Verify old pages/assets remain, new page appears, Hello! and Notepad work,
      and unchanged page assets skip transfers.
- [ ] Duplicate an existing local macro button; publish and verify original and
      copy after sync. Test hold/choice/nested cases already on the pad.
- [ ] Close Studio; repeat OBS Auto show/hide. Unplug/replug and verify sync
      precedes new host actions. Test no COM contention with PC Control.
- [ ] Try edit/discard, and verify restart reloads saved changes.

## Rollback

The Studio publish confirmation reports the backup folder (in
%LOCALAPPDATA%\EmojiPadRustPreview, named deck-v5-<timestamp>.bak). It contains
the previous bundle, assets and previous-actions.json. Exit both trays and Studio.
Run from the Stage 5B source directory:

```powershell
.\Restore-DeckBackup.ps1 -BackupFolder 'C:\Users\Example\AppData\Local\EmojiPadRustPreview\deck-v5-<timestamp>.bak'
```

Restore checks the previous action file digest, backs up the current files,
and leaves the guard in place. Restart the Stage 5B tray, approve and verify
sync before operating the pad. No firmware flashing or service reinstall.
If publication or restore is interrupted, retain all backups and do not
approve actions until the correct bundle and profile are recovered.

## Remaining feature parity

Native device macro compiler/editor + recording/import/export, dynamic OBS
scene captions, sound playback/stop, monitor actions, richer icon/asset library,
deck profile portability, firmware updater, settings/installer and optional
third-party plugin compatibility remain. Optimisation and a long-running
benchmark follow parity. Multiple EmojiPads remain deferred as agreed.

Tests: source guards and original C++ firmware deck/macro regression suites
passed in the source environment. New Rust unit tests are included for
manifest/macro round-trip, RGB565, geometry and Windows dialog layout. They
will run in Build.ps1; no Windows/Rust compiler is available here.
