# EmojiPad Rust Stage 6D — built-in starter macros (Studio v0.6.3)

Stage 6C tray v0.6.2, telemetry service, firmware, device profiles, automatic
sync and existing native macro library are unchanged.

## Upgrade from Stage 6C

Close **Studio only**. Leave the tray and Rust sensor service running.
Extract this source archive over your working Stage 6C source folder.
Run from the folder containing Build-Studio.ps1:

```powershell
.\Build-Studio.ps1 -RefreshLock
```

Open Studio from the tray. For a full fresh build or upgrade from a version
before 6C, close both tray and Studio and run .\Build.ps1 -RefreshLocks, then
.\bin\EmojiPadRustTrayPreview.exe. Do not rerun migration on an existing
working native deck. Stage 6C usage and safety notes are in README_STAGE6C.md.

## Original starter library

The ten XML templates below are byte-for-byte copies of the built-in
.NET library. They are embedded in the Studio executable at build time.
Neither the old .NET library nor the user's existing Rust library is modified.

| Built-in macro | Behaviour |
|---|---|
| Copy to previous window | Ctrl+C, Alt+Tab, Ctrl+V, with delays |
| Find | Ctrl+F |
| Move down N rows | Prompt for count, repeat Down |
| Open File Explorer | Win+E |
| Reopen browser tab | Ctrl+Shift+T |
| Save | Ctrl+S |
| Screenshot snipping tool | Win+Shift+S |
| Switch virtual desktop left | Win+Ctrl+Left |
| Switch virtual desktop right | Win+Ctrl+Right |
| Undo | Ctrl+Z |

1. Select a deck button and open Macro editor.
2. Choose from **Starter macros** and click **Load starter** (confirm replacing
   the XML in the editor if necessary).
3. The loaded XML is an editable copy, not a live reference to the template.
4. To keep a personal version, enter a name in the My macros area and Save.
   You can also export the XML.
5. Use for button → Apply button changes → Publish deck. Wait for the
   approved automatic sync before testing the button.

Starter templates are not part of the deletable My macros list. They are
not copied into the user's directory and do not auto-execute or auto-assign.
Existing assignments and approvals remain unchanged until normal publication.

## Verification

Source guards include the expected ten names, XML parsing and embedding
paths. All files were compared byte-for-byte with the old built-in templates.
The new Studio Rust unit test compiles all ten with the actual Rust macro
compiler. The Windows build/test and interaction with the target pad have not
been run in this environment. No added dependencies or background overhead.
