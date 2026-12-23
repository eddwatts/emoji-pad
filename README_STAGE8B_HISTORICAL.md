# EmojiPad Rust Stage 8B — Automatic new-device onboarding

Studio and tray v0.8.2. No firmware or Rust sensor service update.
This is a **full tray and Studio update**, not a Studio-only patch.
Stage 8A automatic first-run library creation and maximised startup are retained.

## Upgrade / fresh setup

1. Save Studio edits, close Studio and exit the existing Rust tray via the
   tray menu. Keep the Rust sensor service running. Leave the old .NET tray
   disabled.
2. Extract the full archive over the existing Rust source folder.
3. Build both executables:

```powershell
.\Build.ps1 -RefreshLocks
```

4. Launch the resulting tray executable from Explorer or a **normal,
   non-administrator** PowerShell window (not the elevated build shell):

```powershell
.\bin\EmojiPadRustTrayPreview.exe
```

The existing normal-user and unlocked-session safeguards still apply to host
actions. On a fresh computer there is no need for the .NET app or migration
scripts unless specifically importing existing .NET decks.

## New-device flow

- The tray automatically connects and checks the physical USB serial and
  firmware boot diagnostic as before.
- If no native library exists, or its saved serial differs from the verified
  device, the tray offers onboarding **once per USB serial on this Windows
  user profile**. It opens Studio if closed; if open, Studio handles the
  invitation as soon as its draft is clean and no recording is active.
- Stage 8A seeds the editable Everyday deck if the local data directory is
  new. A partial or corrupt library is not reset; use existing backup
  recovery if needed.
- Studio presents one native Yes/No confirmation. It identifies the board,
  number of decks and bindings, emoji setting and automatic sync. It warns
  that the physical device layout may be replaced. Yes links the library
  and requests approval of the exact committed revision; No is the default.
- Yes also resumes automatic sync. The tray validates the serial, its own
  PID and current connection/action epoch, plus the SHA-256 digests of the
  resulting action profile and deck bundle under the existing publication
  mutex. Then it calls the existing approval engine. Host deck buttons
  remain unavailable until verified sync finishes. There is no second
  everyday approval prompt.
- No, closing the invitation, or deferring setup leaves the device
  unlinked; the one-time offer marker is not an approval. Open Device link
  and choose Link connected board (or Link different board) whenever ready.
  The offer marker persists across reconnects and restarts to avoid nagging.
- A board matching the saved library does not trigger onboarding, even if
  actions were deliberately revoked. Known approved boards reconnect
  silently as before.
- If linking a different board, the confirmation explicitly warns that
  this replaces the existing local association. A local revision backup
  is kept; there is still one active board/library, not multi-device
  profiles. The physical board's existing deck is not backed up by this
  flow.
- If the board disconnects or the tray restarts during approval, the
  approval is rejected. If publication already committed, the local
  library can remain linked but unapproved; review and approve manually
  from the tray when the correct board is back. The previous local revision
  is available through the existing backup recovery script.

## Technical notes

A verified HID-session event posts an invitation to the tray's existing
window message loop. Studio claims the invitation while open and uses a
bounded local Windows message for the exact session and digests after the
user confirms. It retries only an explicitly busy publication lock.
If delivery is uncertain, it reports that rather than repeat silently.
No new dependencies, resident processes, tray timer or network listener;
Studio checks invitations once a second only while it is open. As with
DPAPI approval records, this same-user IPC is not an authentication
boundary against malware already running as the same Windows user.
No USB reports, firmware protocols or telemetry format changed (the
local device-status snapshot gains an epoch field).

## Windows acceptance checklist

- Existing matching, approved board: launch the upgraded tray. Studio
  should stay closed; verify telemetry, host actions and auto-sync.
- Clean Windows user account, no .NET files: launch tray without a board,
  then plug in one EmojiPad. Studio should open maximised and prompt.
  Choose Yes; wait for Device link to report the verified deck transfer.
  Test Hello / Copy / Notepad, the device-local macro, and emoji typing.
  Unplug/replug or restart the tray; no setup prompt should return.
- Another clean user or a different unlinked board: choose No. Verify the
  board is not synced and host actions are not automatically enabled.
  Reconnect and restart; Studio should not repeatedly open. Open Studio,
  Device link, and choose Link connected board.
- With Studio already open, plug in an unknown board; the same window is
  used. With unsaved applied/unapplied editor changes or active recording,
  the prompt is deferred until safe. No draft reset is intended.
- Different board: disconnect the first board, connect another and
  confirm the replacement warning; choose No once, verify the old library
  is preserved, then link manually. This release still supports one
  attached EmojiPad at a time.
- Unplug a board while the confirmation is visible, then choose Yes:
  approval must not arm a different or expired session. If a publication
  succeeded locally just before disconnect, no new trust record is
  accepted until the verified session matches.
- Stop actions / forget approval: same board should not receive any
  auto-approval or automatic onboarding prompt.

Python portable source guards and scroll geometry tests passed. New Rust
unit tests cover offer suppression, known/unknown board distinction,
packet length/ABI, and exact serial/session/digest matching. The actual
Windows Rust build, Slint modal behaviour, Windows messaging and hardware
onboarding have not been run here; test before distributing to new users.

## Prior Stage 8A behaviour retained

## Window

Studio opens maximised by default, filling the Windows work area while
retaining the title bar, restore button and taskbar. The Full screen button
in the header toggles borderless fullscreen; use Exit full screen to return
to the normal window. The window can still be restored and resized.

## Fresh installation

On a genuinely clean native setup, Studio automatically creates the base
library, editable Everyday deck, six starter buttons, local Hello macro,
visibility rules, action profile and generated device image/manifest.
The bundled starter macro templates and a personal macro library are
available immediately; no board, old .NET app or PowerShell migration is
required to edit and save. Data is stored under
`%LOCALAPPDATA%\EmojiPadRustPreview`.

This initial library is unpaired. Edit buttons, Apply button changes,
and Save deck. The library is saved locally, not sent to USB. When ready, connect your board and confirm the automatic invitation.
If you deferred the invitation, use Link connected board in Device link.
Future approved updates use the existing automatic publication and sync flow. Pairing is explicit because syncing
a new library can replace the deck currently on your physical board.

Existing native decks and macro files are never reset by startup.
If matching files are missing from an incomplete installation, restore
them rather than overwrite them. An interrupted matching first-run seed
can be resumed. If you want to migrate existing .NET decks *instead* of
starting with a new native library, run the existing migration process
before the first new Studio launch. Do not run the migration script over
native edits; the existing guard protects those edits.


## Stage 8 macro tools retained

See README_STAGE8_HISTORICAL.md for the recorder, debugger, block colour
categories and acceptance checklist, and README_STAGE8A_HISTORICAL.md for
the first-run setup changes. Older upgrade instructions in historical
documents are superseded by this Stage 8B README.
