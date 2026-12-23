> **Public release note:** Legacy .NET migration tools are not shipped. The following is historical development documentation; use the root README for current setup.

# EmojiPad — Stage 11J maintenance notification fix (v0.11.9)

See [README_STAGE11J_MAINTENANCE_ACK.md](README_STAGE11J_MAINTENANCE_ACK.md). Studio remembers the acknowledged exact firmware maintenance result across launches. No firmware or sensor-service change. Earlier stage instructions below are historical.

# EmojiPad — Stage 11I release candidate (v0.11.8)

See [README_STAGE11I_RELEASE_NAMING.md](README_STAGE11I_RELEASE_NAMING.md) for the corrected firmware offer, final Windows executable names, installer migration and acceptance checks. Firmware 10.17.1 (C/R); sensor service 0.3.6. Earlier stage instructions and filenames are historical.

# Stage 11H — release-candidate hardening (v0.11.7)

See [README_STAGE11H_RELEASE_HARDENING.md](README_STAGE11H_RELEASE_HARDENING.md) for the review findings, fixes and release test checklist. Firmware 10.17.1 (C/R); sensor service 0.3.5. Earlier notes are historical.

# Stage 11G — numeric firmware and bundled upgrades (v0.11.6)

See [README_STAGE11G_NUMERIC_FIRMWARE.md](README_STAGE11G_NUMERIC_FIRMWARE.md). Firmware 10.17.0 for both C/R; service remains 0.3.4. Previous notes below are historical.

# Stage 11F — installer updates and service-only (v0.11.5)

See [README_STAGE11F_INSTALLER_UPDATES.md](README_STAGE11F_INSTALLER_UPDATES.md). Reuses the tested 10.16B C/R firmware and 0.3.4 service, includes the NAME_MAX macro fix. Earlier notes below are historical.

# Stage 11E — hardware identity (v0.11.4)

See [README_STAGE11E_HARDWARE_IDENTITY.md](README_STAGE11E_HARDWARE_IDENTITY.md) for the 0.3.4 sensor service, 10.16B C/R firmware, vendor-coloured gauges and multi-display support. Includes the Stage 11D1 installer fix. Earlier stage notes below are historical.

# Stage 11D — final efficiency (v0.11.3)

See [README_STAGE11D_FINAL_EFFICIENCY.md](README_STAGE11D_FINAL_EFFICIENCY.md). Restores page switcher presentation and completes a bounded idle-efficiency pass. Firmware remains the tested 11C version.

# Stage 11C — release polish (v0.11.2)

See [README_STAGE11C_RELEASE_POLISH.md](README_STAGE11C_RELEASE_POLISH.md) for standby, OBS settings, clicker and firmware upgrades. This supersedes 11A and includes all of 11B.

# Stage 11B — themed dialogs (v0.11.1)

See [README_STAGE11B_DIALOGS.md](README_STAGE11B_DIALOGS.md).

# Stage 11A — idle efficiency (v0.11.0)

See [README_STAGE11A_EFFICIENCY.md](README_STAGE11A_EFFICIENCY.md) for the new service and tray, testing and upgrade instructions. Firmware and factory images are unchanged from Stage 10E.

# Stage 10E — factory provisioning and offline installer

See [README_STAGE10E_FACTORY.md](README_STAGE10E_FACTORY.md) for new-device setup and the combined firmware/installer build. Both C and R firmware sources are included in `firmware-source/`.

# Stage 10D1 — dual board updater and unified installer

See [README_STAGE10D_INSTALLER.md](README_STAGE10D_INSTALLER.md) for the unified installer build and migration. The underlying Stage 10C application features below remain unchanged.

# EmojiPad Rust — Stage 10C (0.10.4)

Companion to firmware 10.15B. Retains the verified updater, progress panel,
SD capacity feedback, prompt mode and visible-page reporting from Stage 10B.
No firmware or sensor service rebuild is needed.

## Maintenance (new in Stage 10C)

Open the new **Maintenance** workspace in Studio. It is available even when
the deck editor cannot load a damaged or incomplete library.

### Backup / restore

- **Create backup** captures the *committed* native deck library, visibility
  rules, generated previews, exact compiled artwork and firmware macro bytes,
  matching host action profile and assigned macro source. It validates the
  staged copy before giving it a finished name. No unsaved draft is included.
