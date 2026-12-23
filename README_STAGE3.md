> **Historical development notes.** The old .NET deck exporter and migration scripts described here have been removed from the public source. Use the root README for native setup and publishing.

> Historical development instructions. Replace YOUR_DEVICE_SERIAL with your own verified physical serial and use the current executable names in the main README.

# EmojiPad Rust — Stage 3 Native Actions v0.3

A source-only incremental preview based on the hardware-tested Rust Stage 2 (v0.2).
Keep the existing .NET Stage 10.15 application as your fallback. No firmware or sensor service update is needed. The current ESP32 firmware 10.14C still performs existing device-local macros, including touchscreen prompts, hold/toggle, mouse instructions and conditional blocks. The new tray must never replay them.

## Build & start

Close the v0.2 Rust tray AND Studio, and exit the old .NET tray. Leave the Rust sensor service v0.3 running. Extract this ZIP to a new directory. Inspect scripts before unblocking them. Use your existing x64 MSVC Rust toolchain:

```powershell
.\Build.ps1
.\bin\EmojiPadRustTrayPreview.exe
```

**Launch the tray as a normal logged-in user, not an administrator.** If the compilation was in an elevated shell, launch the built EXE from Explorer or a non-elevated PowerShell. The tray will refuse to arm Windows actions if elevated or Windows session notification registration is unavailable. No changes to services, autostart, driver installation, serial bus, firmware, telemetry or existing deck storage. Keep all three supplied ICO files alongside the EXE. New version uses the same process names and singleton guards as the previews. First build resolves Cargo dependencies and creates lockfiles; subsequent builds retain the locks. The tray adds serde/serde_json and URL parsing to validate configuration; no extra runtime, native GUI toolkit or Node.js in the tray.

## Test 1: device link & emoji typing

1. Open Studio > Device link. With USB disconnected or disabled the tray icon is grey. When verifying a candidate it is amber; after the verified boot diagnostic it is the original full-colour icon. Device link stays separate from telemetry.
2. Right-click tray > Enable device connection. Confirm the USB serial and firmware. Telemetry should still work on the pad and Mini-IPMI.
3. Right-click tray > **Enable emoji typing only**. Confirm. Open normal Notepad and focus the text field. Press several emoji tiles including an emoji outside the basic multilingual plane, and verify correct characters.
4. The Device link page displays action state, successfully completed, stopped and dropped counts. It does not log raw emoji text or action values. Deck button events are still counted, but not executed in emoji-only mode.
5. Cancel / disarm host actions from tray menu. The icon should remain coloured while communication continues. Unplug/replug: icon grey, then amber briefly, then full colour; host actions remain disarmed and require explicit approval again.
6. Pressing an emoji without arming must not type anything. Windows may reject injection into elevated or protected targets; do not elevate the tray to work around that. Test in Notepad first.

## Test 2: bring back the existing host buttons

The old .NET app writes its configured decks to %APPDATA%\EmojiPad\decks\*.json (with index.json), or the old monolithic decks.json. This migration **reads those files only**; it does not alter them, package assets, upload a deck, or read/execute plugin configuration. It retains the stable PageId and button Id, skipping hidden decks, unsupported commands, monitor tiles, sound and plugins and firmware-local macros.

Run the importer with the USB serial shown in Studio (replace the example with your own serial). It writes a separate local preview profile:

```powershell
.\Import-DeckActions.ps1 -Serial 'YOUR_DEVICE_SERIAL'
notepad "$env:LOCALAPPDATA\EmojiPadRustPreview\actions-v3.json"
```

Review the entire copied file. Confirm its page/button IDs and values correspond to the deck **last synced to the physical pad**, not an unsynced edit. An old cache can have different IDs/labels from the latest .NET config; we have not implemented reading/verifying the full on-device manifest yet. Remove bindings you do not wish to run. If in doubt, start emoji-only. The importer refuses to replace an existing preview profile unless -Force is explicitly supplied; back up any test edits first. Use -EmojiOnly to create an empty profile if desired. The tray performs independent full schema validation when loading the file, rejecting malformed/duplicate bindings or unsupported values with a page/button error.

Disarm emoji-only mode, then right-click tray > **Approve imported host actions**. Review the confirmation and accept only for the intended connected serial. The validated profile is copied into memory and does not silently reload when the file changes. Edits require disarm/review/rearm. This is a trust/consent gate for local configurations, not a cryptographically authenticated profile or USB device. Anyone with the same Windows user privileges can edit local files, so use only trusted profiles.

Supported host action types:
- text: 1–512 UTF-16 units, Unicode input
- hotkey: modifiers then one supported key, or a single supported key. Ctrl/Shift/Alt/Win and common keys/F1–F24/numpad/media.
- media: PLAY_PAUSE, NEXT_TRACK, PREV_TRACK, STOP, MUTE, VOLUME_DOWN, VOLUME_UP (may also be specified by hotkey)
- launch: explicit local fixed-drive .exe path (no arguments, scripts, network shares or PATH search), or notepad.exe, calc.exe, mspaint.exe resolved from Windows system directory
- url: only validated HTTP/HTTPS without embedded credentials, opens in default browser
- host_macro: explicit, bounded host-only steps; see next section

