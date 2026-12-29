# EmojiPad

**Build your own touchscreen macro pad, emoji keyboard, stream controller and PC hardware monitor using an ESP32-S3 display and a USB cable.**

EmojiPad started as a standalone emoji keyboard and grew into a configurable desktop controller. It combines on-device macros, custom button decks, native OBS controls, a soundboard and PC telemetry in one DIY project. A separate firmware mode turns the same display into a dedicated system monitor, without a tray application or touchscreen.

The project is [MIT-licensed](LICENSE) for its original work, free to use, lightweight and local-first. The Windows companion applications are written in Rust; the device firmware is C++ on Arduino/ESP32 with LVGL. No Stream Deck, subscription or cloud account is required.

> **0.11.11 development update.** Based on the hardware-tested 10.17.2 stats screen, with updated GPU cable freshness and a persisted Celsius/Fahrenheit setting. SD recording hardware validation remains outstanding. Target builds and device tests are still required. See [stats history](README_STATS_HISTORY.md). See [release readiness](docs/RELEASE_CHECKLIST.md) for remaining publication checks.

## Contents

- [Features](#features)
- [Hardware and firmware options](#hardware-and-firmware-options)
- [Getting started](#getting-started)
- [PC Stats: display-only mode](#pc-stats-display-only-mode)
- [EmojiPad Studio](#emojipad-studio)
- [Why Rust? Architecture and resource use](#why-rust-architecture-and-resource-use)
- [Monitoring and optional PawnIO](#monitoring-and-optional-pawnio)
- [Updating and recovery](#updating-and-recovery)
- [3D-printed enclosure](#3d-printed-enclosure)
- [Build from source](#build-from-source)
- [Security and privacy](#security-and-privacy)
- [Compatibility and limitations](#compatibility-and-limitations)
- [Repository layout](#repository-layout)
- [Credits and licensing](#credits-and-licensing)

## Features

| Feature | Full EmojiPad | PC Stats |
|---|---|---|
| Built-in emoji catalogue and favourites | Yes | — |
| Custom deck pages and touchscreen navigation | Yes | — |
| Custom artwork, backgrounds and labels | Yes | — |
| Keyboard and mouse macros, shortcuts and text | Yes | — |
| Native OBS Studio controls | Yes | — |
| Local MP3/WAV sound effects | Yes | — |
| App launch and website actions | Yes | — |
| CPU, RAM, GPU and VRAM gauges | Yes | Yes, fullscreen |
| CPU/GPU model names and vendor-coloured gauges | Yes | Yes |
| Tap-to-view history graphs | C/R; 10m–12h | C/R; 10m–12h |
| Persistent recording | microSD, rolling CSV | Internal flash journal, USB CSV export |
| Optional hostname, UTC and GPU cable temperatures | Service 0.3.8 | Service 0.3.8 |
| Celsius/Fahrenheit display | On-screen unit button | USB CDC units command |
| Host-loss display standby and wake | Yes | Yes |
| Configurable auto-clicker | Optional | — |
| microSD asset cache | Yes | Not needed |
| EmojiPad Studio and tray | Full desktop functionality | Not needed |
| Windows sensor service | For live PC telemetry | Required for live Windows telemetry |

### Full EmojiPad

- Built-in emoji catalogue of approximately 1,000 emoji, favourites and touchscreen navigation.
- Custom decks (up to 32 pages and 24 buttons per page, subject to layout limits), with images, text, colours and page backgrounds.
- Manual and application-dependent page visibility, including an OBS page that can appear automatically.
- Swipe between pages, or choose title-only, icon-only or icon-and-title tabs.
- Assign text, hotkeys, media controls, local applications, URLs, OBS actions and macros. Device-local macros execute on the pad; Windows/OBS/audio actions are handled by the tray.
- Colour-coded visual macro editor with nested control blocks, drag-and-drop, recording, simulation, variables and a reusable library.
- Import supported actions, static artwork and embedded local audio from exported Stream Deck profiles. Unsupported actions remain inactive for review.
- Page-aware soundboard caching for local WAV/MP3 files.
- Live PC monitoring rendered entirely on the ESP32, rather than streaming Windows screen images.

## Hardware and firmware options

The target is the **Guition JC4827W543** 4.3-inch, 480 × 272 ESP32-S3 board with N4R8 (4 MiB flash, 8 MiB octal PSRAM) and NV3041A QSPI LCD with the expected GPIO layout.

Check the PCB/module markings before purchasing or flashing. Similar-looking displays and different flash/PSRAM revisions may not be compatible.

| Board | Touch controller | Full EmojiPad firmware | PC Stats firmware |
|---|---|---|---|
| **JC4827W543C** | GT911 capacitive | 10.17.4 (`jc4827w543c`) | 0.6.3-preview.2 (`pcstats_c`) |
| **JC4827W543R** | XPT2046 resistive | 10.17.4 (`jc4827w543r`) | 0.6.3-preview.2 (`pcstats_r`) |
| **JC4827W543N** | No touch | Not supported | 0.6.3-preview.2 (`pcstats`), intended compatible; physical N-board validation pending |

The C version is recommended for frequent tapping. The R version supports the same functions with resistive touch and calibration. The N version needs no touch controller, making it suitable for a fixed status display, subject to matching the LCD and pinout.

PC Stats 0.6.3-preview.2 mirrors the [standalone PC Stats Display](https://github.com/eddwatts/PC-Stats-Display) firmware, which is the canonical display-only source. It has separate C/R touch builds (tap-to-view graphs) and an N/no-touch build. Full EmojiPad uses a board-specific C or R build and records to SD rather than the dedicated display’s internal flash partition.

### What you need

- One supported display board and a USB **data** cable connected to its native USB port.
- A compatible microSD card for full deck artwork and cached device macros. Built-in emoji use internal firmware storage; PC Stats does not use SD at all.
- A Windows 10/11 x64 PC for the supported Windows applications.
- Optionally, a [3D-printed case](hardware/README.md), screws/inserts or printed push-fit posts.

No separate Arduino or Pico is required; the ESP32-S3 is already on the display.

### Component versions

| Component | Version |
|---|---|
| Windows installer, tray and Studio | 0.11.11 (stats units update) |
| Windows sensor service | 0.3.10 (shared repository; Windows service `PCStatsSensorService`) |
| Full EmojiPad C and R firmware | 10.17.4, same version with explicit board identity |
| PC Stats display-only firmware | 0.6.3-preview.2 |
| Enclosure | Configurable flat/angled and screwed/screwless OpenSCAD design |

## Getting started

### 1. Install the Windows software

The shared Rust service is maintained in [PC Stats Sensor Service](https://github.com/eddwatts/PC-Stats-SensorService). Full EmojiPad Setup bundles the pinned canonical standalone setup and can migrate recognised legacy `EmojiPadSensorService` installations with approval. Uninstalling EmojiPad leaves the shared service available to other projects. Service-only users can download the standalone installer from the [shared releases](https://github.com/eddwatts/PC-Stats-SensorService/releases) once published. See [shared build instructions](SHARED-SENSOR-SERVICE.md).

Use the matching Windows x64 installer from the project's Releases page when published, or [build locally](#build-from-source). The current source produces `EmojiPad-Rust-Setup-0.11.11-win-x64.exe`.

| Setup type | Included |
|---|---|
| **Full EmojiPad** | Tray, Studio, sensor service, verified firmware helper, both full-pad factory images and app-only update packages |
| **Sensor service only** | Headless sensor service, configuration and modules, for PC Stats or compatible registered Mini-IPMI |

The official signed PawnIO driver is an **optional, default-selected** installation task for CPU temperature. Deselect it for driver-free monitoring. Existing shared PawnIO is retained rather than replaced or removed by EmojiPad.

Setup requires administrator permission to install the service and optional driver; run the tray and Studio as an ordinary Windows user afterwards. End users do not need Rust, PlatformIO, .NET, Python or Visual Studio to run the packaged suite.

### 2. First flash (new C or R board)

If full EmojiPad firmware is already installed, skip this step and use the normal update flow.

1. Open Studio and select **Device link → Set up new device** (also available in Maintenance).
2. Physically check the board label and select C/GT911 or R/XPT2046. The ESP32 ROM cannot distinguish those touch controllers.
3. Disconnect unrelated ESP32 devices/Mini-IPMI. Enter ROM download mode using the physical BOOT button while resetting or reconnecting USB.
4. Review the selected board, target identity and operation. Blank-board provisioning is the default. Replacing vendor demo firmware requires deliberate consent and erases internal flash settings/calibration.
5. Wait for validation, flashing, readback verification and reconnection. Do not unplug, close the helper/tray or suspend the PC during a write.
6. For R, follow the resistive-touch calibration if required.

The full installer bundles both C/R factory images and the on-demand esptool helper, so provisioning does not require PlatformIO or internet on the end user's PC. Do not factory-flash a working pad just to upgrade.

### 3. Connect and configure

The tray connects automatically after startup. A new installation creates a starter library; a new verified pad can open Studio with an invitation to link it. Review and confirm the proposed board and deck. Once approved, publishing and automatic sync work without repeatedly approving normal edits or restarting the tray. New/untrusted boards, foreign profiles or changed authorization require review.

Open Studio from the tray to edit. Closing Studio leaves tray actions and telemetry running.

See [factory provisioning notes](README_STAGE10E_FACTORY.md) and [current firmware/update notes](README_STAGE11I_RELEASE_NAMING.md).

## PC Stats: display-only mode

PC Stats boots straight into six gauges:

| CPU and memory row | GPU and graphics memory row |
|---|---|
| CPU temperature | GPU temperature |
| CPU load | GPU load |
| RAM usage | VRAM usage |

Each row shows its processor model where available. Intel uses blue, AMD red, NVIDIA green, and unidentified hardware grey. Unavailable measurements show N/A; temperature warning colours are independent of vendor colours.

- No emoji, keyboard, mouse, macros, OBS, decks or SD card. N ignores touch; C/R offer graph selection, with resistive calibration on R.
- Dedicated USB HID feature interface receives small telemetry packets; USB CDC is used for CSV export and optional calibration commands.
- One headless Windows sensor service is sufficient: no Studio or tray.
- If updates stop, stale readings clear and the backlight goes off after about 15 seconds, including when USB standby power remains after shutdown. Fresh telemetry packets wake it.
- The same service can distribute one shared sample to up to eight verified HID displays plus a separately registered compatible Mini-IPMI controller. This is telemetry support, **not** multi-pad tray control.

PC Stats is **not currently included as an installer-flashable image**. Build and upload it using physical ROM mode via the separate [PC Stats firmware project](pcstats-firmware/README.md):

```powershell
cd pcstats-firmware
.\Build-PCStats.ps1
# Enter ROM mode and identify the actual COM port before uploading:
.\Build-PCStats.ps1 -UploadPort COM12
```

Replace COM12 with the verified target's ROM port. The standard target is `pcstats` (N). Use `-Board C` or `-Board R` for touch variants; `-Flipped` selects an upside-down mount. Returning a C/R board to full firmware also requires an appropriate ROM upload, not the normal app-only updater.

## Full-pad PC stats history

Firmware 10.17.4 retains tap-to-view graphs, optional hostname and GPU cable readings, and bounded CSV recording on the existing SD card. It retains the persistent °C/°F button and independently hides unavailable cable channels. Its graphs now use a thin, marker-free line and preserve temperature peaks within each display bin. Wire values, CSV temperatures and thermal thresholds remain Celsius. See [stats history and testing](README_STATS_HISTORY.md) for storage, export, firmware-only upgrade and service compatibility.

## EmojiPad Studio

Studio is a native Slint-based configuration application, separate from the resident tray.

| Workspace | Purpose |
|---|---|
| **Deck library** | Edit pages, artwork, actions, visibility, tab presentation and button layout; publish changes |
| **Macro editor** | Reusable macros, visual blocks/XML, colour-coded groups, nested drag-and-drop, auto-scroll, recording and simulation |
| **System monitor** | Live preview of PC sensor readings |
| **Device link** | Verified identity, connection, firmware version, SD space, event counters, sync and board linking |
| **Settings** | Device display power, sound cache and other configuration |
| **Maintenance** | Deck backup/restore, diagnostics, provisioning, firmware verification/update/recovery and software update checks |

### Macros

Device-local macros support keyboard/mouse actions, delays, text, variables, arithmetic, nested IF/ELSE and logical conditions, repeat/loop-until and break, reusable calls, prompts/choices and held-button behaviour. The editor validates supported constructs before publishing. Firmware capability is checked before transferring new compiled formats.

Example prompt policies (individual XML blocks, not complete macro files):

```xml
<prompt var="count" default="3" prompt="always"/>
<prompt var="count" default="3" prompt="long"/>
```

On compatible firmware, the second policy (default) uses the default value on a normal press and allows editing on a long press. See [starter macros](assets/starter-macros/) for complete examples. Review recorded inputs before publishing.

### OBS and soundboard

Enable the OBS WebSocket server in OBS and configure the port/password in Studio's OBS settings. Native OBS integration uses the local connection, with the password protected using Windows current-user DPAPI. No third-party Node.js plugin host is needed.

Soundboard buttons play local WAV and MP3 files. The optional page-aware cache defaults to a shared 30 MiB buffer budget, adjustable to 10/20/30/60 MiB. It does not reserve that amount when unused. Short clips can be predecoded; other clips are cached or streamed. Leaving a sound page releases unneeded buffers, and idle audio output closes. Cache use is visible in Studio; actual latency depends on Windows audio and the file.

## Why Rust? Architecture and resource use

The original Windows implementation used .NET 10 / WinForms, a managed sensor worker using LibreHardwareMonitor, and supporting libraries. It worked, but kept GUI and desktop functions in the same resident process.

The Rust rewrite separates configuration, desktop actions and system telemetry, reducing the work that needs to stay running.

```mermaid
flowchart LR
    U["EmojiPad Studio<br/>Slint UI, open when needed"] <-->|"Local configuration / status"| T["EmojiPad Tray<br/>USB session, deck sync, actions, OBS, audio"]
    T <-->|"HID control / CDC assets"| P["Full EmojiPad<br/>C or R"]
    S["EmojiPad Sensor Service<br/>One native Windows sampler"] -->|"Telemetry HID"| P
    S -->|"Telemetry HID"| D["PC Stats display<br/>C, R or N"]
    S -->|"Registered serial telemetry"| M["Compatible Mini-IPMI"]
    W["Windows native counters<br/>Optional PawnIO / NVML"] --> S
    T -.->|"Only during maintenance"| F["Verified flash helper"]
    F -.->|"Verified ROM session"| P
```

| Process | Runtime | When it runs |
|---|---|---|
| `EmojiPadTray.exe` | Rust, native Windows interfaces | During the desktop session for full-pad desktop features |
| `EmojiPadStudio.exe` | Rust, native Slint UI, software renderer | When configuring or inspecting the pad |
| `EmojiPadSensorService.exe` | Rust, Windows service, no external Rust crates | Background telemetry; the only required PC Stats process |
| `EmojiPadVerifiedFlash.exe` | Bundled Python/esptool helper | Firmware maintenance only |

The native service samples once for all connected displays, idles with no consumers and releases sampler handles after an idle period. Artwork and configuration are kept in Studio, not the resident tray. The tray follows visible pages to avoid unnecessary audio caching, and native OBS control avoids a separate plugin runtime.

### Observed memory comparison

These are **development observations**, not a controlled, identical-workload V1 benchmark. The December 13 .NET Details screenshot shows K values without the memory-column heading; the December 18 Rust screenshots show the Processes memory column. The metrics may differ. Totals illustrate the observed footprint, not an audited reduction percentage.

| Component | Original .NET, 13 Dec 2026 | Rust, 18 Dec 2026 |
|---|---:|---:|
| Tray (original also contains configuration UI) | 39,164 K (≈38.25 MiB) | 2.8 MB |
| Sensor service | 46,056 K (≈44.98 MiB) | 6.2 MB |
| Studio (separate process) | Not applicable | 13.4 MB when open |
| **Resident processes, Studio closed** | **85,220 K (≈83.22 MiB)** | **9.0 MB** |
| **All named suite processes** | **≈83.22 MiB in that capture** | **22.4 MB (sum including separate Studio capture)** |
| PC Stats only | Not a standalone profile in this comparison | 6.2 MB service observation; no tray/Studio required |

Importantly, the later optimised .NET service was also observed at approximately 5.72 MB. The service alone is therefore not necessarily smaller under Rust than that particular tuned .NET snapshot. The architectural win is the smaller always-running tray, the ability to close configuration completely, reduced dependency overhead and the service-only deployment option.

Early Rust 60-second benchmark logs also show low idle CPU use. The Stage 5 connected idle run on 16 December averaged 0.013% of total logical-processor capacity summed across all three processes (resolution-limited). The later Rust Task Manager captures showed 0% CPU at the displayed precision. Neither establishes zero CPU use or a measured CPU improvement percentage over .NET.

### Executable and installation size

| Component | Observed Rust executable size during development |
|---|---:|
| Sensor service, initial native release | ~349 KB |
| Tray, later Stage 10 build | ~1.5 MB |
| Studio, later Stage 10 build | ~12.5 MB |

These developer-reported observations are from different builds, **not** the exact 0.11.9 payload. The old .NET published directory sizes, current executable sizes and comparable whole-suite installed footprint remain to be measured. The full installer also contains firmware images, the on-demand helper and optional driver payload; installer size is not the same as resident-app size.

See [performance measurements and reproducible benchmarking](docs/BENCHMARKS.md) for source observations, separate private/working-set samples and a fair final suite-to-suite comparison procedure.

## Monitoring and optional PawnIO

The shared Windows service operates independently of the desktop controller. It uses native Windows interfaces for CPU load and RAM, WDDM/D3DKMT and performance counters for GPU/VRAM, with NVIDIA NVML fallback when appropriate. Compatible Mini-IPMI hardware also receives interface-level network telemetry.

CPU package temperature is the difficult reading on Windows. In automatic mode the service attempts to use a suitable installed official PawnIO driver, checking known AMD/Intel module hashes. If missing, blocked or unsuitable, native telemetry continues and unavailable temperatures show N/A. It does not guess package temperatures from unrelated ACPI thermal zones.

For strictly driver-free operation, leave PawnIO unchecked and set `cpu_mode=native` in the protected installed service configuration if a shared driver already exists. Restart the service after editing the configuration. The displays use ordinary Windows USB HID support, without a custom USB driver.

PawnIO is a kernel-mode dependency, not a Rust memory-safety guarantee. Compatibility varies with CPU, GPU driver, Windows policy and anti-cheat software. Do not disable security protections to obtain temperature readings.

## Updating and recovery

### Software updates

The same installer handles installation, repair and upgrades. It detects installed versions, preserves setup choices/user data, cooperatively closes desktop apps when safe, and stages service updates in A/B slots with attempted rollback on a failed change. A genuinely identical running service need not restart.

Ordinary upgrades:

1. Download the newer trusted installer.
2. Run setup with the existing Full or Sensor service only choice.
3. Open Studio if using the full suite.
4. Review and accept the matching bundled firmware upgrade when offered.

**Maintenance → Software updates** checks the configured GitHub repository on demand, opening its release page for a newer stable installer. It does not silently download or execute updates. A source build needs the real repository configured at build time.

### Firmware package types

| File | Intended use |
|---|---|
| `.epfw` | Verified application-only update or linked-device recovery for the correct full C/R board |
| `.epfactory` | First-time commissioning of a blank or deliberately approved vendor-demo C/R board |
| PC Stats PlatformIO output | Physical ROM upload only |

Studio checks locally bundled firmware on launch or verified connection. It offers a newer matching version, but never starts a flash automatically. Equal, newer or unidentified firmware does not get an automatic offer. Verify-only reboots to examine hardware/flash layout without writing the app. C/R packages retain explicit board identities even though both use the same numeric version.

The flasher validates package and physical target, checks written bytes and waits for the same board to report the requested running version. Application maintenance is single-slot: there is no automatic firmware rollback partition. Interrupted updates may require physical ROM recovery. Use trusted packages; checksums detect corruption, not publisher authenticity.

## 3D-printed enclosure

The [parametric OpenSCAD enclosure](hardware/EmojiPad_Case.scad) supports four combinations:

| Style | Screwed | Screwless |
|---|---|---|
| Flat | Optional M3 inserts | Default |
| Angled | Default M3 inserts | Optional push-fit |

The stand angle is adjustable from 20° to 60° (original 35° default, 45° supported). Board measurements, clearances, USB positioning, sockets and pins are adjustable. Both parts share a Z=0 bed plane, allowing the combined STL to be sliced without individually dropping parts to the bed. Export separately for different colours or a smaller printer.

Default flat dimensions are 138.8 × 86.8 × 19.4 mm. Print the board fit frame and fastener coupon first. All four configurations were rendered and mesh-checked, and the corrected print layout was confirmed by the project builder; physical fit/retention on every model/printer is not certified.

See [case printing instructions](hardware/README.md).

## Build from source

Use a Windows x64 build PC with Rust stable MSVC/Cargo, Visual Studio C++ Build Tools (Windows SDK), Python, PlatformIO and Inno Setup 6.3+ or 7. The rewrite was built during development with rustc 1.100.1; Slint is pinned to 1.18.1. The actual dependency set may require a newer compiler than the minimum of an individual crate. Retain resolved lockfiles for the final release.

Close old/new desktop applications first (finish firmware maintenance). Leave the installed service running while compiling; setup manages its update. In PowerShell from the repository root:

```powershell
Get-ChildItem -Recurse -Filter *.ps1 | Unblock-File
.\Build-Installer.ps1 -RefreshLocks
```

Once the real GitHub repository exists, configure its owner/name in the build:

```powershell
.\Build-Installer.ps1 -RefreshLocks -ReleaseRepo 'YOUR-OWNER/YOUR-REPO'
```

The script builds and validates C/R factory images, derives app-only packages, builds/tests the Rust apps, bundles the updater, fetches/verifies pinned official PawnIO payloads and compiles the installer. Output is in `installer/output/`. The build itself does not flash any hardware.

### Other build commands

| PowerShell command | Output |
|---|---|
| `.\Build.ps1 -RefreshLocks` | Tray and Studio |
| `.\Build-Studio.ps1 -RefreshLock` | Studio only |
| `.\Build-Installer.ps1` | Builds the pinned shared service as part of setup |
| `.\Build-FirmwareUpdater.ps1` | On-demand flash helper |
| `.\Build-FactoryImages.ps1` | C/R factory and app-only firmware packages |
| `.\firmware-source\Build-FirmwarePackage.ps1 -Board Both` | Application-only full firmware packages |
| `.\pcstats-firmware\Build-PCStats.ps1` | PC Stats firmware |

For development, run `bin/EmojiPadTray.exe` after building the desktop apps. Use installer-based service upgrades rather than running a second service against the same devices. Do not commit generated binary payloads, user data or private logs.

### Testing

Rust unit tests run during the build. Portable structural, packaging and mocked updater tests are included in `tests/`, `updater/` and `firmware-source/updater/`. Portable firmware tests cover telemetry, macro execution, deck parsing/swipes, resistive calibration, SD framing, standby and more; PC Stats has its own `tests/run_tests.sh`.

Real Windows setup, service, reconnect, hardware update and power behaviour also require machine/board tests. See the [release checklist](docs/RELEASE_CHECKLIST.md).

## Security and privacy

Rust's safe code prevents a range of common memory-safety mistakes; Windows FFI, native libraries, firmware and optional kernel drivers still require careful validation. This is an effort to reduce background complexity and attack surface, not a claim of immunity from security problems.

- The privileged headless service is separate from the ordinary-user GUI and tray. It sends monitoring data, not PC power/reset commands.
- Device sessions, USB identities and approved action/deck revisions are checked before host actions or sync.
- Imported profiles never run automatically. Review shortcuts, executable paths, scripts, prompts, URLs and macros before approval. Configured macros run with the current user's privileges.
- Native local OBS integration, without a general-purpose third-party JavaScript/Node.js plugin host.
- OBS credentials and action approvals use current-user protection. These checks are not protection against all same-user malware or physical USB impersonation.
- Firmware maintenance is explicit, board-specific and verified, not a signed over-the-air trust chain.
- No cloud account or usage analytics in this design. The optional software update check contacts GitHub only when requested. Setup/build downloads and user-configured website actions are separate.
- Review diagnostics before sharing; committed deck backups may contain private macro text and paths. Raw firmware logs may identify USB devices.

## Compatibility and limitations

- Windows 10/11 x64 is the Windows release target. An experimental Linux telemetry service exists in separate development, but is not included in this archive; Linux/Steam Deck Studio or tray support is not claimed.
- One active linked full pad/library per tray. The service separately supports up to eight verified HID displays.
- The N board is an intended PC Stats target pending physical validation. No-touch full-pad firmware is unsupported.
- Available GPU/CPU temperatures and GPU counters depend on drivers, selected GPU and service session. N/A is deliberate.
- Stream Deck import converts a supported subset. Third-party plugins, multi-actions, animated artwork and folder navigation are not automatically reproduced. The BBC sound catalogue browser is omitted; native local sound playback remains.
- The public release starts with native Rust starter decks. The private .NET development migration tools are no longer shipped. Existing Rust data, native deck backups and supported Stream Deck profile imports remain supported.
- Native backups cover committed decks, not every original image/audio file, independent macro library or private credential. Preserve original media separately.

## Repository layout

```text
tray/                         Rust desktop background controller
studio/                       Rust + Slint configuration app
sensor-service.version         Pinned version of the shared Rust telemetry service
tools/Resolve-SensorService.ps1  Fetch or use the canonical checkout
shared/                       Shared desktop protocols/configuration
firmware-source/firmware/     Full ESP32-S3 EmojiPad C/R firmware
pcstats-firmware/             Separate display-only ESP32-S3 firmware
hardware/                     OpenSCAD enclosure and printing guide
updater/                      Verified maintenance/package tools
installer/                    Inno Setup and service installation management
assets/                       Product and navigation icons, starter macros
examples/                     Sample host macro and import profile
tests/                        Portable integration checks
docs/                         Benchmarks and release preparation
```

The historical `README_STAGE*.md` files remain to document development and support the unchanged installer/build scripts. Some describe earlier filenames/releases or retired .NET migration tooling; follow this README and the latest 11J guidance for current builds. See [development history](README_DEVELOPMENT_HISTORY.md) for the detailed evolution.

## Credits and licensing

EmojiPad is an independent DIY project, not affiliated with Elgato, OBS, Guition, Microsoft, Intel, AMD or NVIDIA. Their names identify compatible hardware, software or monitoring backends.

Firmware uses Arduino, Arduino_GFX and LVGL. The built-in emoji use [Twemoji artwork](https://github.com/jdecked/twemoji) (CC BY 4.0), converted to the device palette/compressed tile format, and [iamcal/emoji-data](https://github.com/iamcal/emoji-data) metadata (MIT). The Windows UI uses Slint (desktop royalty-free licensing option; attribution required); the tray uses Rodio and other Rust libraries. Firmware maintenance uses Espressif esptool; optional low-level sensing uses official PawnIO and its modules. See [third-party components](installer/THIRD_PARTY.md) and [release licensing checklist](docs/RELEASE_CHECKLIST.md).

[![Made with Slint](https://github.com/slint-ui/slint/raw/master/logo/MadeWithSlint-logo-whitebg.png)](https://slint.dev/)

**Project licence: [MIT](LICENSE).** Copyright (c) 2026 Edward Watts. The licence covers original EmojiPad software, firmware, build scripts, documentation and OpenSCAD enclosure designs. It permits commercial use and redistribution, including modified and closed-source versions, with the original licence and copyright notice retained. Third-party components and assets retain their respective licences. See [licensing and third-party obligations](docs/LICENSING.md) and the release checklist before public distribution.

