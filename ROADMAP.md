# EmojiPad — proposed Rust migration roadmap

16 December 2026 | Companion to Rust GUI Preview v0.1 and Rust Sensor Service v0.3

## Decision gate

- [x] Build and test the Rust GUI preview on Windows; verify that Studio actually exits when closed.
- [x] Measure idle tray, open editor and closed editor; 8.18 / 16.05 / 8.86 MiB combined private memory, tray 0.0000% measured idle CPU.
- [ ] Measure monitor page and compare full feature parity with the old setup.
- [ ] Confirm sensor service stability on Intel and AMD systems and both hardware products (Mini-IPMI and EmojiPad direct HID).
- [ ] Proceed with the migration only if the results justify it. Preserve Stage 10.15 as the known-working baseline and retain rollback.

The user has observed about 6 MB for the Rust service versus over 50 MB previously, with a roughly 349 KB executable. Aim for an idle complete background stack around or below 15 MB if feasible; this is a target, not a measured result or release guarantee. The launcher-only preview is not an equivalent comparison to the full existing tray.

## Architecture and performance

- [ ] Keep the Rust telemetry service headless, responsible for sensor sampling and existing PC Control / EmojiPad telemetry only.
- [ ] Native Windows tray agent owns logged-in user actions, device connection lifecycle, macros, and OBS integration. Block on events where practical; use bounded timers only when needed for heartbeats, reconnects and data collection.
- [ ] Separate Rust Studio process loaded only for editing/configuration; exit on close. Monitor polling only on monitor page.
- [ ] Keep firmware updater on demand, using verified device identity, bounded bootloader detection and board-specific firmware verification; never flash an ambiguous candidate.
- [ ] Standard installation should need no .NET, WebView2 or Node.js runtime once feature parity is reached.
- [ ] Measure performance at each migration step on the same hardware and workloads, including full functionality, and avoid duplicate device owners.
- [ ] Preserve current decks, settings, macro import/export, nested logic, recording, OBS and updater functionality; migrate incrementally and regression-test each stage.
- [ ] Defer multi-EmojiPad support until later; PC Control and one EmojiPad must continue to coexist.

## Security built in from the start

### First-party components

- [ ] Keep the core, native OBS client and telemetry code small, auditable and separate; maintain pinned dependencies, reproducible lock files, vulnerability checks and signed release artifacts where feasible.
- [ ] Keep Studio, tray, macros and OBS in the interactive user's non-elevated context; the service must not execute arbitrary commands or user macros.
- [ ] Keep service IPC local, read-only for sensor consumers, and enforce suitable Windows access controls, message types, length limits, timeouts and input validation.
- [ ] Use driver-free sensor backends where possible; make supported signed driver use explicit and conditional, with graceful fallback and honest unavailable readings. Do not bypass OS protections or anti-cheat.
- [ ] OBS: use intended WebSocket authentication, safe credential storage, scoped capabilities, explicit configuration, and no unnecessary network exposure.
- [ ] Validate deck/profile/macro imports and plugin messages; require explicit user action for sensitive operations and avoid exposing service privileges through client APIs.
- [ ] Log errors without leaking credentials or sensitive data. Test malformed input, disconnects, restarts and device identity handling.

### Optional third-party Node.js plugins

- [ ] Node.js support is a separately installed/enabled compatibility feature, not part of the standard runtime.
- [ ] Explicit consent for each plugin before first use; make requested permissions and publisher/source visible. Allow disabling and removing plugins.
- [ ] Spawn isolated plugin hosts as ordinary user processes, on demand where compatible with plugin lifecycle. Never load third-party JS into the service or native tray.
- [ ] Broker actions through a documented, narrow, capability-checked IPC API; no arbitrary shell commands, direct service control or unrestricted sensitive data via the broker.
- [ ] Add bounded requests, resource limits where possible, crash isolation, watchdogs, termination/recovery, and clear failure status.
- [ ] Assess and implement enforceable Windows isolation (e.g. a restricted token or AppContainer where compatible, with explicit handle, filesystem, network and device permissions); process separation alone is not a sandbox. Do not promise direct HID/COM or file/network access restrictions unless verified against hostile plugins.
- [ ] Test sandbox escape attempts, cross-plugin access and failure cases. If a legacy plugin needs broader access, disclose it and keep it disabled by default. Treat third-party code as outside our trust boundary, even if compatible.

## Suggested migration order

1. Validate the GUI/tray performance prototype (no hardware changes).
2. Port real tray communication and device lifecycle; retain the tested sensor service and verify both devices.
3. Port macro runtime and first-party native OBS, audio and existing deck actions; test parity.
4. Complete the Studio editor, import/export, profiles and verified firmware updater.
5. Add optional third-party compatibility behind audited isolation and permissions.
6. Installer/upgrade/rollback, security review, and full regression/performance test before replacing the stable release.

