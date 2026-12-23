# V1 public release checklist

This is a repository preparation based on Stage 11J (desktop 0.11.9, service 0.3.6, full C/R firmware 10.17.1, PC Stats 0.2.0). It deliberately preserves the tested runtime behaviour and version numbers. A 1.0.0 tag/installer must be coordinated with the actual application versions and update checker; do not simply rename the 0.11.9 installer to 1.0.0.

## What has been tested

The builder reported successful Rust builds during development, device connection and reconnects, emoji typing, local keyboard macros, Windows launch actions, deck publishing, visual macro editing/recording, live telemetry, installer operation, full C/R flashing and a working PC Stats display. The latest full-pad update offer and 10.17.1 installation worked, and 11J fixed the completion prompt repeating on every Studio launch. The corrected enclosure print layout was confirmed level by the builder.

On this prepared repository copy, 13 Python structural check runners passed, 36 desktop updater tests and 48 firmware-side packaging/updater tests passed, eight full-firmware C++ test runners passed, host-standby and SD-wire tests passed, and all three PC Stats C++ test programs passed. These are portable source/emulator tests, not a Windows or PlatformIO hardware build. The public-source cleanup retires private .NET migration tooling and preserves native Rust installer upgrades and all navigation artwork. Re-run the Windows installer tests, including refusal to take over an unrelated service. GitHub preparation replaces real board serials and user-specific paths in example/test fixtures with synthetic ones (no change to application logic), adds this documentation, companion display source and hardware design. Rebuild the exact packaged tree and run its Windows tests before distribution.

## Publication blockers and decisions

- [x] Maintainer approved MIT for original software, firmware, build scripts, documentation and OpenSCAD designs. Copyright (c) 2026 Edward Watts. The root [LICENSE](../LICENSE) and installer licence file are included in the source; see [licensing and third-party obligations](LICENSING.md).
- [ ] Complete third-party inventory and obligations for **both source and binary distribution**, including transitive Rust dependencies, Slint desktop royalty-free licensing option and attribution badge (verify it renders on the public download page), Arduino/ESP32 platform/core, libraries, LVGL/Arduino_GFX, embedded fonts/artwork and data, bundled Python/esptool/PyInstaller, PawnIO modules/installer and Inno Setup usage. Preserve the existing upstream notices and source obligations.
- [ ] Specifically verify Twemoji attribution/CC BY 4.0 notice with transformations noted, the appropriate iamcal/emoji-data MIT notice, and provenance/permission for every bundled navigation icon, product icon, font and sample profile asset. A source comment alone is not a full attribution package.
- [ ] Confirm that the USB vendor/product IDs are authorized for this project's public distribution. The development firmware currently uses Espressif VID 0x303A with 0x81E0 (full pad) and 0x81E1 (PC Stats). If allocation/permission is not settled, obtain authorized identifiers, update the corresponding Windows service/tray matching and test the migration/recovery plan before publishing firmware binaries.
- [ ] Decide on the actual GitHub owner/repository, configure it with `-ReleaseRepo`, and verify the updater resolves the correct stable release page. No repository name is assumed in this checkout.
- [ ] Add or review application/installer code signing and release checksums; clarify unsigned binaries if signing is unavailable. Firmware package checksums alone are not signatures.
- [ ] Decide whether first tag is the tested 0.11.9 release candidate (pre-release or stable as appropriate) or a coordinated 1.0.0 version bump. Build and test the exact tag before distribution.
- [ ] Complete the matched performance and file-size comparison described in [BENCHMARKS.md](BENCHMARKS.md), or keep the explicitly qualified historical observations. Do not imply unmeasured totals or percentage CPU gains.
- [ ] Add final product screenshots/photographs of installed Studio, full EmojiPad and PC Stats plus case variants if desired. Crop device IDs, private paths, usernames and data.
- [ ] Perform a final private-data and credentials review (including examples, images, configs, logs, fixtures). Do not publish real user profiles, credentials, registry exports or firmware logs.

