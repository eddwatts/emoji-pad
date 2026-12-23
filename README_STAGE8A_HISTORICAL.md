# EmojiPad Rust Stage 8A — First run and full-screen Studio

Studio v0.8.1; tray v0.7.0; firmware and Rust sensor service unchanged.
Retains the Stage 8 colour-coded macro editor, recorder and debugger.

## Upgrade

Close Studio only, extract this full source archive over your current Rust
source, and run:

```powershell
.\Build-Studio.ps1 -RefreshLock
```

Keep the current Rust tray and sensor service running. On a new computer
without the Stage 7 tray build, use `.\Build.ps1 -RefreshLocks` instead,
then start `.\bin\EmojiPadRustTrayPreview.exe` and open Studio.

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
and Save deck. The library is saved locally, not sent to USB. When ready:
connect your board, open Device link, wait for the verified connection,
click Pair connected board, confirm its USB serial, then approve the new
profile once in the tray. Future approved updates use the existing
automatic publication and sync flow. Pairing is explicit because syncing
a new library can replace the deck currently on your physical board.

Existing native decks and macro files are never reset by startup.
If matching files are missing from an incomplete installation, restore
them rather than overwrite them. An interrupted matching first-run seed
can be resumed. If you want to migrate existing .NET decks *instead* of
starting with a new native library, run the existing migration process
before the first new Studio launch. Do not run the migration script over
native edits; the existing guard protects those edits.

## Stage 8A acceptance checklist

- On an existing installation, open Studio; verify it starts maximised,
  restore and resize it, then enter and exit the optional full-screen mode.
  Confirm all decks and macro assignments are unchanged.
- On a separate clean Windows user account, start Studio without a board
  or a prior .NET setup. Confirm Everyday and Macro editor are editable,
  save a change, close and reopen, and confirm it persists.
- Connect a board, verify the USB identity and pair it explicitly. Confirm
  the new profile requires one approval and that subsequent saved updates
  sync normally. Use harmless starter actions for initial testing.
- An incomplete existing library must produce an error rather than reset
  existing data. New Rust unit tests cover initialisation, partial files
  and interrupted starter recovery.

Portable source safeguards and edge-scroll model checks passed. Windows
Rust tests, actual Slint window interaction and USB pairing still need
validation on Windows. No new Cargo dependencies, tray changes or firmware
changes were made.

## Stage 8 functionality retained

## Block accent colours

The dark surfaces and teal selection/drop indicators remain unchanged.

| Type | Accent |
|---|---|
| Keyboard and text | Teal |
| Mouse movement, buttons, wheel | Blue |
| Delay | Amber |
| Control: repeat, until, if, then, else, break, call | Coral |
| Variables and arithmetic | Violet |
| Prompts | Pink |

The titles remain visible, so colour is never the only distinction.
Repeat and Until are classified as control even though the existing palette
contains them in Timing.

## Record
Select a deck button, open Macro editor and choose Record. Select input types
(keyboard, mouse buttons/wheel, and optional movement). Start recording and
switch to the intended application within four seconds. Release any held
keys/buttons before recording. Use a non-sensitive test window such as Notepad.
No keyboard/mouse hooks are installed before this explicit countdown completes.
Only physical input in the selected foreground window is accepted, and mouse
events must also lie in that window. Injected input is ignored.
F12 ends recording (not captured, still passed through to the target app).
Focus change, two minutes, 400 captured events, Stop, navigation or shutdown
also end capture. Navigation away discards the in-memory recording. Recorder
does not read text fields, clipboard or passwords; nevertheless physical key
events can represent sensitive text, so never enter credentials while recording.

The capture is not saved or synced. Review the generated XML, then Append to
macro inserts validated, editable blocks at the macro root. Drag blocks into
loops/branches as needed, validate, Use for button, Apply button changes and
Publish normally. Discard leaves the original draft untouched. If the existing
draft has unsupported visual XML or fails compilation, append refuses to
modify it. Recorded key repeat is not reproduced explicitly, unsupported
keys are omitted, and cursor movement uses sampled, relative screen deltas
(40ms maximum sampling rate plus click/wheel positions). Windows mouse
acceleration and target device HID cadence may make playback approximate.
The recorder balances keys/buttons pressed during capture with releases
when stopping, and accounts for the normal 8ms EMAC pacing when generating
delay blocks.