Try a harmless text tile, a Copy or other benign shortcut, calculator/Notepad and a trusted website. Avoid buttons that control power or delete data. Test device-local macros normally: pressing a valid firmware macro runs on the pad without a corresponding host button report. The Rust host never converts old "macro" bindings into host macro jobs. On-device macros can run even when host actions are disarmed.

## Test 3: optional host macro runner

The old macro editor compiles XML into EMAC for the ESP32 and supports touchscreen prompts/hold. It is not a Windows scripting language. This stage preserves that runtime and adds an independent, small host macro interpreter for explicit *host-reporting* buttons in the separate JSON profile. This lets us exercise the new native engine without changing firmware. Do NOT map an existing local macro to host_macro.

First choose a harmless existing **text action** button on a previously synced page. With host actions disarmed, tap it and read the page and button ID from Device link's Last event. Then create a test copy (replace example IDs):

```powershell
.\Import-DeckActions.ps1 -Serial 'YOUR_DEVICE_SERIAL' -TestPage 1 -TestButton 2 -Force
notepad "$env:LOCALAPPDATA\EmojiPadRustPreview\actions-v3.json"
```

The script checks that the chosen binding is an existing text button, then overrides only that copied binding. It uses a variable, loop, IF and delay to type "Hello! " three times. Approve imported actions, focus Notepad, press that button. The physical button label stays unchanged. No deck sync is performed. Verify action counts and text, then disarm. Re-import without -TestPage/-TestButton (and with -Force) to restore the copied normal actions. The example JSON in examples/host-macro.json documents the schema; replace placeholder IDs and serial before using it. Do not install the example blindly.

### Host macro blocks

Each step is a JSON object with a type:
- text: value (string)
- hotkey: value (shortcut)
- down / up: key (only keys held by this macro may be released; text cannot run while macro keys are held)
- delay: ms (integer or "$variable", 0–30000)
- repeat: count (integer or "$variable", 0–100), steps (list)
- if: condition ({var,op,value}), then (list), else (optional list)
- until: condition, steps (pre-test loop; max 100 iterations)
- break: exit nearest enclosing loop
- var: var (name), op (set/add/sub/mul/div), value (int32 or "$variable")

Variables are case-insensitive, default zero and scoped to one invocation. Comparisons: eq/ne/lt/le/gt/ge. Numeric overflow or division by zero stops the macro. Max 4 levels of control nesting, 16 variables, 256 source blocks, 1,000 runtime steps, 60 seconds, 8,192 input units. One active host action at a time, no backlog (extra presses while busy are dropped). No arbitrary process arguments, script execution, file operations, network commands, or plugin calls from macros. Windows-side prompts, toggle/hold, mouse and recorder are not ported here; existing hardware-local versions remain available.

To test cancellation, use a test macro with a 5-second delay. Change the focused window, disarm using the tray menu, or unplug the pad while it runs. It should stop on cancellation/focus change/disconnect, not restart when reconnected. For held-key tests use harmless keys in Notepad, e.g. Shift then delay then release. The worker releases its own held keys on normal completion, stop or error, including best-effort cleanup if Windows rejects input; Windows restrictions, forced process termination or driver failure can prevent cleanup. A previously started program/browser cannot be unlaunched. Launch and shell calls already in progress are not cancellable. Detection of disconnect is bounded by HID driver behavior, not instantaneous. No automatic replay.

## Benchmark & limitations

```powershell
.\Measure-Resources.ps1 -Seconds 60 -Label stage3-connected-disarmed
.\Measure-Resources.ps1 -Seconds 60 -Label stage3-armed-idle
.\Measure-Resources.ps1 -Seconds 60 -Label stage3-studio-open
```

Close Studio for the idle measurement. Keep the telemetry service running. Compare against v0.2 (same process names). The action worker blocks on a bounded channel when idle; no UI timer in background tray, no global keyboard hooks, no polling for key presses. Status publishing uses existing heartbeat wakeups and avoids writing unchanged snapshots. The full-colour icon indicates a verified connection, not authorization to inject actions. See Device link for arming and action diagnostics.

Still outstanding: full Rust deck syncing/asset rendering, macro XML compilation/editing integration, native OBS (next), sound, clipboard paste mode, display-power sync, clicker/focus policy, favorites, firmware updater, optional isolated plugins and installer. The current Studio deck and macro editors still save only the local sample preview; they do not change or arm the action profile. No multi-pad support or firmware changes. Re-use the original Stage 10.15 tray to edit/sync decks until that feature is ported (first exit Rust tray entirely). The native engine uses normal Windows input restrictions. No anti-cheat compatibility guarantee. Do not use this preview in games until tested; respect their rules.

## Verification

Portable source guards verified firmware protocol constants, local macro interception, action/profile gates, three ICO assets, and x64 FFI structure sizes. Rust unit tests for Unicode report decoding, profile validation, sample loop logic, nested IF/break/until, arithmetic and input ABI are included and run by Build.ps1, without triggering real input. The Linux workspace used to prepare this source had no Cargo/Rust compiler, PowerShell or Windows SDK/runtime. No Rust compile, PowerShell execution, Windows injection, actual hardware test or performance result for this new stage is claimed. Please run the included build/tests, then the staged hardware checks.

Windows API references used in implementation:
- https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput
- https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shellexecutew
- https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-shell_notifyiconw