The above are release-readiness items, not a legal opinion or an independent security certification. The existing [third-party list](../installer/THIRD_PARTY.md) is a useful starting point, not a complete licence audit.

## Final acceptance matrix

| Area | Check |
|---|---|
| Windows builds | Rust/MSVC and Slint tests, release executables and icons, Windows VERSIONINFO; Inno Setup 6.3+/7 build |
| Clean setup | Full and sensor-only on Windows 10/11 x64, ordinary user app launch, optional PawnIO on/off |
| Installer updates | Upgrade previous full/service-only installations, identical repair, preserve profiles/decks, service restart/rollback and uninstall |
| C full firmware | Blank setup, normal update, verify-only/cancel, telemetry, GT911 touch, deck actions and SD cache |
| R full firmware | Blank setup, correct label/board match, calibration persistence, normal update and all the same functional checks |
| N hardware | Verify exact module/LCD/PSRAM and physically smoke-test PC Stats before marking N tested |
| PC Stats | Cold boot, correct six readings and identity, no SD/touch/tray, concurrent display telemetry, disconnect, timeout/backlight and sleep/shutdown/resume |
| Sensor service | Intel/AMD CPUs, NVIDIA and AMD/Intel GPUs where available, missing/blocked driver fallback, native-only mode, Session 0 availability, no devices |
| Device sessions | Reconnect, wrong board refusal, one-time pairing consent, lock/suspend, auto-sync and revocation |
| Studio | Starter experience, maximized launch/close, editor, macro prompt/hold/loop, copy/import, OBS config, audio cache, backup/restore, no repeated firmware completion |
| Firmware recovery | Wrong-board refusal before reset, interrupted-operation handling and known-good linked recovery on spare board; never deliberately corrupt a production board |
| Enclosure | Confirm full C/R and N fit as applicable, connector clearance, four print modes, push-fit retention and actual print quality |
| Resource use | Same-PC comparison, per-process and suite totals, file sizes, extended idle/use, cache peak |

## Publish the repository

1. From the reviewed source root, create a new Git repository if not already using an existing one. Review `.gitignore` and the complete staged file list; preserve final Cargo.lock files. Do not add locally generated installers, secrets, AppData, backups, or build caches to Git history.
2. Once third-party licence obligations and USB authorization are settled, verify the project licence and applicable notices are included in source and binary distributions. Build from a clean checkout with the actual release repository configured:

   ```powershell
   .\Build-Installer.ps1 -RefreshLocks -ReleaseRepo 'YOUR-OWNER/YOUR-REPO'
   ```

3. Test the exact binaries and firmware packages produced by that checkout. The public download filename must match the numeric stable release tag for Studio's release checker: `EmojiPad-Rust-Setup-X.Y.Z-win-x64.exe`. For the unchanged 0.11.9 source, that means `EmojiPad-Rust-Setup-0.11.9-win-x64.exe` and tag `v0.11.9`. The checker ignores prereleases.
4. Create a release only once the publication gates are satisfied. Suggested release attachments: matching signed (if available) full installer, checksums, optional C/R `.epfw` and `.epfactory` packages if you want standalone access, and optionally clearly identified PC Stats firmware and separate flash instructions. PC Stats is not currently an installer-selectable factory flash. Do not offer one universal full-pad file.
5. Publish concise release notes with version matrix, supported hardware, known limitations, installation/upgrade instructions and licence/attribution details. Keep the tested previous installer/packages as a recovery reference, not an automatic rollback promise.

Calculate release hashes in PowerShell:

```powershell
Get-FileHash .\installer\output\EmojiPad-Rust-Setup-0.11.9-win-x64.exe -Algorithm SHA256
Get-ChildItem .\bin\Firmware -File | Get-FileHash -Algorithm SHA256
```

Record the hash from the final signed file, not an earlier unsigned or rebuilt copy.

## Roadmap after V1

Focus on reliability and hardware feedback. Potential later work: general plugins with a carefully designed trust boundary, additional sensors/GPU selection, more supported profile import actions, broader Linux/Steam Deck telemetry testing, and separate desktop support if useful. No unsupported plugins are promised for V1.