None of these checklist items is claimed implemented by the GUI preview unless already independently tested. This is the work list to carry forward if the Rust approach proves worthwhile.

## Stage 2 build status (16 December 2026)

- Transport preview: explicit opt-in, verified vendor HID, heartbeats, diagnostics, event counters and reconnect logic, with no host action execution.
- [ ] Compile on Windows and verify live hardware behavior, including service coexistence, reconnect and safety.
- [ ] Port action routing and remaining tray functionality in a later stage.

## Stage 3 preview v0.3
Stage 2 verified by Edd 16 December 2026 (HID events and three successful connections, direct telemetry working). Stage 3 restores native emoji/actions with an opt-in copied host action map and adds a bounded host-specific macro interpreter. Device-side macro runtime remains the authoritative execution path for synced XML/EMAC macros. Native OBS next once Stage 3 is tested; full deck/asset sync and Studio editing remain their own stages.

## Stage 4 preview v0.4
Automatic verified single-pad link, per-user remembered exact-profile approval, native localhost OBS v5, separate bounded OBS worker, legacy OBS importer and DPAPI password reuse, HID feedback 0x82. Firmware/service unchanged. Await Windows build and hardware/OBS regression tests. Dynamic scene labels/auto-page visibility need later deck-sync migration.

## Stage 5A v0.5
Native CDC sync of migrated, CRC-checked artwork and macro manifests; paired
COM interface identity; imported multi-page Studio view and visibility/order
editing; automatic application visibility while Studio closed. Initial
one-time .NET export deliberately reuses the tested Stage 10.15 renderer to
avoid changing the wire bytes or macro compiler during the USB test. Native
renderer, full deck/macro editor, dynamic OBS scene captions and updater are
still outstanding. Windows compilation/hardware verification pending.

## Stage 5B v0.5.1
Stage 5A tested successfully on Edd's hardware (all regression checklist
items). Connected benchmark: tray 3.70 MiB private / 0.013% average total CPU;
combined tray and sensor service 10.45 MiB private. Studio remained running
(9.67 MiB private). Defer optimisation until feature parity. Stage 5B adds
native page/button editing and Rust-only artwork/manifest generation after
migration. Existing local macro programs preserved; explicit backup and sync
gate on publish. Await build and physical test. Next: full local macro
compiler/editor, recording/import/export, dynamic OBS labels, audio and other
missing first-party actions; firmware updater and installer.

## Stage 6A v0.6
Stage 5B.1 editor opened successfully on Edd's hardware. Native Studio now
includes XML-based device macro compiler/assignment and an executable picker;
existing native tray, service, firmware, publication gate and data unchanged.
Source guards and existing firmware tests passed; Windows tests pending.
Next: visual macro blocks, full library/recording/debugger, audio and remaining
first-party features. Only Studio gains the pinned XML parser.

## Stage 6B / 6C v0.6.2
Stage 6B added trusted live publication and USB asset sync without restarting
the tray; user reports it working. Stage 6C makes sync enabled by default
with a persistent pause and a compact native tray menu. Studio adds a
separate validated XML macro library with load/save/delete/import/export.
Existing .NET data and published assignments remain unchanged unless the
user explicitly applies and publishes a Studio draft. No dependency or
firmware change. Windows build and hardware testing remain pending.
Next: full device visual block editor, recording/debugging, starter macros,
remaining first-party actions/dynamic OBS labels, updater and installer.

## Stage 6D Studio v0.6.3
Restore all ten original .NET read-only starter macros as embedded XML.
My macros remains independent and unchanged. Load only edits a copy in
Studio; normal application/publication remains required. Tray stays v0.6.2.
Windows compile-all-starters test pending target build. Next: genuine
visual device macro blocks, recording and debugger.

## Stage 7 v0.7.0
Stage 6D working on the user's hardware. Visual device macro editing with
nested control flow, property inspector and XML interchange. Firmware
10.16A adds explicitly opt-in default-on-tap prompts with a one-run
long-press override; v1–v3 unchanged. Tray preflights v4 firmware capability.
Portable C++ regression tests and source guards passed; Windows and ESP32
target builds and physical gesture checks pending.
Next: macro recording / debugger, dynamic OBS captions, remaining first-party
actions, firmware updater, installer and final resource optimisation.

## Stage 7A v0.7.1
User chose to postpone firmware changes to the end of the Rust port.
Use prompt="always" or prompt="long" in XML, long by default for new
blocks, always for unmarked legacy macros. Host-only compile target stays
at EMAC v1–v3; saves the mode for future upgrade without blocking sync.
Later firmware release must recompile all explicitly long-prompt assigned
macros from stored source and verify board capability before upload.

