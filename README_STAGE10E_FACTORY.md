# Stage 10E — New-device provisioning (Windows v0.10.7)

One combined source archive includes the Rust tray, Studio, sensor service v0.3.1,
official esptool-based on-demand maintenance helper, and unchanged 10.15C dual-board
firmware source (plus the factory build target). The final installer must include
both board-specific factory packages:

| Board | Touch controller | Factory release |
| --- | --- | --- |
| JC4827W543C | GT911 capacitive | 10.15C |
| JC4827W543R | XPT2046 resistive | 10.15C-R |

All three Windows applications and the optional, default-selected signed PawnIO
driver remain part of the installer. No flash operation is triggered by Setup itself.

## Build on your Windows developer PC

Extract the **whole** archive into a fresh folder, close the tray and Studio,
then open 64-bit PowerShell in the extracted folder.

    Get-ChildItem -Recurse -Filter *.ps1 | Unblock-File
    .\Build-Installer.ps1 -RefreshLocks

Requires Rust MSVC, VS C++ Build Tools, Python, PlatformIO and Inno Setup 6.3+
on the build PC. It builds both factory images first, then the apps/helper/service,
verifies the payloads, and builds the installer. Output:

    installer\output\EmojiPad-Rust-Setup-0.10.7-win-x64.exe

For testing without building Inno Setup:

    .\Build-FactoryImages.ps1
    .\Build.ps1 -RefreshLocks
    .\Build-FirmwareUpdater.ps1
    .\bin\EmojiPadRustTrayPreview.exe

If PlatformIO is not on PATH, pass -PlatformIO with the full path to platformio.exe.
The earlier PlatformIO Python dependency problem must be resolved on the build PC;
this source does not change the pinned platform or bypass a failed build.

If another build PC already produced **both** factory packages with this source,
copy its bin\Firmware folder and use:

    .\Build-Installer.ps1 -RefreshLocks -FactoryImages "C:\Builds\Firmware"

Both images must match the embedded source release and physical board marker,
fixed offsets, and hashes. A failed validation does not build a new installer.
The final installer contains both images and the standalone helper. End users
do not need Python, PlatformIO, Rust or internet access to provision a board.

For ordinary application-only firmware packages use:

    cd firmware-source
    .\Build-FirmwarePackage.ps1 -Board Both

## New user workflow

1. Install EmojiPad Rust normally. Do not use elevated Studio or tray.
2. Open Studio > Device link > Set up new device (also in Maintenance and
   tray > Advanced). Leave tray connection enabled.
3. Choose the physical model from its label: **C / GT911** or **R / XPT2046**.
   ROM identifies the ESP32-S3 and MAC, NOT the board's touch controller.
4. Disconnect other EmojiPads/ESP32/Mini-IPMI USB devices. Hold BOOT, connect
   USB (or press RESET while holding BOOT), then release BOOT. Use a data cable.
5. Select blank-only (default), or explicitly permit erasing vendor demo firmware
   if this is a new board. Review the final board and MAC confirmation.
6. Wait while the helper verifies the chip, eFuse MAC, 4 MiB flash size, security
   state and existing flash contents. The read of the full flash can take time.
   Do not disconnect USB or kill the tray/helper. It verifies all written segments
   before resetting and then checks the exact normal-mode firmware/version.
7. On R, complete the on-device resistive calibration when shown. The tray allows
   up to 120 seconds for the exact flashed board to return.
8. Normal first-run pairing and deck approval follows. If prompted, link the
   device and approve the selected deck. No consent is bypassed.

If an old or enrollment-enabled unregistered sensor service may probe ROM ports,
the tray refuses maintenance. Upgrade to the included sensor service with
mini_ipmi_enroll=false (default), or temporarily stop the old sensor service
before retrying and restart afterwards. The new LocalSystem service publishes
a runtime policy tied to its PID and process creation time; it does not open
unknown serial devices when enrollment is disabled. The marker is not a USB
protocol, and no polling/service footprint is added.

## Three distinct maintenance operations

* First-time setup: .epfactory; bootloader (0x0), partitions (0x8000),
  Arduino initial OTA data (0xe000), and application (0x10000), derived
  from the actual PlatformIO upload inputs. Nonblank flash is refused unless
  explicitly permitted, and existing EmojiPad/PC Control markers are refused.
  Linked target and registered Mini-IPMI are blocked. Demo replacement erases
  *all internal flash*, including demo firmware and saved calibration/settings.
  This cannot be undone. The marker check is a conservative heuristic, not proof
  of board identity; physically identify the board. No generic COM probing or
  forced security override. Factory setup does not directly format or write the
  SD card; normal deck sync may subsequently update its cache.
* Firmware update/verify: .epfw; existing linked/verified board, application
  only, exact partition table and matching board.
* Linked recovery: .epfw; pre-linked serial in manual ROM mode, application only,
  exact partition table. Use this if a working EmojiPad stops booting.

If factory setup is interrupted, inspect the maintenance log. Do not repeatedly
erase or attempt another board variant. A partial EmojiPad image may be refused
by the factory marker gate; developer-assisted manual PlatformIO recovery may
be needed if the board has never paired. No automatic writes or retries.

## Test status and release checklist

Portable Python tests and structural guards exercise synthetic package validation,
C/R selection, exact address checks, wrong MAC/capacity/security checks, blank
vs demo consent, installed-firmware marker rejection and app-only isolation.
The synthetic images are never included in the installer. Windows Rust/Slint,
PyInstaller, Inno Setup and PlatformIO compilation / physical flash have NOT
been run in the source-preparation environment.

Before distributing: build both variants successfully; test the completed installer
offline on a clean non-admin user account (UAC only for installation); verify blank
R and C hardware, demo replacement with deliberate consent, cancel/wrong board
refusals, normal updater still works, R calibration persists, automatic pairing
requires consent, SD cache/sync, and service/driver-free mode. Verify installer
size and sign the final executable for public distribution.
