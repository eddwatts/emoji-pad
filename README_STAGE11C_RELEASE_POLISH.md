# Stage 11C — release polish / Windows 0.11.2

This is a **full source build** from 11A plus the complete 11B themed-dialog
work and factory-image permissions fix. There is no need to install 11B first.
Sensor service stays at 0.3.2. Studio continues to exit independently from the
tray. No additional resident OBS/settings worker or runtime was introduced.

## Build and upgrade

Close Studio and both old/new trays. Leave the Rust sensor service running.
Extract the complete archive over your development checkout, preserve the
local data, and run from 64-bit PowerShell:

    Get-ChildItem -Recurse -Filter *.ps1 | Unblock-File
    .\Build.ps1 -RefreshLocks
    .\bin\EmojiPadRustTrayPreview.exe

Use an ordinary non-elevated session for the apps. Existing profiles, exact
approval and encryption format are unchanged. RefreshLocks is necessary when
reusing an old generated Cargo.lock. Do not use an old executable on a failed build.

### Firmware 10.16A (C and R)

The host-loss standby feature requires the new firmware, included in the
firmware-source folder. Keep the normal upgrade (not factory reset) path for
existing pads:

    cd firmware-source
    .\Build-FirmwarePackage.ps1 -Board Both

Use the matching generated .epfw with Studio's firmware maintenance tool.
C/GT911 = 10.16A, R/XPT2046 = 10.16A-R. Do not cross-flash. The existing board
validation and ROM recovery workflows are retained. Verify first; keep USB
connected throughout the flash. The normal app-only update preserves the
SD card, device configuration and favourites. If using the older updater
binary, rebuild from the same source with Build-FirmwareUpdater.ps1.

For the distributor installer, run from the root:

    .\Build-Installer.ps1 -RefreshLocks

Produces installer\output\EmojiPad-Rust-Setup-0.11.2-win-x64.exe after
validating fresh 10.16A and 10.16A-R factory images. Installs all three apps,
with PawnIO optional and selected by default. Do not factory-flash a working
pad just to apply this release.

## Features and behavior

- Settings > Device behaviour: automatic host-loss standby (default on).
  When a previously verified tray heartbeat expires or USB is no longer
  usable, the backlight turns off after approximately 15–18 seconds (15
  seconds from detecting loss, plus up to 3 seconds heartbeat expiry). A
  new verified heartbeat wakes the screen unless Windows requests OFF.
  First touch wakes without pressing a button, then returns to standby
  after 30 seconds of no touch. Macro and USB facilities remain available;
  this is backlight standby, not deep sleep. A newly booted USB-enumerated
  pad which has never seen a heartbeat stays visible for onboarding.
  Disabling standby preserves the former behavior after a linked host
  disconnects. Preference is retained on the PC, sent in heartbeat, and
  defaults on after a device power cycle until the tray supplies it.
  Explicit Windows display OFF and automatic standby are distinct.
  Closing/locking the tray can also cause standby; the pad cannot
  distinguish a shutdown from a lost tray heartbeat on powered USB.
- Settings > OBS WebSocket (also via OBS connection settings in deck Page
  properties): port (default 4455) and masked password. Save and reconnect
  uses the existing local OBS worker, with no tray restart. Blank preserves
  existing credential, explicit remove clears it. OBS remains localhost
  only. No password in deck exports or logs; the saved credential uses
  current-user Windows DPAPI, in obs-v4.json, compatible with the previous
  Configure-OBS.ps1 and original DPAPI format. Use the ordinary account
  running the tray. The worker only connects when an approved deck requests
  OBS; 'Not requested' without such a deck is expected. Enable OBS's
  WebSocket server in OBS Tools > WebSocket Server Settings.
- Settings > Device behaviour: Enable auto-clicker page (default off).
  Unlocks the original device-local Mouse tab, no new Windows auto-clicker.
  The gate is sent only during a verified, unlocked session with remembered
  approved deck and a completed sync; physical Start/Stop remains on the pad.
  Existing 50 CPS cap retained; no app-specific focus allow-list in this
  build. Do not assume games allow automation. Disable, disarm, entering
  maintenance, leaving its page, BOOT, host timeout or USB loss stops or
  hides it. Host loss takes up to 3 seconds to expire, orderly disconnect
  attempts to revoke immediately. The setting will not auto-start a clicker.
  Clicker works on the existing compatible firmware too.

## Windows / hardware test checklist

1. Confirm both apps build with tests and open; check 11B modal keyboard/
   mouse cancellation and firmware review, including no reset on Cancel.
2. On each C and R model, update normally, check exact firmware version
   and touch calibration (R). Verify the SD deck and macro data remain.
3. Pair and connect. Shutdown Windows with USB power left on; wait 20 s.
   Backlight should be off. Touch should wake only; wait 30 seconds for off.
   Power on and start tray: the screen should wake and sync without a reboot.
   Also test lock/unlock, sleep/resume, USB removal, tray exit/restart,
   manual OFF, Always on and standby opt-out.
4. Set OBS correct password using Studio, save, wait for connected status
   on an approved OBS deck, then verify scene/mute control. Check wrong
   password produces an unavailable state; correct password restores it.
   Reopen Studio to confirm password is not displayed and blank retains it.
5. Enable clicker, verify tab appears and manual Start/Stop works in a
   harmless desktop test. Disable and disarm, lock, unplug and test loss
   of heartbeat; verify no clicker auto-resume. Check both board variants.
6. Recheck telemetry, page sync, media, favorites, live publishing, installer
   first run and idle memory. Themed dialogues and factory provisioning
   are still pending physical verification.

## Validation in source environment

Portable C++ standby policy test passes (power-only boot, linked timeout,
USB suspend, reconnection, opt-out, maintenance and millis rollover).
Python source and installer guards pass; 34 updater + 43 firmware packager
unit tests pass. Windows Rust/Slint build, PlatformIO firmware compilation,
installer build and actual board behavior were not run here; those remain
the release gates. The standalone standby test does not exercise LVGL,
USB hardware or the display pin.
