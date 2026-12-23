# Stage 11G — numeric releases and installer-bundled firmware upgrades

Desktop release: **0.11.6**. Full EmojiPad firmware: **10.17.0** (both JC4827W543C and JC4827W543R).
Sensor service is unchanged (0.3.4), as is the separate PC Stats display-only firmware.

## Version rules

- Update the one EMOJIPAD_BASE_VERSION definition in firmware-source/firmware/include/firmware_build.h for each future release, e.g. 10.17.1, 10.17.2 or 10.18.0.
- Use three numeric components, no leading zeroes, suffixes or letters. The existing HID diagnostic has an eight-byte version field; versions must fit it. A compile-time check enforces the length. Use numeric tuple ordering, not text ordering or floating point (10.17.10 > 10.17.9).
- The boot diagnostic now fills formerly reserved payload byte 62 with C or R. Both builds otherwise retain the exact existing HID protocol and partition layout. Future numeric firmware must explicitly advertise its board. Older firmware's legacy C/R naming is accepted; no guessing the board from a new numeric version.
- Firmware feature thresholds for EMAC v4/physical visible-page reporting use a numerical minimum corresponding to legacy 10.15B. CDC's actual capability check still runs before EMAC transfers. Legacy 10.13–10.16 release family is translated to sortable components; e.g. 10.15A < 10.15A1 < 10.15B < 10.15C < 10.16B < 10.17.0. The older -R suffix is merely a board identifier, not a later version.
- Install the new desktop app and updater helper BEFORE migrating a pad to numeric firmware; older updater builds do not understand the new format.

## Full installer

Close Studio and tray, leave the sensor service running. In an extracted source folder:

    .\Build-Installer.ps1 -RefreshLocks

Optional existing release repository: add -ReleaseRepo owner/repository (the application release checker is separate from the offline firmware check).
The installer now includes these four packages under Firmware:
- EmojiPad-JC4827W543C.epfactory and EmojiPad-JC4827W543R.epfactory (blank-board provisioning only).
- EmojiPad-JC4827W543C.epfw and EmojiPad-JC4827W543R.epfw (application-only upgrades).
- version.txt: advisory version index shared by both board-specific upgrade packages.

The build compiles each hardware environment only once, validates both factory packages, derives the app-only upgrade packages from their exact firmware/partition bytes, and validates all packages again. -FactoryImages expects matching current-release factory images. -ReusePayload is restricted to a previously built 11G payload and validates all four packages and the version; do not use 11F payloads. New output: installer/output/EmojiPad-Rust-Setup-0.11.6-win-x64.exe. Service-only installation includes none of these full-pad packages.

For development without rebuilding the installer: run Build.ps1 -RefreshLocks, Build-FirmwareUpdater.ps1, and Build-FactoryImages.ps1 to populate bin. The latter builds both factory and upgrade packages; no upload occurs.

## Startup and update UX

On Studio launch, or upon the first verified linked connection during that Studio session, the existing snapshot timer checks the bundled release. It offers a newer firmware once per device/release, after onboarding or current modal activity. Later dismisses the offer for that Studio session; Device link keeps a bundled update button while an upgrade is available. Equal, newer, unknown and unidentifiable running versions get no automatic offer. No firmware is fetched over the network. Full-pad updates are never offered to a telemetry-only display or Mini-IPMI.

Review update requests the board-specific package from the trusted local installation. The request carries the verified connection ticket, never a caller-supplied file or pre-authorised flash. Tray rechecks the live board, version, manifest, binary marker, package hashes, exact linked MAC, partition layout and session before resetting, with its normal confirmation (Cancel / Verify only / Install firmware). Fresh diagnostics recheck hardware and version before reset, and after flashing the returned board and version must match. No factory erase, SD rewrite, forced update or automatic retry. Manual local .epfw selection and recovery are still available; manual recovery in ROM mode needs physical-board confirmation because ROM cannot tell the C and R apart. Checksums detect corruption; they are not publisher signatures.

## Test checklist
1. Upgrade desktop on a machine with 10.16B or 10.16B-R connected. Start Studio: expect 10.17.0 offer and correct board. Choose Later, then open Device link and use bundled upgrade.
2. Confirm appropriate board and package, run Verify only first, then Install firmware. Observe progress, reboot and exact firmware/board verification. Check macros, telemetry, deck and settings remain intact.
3. Restart Studio: no repeat offer for 10.17.0. With device disconnected at launch, connect it later and verify the offer appears if older. Repeat with each hardware variant.
4. Deliberately select the other board's .epfw manually; it must refuse before reset. Do not try cross-flashing. Confirm separate standalone stats display and Mini-IPMI still work with service-only setup.
5. Test 11F -> 11G installer upgrade and service restart/skip-identical behaviour as applicable. No driver or service code changed.

Portable Python package and structural source tests run in the development workspace; Windows Rust/MSVC, Slint, PlatformIO and Inno Setup builds plus physical-device tests remain required.

Development verification: 34 helper tests + 46 firmware-side packaging/helper tests passed, all source verification scripts passed, and portable visible-page, identity, macro VM and resistive calibration tests passed. The new Rust unit tests are included for the Windows build but were not executed here.
