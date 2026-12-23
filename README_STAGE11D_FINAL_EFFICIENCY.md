# Stage 11D — final efficiency and page switcher (0.11.3)

Full source release based on 11C. Firmware remains exactly 10.16A (C/GT911)
and 10.16A-R (R/XPT2046); no need to reflash a working board. No new library
dependencies, background workers, protocol changes, or driver requirements.

## Page switcher
In Studio, select a page in Deck library → Page properties → Page switcher.
- **Title:** 112-pixel wide title-only tab.
- **Icon:** compact 40-pixel wide tab with a centred 24×24 icon.
- **Both:** 112-pixel wide tab with the icon on the left and title on the
  right. The preview approximates the firmware font, with ellipsis for long
  titles. Firmware has the exact same icon/text positioning as before.

Choose icon opens the standard file picker. Use default selects one of the
existing bundled app, gaming, OBS or monitoring images based on the page name.
Artwork is resized and stored as a 24×24 RGB565 raster. Existing imported
icon pixels are retained even if their source files no longer exist. Title
mode hides the icon without removing its saved pixels. Duplicating a page
carries its navigation style and artwork. Old title-only pages without saved
pixels receive a bundled icon when explicitly switching to Icon or Both.
The previous .NET automatic application-EXE icon extraction is not included;
choose an image (PNG/JPEG/BMP/ICO/WebP) instead.

Apply page properties, then Publish deck. The tray will use its existing
approved auto-sync path, or prompt for approval if required by the previous
trust rules. Only the SD index metadata changes for a navigation-only edit;
existing page artwork and compiled macros are reused, and cached assets are
still verified. No changes are written on simply opening Studio.

## Idle efficiency
- Sensor service 0.3.3 keeps its NVIDIA NVML mapping across unchanged periodic
  WDDM adapter scans. Real topology changes invalidate it, and failed NVML
  queries invalidate the old handles and retry at a bounded 60-second interval.
  Native temperature remains preferred; driver-free behaviour is unchanged.
- Tray shares immutable OBS feedback/catalogue snapshots instead of copying
  the map and reformatting the catalogue every heartbeat/status refresh.
  Generation checks, local-only OBS, approval and disconnect rules unchanged.
- Studio caches each bundled navigation raster on demand for its lifetime.
  This adds no resident tray image decoding or new firmware allocations.

## Build / upgrade
Close Studio and both trays; leave the currently running sensor service alone
while compiling. Extract over your existing source checkout (not the live
installation or user data). In ordinary 64-bit PowerShell:
    
    Get-ChildItem -Recurse -Filter *.ps1 | Unblock-File
    .\Build.ps1 -RefreshLocks
    .\bin\EmojiPadRustTrayPreview.exe

For an installed service and all three apps, prefer the unified installer:
    
    .\Build-Installer.ps1 -RefreshLocks

This builds the 0.11.3 installer, including both factory images and the new
service. Optionally reuse your existing matching validated 10.16A C/R factory
image directory with -FactoryImages <directory>. Continue using the default-on
optional PawnIO choice as desired. Do not uninstall your working driver or
factory-flash an existing board simply to upgrade. The old standalone
Install-Service.ps1 is a first-install developer script, NOT an in-place
service update. The unified installer handles an installed Rust service.

## Acceptance checklist
1. Open an existing deck without changing or publishing anything.
2. For one page, choose Both and an image, Apply and Publish. Confirm icon
   left / title right on the device. Repeat for Icon and Title, then Both
   again to check the saved icon returns. Try a long title.
3. Duplicate the page, publish, restart Studio and tray; verify the styles
   persist and other pages' actions, macros and visibility are unchanged.
4. On both C and R boards: switch/scroll pages, disconnect/reconnect, verify
   standby/wake, sound cache, auto-clicker opt-in and OBS reconnect.
5. On Intel/AMD/NVIDIA test hosts: check live readings, including Mini-IPMI,
   for at least 5 minutes (multiple GPU adapter rescans). Watch the log for
   NVML mapping: stable GPU mappings should not be recreated every minute.
   Compare idle memory/CPU values using Measure-Resources.ps1.
6. Build and smoke-test the complete installer on a clean Windows user
   account and an existing installation before labelling it a public release.

Source-level guards, portable updater and firmware host tests are available.
Windows Rust/Slint compilation, Windows installer build and real-device
performance/layout still require verification on Windows/hardware.
