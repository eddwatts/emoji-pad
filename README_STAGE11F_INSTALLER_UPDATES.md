# Stage 11F — one installer for install, update and repair (0.11.5)

## Versions

- Studio/tray/installer: 0.11.5
- Windows sensor service: 0.3.4 (unchanged from Stage 11E)
- Full firmware: 10.16B / 10.16B-R (unchanged protocol and version;
  renamed constant IDENTITY_NAME_MAX to fix the ESP32 system macro collision).
- PC Stats standalone: 0.2.0, no firmware update needed if working.

## What setup does

Same application ID and protected Program Files folder as previous Rust
installers. Detects the previously installed version in the 64-bit uninstall
registry key. Welcomes the user with Install, Update, Repair/reinstall or
Downgrade; downgrade requires explicit consent (always refused in silent
mode). For an older standalone service with no suite registration, the
standard protected service path is still detected and migrated by the helper.

Select one of two installation types:
- Full EmojiPad: Studio, tray, sensor service, offline C/R factory images and
  the verified firmware helper.
- Sensor service only: for PC Stats or registered Mini-IPMI users. Installs
  just the shared sensor service, its modules/configuration, uninstall files
  and documentation. No tray, Studio, deck data, startup link or firmware
  helper is installed on a clean PC. Does not flash any board.

An upgrade from service-only to Full is supported. Setup refuses to downgrade
an existing Full installation to service-only in place, because merely
deselecting components would leave stale desktop executables and ambiguous
uninstall records. To make that switch, uninstall the suite, then install
service-only; user decks and registration are preserved, but the service is
temporarily stopped. Installer profiles and optional PawnIO/autostart tasks
are retained by Inno Setup. PawnIO remains enabled by default on a clean PC.
Shared existing PawnIO is never removed or upgraded by this installer.

The wizard can request normal closure of installed apps in the same Windows
session when preflight identifies running apps. Studio gets its ordinary
close request, including its unsaved-work prompt. The new tray accepts a
dedicated close message only when no firmware maintenance, picker, dialogue,
action or sync is in progress. No force-kill, no closure of unrelated processes
or a running flashing helper. Old trays may ignore this message: for the first
upgrade from 11E, close the old tray manually if requested. Save/publish edits
before installing. A busy app, old portable build or another logged-in user's
app blocks setup until it is closed. Interactive full installations offer to
launch the tray if startup is enabled; silent installs do not launch a GUI.

## Service replacement

Leave the sensor service running during setup. Setup reads the existing
registration/config and verifies the official PawnIO module hashes before
staging. On a real upgrade or repair, it stages the service in the inactive
A/B slot first, stops the old service, updates the same Windows service
registration, starts the replacement and verifies it remains running.
If switching or start fails, it attempts to restore the old registration
and previous running state. This does not roll back every desktop file;
do not treat it as a transactional whole-suite update. The existing service
configuration is copied except for the CPU monitoring mode selected in setup.

If an owned automatic service is already running and its executable/module
hashes and effective configuration match the requested installation, setup
skips the service switch and restart entirely. Otherwise it replaces it and
starts it automatically (including if the service had previously been stopped).
Old standalone service paths are migrated even if the executable matches.
Manual rollback information for the last switch remains in the protected
setup/service-switch.json. The installer verifies service start status,
not live readings or driver sensor availability; check telemetry after upgrade.

## Check for updates in Studio

Maintenance -> Software updates. The check is explicit/on-demand, runs off
the UI thread with finite network timeouts and a capped response, and
compares numeric stable release tags. No extra idle process, no automatic
download/execute, no telemetry sent. If a new stable release has an installer
named EmojiPad-Rust-Setup-X.Y.Z-win-x64.exe, Studio offers its GitHub release
page and displays the SHA-256 digest if GitHub provided one. Download it
yourself, check the release publisher/hash, and run setup normally. Firmware
updates remain a separate operation.

A trusted, public GitHub repository must be supplied by the release builder.
None was assumed or invented. Set EMOJIPAD_RELEASE_REPO to owner/repository
before a Studio-only or full build, or use the installer build parameter
-ReleaseRepo. Studio displays the configured source; an unconfigured build
reports that no source is set, without making a network request.
Use stable tags v0.11.5 or 0.11.5 (three numeric components), attach the matching
Windows installer, and publish the release as non-prerelease. The checker
uses GitHub's public latest-stable endpoint and opens the configured
repository's release page; it does not follow redirects or remote-supplied URLs.
HTTPS authenticates GitHub, not the identity of the software publisher:
use a trusted repository and publish installer checksums/signatures for releases.

## Building

From the full source tree, close the tray and Studio; leave sensor service running.

    .\Build-Installer.ps1 -RefreshLocks

Once your release repository exists:

    .\Build-Installer.ps1 -RefreshLocks -ReleaseRepo 'YOUR-OWNER/YOUR-REPO'

Replace the example with your actual trusted owner and repository. You may
reuse the previously validated 10.16B factory images instead of compiling
the unchanged firmware again:

    .\Build-Installer.ps1 -RefreshLocks -FactoryImages 'C:\path\to\10.16B\bin\Firmware'

The existing factory image checks still run (both required). Do not reuse
a Stage 11E installer payload: the desktop binaries must be rebuilt for 11F.
A subsequent build of an identical 11F payload can use -ReusePayload.
Run installer/output/EmojiPad-Rust-Setup-0.11.5-win-x64.exe normally.
For deployment, Inno type names are full and serviceonly, e.g.
    EmojiPad-Rust-Setup-0.11.5-win-x64.exe /TYPE=serviceonly
This selects the service-only profile; does not suppress elevation or prompts.

## Acceptance tests to run on Windows

1. Clean install service-only; confirm service running, PC Stats receives
   telemetry, no tray/Studio/updater/factory files/startup link installed.
2. Re-run service-only; preferences retained, same current running service PID
   when hashes/settings match. Stop the service then repair and verify starts.
3. Upgrade from 11E full (close old tray manually if requested); preserve decks,
   host approval, service config and optional driver preference.
4. Upgrade service-only to full; confirm all desktop features and startup.
5. Attempt full -> service-only; verify setup refuses without deleting files.
6. Start firmware maintenance, or leave an unsaved draft/sync active; verify
   setup does not force-close or start replacing desktop files. Retry when safe.
7. Test a real service binary update (or deliberately invalid test payload on
   a disposable VM, with prior service backup); confirm A/B switch or rollback.
8. Studio update check: unconfigured/offline, repository not found, current
   release, newer release with/without installer, prerelease, GitHub rate limit.
9. Uninstall service-only (service removed; config/logs preserved); ensure
   a shared PawnIO driver and Mini-IPMI registration are left untouched.

Portable source tests and firmware identity regression are provided. Actual
Inno compilation, Windows Rust/PowerShell execution and Windows installation
tests have not been performed in the Linux build workspace.
