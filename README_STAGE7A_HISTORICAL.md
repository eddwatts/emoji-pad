# EmojiPad Rust Stage 7A — Visual macros and prompt preparation

Studio v0.7.1; tray v0.7.0; existing sensor service and existing firmware
unchanged. This host-only package supersedes Stage 7's firmware-enabled
preview for the duration of the Rust conversion. No firmware update is needed.

## Build and start

Save your Studio work first. Exit Studio, the Rust tray (right-click its icon
and select Exit), and the legacy .NET tray if it is running. Leave the Rust
sensor service running. The build script now lists blocking app names, PIDs
and executable paths. To diagnose a remaining background process:

```powershell
Get-Process -Name EmojiPadRustTrayPreview,EmojiPadRustStudio,EmojiPadTray -ErrorAction SilentlyContinue | Select-Object ProcessName,Id,Path
```

Once closed, extract these files over the existing Rust working source
directory, then run:

```powershell
.\Build.ps1 -RefreshLocks
```

Start `.\bin\EmojiPadRustTrayPreview.exe` as a normal non-elevated user.
Build both apps if upgrading from Stage 6D: the Stage 7 tray uses the
updated live-publication capability. Do not rerun migration, reimport or
delete your native decks. If you already have the Stage 7 tray running,
you can instead close only Studio and use `.\Build-Studio.ps1 -RefreshLock`.

## Prompt source format

```xml
<prompt var="count" default="3" prompt="always"/>
<prompt var="count" default="3" prompt="long"/>
```

These also apply to promptYesNo and promptChoice. New visual prompt blocks
explicitly default to long. Legacy XML without a prompt attribute is
treated as always; the old Stage 7 preview policy="default" is accepted as
an alias for long, normalised by visual editing. Invalid values and both
attributes on the same element are rejected. Long requires an explicit
valid default. Hold-to-run macros still cannot contain prompt blocks.

Both modes produce the existing EMAC v1–v3 bytecode in this release.
The XML retains the chosen mode in saved macros and assigned deck source.
Studio's Validate and Use for button display a firmware-pending notice;
the old firmware still asks for both modes. It is intentional that
selecting long cannot trigger the new behaviour yet.
No checkbox, connection event or firmware version can turn on EMAC v4
during this release. The compatible bytecode remains the same for all
current boards. Do not flash the experimental firmware from Stage 7.

For the later firmware stage: enable the prepared compiler target only
after verifying the new capability. Recompile every saved assigned macro
with the new explicit long setting and republish atomically; do not rely
on a visual edit changing preserved bytecode. The Stage 7 tray still has
the preflight guard to prevent sending a v4 manifest to old firmware.
Keep previous validated deck backups for rollback.

## Visual editor test

Select a deck button and open Macro editor. Load a starter or personal
macro, or choose a block type and click Add. Select a step to edit its
properties. After inserts next to a selected step; Inside inserts into a
loop, embedded macro, Then or Else branch; selecting If inserts into Then.
Move up/down moves within the same branch. Delete removes the selected
step and children after confirmation. Macro settings selects the root and
run mode. XML remains available for unsupported or advanced editing.

Try adding a numeric prompt. Confirm that When to ask defaults to long.
Switch to XML and verify prompt="long" and default="3". Validate and
observe the firmware-pending message. Use for button, Apply button changes,
Publish deck; the existing hardware should still show the prompt.

Existing starter "Move down N rows" still uses its original always mode.
Use that starter to check the old behaviour, then change to long and
confirm Studio stores the new preference while sync works without a
firmware upgrade. Retain auto-connect, auto-sync and legacy actions.

Portable source checks passed. The Windows Rust/Slint compiler and
physical hardware are not available in this environment; run the normal
build and tests. Previous firmware interpreter tests are in the Stage 7
source release. The Stage 7A package intentionally contains no firmware.