- Backups live in %LOCALAPPDATA%\EmojiPadRustPreview\deck-v5-<number>.bak.
  Open the data folder to copy a backup to your own storage. Backups can
  contain private macro text and application paths; store them securely.
- **Restore backup…**: Exit both trays (leave the sensor service running);
  Studio may remain open. Browse to bundle.json in a completed backup folder,
  including an older backup from publication. The matching previous-actions.json
  must be present. Review the target serial, deck and binding count. The
  restore stages and validates the source first, preserves previous files,
  pauses sync, forgets host-action approval, then replaces the active
  library/profile. Studio closes on success; reopen it and review before
  starting the tray, approving host actions or resuming automatic sync.
- No DPAPI approval, publication receipt, OBS credentials or device authorisation
  is copied into a backup or restored. Restore does not write USB/SD or
  start a tray. Do not run the legacy tray against restored native data.
- This is a **same-PC deck backup**, not a complete portable system backup.
  A referenced original image or audio file, imported-profile media, standalone
  macro library, or display/cache preferences are not included. Keep those
  files separately. Compiled artwork and assigned macros are included, but
  editing images and playing sounds still require their original file paths.
  Existing user macro sources outside the committed deck remain untouched.
- The previous Restore-DeckBackup.ps1 script remains available for older
  versions. Prefer the new validated Studio restore. An interrupted restore
  retains prior files where possible and leaves sync paused. If a restore
  reports failure, keep the tray closed, inspect the reported backup/staged
  folder and select a valid backup; do not approve until review is complete.

### Diagnostic snapshot

Collect and review the report, then save the exact displayed snapshot as
a new .txt file. Reports show executable sizes, matching deck/profile metadata,
verified-device and firmware status, counters, cache usage and maintenance
state. No typed text, macro values, full USB serial, user paths, OBS names,
credentials, or raw firmware log are exported. **Open firmware logs** opens
the existing raw log folder separately; review logs before sharing because
they may contain USB identity and package details. No telemetry polling,
extra tray worker or background diagnostic collection is added.

### Manual firmware recovery

If the application cannot boot but ROM mode is available:
1. Keep the Rust tray running and looking for devices in an unlocked ordinary
   user session. Disconnect extra EmojiPads. Manually enter ROM mode using
   the board's BOOT/reset or BOOT/power sequence.
2. In Maintenance, select **Recover linked firmware…** (also Tray > Advanced).
   Read the native instructions. The tray must have a matching previously
   linked deck and action profile. It will refuse an offline/unpaired library,
   multiple matching COM ports, a target with any normal HID interface,
   a registered Mini-IPMI identity, or a prohibited session.
3. Choose a trusted local .epfw matching the physical board (C or R). ROM cannot distinguish the touch controllers; check the physical model label. The normal
   package inspector and final native default-No confirmation are reused.
   No/Cancel means no write. No automatic boot command, generic COM scan
   or first-port fallback is used. No unknown-device recovery is supported.
4. The existing control worker waits for the exact ROM COM, and the official
   helper verifies ROM MAC, chip, 4 MiB flash and exact partition table before
   writing only the app partition. The normal maintenance progress panel,
   logs, application readback and exact running-version check are reused.
   Never unplug or close the tray while a write is underway.
5. If no matching ROM port is found or partition layout is wrong, stop.
   Use trusted board-specific PlatformIO/USB recovery tooling if the ROM,
   bootloader or partition table needs repair. No automatic retry or rollback.

For unregistered sensor-service installations that may probe ROM COM ports,
stop that service temporarily if the updater asks. Registered unrelated
Mini-IPMI remains supported without changing the sensor service.

## Stage 10C acceptance checklist

- Build both apps; launch tray and Studio. Check Maintenance is visible and
  all existing 10B features work.
- Collect a report, check the report contains no private action text, save a
  fresh filename. Open the firmware logs and data folder.
- Publish a test deck, create a backup, then make/publish one identifiable
  test change. Exit the tray. Restore the earlier backup in Studio. Check
  restored pages/macros and the preserved pre-restore backup. Restart and
  verify auto sync is paused and prior approval is not reused.
- Select a corrupt or mismatched **copy** of a backup and verify rejection
  without replacing the current committed library.