## Stage 7B Studio v0.7.2
All 27 visual block types exposed in six short categories. Direct Then
and Else insertion; always-visible run mode. Cooperative Studio shutdown
with owned confirmations and cancellation of outstanding read-only
monitor pipe I/O. Existing Stage 7 tray and sensor service unchanged.
Windows validation pending. Next: macro recorder and debugger, dynamic
OBS captions, remaining first-party actions, updater/installer, followed
by firmware prompt implementation and resource optimisation.

## Stage 7C Studio v0.7.3
User confirmed the Stage 7B editor works and requested nested reordering.
Move up/down traverse adjacent containers and exit at branch boundaries;
Move out and row drag/drop can reparent existing steps between Then, Else,
loops and root. Safety checks preserve the original subtree and reject
self/descendant drops. No changes to tray, service or firmware. Portable
source guards passed; Windows pointer interaction and Rust tests pending.

## Stage 7D Studio v0.7.4
User confirmed Stage 7C drag/drop working. Add active-drag edge scrolling
with bounded speed, viewport-relative pointer tracking, live drop target
and automatic stop when not needed. No new dependencies or background
workers. Windows gesture testing pending. Next: Stage 8 macro recorder
and debugger (explicit recording controls; no background input capture
when Studio/recording is closed; review before assignment/publication).

## Stage 8 Studio v0.8.0
User requested six block accent families in the existing theme. Add
explicit, bounded single-window keyboard/mouse recording with optional
relative movement, review/append to existing XML, and a compiled EMAC
simulation debugger with step, breakpoint, prompts and named variables.
No tray, service, firmware, or dependency changes. Source guards passed;
Windows Rust build and on-device/desktop testing pending.
Next: remaining first-party actions and dynamic OBS feedback, followed by
the verified firmware updater, installer, deferred firmware prompt change,
security review and final measured resource optimisation.

## Stage 8A Studio v0.8.1
Studio maximised by default, optional borderless fullscreen toggle.
Initialise a native editable starter deck on first launch without migration.
Support offline save and explicit verified-device pairing; preserve
existing native and incomplete data, require one approval for the new
serial before syncing. Existing tray, sensor service, firmware and wire
format unchanged. Portable source guards passed; Windows build and first
run/pairing acceptance pending. Continue to remaining Stage 9 parity work
after this test.

## Stage 8B Studio + tray v0.8.2
Event-driven automatic Studio onboarding for verified new device serials.
One default-No confirmation links and approves the exact committed
library, using the existing trust engine and sync gate. Persistent offer
suppression, manual recovery link, clean-draft deferral and explicit board
reassociation with local backup. Same board reconnect remains silent.
No firmware, service, new dependency, or resident worker additions.
Portable source guards passed; Windows compile and hardware tests pending.

## Stage 8C Studio v0.8.3
Restore visible loop discovery under Control; all 27 original block types
remain reachable. Move startup maximisation after native show and perform
a one-shot native check/fallback. Studio only; tray v0.8.2, service,
firmware, trust and wire formats unchanged. Windows acceptance pending.

## Stage 9A Studio + tray v0.9.0
Embed PE icon resources and set native Studio window icons; tray connection
variants embedded with existing sidecar compatibility. Native OBS command,
scene/input and media-key selectors, explicit starter OBS page creation,
and live scene-slot state badges via the existing firmware feedback packet.
No firmware or sensor service changes, no extra background workers, no
new runtime dependency. Source guards passed; MSVC/Slint build and device
testing pending. Next: remaining native actions, soundboard and display
power parity, followed by updater/installer and measured optimisation.

## Stage 9B Studio + tray v0.9.1
Correct false-maximised startup geometry with explicit Slint layout limits
and a one-shot native work-area measurement. Add local native WAV/MP3
soundboard with on-demand audio output, imported volume support and stop action.
Add persisted display power mode and event-driven per-session display state
sync via the already implemented firmware command. Security pause on
lock/sleep remains; standalone display fallback remains. No service or
firmware changes. Portable checks passed; Windows testing pending.

## Stage 9C Studio + tray v0.9.2
- Page-driven WAV/MP3 output warm-up and bounded shared PCM/encoded cache.
- Page cache on/off; default 30 MiB configurable global budget; live cache status.
- Reuse matching sounds across pages; release output after five seconds of inactivity on non-sound pages.
- Deferred to firmware: report leaving deck pages for emoji/favourites/clicker views.
- Windows compilation, physical audio latency and memory measurements pending.

## Stage 9D Studio v0.9.3 — profile import
Stage 9C tray unchanged. Restore Stream Deck exported profile importer,
embedded sounds, static icons, safe supported action conversion, inactive
unknown actions and draft-first review; split large grids. Skip the BBC catalogue
as it was oversized and less useful than profile import. Offline synthetic fixture
and portable guards included; Windows compilation and real profile testing pending.
Next: firmware updater/recovery and first-run installer parity, then optimisation.

