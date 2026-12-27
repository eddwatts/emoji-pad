# EmojiPad Sensor Service v0.3.8

Version 0.3.8 adopts the supplied cable-staleness update: cached Mini IPMI cable readings expire after five seconds, independently of core telemetry. Version 0.3.7 added negotiated hostname, UTC time and optional Mini IPMI GPU cable temperatures; see [protocol](../docs/OPTIONAL_TELEMETRY_PROTOCOL.md) and [build fixes](../docs/SENSOR_SERVICE_0.3.7_BUILD_FIXES.md).

Final process and executable name, Windows version information and a PawnIO module-loading compile fix. The existing service registration, shared telemetry protocol and optional driver fallback are retained. Use the full Stage 11I installer to upgrade an already installed service. Earlier release notes below are historical.

# EmojiPad Rust Sensor Service v0.3.5 — hardening

This maintenance version adds configured pipe readiness before SCM Running, bounded configuration/module reads and fail-closed conflicting COM identity detection. Telemetry and driver fallback protocols are unchanged. See the Stage 11H release notes. Earlier notes below are historical.

# EmojiPad Rust Sensor Service v0.3.4 — integration preview

The 0.3.4 update adds optional model-name/vendor HID reports and broadcasts
one shared sensor snapshot to up to eight verified HID displays. Legacy
firmware and registered Mini-IPMI remain supported. See the Stage 11E
README for compatibility and recommended installer-based upgrades.

Native Windows service based on the hardware-tested v0.2 Rust telemetry probe. It runs independently of the tray and Studio. Requires Windows 10/11 x64. Source only; no .NET runtime or
external Rust crates. No automatic driver install, downgrade, removal, or
driver/service manipulation by the telemetry executable.

## 1. Build and test before installing

Extract to a new directory. Use the Rust MSVC toolchain already used for v0.2.

    Get-ChildItem -Filter *.ps1 | Unblock-File
    .\Build.ps1

Build.ps1 runs Rust unit tests then creates EmojiPadSensorService.exe.
If you copied the modules directory from v0.2, you can reuse it. Otherwise:

    .\Fetch-PawnIO-Modules.ps1

This fetches two pinned, SHA256-verified official PawnIO modules, not a driver.
The executable rechecks each hash. It detects the existing official PawnIO
installation, or reports CPU temperature unavailable without it. All other
telemetry continues. If you prefer to disable driver access entirely, edit
service.conf and set cpu_mode=native. No Windows security features are changed.

Inspect the device identification without opening any serial ports:

    .\EmojiPadSensorService.exe --list-devices

The PC Control physical USB serial should match the existing saved
registration. The registration uses this registry key:

    Get-ItemProperty 'HKLM:\SOFTWARE\EmojiPadSensorService\MiniIPMI' -Name UsbSerialNumber

Close any serial monitor/Scarab Monitor and run in elevated PowerShell:

    .\Test-Service.ps1

This stops the installed service if it was running, launches Rust interactively,
and attempts to restart the original service in finally when the test ends.
Ctrl+C stops the Rust console. Confirm the original status afterwards with:

    Get-Service EmojiPadSensorService

If it was previously running but did not restart (e.g. terminal forcibly
closed), first make sure the Rust console is closed, then Start-Service
EmojiPadSensorService. Do not run another registered service while the Rust console is running.
Alternatively manually stop the installed service and run the executable --console.
The executable refuses console mode if the registered service is not stopped,
and a global mutex prevents two Rust writers. It cannot stop an independently
started non-Rust service once a console test has begun.

The console prints live sensor values every sampling interval. In a second
ordinary PowerShell window, optionally test the compatibility pipe:

    .\Test-Pipe.ps1

### Recommended acceptance tests

- With any installed service stopped, connect both devices. Look for "EmojiPad HID
  verified" and "Mini-IPMI verified", plus CPU/GPU backend messages.
- Close the tray: native status page should continue updating. Start it, run
  macros, OBS and sync a deck during telemetry. Service must not open EmojiPad
  CDC. Only the telemetry feature collection is written.
- Unplug/replug either device; the other continues receiving. Move PC Control
  to another USB socket; COM may change but physical serial must stay the same.
- Reboot PC Control firmware while USB stays connected; names should refresh
  on HELLO or within 60s. Never send power/reset/configuration commands.
- Stop Rust; EmojiPad status icon should hide after its existing ~6s expiry.
- Try cpu_mode=native on a restart: CPU temperature N/A, other readings valid.
- For a missing/blocked PawnIO driver, observe unavailable CPU temp and retry
  every 30 seconds; do not disable security/anti-cheat or remove protections.
- Run simultaneous PC Control + EmojiPad for an hour and note Task Manager
  memory/CPU; then test sleep/wake and normal Windows reboot after installation.
- Test GPU sampling in the installed service (Session 0): console GPU success
  alone does not establish Windows service GPU availability.

## 2. Windows service installation

For normal use, run the official EmojiPad Windows installer and choose
**Sensor service only** (PC Stats display or Mini-IPMI) or the full EmojiPad
desktop installation. Setup manages Rust service updates, startup, and
automatic rollback on failure. No old .NET application or migration is needed.

