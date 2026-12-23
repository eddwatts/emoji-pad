# Stage 11E — hardware identity and multiple telemetry displays

Release components:
- Windows Studio/tray/installer: 0.11.4 (includes 11D1 installer repair).
- Sensor service: 0.3.4.
- Full EmojiPad C firmware: 10.16B; R firmware: 10.16B-R.
- Companion PC Stats display: 0.2.0, separate PlatformIO project.

## Device status screen

CPU and GPU model names are displayed above their respective three-gauge
rows. The CPU row is CPU temperature, CPU load, RAM; the GPU row is GPU
temperature, GPU load, VRAM. These retain the previous numeric telemetry.
Each row inherits the hardware vendor colour: Intel blue, AMD red, NVIDIA
green, unknown grey. Missing values display N/A with a neutral arc;
temperature warning numbers are amber/red independently of vendor colour.
Long names are shortened on-screen with an ellipsis. Normal EmojiPad retains
the existing navigation bar. PC Stats uses its entire panel for stats.

CPU identity is from the existing CPUID name/vendor. The GPU name is the
existing selected WDDM adapter description, classified from recognisable
vendor/product names (not PCI ID); unrecognised adapters remain neutral.
The GPU name therefore refers to the same adapter the service samples,
including on multi-GPU PCs. No extra driver, WMI query or sensor sampling
loop is introduced. No hardware model is assumed from temperature data.
The existing PawnIO/fallback choice remains unchanged.

## Compatibility

Numeric reports E3 v1 are unchanged, including HID feature report ID 0x21
and original 16-byte payload. EPTM legacy capability remains valid.
New firmware advertises N/1 at bytes 6/7 of the capability payload (not
including report ID). Service 0.3.4 only sends E4 v1 identity messages to
these capable devices. E4 contains type, version, slot (CPU 0/GPU 1), vendor
(unknown 0/Intel 1/AMD 2/NVIDIA 3), offset, total name length and up to ten
printable ASCII bytes. Names are bounded to 80 bytes; zero padding and
contiguous offset order are validated. Empty names are allowed. Two
separate assembly slots and queues preserve numeric and name delivery.
Names are sent on connection or change, refreshed every 60s for recovery,
expire after 125s, and are not used to keep the screen awake.

The same service samples once and distributes the snapshot to up to eight
verified HID telemetry endpoints. No extra sensor queries or threads per
display. Existing Mini-IPMI serial support and framing are unchanged. USB
notifications and fallback scans remain active. Old firmware receives only
the original numeric report. New firmware with older service still receives
numeric values and uses grey when no fresh identity is present. Multiple
HID displays require the new service; this does **not** enable multiple
full-pad tray control. Only the normal firmware exposes deck/control reports.

## Build and update

Extract the complete source into a fresh directory (or back up and overlay
the tested Stage 11D1 source). Do not overwrite the PC Stats project with
this ZIP. Back up existing decks before updating. Close Studio and tray.
Leave the installed service running until the installer updates it.

From the full source directory:

```powershell
.\Build-Installer.ps1 -RefreshLocks
```

This builds all three Windows apps, updater and separate factory images.
Inno 6.3+ or 7, PlatformIO, Python and Rust are required, just as in Stage
11D1. Run installer/output/EmojiPad-Rust-Setup-0.11.4-win-x64.exe to update
the installed suite. Do not reuse a Stage 11D1 payload.

To create app-only update packages for the two normal pads:

```powershell
.\firmware-source\Build-FirmwarePackage.ps1 -Board Both
```

Use the matching .epfw package in the new Studio maintenance page:
firmware-source/releases/EmojiPad-JC4827W543C-10.16B.epfw or
EmojiPad-JC4827W543R-10.16B-R.epfw. Preserve the existing board-type
verification. The factory image build is for initial commissioning,
not necessary for a normal installed pad update. PC Stats firmware
0.2.0 is delivered independently, using its normal physical ROM upload.
There is no new factory image or ordinary tray updater for PC Stats yet.

## Verification

Portable C++ tests cover legacy parsing, identity framer receive, both
slots, length/vendor/offset validation, expiry/wrap, and palette values.
Shared headers are identical in both projects. The legacy macro, deck,
touch and standby paths have regression checks. Rust identity vector tests
are included for execution via the Windows build. Actual Rust Windows
builds, ESP32 PlatformIO builds, hardware display fit, simultaneous USB
delivery and measured resource overhead require local testing.

Suggested hardware checks:
1. AMD/NVIDIA: red CPU row and green GPU row, correct model names.
2. Intel/Intel: blue CPU and blue GPU; Intel/NVIDIA: blue and green.
3. Test an AMD Radeon adapter if available; absent sensors remain N/A.
4. Connect PC Stats alongside a full pad while the same service runs.
   Disconnect either device and verify the other continues receiving data.
5. Close tray and Studio; verify PC Stats continues updating.
6. Sleep/resume and shutdown with USB standby power; check both backlights.
7. Test existing firmware on new service and new firmware on old service.
8. Reconfirm normal deck sync, macros and OBS on the freshly updated pad.