## Debugger
Open a macro draft and choose Debugger. Reset compiles exactly the current
firmware-compatible EMAC stream without device or host input access.
Step advances one compiled instruction, Run advances up to 500 instructions
and pauses at prompts or the chosen breakpoint (1-based compiled instruction
number, 0 disables it). To continue past a breakpoint, Step or clear it.
The trace shows the latest 200 simulated instructions, named variables,
estimated elapsed time and the next operation. A prompt shows the default
and allowed range; supply an answer and resume. Once-mode completes, while
toggle/hold simulate repeat cycles until stopped. Arithmetic faults stop
the simulation. The debugger limits work to 100,000 simulated instructions
or one virtual hour (the real firmware allows up to 1,000,000 instructions).
Random uses a fixed seed for reproducible debugging; time is approximate.
Current firmware prompts always open, including macros marked prompt="long".
The simulator does not model physical HID, state of external apps or
touch gestures. Leaving the debugger drops its snapshot without editing
the macro.

## Windows acceptance checklist (Stage 8)
1. Open an existing mixed macro and verify the six accent colours, selection,
   nested drag/drop and edge scrolling.
2. Record keyboard and clicks in Notepad, stop with F12, and check the review
   has balanced key/mouse down and up and delays. Try mouse movement separately.
   Confirm typing before Start or after Stop is not recorded, and changing
   foreground window stops capture. Try closing Studio during a recording.
3. Discard a recording; confirm the draft is unchanged. Record again, append
   to an existing valid macro, view both Blocks and XML, then Validate.
4. Debug a macro that sets a variable, repeats, branches and prompts. Step,
   set a breakpoint, Run, answer the prompt, and check the final variables.
   Confirm no actual keyboard/mouse input reaches the target application.
5. Open/close Studio repeatedly, check the disconnected/connected tray state,
   device telemetry, and idle memory/CPU. The tray/service should be unchanged.

Portable source guards and previous edge-scroll geometry tests passed.
The Windows Rust tests, Slint target compile, hook installation and actual
pointer interaction have NOT been run in this environment. Test a harmless
macro first. Report the first complete build error if one occurs.

## Previous editor features and compatibility



Hold a dragged macro block just inside the top or bottom edge of the
visible block list to scroll in that direction. The speed increases as
the pointer approaches the edge. Move the pointer away from the edge
to stop; release to drop at the currently highlighted position.
Dragging outside the viewport cancels the drop. The timer stops at
either scroll limit, when releasing/cancelling, or on leaving block
mode. It runs only when scrolling is needed during an active drag.
The pointer stays anchored to the viewport even while content moves,
so drop coordinates and highlighting follow the row underneath it.

No background thread, dependencies, macro format or firmware changes.

### Stage 7C nested movement retained

Existing macro steps can now be moved between root, Then, Else, loops
and embedded macro bodies. Moving a container moves its entire subtree.

- **Move up:** if the previous sibling is an If or other container,
  enter it at the end (If defaults to Then). Otherwise move before
  the sibling. At the start of a nested branch, move before its owner.
- **Move down:** enter a following container at its start, move after
  an ordinary sibling, or move after the owner at the end of a branch.
- **Move out:** put the selected step immediately after its containing
  If, loop or call, one nesting level out.
- **Drag a row:** the grip (≡) or row body can be dragged. A teal line
  at the top or bottom means before or after the target; either
  position is at the target's own nesting level. The highlighted
  centre of a loop, call or branch means inside it (append).
  Drop on the centre of an If to enter Then, or directly onto Else
  to enter Else. Drop on the macro-end row or empty area below the
  list to append at the root. Edge scrolling brings distant targets
  into view before release.
  Dropping outside the list cancels; Then and Else cannot be dragged.
- The moved subtree and attributes are preserved and the moved
  block stays selected. Invalid/self-descendant drops do not change
  the XML. Editing can temporarily produce a macro requiring further
  fixes (e.g. moving the last step out of a Repeat); Validate still
  checks the final macro before assignment.

### Stage 7B improvements retained

- All 27 existing visual block types are exposed through six short,
  visible categories: Keys, Mouse, Timing, Logic, Vars and Prompts.
  The selected type is marked with a check. Choose a type, then add
  it at the root, after the selection, or inside a nested container.
- If, If AND and If OR always have Then and Else branch rows.
  Select the condition and use Into Then / Into Else; or select a
  branch row and use Add inside. Else is part of If, not a standalone
  instruction.
