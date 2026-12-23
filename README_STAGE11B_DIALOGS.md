# Stage 11B — Themed dialogs (v0.11.1)

Build both tray and Studio together. Close both first; keep the Rust sensor service running.
Extract over Stage 11A (retain the previously built bin/Updater, bin/Firmware and local user data), then:

```powershell
.\Build.ps1 -RefreshLocks
.\bin\EmojiPadRustTrayPreview.exe
```

Use a normal non-elevated session to run the tray. No firmware or sensor-service rebuild is required for 11B. The factory image output permissions fix is included; rebuilding factory packages is optional if the existing files already work.

- Centered Studio modal, dimmed workspace, themed named actions, safe default Cancel / Not now. Escape cancels; Tab/arrows select; Enter activates the selected choice. Native file pickers remain. Startup failures when Studio cannot open retain a Windows error dialog.
- Page/button/macro removal, replacement, import, discard, linking, backup restore and close review use the shared modal. Native deck edits still require explicit Apply / Publish; sample changes can Save and close.
- Tray opens Studio only when a choice or alert is needed; no added GUI runtime or idle worker in the tray. The existing Studio snapshot timer receives bounded one-use local requests. Consent binds the exact review and current request; timeout, session lock or disappearing target cancels. The tray rechecks firmware target and package before writing.
- Factory selection has independent JC4827W543C and JC4827W543R buttons; ESP32 ROM does not identify touch controller. Select the actual board label. Blank and replace-demo choices are named; a final verification/confirmation is still necessary.
- Normal updates have Cancel / Verify only / Install firmware, then global maintenance progress. Verify only can reboot into ROM but does not write flash. Factory replacement erases internal flash; the SD card is separate.
- Host-generated input cannot target Studio while focused. Device-local hardware macros are separate; avoid using them during maintenance.

## Test on Windows
1. Open Studio, cancel page/button deletion using Escape; check the draft is unchanged. Confirm a disposable draft edit; discard it.
2. Check Tab/arrow selection, narrow/maximized layout, scrolling long reviews, background clicks and close behavior. Native file open/save should stay usable.
3. Start new-board setup and cancel at each page using a disconnected device (no writes). Check named C/R choices. Test correct factory image only on the matching board.
4. Verify an existing firmware package with Verify only first; check progress and the result modal. Confirm that Cancel never reboots/writes. Do not unplug during an active maintenance operation.
5. Test lock/unlock, unplug before consent, Studio close, restarting tray, and ordinary onboarding. Test backup restore only on a disposable library with both trays closed.
6. Recheck existing OBS, macros, telemetry and tray idle use.

Portable source guards, installer guards and Python packaging/flashing unit tests pass; native Windows Rust/Slint compilation and actual hardware/UI behavior have not been verified in this environment.