For developers who have built the service separately, a fresh standalone
test installation is also available from 64-bit elevated PowerShell. Close
the Rust console first. Do not use this script to replace an existing service.

    .\Install-Service.ps1 -WhatIf
    .\Install-Service.ps1

This creates the LocalSystem service and starts it automatically from
C:\Program Files\EmojiPadRustSensorService, copying the configuration and
optional module files. If a service with the same name already exists, the
script refuses to proceed; use the main installer for Rust upgrades.

    Get-Service EmojiPadSensorService
    Get-Content "$env:ProgramFiles\EmojiPadRustSensorService\service.log" -Tail 30 -Wait

The log is limited to two rotating ~1 MiB files. It records connection
state, memory and readings, plus backend changes and reconnects. Editing
service.conf requires an administrator and a service restart.

### Remove a standalone test installation

    .\Rollback-Service.ps1

This removes the fresh standalone registration without deleting its files
or logs. It refuses to alter an unrelated service path. Archive the
standalone directory as administrator before re-installing. For a normal
installed suite, use its installer/uninstaller instead.

## Implementation

- One shared native sampler, demand-driven. No sampling when no connected
  consumer or recent pipe GET. Releases sampler handles after two idle minutes.
- CPU usage/RAM: Win32 counters; CPU package temperature: optional tested
  PawnIO module, fallback unavailable. ACPI is NOT automatically loaded in
  service mode (v0.2 tests showed untrustworthy thermal zones).
- GPU: WDDM/D3DKMT and PDH. Choose highest dedicated video-memory capacity;
  other GPU selection policies deferred. Dedicated VRAM used when available,
  shared memory used only for a GPU reporting zero dedicated capacity.
  NVML is enabled by default as a fallback but not loaded until three missing
  WDDM readings on a selected NVIDIA GPU; disable via nvml_fallback=false.
  NVIDIA DLL mapped by PCI address and matching adapter name, never from cwd.
  GPU re-enumeration every 60 seconds. Some drivers may not expose all counters
  in Session 0; report unavailable rather than fabricating readings.
- Network: ordinary Windows interface counters; fastest active physical NIC
  chosen, or exact network_alias override. Unlike old .NET selection, no
  gateway preference. Legacy PC Control DOWN/UP units are MiB/s (not Mbps).
  Link speed is Mbps. No packet capture or application-level traffic attribution.
- HID: 303A VID, dedicated FF00:0051 collection only, no input/output reports,
  17-byte feature report 0x21; verify GET_FEATURE E3 01 EPTM before writes.
  Send six values as LE tenths, valid bits; keep sequence and 6s firmware TTL.
  One pad selected, as requested; PC Control can operate simultaneously.
- PC Control: SetupAPI COM interface and Ports class, physical USB parent
  303A:1001 and strict 12-hex serial; exclude recognized EmojiPad HID parents.
  Existing registry registration reused. Always receive passive HELLO before
  transmitting, even if registered. Only NAME_CPU, NAME_GPU and existing
  ten-field Scarab lines; no power/reset/settings commands.
  Unknown ports NOT opened by default. To enroll a new PC Control deliberately,
  set mini_ipmi_enroll=true and ensure other ESP32 boards are unplugged.
  If replacing a device, stop service and deliberately remove only the saved
  UsbSerialNumber value first. On valid HELLO the new physical serial is saved
  to HKLM before telemetry. Set enrollment back to false after success.
  Enrollment is device selection, not cryptographic authentication.
- Dedicated transport workers isolate device reconnects. Failed HID feature
  write drops handle; serial errors close handle; re-enumerate about every 4s.
  On SCM power notifications, suspend clears/stops updates and resume opens
  fresh handles/resets sampled deltas. A long scheduling gap also resets
  baselines. Synchronous HID/driver calls rely on Windows to return; stop waits
  up to five seconds for transport workers, but a wedged native sampler can
  still delay shutdown. Real-device suspend/resume remains to be proven.
- Legacy EmojiPad.Sensors.v1 pipe: local authenticated read/write clients,
  bounded GET newline request, JSONL sensor array. CPU/GPU/RAM data only
  (synthetic stable sensor IDs, not all LibreHardwareMonitor IDs/board/fan
  sensors). Legacy clients depending on exact LHM IDs will need remapping;
  Stage 10.15 native status and current PC Control use USB, not this pipe.
- Configuration interval 1000–3000ms, default 2000; no telemetry writes when
  stale, invalid readings represented as N/A, no settings endpoint.
- Standalone diagnostic mode remains available via Run-Test.ps1 or
  EmojiPadSensorService.exe --probe --help. Use -AcpiCompare for thermal
  zone diagnostics: Auto no longer automatically loads unmapped ACPI.
  README_PROBE_V02.md is historic probe documentation, not v0.3 build steps.

## Verification status

v0.2's Intel and AMD/NVIDIA sensor routines were tested on the user's hardware.
v0.3 integrates those routines with NEW Windows SCM, USB and pipe code.
The existing Stage 10.15 firmware telemetry decoder tests passed in the Linux
workspace. Rust compiler and Windows SDK/runtime are not available here; the
new Rust code, PowerShell scripts, Windows service GPU behavior, actual USB
writes/reconnects and rollback have not been compiled or exercised here.
Use the separate console test first; do not treat this as a production release.