- For manual recovery, first try with the pad normally connected (refusal).
  Use a test board in ROM mode, select a valid local package, then Cancel at
  the final dialog (no write). Only after that, recover a known-good release
  on a suitable test board; check progress and exact firmware reconnect.
  Do not deliberately corrupt any board to test recovery.

Source checks and the inherited mocked verified-flasher tests run in the
development environment. Native Rust backup snapshot/validation tests are
included for Build.ps1. Actual Windows MSVC/Slint compilation, restore
transaction acceptance and physical ROM recovery have not yet been tested.


## Firmware parity

- New/edited device-local macro XML with explicit default and long-press
  policy compiles to EMAC v4 on a verified, paired 10.15B board. Older
  firmware continues using EMAC v1–v3. CDC checks macro capability before
  transferring v4 assets. The earlier experimental 10.16A build is also
  recognised for EMAC v4.
- Existing saved compiled macros are not silently changed. After flashing and
  reconnecting, open Device link > Upgrade saved long-press macros. Accept
  the confirmation, review the staged draft in Deck library, then Publish.
  Existing images and unaffected macros are retained. The regular publication
  trust and backup flow applies.
- 10.15B reports the actual visible deck, with page 0 for other views.
  Tray audio cache follows that state and does not warm a hidden page merely
  because deck sync selected it. Current playback may finish; unused cache
  entries are released and the output closes after five seconds idle.
  Existing legacy firmware retains its original page behaviour.
- No changes to the Rust sensor service or firmware updater helper. Build the
  matching firmware separately using its Build-FirmwarePackage.ps1 script.

Firmware update and verification from the native Rust tray/Studio.
Stage 10A2 adds a global live firmware maintenance panel on every Studio page.
It stays visible while the device reboots into ROM and shows a five-step
phase bar, or the helper's actual application-writing percentage if available.
A 100% write is not a success: the helper must verify the application and
the original device must return with the expected running version. The final
result remains visible until dismissed. The tray also requests one silent
Windows notification at the end, subject to Windows notification settings. If status temporarily disappears,
the panel warns rather than assuming success. Reuses Studio's existing
one-second snapshot timer and existing helper log polling; no additional
resident process. Existing trusted updater helper binaries are compatible.

Stage 10A1 adds SD-card capacity feedback to Device link. After a verified
connection, the existing CDC worker reads SD status once. The Refresh SD button
requests another reading, even with automatic deck sync paused. It reports
mounted/unavailable, total, free and used MiB. These are the last successful
reading (manual refresh after asynchronous SD cache writes); not flash
capacity. No card formatting, clearing, probing unrelated COM ports, new
resident worker, or continuous SD polling. A failed read reports unavailable
rather than disabling deck sync. Read requests are coalesced, rate-limited and
deferred during firmware maintenance or deck publication. Unplugging clears
the displayed reading. Includes the
Stage 9D profile import compiler correction for the newer zip crate. No changes
to the existing Rust sensor service, the hardware firmware, or the deck format.
Third-party plugins and the BBC catalogue are intentionally deferred.

## Build

Close the Rust tray and Studio, and ensure the old .NET tray is not running.
Extract into the existing source directory (back up your source first).
Keep your installed user data in AppData intact. Build both components once:

    .\Build.ps1 -RefreshLocks

The updater is a **separate, on-demand helper**, not a resident process.
If you already have the trusted Stage 10.14B/10.14C/10.15 verified helper from
the old project, copy its EmojiPadVerifiedFlash.exe to bin\Updater\.
Otherwise use Python on the build PC to bundle official esptool:

    .\Build-FirmwareUpdater.ps1

This script creates an isolated venv with pinned esptool and PyInstaller.
The finished helper includes its own Python runtime; Python is not needed
on the user's PC. Do not copy a helper from an untrusted source. No updater
binary or firmware release is included in this source package. Start using

    .\bin\EmojiPadRustTrayPreview.exe

Both apps use normal user privileges; do not launch elevated. Leave the
registered Rust sensor service running if its Mini-IPMI serial is different
from your pad. If no Mini-IPMI registration exists and a known sensor service
process is running, maintenance refuses and asks you to stop that service
temporarily to avoid possible serial contention.

## First acceptance test — verify-only

