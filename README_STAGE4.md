> **Historical development notes.** The old .NET deck exporter and migration scripts described here have been removed from the public source. Use the root README for native setup and publishing.

> Historical development instructions. Replace YOUR_DEVICE_SERIAL with your own verified physical serial and use the current executable names in the main README.

# EmojiPad Rust — Stage 4 Native OBS & Automatic Link v0.4

Incremental source preview based on Edd's working Stage 3. Build both tray and Studio.
No firmware, Rust sensor service, PC Mini-IPMI, driver, CDC, installed deck, or .NET app changes.
Keep your Stage 3 and .NET archives for rollback.

## Build

Close previous Rust tray and Studio and exit the .NET tray first. Leave the Rust sensor service running. Extract the new ZIP to a separate folder. Inspect the PowerShell scripts before running.

```powershell
.\Build.ps1
.\bin\EmojiPadRustTrayPreview.exe
```

Run the built tray as your normal logged-in Windows user, not from an elevated PowerShell.
Keep the three ICO files next to the EXE. The build uses x64 MSVC and runs Rust unit tests before release builds; the existing Slint Studio is unchanged apart from diagnostics. First build resolves additional Rust dependencies (tungstenite WebSocket, SHA-256, base64, zeroize). No Node.js, WebView, .NET runtime or async runtime required by the tray itself. Windows PowerShell configuration scripts are optional build/setup tools.

## Test 1 — Automatic link and approval

