# EmojiPad Rust Stage 9D — Stream Deck profile importer

Studio v0.9.3; tray remains v0.9.2 (Stage 9C). The sensor service and
firmware are unchanged. No BBC catalogue or sound effect download service.

## Upgrade from Stage 9C

Save your work, close Studio, extract this source ZIP over the existing Rust
source directory, preserving target folders for incremental builds. Leave the
Stage 9C tray and Rust sensor service running. Build only Studio:

```powershell
.\Build-Studio.ps1 -RefreshLock
```

Open Studio from the tray, or run `.\bin\EmojiPadRustStudio.exe` directly.
On later builds, use `.\Build-Studio.ps1` without the refresh switch.
For a fresh installation use `.\Build.ps1 -RefreshLocks` and start the tray.
No legacy migration or firmware reflash is required.

## Import a profile

1. In Stream Deck, export a profile as a .streamDeckProfile.
2. In Studio > Deck library choose **Import profile**.
3. Choose an exported profile, or a ZIP with exactly one exported profile.
4. Review the summary and warnings; accept to add pages to the editable draft.
5. Inspect the new buttons (inactive actions show their original UUID/target).
   Save offline or Publish deck when ready. For paired devices this uses the
   existing verified Studio publication and auto-sync workflow.

Existing decks remain in place. Imported buttons never execute merely because
the archive was opened. No external executables or plugins are installed.
Application/file launch actions are deliberately disabled; assign a reviewed
local executable explicitly. Unknown plugins and multi-actions remain inactive;
their original UUID and controller type are retained, not arbitrary plugin
settings (which may contain credentials). Native OBS is unchanged.

Supported conversions: local embedded MP3/WAV soundboard clips with volume,
stop sound, single Windows hotkeys, text and HTTP(S) website links. Two supported
encoder hotkeys can become separate left/right buttons. Keypad coordinates are
preserved where possible; larger layouts split into 8x3 or smaller pages.
Static button artwork is copied to bounded PNGs; GIFs use a static frame.
Missing icons or audio are reported; external audio references are not fetched.
Profile-folder navigation, multi-actions, animated artwork and third-party
plugins are not automatically converted. Review foreign profile links and
actions before publishing.

The importer operates on exported ZIP data, with bounded file/count/read/dimension
limits (350 MiB total archive/expanded work, 25 MiB per clip, 12 MiB per icon,
4000 entries and the existing 32-page/24-button deck limits). Assets use generated
names in the local user's imported-profiles directory. Identical asset references
within one import share their copied file. Cancelled/rejected/failed imports
remove the new asset folder. Accepted imports keep copied assets even if the
draft is subsequently discarded; do not remove those folders while decks
reference them. No additional tray worker, dependency or periodic poll.

## Test without a board

Import `examples/EmojiPad_Import_Test.streamDeckProfile` from the source folder.
It is an original synthetic profile with a short generated tone and artwork.
Expected result: 3 added pages, 9 buttons, 7 supported actions, 2 inactive
(launch and unknown plugin), 2 unique images, 1 shared WAV, and a warning for
the large layout split. Check both sound buttons have the same file and
different volume (35 and 80). Review, then Save/Publish only if desired.
Test Cancel during import and reject the review; existing saved decks must
be unchanged. A connected board is not needed for import, preview or drafting.
Playback, latency, live publishing and actual Stream Deck exports should still
be tested on Windows with the board.

## Verification

Portable structural guards and fixture ZIP integrity checked here. Rust/Slint
MSVC compilation and Rust unit tests require your Windows build environment;
they were not run here. The Stage 9C release compiled and opened on your PC;
physical sound tests are still deferred. See README_STAGE9C_HISTORICAL.md for
cache settings/test checklist.

Next: verified native firmware updater/recovery and installer parity, then
measured memory/CPU and performance optimisation. BBC catalogue is deprioritised.