- Run mode (once, toggle, hold) is always visible in block mode.
  Macro settings selects the macro root and explains the modes.
- Closing Studio confirms unsaved sample, applied deck, or unassigned
  macro edits; all confirmations are owned by the Studio window.
  Close stops UI polling, wakes the telemetry worker, requests
  cancellation of its outstanding synchronous I/O if necessary,
  waits up to approximately 1.2 seconds for its exit, and releases
  the UI and singleton normally. The idle worker remains asleep,
  with no new background polling. Tray/service remain running.
  This targets the reported stuck Studio process, but the exact
  cause of Windows denying termination has not been reproduced.

### Earlier upgrades (historical)

Save your work and close **Studio only**. Extract this archive over
your existing source tree, then run:

```powershell
.\Build-Studio.ps1 -RefreshLock
```

Keep the existing Stage 7 tray and Rust sensor service running.
Do not remigrate; all installed decks and native macro libraries remain.
Open Studio via the tray after the build.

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

## Windows acceptance tests

**New edge-scroll tests:**

1. Create/load a macro with enough blocks to require a scrollbar.
2. Drag a block from near the top to the bottom edge and hold.
   The list should scroll down continuously, including after the
   original source row scrolls out of view. The highlighted target
   should follow the pointer. Move away from the edge and release.
3. Repeat upward. Release onto a Then or Else branch that was not
   initially visible. Verify the XML nesting and selected block.
4. Test both scroll limits, a short list that needs no scrolling,
   cancellation by dragging outside the list, and ordinary clicks.
   The list should stop scrolling immediately on release/cancel,
   and no timer should run when the editor is idle.
5. Switch to XML and back, verify the editor remains responsive.
   Validate and test on a safe macro.

The portable scroll math test and structural guards passed; live
Windows pointer capture and scrolling still need target testing.


**New nested move tests:**
1. Add an If, then a Delay at the macro root after it. With Delay
   selected, Move up should nest it inside Then.
2. Move down from the last step of Then should return it to the
   root after If. Use Move out to do the same from anywhere in Then.
3. Drag Delay onto Else (highlighted centre). Drag it back to Then,
   then onto the top or bottom of the If to move it outside.
4. Drag a loop with children across branches; all children and values
   should move together. Try dropping a loop on its own child:
   the XML must remain unchanged. Check that dropping outside the
   visible list does nothing. Use the new edge scrolling to reach
   targets far away, or use the move buttons.
5. Switch to XML, verify nesting and Validate before assigning.

**Regression checks:**

1. Select a deck button, open Macro editor, choose Mouse / Mouse move,
   then Add at end. Set X and Y. Select Timing / Delay and add it.
2. Choose Logic / If; the Then and Else rows should be visible.
   With If selected, choose a block and click Into Then; reselect If
   and click Into Else. Select Else and Add inside to nest another step.
3. Try all six categories. Use Macro settings to return to the root.
   Change the always-visible Run mode from once to toggle or hold.
   Switch to XML and verify the run attribute and nested branches.
   Validate. Hold macros cannot contain prompt blocks.
4. Load a starter or personal macro, validate, use for button, apply,
   publish; check the running tray syncs on the existing firmware.
   A newly added prompt defaults to long. Validate warns that the
   existing firmware still asks in both modes.
5. Close Studio (with no edits, then with unsaved edits). Cancel a
   close once and verify Studio continues to function. Confirm close.
   Test from System monitor while live readings are being fetched and
   from Device link. Reopen via tray and verify it is responsive.
6. Check after a few seconds that Studio has gone:
   ```powershell
   Get-Process -Name EmojiPadRustStudio -ErrorAction SilentlyContinue
   ```
   No output is expected. Tray and sensor service should remain.
   If the process still remains or Windows reports Access Denied,
   capture its PID, path, and whether the tray was started elevated;
   do not disable process or driver protection to work around it.

Portable source checks passed, including all 27 palette types. New Rust
unit tests cover arrows, outdent, moving subtrees across branches,
index shifts, wrong targets and exhaustive source/destination pairs,
in addition to the Stage 7B palette and shutdown tests. The Windows Rust/Slint compiler
and hardware are unavailable here; the normal Windows build must run
these tests and the manual acceptance checklist. This is a host-only
source release; no firmware flash and no changes to the tray binaries.