- First launch without the board: grey tray icon. Plug it in: amber while verifying, then colour. No need to enable the connection. Device link verifies the USB serial, telemetry identity and boot diagnostic. It never opens COM ports.
- First launch of Stage 4: host actions still disarmed; choose **Approve imported host actions** once after reviewing the profile. Stage 3 did not persist approvals.
- Approved profile is the exact byte SHA-256 digest of actions-v3.json and USB serial, protected with Windows current-user DPAPI in the separate approval-v4.dpapi file. On reconnect/restart, the tray uses the same profile only if both match, normal user and session notifications are available, and the interactive desktop is open. A new or altered profile needs explicit approval. A copy of the approved profile is immutable while armed; edits are not applied until subsequent approval/reconnection.
- Unplug or lock/sleep Windows: stop host actions and drop the OBS session. Replug/unlock/resume: verified link reconnects automatically; unchanged approved profile may rearm. Do not expect a cancelled macro to resume. If a prior action is still unwinding when the link returns, manually approve when idle.
- **Cancel / forget host approval** clears persisted consent and disarms; available even if disconnected. **Disable device connection** pauses the link for this tray session. Enable it again to resume. Tray restart defaults to connecting.
- The emoji-only menu option is deliberately temporary and revokes old remembered profile approval, so no deck actions unexpectedly return.
- On-device macro execution remains independent of the Windows tray. See README_STAGE3.md for supported input actions and host macro instructions (Stage 4 replaces Stage 3's manual link/approval steps).

The approval is a consent gate, not hardware cryptographic authentication or a defence against another program already running as the same Windows user. It binds the local profile, not the physical deck manifest. The synced button IDs must correspond to the configuration you review. No Windows login autostart change is installed by this preview.

## Test 2 — OBS

The new importer includes the existing native OBS plugin actions (not other plugins). Back up your Stage 3 profile, exit the tray or cancel/forget approval, then import:

```powershell
Copy-Item "$env:LOCALAPPDATA\EmojiPadRustPreview\actions-v3.json" "$env:LOCALAPPDATA\EmojiPadRustPreview\actions-stage3-backup.json"
.\Import-DeckActions.ps1 -Serial 'YOUR_DEVICE_SERIAL' -Force
notepad "$env:LOCALAPPDATA\EmojiPadRustPreview\actions-v3.json"
```

If the original profile does not exist, omit the backup and -Force. Replace the serial if you are using another pad. This imports but never edits the .NET deck files. If the preview profile has hand-written host macros, merge them back manually after reviewing. Approve the new profile from the tray menu. Only native 'obs' plugin commands are supported; non-OBS plugins and firmware-local macros are skipped.

Start OBS with WebSocket server enabled (Tools > WebSocket Server Settings). Password authentication recommended. The Rust tray reads the original **%APPDATA%\EmojiPad\obs.json** port/encrypted password for the current user, without altering it. If absent or authentication fails, run this in normal Windows PowerShell under the same user (optional, creates a separate Rust config, not the old config):

```powershell
.\Configure-OBS.ps1 -Port 4455
```

Restart the tray if already connected; otherwise it retries every four seconds. No plaintext password is written or logged. The password is decrypted only when connecting. The optional setup script uses Windows PowerShell's DPAPI support.

Check Studio > Device link > OBS. With at least one approved OBS binding, it will automatically attempt localhost:configured port (default 4455), authenticate and subscribe to OBS events. With none, the worker is asleep and does not connect. No externally reachable listener, HTTP URL from config, remote server, executable plugin or Node.js host. The 250 ms read timeout and bounded RPC timeouts run on a separate worker, never in the HID loop. Status is derived from OBS responses/events and periodically refreshed; the pad receives changed feedback only, up to four changed and four cleared reports per heartbeat. OBS commands are dropped if offline/busy/stale; no replay after reconnect.

Test in this order:
1. With OBS closed, verify "Waiting for OBS"/OFFLINE. Normal EmojiPad buttons and telemetry still work.
2. Start OBS, verify "Connected". Test scene change and local start/stop recording first. Confirm scene ON AIR, REC, and idle state overlays. Switch scenes or record from OBS itself and confirm the pad follows.
3. Test microphone mute/unmute with a configured input name (MUTED when muted).
4. Stream commands are mapped, but only test with a private/test stream when ready.
5. Close OBS, verify OFFLINE overlay; press an OBS button while closed (must not be replayed on reopening). Start OBS again; feedback updates and the buttons respond on fresh presses.
6. Unplug/replug and restart tray; verify consent restore. Cancel/forget; press ordinary host and OBS buttons (must not execute), then reconnect (must stay disarmed). Verify changing the profile while disarmed requires new approval.

Actions: scene.select (literal name or @scene:1..5, OBS list order), record.toggle/start/stop, stream.toggle/start/stop, mic.toggle/mute/unmute (exact OBS input name). Feedback uses existing Stage 10.14C/10.15 HID report 0x82. OBS page must already be available on the device; live scene caption updates, application-triggered page visibility changes, and deck manifest synchronization still require the .NET app and are not included. If the OBS page was hidden on the pad, make it visible and sync once using .NET while the Rust tray is closed. The preview will not automatically flip decks, change labels, or upload anything.

The Studio is still a local sample editor, but the Device link and system monitor pages show live data. Studio does not start OBS or own USB.

## Benchmark

Close Studio and use the same 60-second script as before:
```powershell
.\Measure-Resources.ps1 -Seconds 60 -Label stage4-obs-closed
.\Measure-Resources.ps1 -Seconds 60 -Label stage4-obs-open
.\Measure-Resources.ps1 -Seconds 60 -Label stage4-studio-open
```

Compare Stage 3 armed idle 3.33 MiB tray private, 6.33 MiB sensor service private, 9.66 MiB combined on your PC. New build's resource figures must be measured; an OBS connection consumes some extra memory. Sensor service remains unchanged.

## Verification and scope

Portable source guards and firmware constant checks ran successfully; included Rust tests cover protocol report packing, host action validation, OBS authentication vector/target/feedback, trust record digest and DPAPI round trip. This preparation environment has no Rust compiler, Windows SDK or hardware, so compilation, actual OBS authentication/control and Windows/USB runtime are not verified here. Build.ps1 runs the Rust tests on your Windows machine. This is an incremental preview, not a production updater or installer. Keep the known working Stage 3 and .NET backups. No multi-pad support yet. Full deck/asset sync, dynamic labels, display power, full Studio editor/macro integration and verified firmware updater remain upcoming.

OBS protocol reference: https://github.com/obsproject/obs-websocket/blob/master/docs/generated/protocol.md
WebSocket crate reference: https://docs.rs/tungstenite/0.28.0/tungstenite/
