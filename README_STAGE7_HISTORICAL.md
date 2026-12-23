> **Historical development notes.** The old .NET deck exporter and migration scripts described here have been removed from the public source. Use the root README for native setup and publishing.

# EmojiPad Rust Stage 7 — Visual device macros (v0.7.0)

This full source release builds on Stage 6D. The tray and Studio both move to
v0.7.0; the separate Rust sensor service remains installed and unchanged.
The optional new prompt policy requires the included firmware 10.16A, based
on the Stage 10.15 optimisation source (previous build version 10.14C).

## Upgrade the Windows apps

1. Close Studio and both Rust/legacy trays. Leave the Rust sensor service running.
2. Unpack over the working Rust source folder (or into a fresh source folder).
   Do not rerun Export-DeckAssets.ps1 or Import-DeckActions.ps1 on a working native deck.
3. In PowerShell, run:

   ```powershell
   .\Build.ps1 -RefreshLocks
   ```

4. Start `.\bin\EmojiPadRustTrayPreview.exe` from a normal, non-administrator
   session. Open Studio from the tray. Existing imported decks, personal
   macros, paired device and approval are kept. Auto-connect and auto-sync
   remain enabled unless previously paused.

Upgrade both tray and Studio together. The local live-publication capability
has been advanced so a new Studio cannot publish against a running older tray.
Existing data/approval formats have not changed.

## New visual editor

Choose a deck button, then Macro editor. Blocks is the default view. Load a
starter or personal macro, or add blocks to an empty draft. Select a block to
edit its fields; changes update the XML draft immediately. Add appends at
the top level when Macro settings is selected. After inserts next to the
selected block. Inside inserts into a repeat, until, embedded call, Then or
Else; selecting an If and Inside inserts into its Then branch. Select the
Else row to add the alternative branch. Move up/down reorders siblings only.
Delete removes a block and its descendants after confirmation. Run modes:
once, toggle, hold. XML view remains available for advanced editing,
multiline text input and unsupported XML structures. Visual editing can
normalise formatting and expose an empty Else branch; it refuses to rewrite
XML containing comments, processing instructions or unknown fields.

Use Validate, then Use for button, Apply button changes, Publish deck.
Existing starter macros stay read-only templates. Saving to My macros does
not change already assigned macros. No macro is run during editing.
This is a visual list/branch editor, not yet the final drag-and-drop editor,
recording tool or debugger.

## New prompt behaviour

All existing macros remain "always" (the prompt opens with its default
preselected). Choose a Number prompt, Yes / No prompt or Multiple choice
prompt block. Set the Default value and Tap behaviour:

- **always:** asks on every execution, just as before.
- **default:** an ordinary tap sets the local variable to the default and
  continues without showing the prompt; long-press the macro button and
  release to open the prompt. The entered value overrides only that run.
  All "default" prompts in that invocation ask when long-pressed. Normal
  "always" prompts still ask. For toggle macros the override applies until
  the toggle run is stopped. Hold-to-run macros still cannot contain prompts.

The new XML attribute is `policy="default"` (explicit default required):

```xml
<macro>
  <prompt var="count" default="3" title="Rows" policy="default"/>
  <repeat count="$count">
    <tap key="DOWN" ms="40"/>
    <delay ms="100"/>
  </repeat>
</macro>
```

Numeric defaults: 0–10000. Yes/no: 0 = No, 1 = Yes. Multiple choice:
1-based option number. Prompt values and choices remain entirely on the
hardware. Long-press does not trigger a regular host action. The new mode
does not store an override as a permanent default.

## Firmware for the new prompt mode

Ordinary visual edits and v1–v3 macro programs work with the old firmware.
To use "default", compile and upload the included `firmware/` project for
the Guition JC4827W543C ESP32-S3 N4R8 using the existing PlatformIO setup
(`pio run -e jc4827w543c`, then `pio run -e jc4827w543c -t upload` with
the correct board selected). Close the tray before flashing, use your usual
verified USB/bootloader workflow, do not erase flash/SD or change partitions.
Use the firmware only for this supported hardware. Confirm firmware 10.16A
and correct serial in Device link; resume the tray, then publish the new
macro. This archive contains source, not a precompiled binary.

A new EMAC v4 opcode (23) distinguishes default-on-tap prompts from existing
opcode 21. Existing firmware deliberately cannot interpret v4. The tray
checks every resident manifest and queries capability bit 4 before any asset
upload. If the board lacks v4 support, sync pauses with a firmware-upgrade
message; upgrade first, then resume sync (review/reapprove if requested).
Do not use a Stage 6 tray to upload a v4 deck or downgrade firmware with
v4 macros still cached. For rollback first restore/re-publish a v1–v3 deck
using Stage 7, confirm it syncs, then revert the firmware/host applications.
Keep the last known-good firmware and deck backup.

## Test checklist

- Rust tray auto-connect, correct firmware/serial, auto-sync and existing
  decks, OBS, telemetry, emoji and text actions.
- Load "Move down N rows". Validate and assign its unchanged prompt: ordinary
  tap must ask, with 3 as the default.
- Change policy to default and publish. Test in an unsaved blank Notepad
  document with enough lines: tap moves the caret three rows, no modal.
- Hold the macro button until long press, then release. Prompt opens with 3;
  change to 5 and confirm. Next tap uses 3 again. Cancel a long-press prompt:
  it must not execute the remaining macro steps.
- Try Yes/No and Choice prompts; verify defaults and overrides, and that
  an ordinary prompt in a mixed macro still asks. Swipe across a macro
  button; no macro or host action should fire. Hold a regular launcher;
  it must not launch. Verify existing hold-to-run and toggle macros.
- Build a new conditional macro via Blocks with nested Repeat and Then/Else.
  Reorder/delete steps, switch to XML and back, Validate, save/reload.
- Confirm Studio can close while tray + sensor service continue working.

## Validation performed in this environment

Portable C++ tests passed for EMAC v1–v4 interpreter + SDP4 integration,
deck protocol, swipe and telemetry. Static source guards (including
existing Stage 3–6 guards and v4 preflight) passed. New Rust unit tests
are included for wire bytes, version gates, and visual XML editing.
The Windows Rust/Slint compiler, ESP32 toolchain and physical hardware
are not available here; run the normal build and the hardware checklist.
