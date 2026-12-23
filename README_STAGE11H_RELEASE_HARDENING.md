# Stage 11H — release-candidate hardening

Desktop (tray and Studio): **0.11.7**. Sensor service: **0.3.5**.
Full EmojiPad C and R firmware: **10.17.1**. This is a maintenance release, not a new protocol or deck format. The standalone PC Stats display and Mini-IPMI firmware are unchanged.

## Findings and fixes

| Priority | Area | Finding and implemented fix |
| --- | --- | --- |
| High | App-only firmware updater | Factory provisioning refused protected flash, but application-only updates did not perform the same explicit secure-boot/flash-encryption check. Both helper copies now reject these devices before stub upload, flash read or write. Unknown/error states fail closed. |
| High | Windows service start/installer | SCM was told Running before the single-instance guard and named pipe were acquired. A pipe collision could therefore escape the installer's two-second startup check. The service now waits for pipe initialization (bounded five-second readiness handshake) before advertising Running. With the legacy pipe disabled, it reports ready after worker creation. This is readiness of the configured IPC, not proof of working hardware sensors. |
| High | Firmware CDC/SD | An unexpected host exit could leave an incomplete asset and binary CDC ownership indefinitely, preventing SD persistence. Fresh HELLO discards pending bytes only; a 60-second inactive claim releases the session and allows SD persistence again. Tray also explicitly ABORTs incomplete transfers on claim for backwards compatibility with older firmware. Committed asset CRC and bytes remain untouched. |
| Medium | Installer service switch | Recheck the copied executable and official module hashes and recheck service identity/account/mode/state/PID and running apps before the final stop/switch. Refuse changes when staging is no longer current. Keep the existing A/B slot and rollback scheme. This does not make concurrent external administrator changes transactional. |
| Medium | Sensor discovery | Two enumerated interfaces claiming the same COM port with conflicting physical serials previously overwrote each other in a map. Conflicts now abort COM discovery rather than selecting one identity. Duplicate identical observations remain valid. |
| Medium | Sensor resource bounds | Read at most 16 KiB + 1 from service.conf and 1 MiB + 1 from a PawnIO module before rejecting oversized inputs. Existing pinned module hashes and driver-free fallback remain. |
| Low | Firmware deck index | Validate that the selected page is present before mutating the caller's index. A malformed SDIX cannot partially replace the last accepted index. |
| Low | Bundled firmware version index | Reject an oversized advisory index instead of accepting a valid prefix with undisclosed trailing bytes. The tray still independently validates package contents. |
| Low | Version/UX | Studio's stale stage labels and service probe version now show the actual installed build version. |

## Review coverage

Risk-based source review of the updater/factory packaging and release checks, Windows installer/service lifecycle, native sensor providers and USB/pipe discovery, tray device/actions/OBS/audio/sync, Studio profile import, publishing/backup/restore, macro compiler/recorder and renderer, firmware CDC/SD, deck parsing, telemetry, standby and macro handling. Existing defensive checks were retained when no concrete change was warranted. The work is not an exhaustive independent security audit of every dependency or a certification of Windows FFI/driver behaviour. No user profile migrations, permission broadening, new plugin runtime, external downloads at runtime, or new background worker were introduced by this stage. The service's existing pipe worker now participates in startup readiness.

## Build/install

Close Studio and tray, leave the installed Rust sensor service running. Extract to a clean source folder.

    .\Build-Installer.ps1 -RefreshLocks

Optional -ReleaseRepo owner/repository remains available if you have a designated GitHub release repository.
Expected file: installer/output/EmojiPad-Rust-Setup-0.11.7-win-x64.exe.
Do not reuse an 11G payload: the version stamp now requires an 11H build. Factory images and both app-only packages must be rebuilt for 10.17.1. Use the installer in the usual way. Existing settings and decks are retained; service-only users should keep that installation type. On next Studio launch, review the offered 10.17.1 upgrade for the correct board, confirm and let the verification complete. 
For the standard workflow and optional PawnIO, see README_STAGE11F_INSTALLER_UPDATES.md and README_STAGE11G_NUMERIC_FIRMWARE.md.

## Development verification

- 36 desktop updater Python tests and 48 firmware-side packaging/updater Python tests passed. The two copies of the verified flash helper have the same protected-flash guards.
- Eight portable C++ firmware test runners passed: CDC (including interrupted-claim recovery), deck parser (including invalid-index atomicity), identity, macro VM, resistive touch calibration, swipe, telemetry, visible-page reporting. Separate standby and SD-wire emulators also passed.
- Existing ten structural/source verification scripts and the new 11H source guards passed. These are not substitutes for platform compilation.
- No Windows Rust/MSVC/Slint, PlatformIO or Inno compiler is available in the review environment; Windows Rust unit tests, complete ESP32 images and installer compilation remain to be run on the user's build machine.

## Release-candidate acceptance checklist

1. Upgrade a full 11G installation while service is running: check service reaches Running, tray auto-connects, Studio stays fast, and settings/profile remain intact. Repeat installer as a repair; an identical running service should not unnecessarily restart.
2. Test clean service-only setup, driver-free mode, optional PawnIO, CPU/GPU identity/temperature/load and Stats display/Mini-IPMI. Test Intel/AMD and NVIDIA as available; no invented readings for missing sensors.
3. Test factory and normal app-only firmware update on the correct C and R board, including the startup prompt and correct final version. A mismatched package should be refused before reset. Do not deliberately disconnect power during a flash.
4. During a normal deck sync, test a non-destructive interruption (close host app or unplug only during a deck transfer, never during a firmware flash). Reconnect/review if required and sync again. Confirm committed pages, SD cache, and macros work without reboot. Check standby after shutdown/sleep and recovery after resume.
5. Check emoji, keyboard/mouse/macros, prompt default and hold, launcher, OBS, sound cache, page visibility/order/navigation, import/export and backup/restore using test profiles. Test Studio close and reopen, window maximisation, locked session and disconnect/reconnect. Keep the known-good installer and factory packages.
6. Run overnight with tray/Studio closed as appropriate, log idle/service/tray memory and CPU, repetitive reconnects and errors. Compare same workloads with the .NET build. Test rollback using the documented procedure; back up real profiles first.

Once this passes, fix release-blocking regressions only, then prepare the public documentation and v1.0.0 release. Code signing, release SHA-256 manifest, dependency/licence review and clean-machine install documentation remain release-preparation items; do not present unsigned builds or package hashes as publisher authentication.
