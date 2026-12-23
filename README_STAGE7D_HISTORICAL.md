# EmojiPad Rust Stage 7D — Auto-scroll during macro drag/drop

Studio v0.7.4; tray v0.7.0; existing sensor service and existing firmware
unchanged. This host-only package supersedes Stage 7's firmware-enabled
preview for the duration of the Rust conversion. No firmware update is needed.

## Stage 7D changes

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

### Upgrade from 7A, 7B or 7C (fast path)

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
