> **Public release note:** The installer now upgrades known Rust installations only. .NET migration/shortcut retirement is no longer supported. Older Rust executable names are still recognised for upgrades.

# EmojiPad — Stage 11I (desktop 0.11.8, sensor service 0.3.6)

Release-candidate fixes after the Stage 11H review and the 10.16B → 10.17.1 offer test.

## Firmware update offer

Studio previously showed a newer bundled version in Device link but only raised the
automatic prompt when the verified physical serial matched the loaded deck library.
An unlinked board could therefore never receive the offer (even though the bundled
update button correctly detected a package). Firmware maintenance now uses the
verified physical device identity, independently of library loading, pairing or
host-action approval.

Open Studio with a verified C or R board connected. An appropriate newer bundled
firmware is offered once per connected serial / release per Studio session.
If the board is not linked to the library, the dialog identifies the actual
serial and explains that this does not link a deck or approve its host actions.
Onboarding and existing modal dialogs retain priority; recording, profile import,
deck sync, running host actions and active firmware maintenance defer the offer.
Later leaves the existing firmware untouched. The bundled update button remains
available in Device link.

Review update opens the existing board-specific package validation and maintenance
confirmation. It rechecks the live identity, tray PID, session epoch, installed version
and board. The tray then independently verifies the package and device through
the existing verified updater. No automatic flash, deck relink, or host-action approval.

## Final product names

| Component | Executable | Version |
|---|---|---|
| Tray | EmojiPadTray.exe | 0.11.8 |
| Studio | EmojiPadStudio.exe | 0.11.8 |
| Sensor service | EmojiPadSensorService.exe | 0.3.6 |
| C/R firmware | board-specific .epfw and .epfactory | 10.17.1 |

Tray and Studio keep their embedded icons and now have Windows VERSIONINFO
descriptions, version and original filename. The headless sensor service has
version information without adding an external Rust dependency. The Studio title
is simply EmojiPad Studio, and the product name in Setup is EmojiPad.
Real editor/sample/recording previews retain their descriptive labels.

The familiar legacy installer release filename stays compatible with the existing
GitHub update checker. The installer AppId, protected Program Files directory,
Start menu group, service name, local data folder, pipe, mutex and IPC identities
are deliberately unchanged to preserve data, installed upgrade recognition and
single-instance protection. The startup shortcut is now EmojiPad Tray.

Both old and new installed desktop names are recognised during preflight and
cooperative closure; only the installed apps in the current session are asked to
close, never force-killed. The new tray basename is also the earlier .NET basename:
publishing distinguishes the live tray by its window PID and supported capability,
and firmware maintenance excludes its own process from the old-tray check.
The service ROM safety marker continues to be verified by PID and process
creation time, including for the new executable name.

The installer recognises both service names in each protected A/B slot and the
standalone service folder. It stages the new name in the inactive slot, preserves
the previous configuration and restarts the verified service registration; on
failure it attempts to restore the old exact command line and previous running
state. It retains the old active slot for rollback, and uninstall handles both
old/new managed names. Old desktop binaries and the obsolete startup shortcut
are removed only after successful service configuration. Neither the .NET
application files nor the user's saved deck library are removed.

The PawnIO compile error was variable shadowing: the module filename was replaced
with a File handle. The handle now has its own name; SHA-256 verification still
takes the original known module name. CPUID calls retain compatibility with
older supported Rust versions; the unnecessary-unsafe lint is scoped only there.

## Building and testing

Close the old tray and Studio (and finish any maintenance), but leave the installed
sensor service running. Extract this complete source archive into a clean build
directory, or overlay the previous source tree. Keep the installer payload separate
from the installed app.

    .\Build-Installer.ps1 -RefreshLocks

Expected installer: installer/output/EmojiPad-Rust-Setup-0.11.8-win-x64.exe

Do not reuse an earlier Stage 11H payload, or mix old and new named executables.
The firmware source is unchanged from Stage 11H; the full installer build packages
the same 10.17.1 C and R firmware release and matching factory images. The updater
helper is unchanged. Stats-only firmware is unchanged and remains separate.
Use the normal upgrade path, preserving your previous Full or Sensor service only
selection and your optional PawnIO choice. The old installer can be kept as a
known-good recovery reference. Back up real decks before upgrade testing.

### Acceptance tests on Windows

1. Upgrade a previous full installation (with running service), open Task Manager
   and confirm the three new executable names. Check File Explorer Properties >
   Details for descriptions/version. Check startup, icon, automatic connection,
   live publishing and saved deck/profile preservation.
2. Test with firmware 10.16B and the different linked library shown in Device link.
   Wait for the automatic offer, verify the correct serial/model and 10.17.1.
   Select Later; there should be no repeat until Studio is restarted. After
   restarting, Review update and choose Verify only or Install explicitly. Keep
   the device connected and let the maintenance finish.
3. Confirm no update offer on the same or a newer firmware, or with no verified
   connection. A mismatched board package must still be refused before reset.
4. Upgrade a service-only installation and confirm Windows starts the renamed
   service executable with its existing configuration; no tray/Studio required.
   Repair an identical service installation and confirm no unnecessary restart.
5. Check that the old .NET tray is not accepted as a live publisher. Confirm
   manual deck linking and host-action approval work separately from firmware.
6. Finish the Stage 11H release acceptance checklist (C/R factory, USB reconnect,
   sleep, OBS, macro execution, sound and import/backup, long idle resource use).

## Verification performed in the source environment

- All 12 structural/source verification scripts passed, including the new
  Stage 11I checks for physical-device-based offer, PID and service-slot migration.
- 36 desktop updater tests + 48 firmware-side package/updater tests passed.
- Eight firmware C++ test runners, the standby and SD-wire emulators passed.
- No Windows Rust/MSVC, Slint, PlatformIO or Inno Setup compiler is available here.
  The new Rust snapshot regression test, Windows executable resource linking,
  Setup upgrade/rollback, and actual device update remain to be verified on
  Windows. The archive is source, not a compiled or code-signed installer.