1. Connect exactly one known supported EmojiPad. Device link should report
   verified connection and installed firmware (10.13 or later within Stage 10).
2. In Studio > Device link select Firmware update / verify, or choose
   Advanced > Firmware update / verify from the tray.
3. Select a trusted local .epfw file (existing verified packages work).
4. Review exact USB serial, board and versions in the confirmation dialog.
   **No is the default: verify-only.** Yes performs a flash, Cancel does
   nothing. Do not choose Yes until verify-only succeeds.
5. Keep all USB devices attached and do not shut down or sleep. The tray
   turns amber; host actions and deck transfers are paused. The global Studio maintenance panel shows
   live progress and the maintenance log name from any page. The confirmation is native Windows
   UI owned by the maintenance operation; look for it if it is behind Studio.
6. Confirm the pad returns to the same running firmware and exact physical
   serial; the tray reconnects, resumes ordinary sync and restores previously
   approved actions. Try a button and check deck sync.

The helper verifies the ESP32-S3 ROM MAC, 4 MiB flash and exact partition
table in one serial session. It never opens a guessed COM port. Verify-only
does not write flash, but does reboot the pad. The write mode writes and
verifies only the application at 0x10000; it does not modify the bootloader,
partition table, NVS, or SD data. It waits for a boot diagnostic reporting the
requested version before reporting success. Neither mode activates
automatically. No automatic retry after an update failure.

## Firmware package

Use a trusted .epfw made for your Guition JC4827W543C or JC4827W543R
4.3-inch ESP32-S3 4 MiB flash board, or package a matching, locally built
PlatformIO release using the existing packaging script:

    python updater/make_package.py "C:\path\to\firmware\.pio\build\jc4827w543c" "releases\EmojiPad-10.16A.epfw" --version 10.16A --board JC4827W543C

For R, use the jc4827w543r build folder, --version 10.16A-R and --board JC4827W543R. The separate firmware archive builds both packages automatically.
Replace the build folder and version with your actual board environment and
compiled version. Package version must be present in the image. Firmware IDs
must fit the existing eight-byte diagnostic and be supported Stage 10 versions.
The manifest checksum and whole-package digest prevent unintended changes;
they do not establish publisher authenticity. Only use releases you trust.
This is app-only single-slot maintenance: there is no rollback partition.
A failed flash may leave the device in ROM. Inspect the log in
%LOCALAPPDATA%\EmojiPadRustPreview\firmware-logs before trying anything else.
Manual recovery remains possible with the existing board-specific tooling;
do not flash a different device or a different board configuration.

## Scope and verification

- No new driver, persistent updater worker, generic serial probing, automatic
  firmware downloads, unsolicited updates or new tray dependency.
- Existing safe heartbeat, exact-session actions and deck publication guards.
- Firmware 10.15B is a separate source archive; no sensor service changes.
- Progress reports real phases and actual write percentage when logged.
- Local logs persist through failure. Manual linked-device recovery is now
  available; installer integration remains a future stage.
- Portable structural guards and mocked helper tests are supplied; run
  `python tests/verify_source.py` and `python updater/test_verified_flash.py`.
  Actual MSVC/Slint build, bundled esptool build and physical ROM/update
  acceptance must be tested on Windows. Do verify-only before any real flash.

### SD acceptance
With a verified normal HID connection, open Device link and check the last
SD reading. For a mounted card, total/free are the filesystem's integer MiB
values and used is their difference. A full card has zero free MiB and is
still mounted. A failed mount/unavailable card is not described as zero free
space. Use Refresh SD after the device's asynchronous cache writes settle.
A refresh is serialized with the existing deck worker and may wait until
asset sync completes; an active read may briefly make firmware maintenance
return "try again shortly". No SD-card commands are sent to ROM mode.
Try paused sync, a disconnected device, and an absent card (power down the
pad before removing the card). SD diagnostics never clear the card.

In addition to the existing portable source checks and eight mocked flasher
tests, the portable firmware CDC emulator verifies absent/mounted/full SD
status: `sh tests/sd_wire/run.sh /path/to/firmware/src` using the separate
10.15B source (legacy 10.15A also supported). Native Rust unit tests are supplied for reply interpretation
and snapshots; Windows compile and hardware validation remain pending.