## Stage 10A Studio + tray v0.10.0 — verified firmware maintenance
Local app-only firmware package selection, manual consent (verify-only
default), exact-device ROM COM identification, release/partition verification
through the existing on-demand esptool helper, progress/logging and exact
normal firmware reconnect. Publication and host actions paused during
maintenance. Includes 9D ZIP API compile fix. Sensor service and firmware
unchanged. Next: manual recovery/diagnostics, installer and parity checks,
then measured optimisation. Windows compilation and physical verification pending.

## Stage 10A1 Studio + tray v0.10.1 — SD feedback
Read mounted/free/total/used MiB via already implemented 0x19 / 0x1A.
One reading per verified connection plus manual refresh on Device link.
Same paired CDC worker, publication lock and firmware maintenance guard;
no new polling thread, media changes, SD clear or firmware/service changes.

## Stage 10A2 Studio + tray v0.10.2 — visible firmware maintenance

Global status panel and five real maintenance phases; use esptool's actual
application-write percentage when logged. Retain terminal verified result or
failure until dismissal; do not infer success from 100% or loss of HID.
Existing helper, firmware 10.15A and sensor service unchanged. Next firmware
revision can serve as the real update acceptance test.

## Stage 10B Studio + tray v0.10.3 — firmware parity (10.15B)
EMAC v4 explicit default/long prompt support, an explicit draft upgrade of
saved long-prompt macros, actual visible-page reports including page zero
for non-deck views, and page-aware sound cache release. Preserve legacy
macro formats and sync behaviour on earlier firmware. No changes to sensor
service, updater helper, flash layout or storage format. Host-side Windows
build and the real ESP32-S3 build and hardware acceptance remain pending.

## Stage 10C Studio + tray v0.10.4 — maintenance
Native Maintenance workspace: on-demand redacted diagnostics and report export,
existing raw firmware log folder, validated committed deck snapshots and
offline restore (preserve prior data, pause sync, clear approval), and explicit
linked-device-only manual ROM app recovery using the existing updater worker,
verified helper and progress UI. No new dependency or background worker.
Firmware 10.15B and sensor service unchanged. Windows build, actual restore and
hardware acceptance pending. Next: Stage 10D installer and migration.

## Stage 10D installer v0.10.5
Unified x64 Windows Inno Setup build with three mandatory Rust apps and
on-demand firmware helper; selected-by-default optional pinned official
PawnIO installer and CPU modules; native fallback and safe service switch.
Existing user data, Mini-IPMI registration and shared driver remain intact.
Windows compilation, fresh install, upgrade and uninstall acceptance pending.

## Stage 10D1 v0.10.6 — C/R firmware compatibility
One firmware source tree (10.15C) with C and R targets, persisted R calibration,
shared SD/touch SPI and safe board-specific updater validation. Full Windows and
PlatformIO compilation and physical R commissioning remain to be tested.

## Stage 10E v0.10.7 — factory provisioning
Bundled C/R offline factory release images built from exact PlatformIO upload
inputs; distinct first-time setup, manual physical board selection, ROM check,
explicit demo-replacement consent, full verification and subsequent linking.
Native sensor v0.3.1 publishes a one-time restricted no-unknown-COM runtime policy.
Windows/PIO compile and both hardware variants pending developer testing.

## Stage 11A v0.11.0 — idle efficiency

- Native sensor service 0.3.2 uses counted wake signals, cancellable overlapped GET pipe and Plug and Play notifications, with bounded discovery recovery.
- Tray watches committed deck changes and caches unchanged metadata; full validation remains mandatory before transfer/approval.
- Firmware 10.15C C/R, factory provisioning, telemetry/sync wire formats, and driver choice unchanged.
- Pending Windows build and hardware benchmarking before further optimisations.


## Stage 11B — themed dialogs

- Shared Studio overlay for explicit named actions; safe default cancellation.
- Tray requests reuse existing Studio polling; no new background UI process.
- Factory package ACL fix integrated. Windows validation still required.

## Stage 11C — release polish
- Host-loss backlight standby (10.16A on C/R), retained touch-wake.
- Native settings for OBS with DPAPI and live reconnect.
- Restore device-local Mouse/auto-clicker tab with explicit opt-in and gated heartbeat.
- Next: hardware regression on both models, Windows build, clean install test, public-release documentation and licensing review.

## Stage 11D v0.11.3 — final efficiency
- Page switcher Title, Icon, Both (horizontal), native draft/publish and legacy icon preservation.
- Cached OBS snapshots and sensor 0.3.3 NVML mapping retention with bounded recovery.
- 10.16A C/R firmware unchanged. Next: release-candidate regression, clean install/upgrade and final documentation/licensing.
