# Stage 6A — native macro assignment and launcher

Apply over Stage 5B or 5B.1, keeping your existing Rust data. This patch also
includes the Stage 5B.1 multiline caption compatibility changes. It only
changes Studio; no firmware update, telemetry service change or tray rewrite.
Do not re-export the .NET library over native edits.

## Install

Close Studio and both tray applications; leave the Rust sensor service running.
Extract the patch directly into the same source directory containing Build.ps1.
Build the modified Studio (first build refreshes the existing Cargo.lock for
the pinned roxmltree 0.20.0 parser and new Studio version):

```powershell
.\Build-Studio.ps1 -RefreshLock
.\bin\EmojiPadRustTrayPreview.exe
```

Future Studio builds use .\Build-Studio.ps1 without -RefreshLock.

## Test the launcher

In Deck library select a button, choose **launch**, browse (…) for an installed
.exe, or enter its absolute path. The separate Notepad action is no longer
offered and old Notepad actions display as launch / notepad.exe. Existing
notepad.exe, calc.exe and mspaint.exe still work. If an imported launcher was
skipped previously, explicitly applying a valid target recreates the binding.
No shell commands, command-line arguments, shortcuts (.lnk) or scripts are
enabled in this release; that is the existing tray security policy.

## Test macro assignment

Select a spare button. Choose **macro**, then **Edit / choose macro**.
**Choose saved macro…** opens %APPDATA%\EmojiPad\macros if that folder exists.
You can also edit the XML or start with New example. Validate shows bytecode
version, instruction count and size. Use for button returns to the deck.
Apply button changes commits to the local draft. No macro runs during editing.

Close both tray apps, Publish deck, restart the Rust tray, review and approve
host actions, and enable verified CDC sync as before. Test on a harmless
text document first. Device macros are stored in the existing SDP4 manifest,
execute on the ESP32, and are not also replayed by the host. The .NET
macro library is read-only to Studio and the previous published deck is
backed up by the existing publisher. Existing macro bytecode is preserved
when its action source is unchanged. Switching a macro to another action
removes its compiled bytes from the manifest. Changing a button's label or
geometry does not silently enable a skipped host binding.

The XML compiler ports Stage 10.15 physical keyboard operations, UK/US text,
mouse operations, delay, loops, variables, compound/nested conditions,
numeric/yes-no/choice prompts, embedded calls, toggle and hold. It rejects DTDs,
unknown attributes/steps, excessive nesting, size violations and invalid
operands. Disabled comment blocks remain in the source and don't emit code.
It does not yet provide the visual block editor, recorder, debugger, or full
macro library management. The original .NET library can be imported by
choosing an XML file from it, without running the .NET application.

## Verification and rollback

Source guards and the existing C++ firmware deck and macro regression tests
pass. Rust unit tests are included for the compiler and for action assignment,
bytecode preservation, invalid macro rejection and manifest round-tripping.
Windows Rust compilation and live hardware validation are still required.
Use Restore-DeckBackup.ps1 with the backup created at publish if necessary.
