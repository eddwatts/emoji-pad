# Stage 10E — unified Windows installer (0.10.7)

Packages the updated Stage 10E tray + Studio, Rust Sensor Service v0.3.1,
and the on-demand verified firmware helper. Supports firmware 10.15B and 10.15C (C/R).
No .NET runtime, Node.js, Python or Rust required on the installed computer.
Build machine requires Rust MSVC, VS C++ Build Tools, Python and Inno Setup 6.3+.

## Build

In 64-bit PowerShell on the build PC, close both trays and Studio (leave
the installed sensor service running), extract the complete archive, then:

    Get-ChildItem -Recurse -Filter *.ps1 | Unblock-File
    .\Build-Installer.ps1 -RefreshLocks

Builds/tests both Rust applications and the sensor service, builds the
standalone firmware helper, verifies the two pinned PawnIO modules and
downloads/verifies the original official PawnIO Setup 2.2.0 from GitHub.
Includes both factory images; see README_STAGE10E_FACTORY.md. Requires internet for first build. A locally downloaded **unchanged** copy
of the exact release is accepted with -PawnIOInstaller "C:\Downloads\PawnIO_setup.exe".
Specify -InnoCompiler if ISCC.exe is not in the standard installation folder.
No driver installation occurs on the build machine.

Output: installer\output\EmojiPad-Rust-Setup-0.10.7-win-x64.exe

The source ZIP does not contain precompiled executables/PawnIO. The final
installer produced by this script has the payloads inside and can install
offline. It is not yet code-signed; direct local developer testing only.

## Install

Run Setup from ordinary Explorer (UAC elevation for install only).
Three mandatory components: tray, Studio and sensor service.
Startup tray is selected by default. Studio only loads on demand.
**PawnIO** selected by default: installs official edition only if not already
detected; no upgrade/downgrade of shared existing driver. Uncheck to set
cpu_mode=native even if PawnIO is present. This leaves the shared driver
installed but EmojiPad will not open it. No test signing, Secure Boot changes,
security exclusions or unrestricted driver. Optional setup failure continues
in native mode. A restart requested by the official installer is surfaced
by Setup. CPU package temperature may be N/A without a working PawnIO backend;
CPU load/RAM/GPU/network and direct USB telemetry continue.

## Upgrading from the Rust test builds

- The existing LocalAppData EmojiPadRustPreview and Roaming EmojiPad files
  are not moved, reset or approved by the installer. Keep your backup.
- The new tray starts in the normal desktop session with the same per-user
  native settings. First run on a clean PC uses the existing Stage 8
  onboarding and starter deck. No device firmware is flashed by Setup.
- MSI/other custom service paths or accounts are refused, not overwritten.
  The existing standalone Rust preview's standard Program Files path and
  old .NET installer's standard path are accepted. The same Windows
  service name EmojiPadSensorService and existing registry Mini-IPMI
  serial are reused. Existing Rust service.conf settings are retained,
  except cpu_mode which intentionally follows the checkbox. Old .NET
  appsettings.json is NOT converted; manually transfer any custom settings.
- Service A/B slots keep the previous executable+configuration intact until
  the new service has been started and verified. Prior SCM registration
  and running state are restored on a failure where possible. Each successful
  update uses the other slot. The old preview folder is not overwritten.
  Automatic start is enabled for the installed service.
- The exact old .NET common-startup shortcut is moved to the protected new
  install folder, not deleted. Disable any other old startup entries yourself.
  Old .NET apps remain installed for recovery/migration; do NOT run their
  uninstaller after switching, because it may unregister the shared service.
  If you want to remove the old .NET app, do so BEFORE installing the new
  package (backup existing Rust service config and Mini-IPMI registration).
  Keep it disabled otherwise. Existing Rust native decks need no import;
  legacy-only decks can be migrated using the original source migration
  scripts before first use. Do not run two trays.
- Service configuration/logs are under the active
  C:\Program Files\EmojiPad Rust\ServiceSlots\A or B.
  Identify active slot: Get-CimInstance Win32_Service -Filter "Name='EmojiPadSensorService'" |
  Select-Object PathName,State,StartMode

## Uninstall

Exit tray and Studio; do not uninstall during firmware maintenance. Removes
new Rust applications, startup shortcut and the service registration if it
still references an installer-owned slot. It does not delete user decks,
macros, cached assets, approvals, Mini-IPMI registration, prior .NET/Rust
preview files, slot configurations/logs, or the shared PawnIO driver.
If a separate service installation has taken over, its registration is not
removed. It does not automatically reinstate an older service.

## Acceptance tests

1. Build and confirm Rust tests and Inno compiler pass.
2. Fresh Windows test PC, install with default tasks. Check Programs and
   Features, tray on sign-in, Studio startup, verified pad onboarding and
   the service Running. Test telemetry on Intel/AMD and NVIDIA as applicable.
3. Install with PawnIO unchecked on a clean test machine: no driver install,
   cpu_mode=native, CPU temperature N/A, other telemetry valid. On an existing
   PawnIO machine check installed driver remains untouched.
4. Upgrade a running standalone Rust service: close user apps, keep service
   running, install. Check only one service, Mini-IPMI registration retained,
   config preserved, same deck, macros and device sync. Repair/reinstall once
   to exercise opposite slot. Check old .NET startup entry no longer runs.
5. Test updating firmware through bundled helper (on spare pad).
6. Uninstall; check user data preserved and shared PawnIO remains, service
   removed, reinstall and verify persisted user decks.
7. Test refused preflight with Studio/tray running (no forced kill) and
   service migration failure/rollback on a disposable VM.

No native Windows compiler/ISCC available in the preparation environment.
Source-level checks are not substitutes for the Windows installer build,
clean-system testing, service rollback, driver load or hardware acceptance.
