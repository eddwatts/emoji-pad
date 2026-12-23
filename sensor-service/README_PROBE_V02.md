# EmojiPad native Rust telemetry probe — 0.2.0 (experimental)

Standalone Windows x64 console probe for the future shared EmojiPad and PC Control
sensor service. No .NET, no external Rust crates, no USB writes, no installer or
Windows service changes. No automated driver installation/start/stop/removal, no
GPU/CPU settings writes. This is the second validation stage, not the production
service. Keep v0.1 and the current .NET service unchanged.

## Changes from the tested v0.1

- Automatic CPU backend selection; try the installed PawnIO DLL and the correct
  verified CPU module, drop the probe's own handle on failure, retry after 30s.
- Native WMI ACPI thermal-zone diagnostics on a separate worker thread; no
  PowerShell subprocess. Runs on fallback, explicit driver-free ACPI mode or
  comparison mode. Stale successful data expires; retry a failing provider.
- Never treat an arbitrary ACPI thermal zone as CPU package temperature.
  An explicit, uniquely matched, user-validated instance name is required for
  selection; still marked as ACPI, not hardware CPU package temperature.
- GPU dedicated/shared usage and capacity separately; D3DKMT & PDH remain primary.
  Optional NVIDIA NVML temperature fallback/comparison using the already installed
  vendor DLL and conservative PCI address/name matching. No new GPU driver.
- Refresh GPU discovery/handles every 60s; rebuild PDH query on topology changes or
  counter failures. Refresh optional NVML context on rescan. Network rate baselines
  naturally reset after an interface is removed, returns, or counter resets.
- Cumulative summary of process CPU, working set, private bytes, sample intervals,
  temperature per source and missing samples. Every 60 samples and at normal
  completion. Local logs; no telemetry transmitted outside the machine.
- Simulated PawnIO connection loss closes only the probe's handle, pauses retry,
  and automatically reopens it. This does not uninstall/stop the system driver.
- Verify pinned SHA256 module bytes at runtime with Windows CNG as well as at fetch.

## Build

Requires Rust stable x64 MSVC (https://rustup.rs/), Visual Studio C++ Build Tools
with Desktop development with C++ and Windows SDK. The same environment used
successfully for v0.1 is sufficient. Extract the ZIP to a **new** directory:

    Get-ChildItem -Filter *.ps1 | Unblock-File
    .\Build.ps1

The build first runs Rust unit tests, then creates EmojiTelemetryProbe.exe.
No crates downloaded. No prebuilt binary in this package.

## Recommended test order on both previously tested PCs

1. **Native baseline**, no PawnIO or WMI (even if the driver is installed):

       .\Run-Test.ps1 -Mode Native

2. **Driver-free ACPI**: this runs native WMI and lists the exact same zones as
   the previous PowerShell comparison. No PawnIO calls.

       .\Run-Test.ps1 -Mode Acpi -Samples 30

   Normal PowerShell first, then elevated if access is denied. An absent class,
   access denied, missing values or unchanged readings are useful diagnostics.
   The independent script is still available: 
   
       .\Test-ACPI-Temperature.ps1 -Samples 15

3. **Auto with PawnIO**: if using it, ensure the official signed PawnIO driver is
   installed from https://pawnio.eu/ (2.2 or newer recommended, do not choose
   the unrestricted edition). Fetch the same pinned modules as v0.1:

       .\Fetch-PawnIO-Modules.ps1

   The module-fetch script only downloads and hash checks the two modules;
   it does not install any driver. You can copy the v0.1 verified modules/
   folder instead, but the runtime hashes must match the pinned 0.2.11 release.
   Stop the original EmojiPad sensor service temporarily if it is running,
   especially while comparing low-level monitoring. Use elevated PowerShell:

       .\Run-Test.ps1 -Mode Auto -AcpiCompare

   CPU temperature should be PawnIO / Intel package or PawnIO / AMD Tctl, with
   independent ACPI diagnostic output for comparison. AUTO is the default;
   without -AcpiCompare it does not start WMI when PawnIO is healthy.

4. **NVIDIA comparison**, on the RTX 3080 PC:

       .\Run-Test.ps1 -Mode Auto -NvmlCompare

   WDDM remains primary. NVML is optional and queried from existing NVIDIA
   driver installations only. -Nvml enables fallback when WDDM temperature is
   unavailable; -NvmlCompare also queries both when WDDM is available.
   No NVIDIA sensor should be assigned when adapter PCI address/name cannot be
   matched. Intel/AMD vendor-specific GPU fallback is deferred.

5. **Simulated lost connection + recovery** (elevated, PawnIO installed):

       .\Run-Test.ps1 -Mode Auto -Samples 30 -RetrySeconds 10 -SimulatePawnioLossAfter 5

   Expect a TEST event at sample 5, no package temperature for around ten
   seconds (unless a verified ACPI zone has been configured), followed by a
   reopened PawnIO handle. All other metrics should continue. No driver or
   service is stopped. This tests our selection/retry logic, not an actual
   kernel driver outage.

6. **Long-duration run** (one hour at the default two-second sampling interval,
   plus collection overhead):

       .\Run-Test.ps1 -Mode Auto -Samples 1800

   Use -SummaryEvery 30 for more frequent summaries, -RescanSeconds 10 to
   exercise graphics discovery more frequently, and -NoGpu to isolate CPU/RAM
   overhead. Use -Samples 0 for continuous (Ctrl+C stops the console; the final
   cumulative summary may not print on interruption). On laptops, -NoGpu
   avoids graphics polling potentially waking the discrete GPU.

7. **Comparison under load**: compare a short idle/load trace against your
   reference monitor; validate CPU and GPU temperatures, GPU dedicated/shared
   memory usage against Task Manager, and resource consumption. WMI ACPI zones
   may not correspond to the CPU and may be slow/stale despite fresh WMI queries.
   Do not use ACPI values as thermal protection inputs without independent
   validation. Restart the existing service after testing if you stopped it.

## CPU selection

| Mode | Behaviour |
| --- | --- |
| Auto (default) | PawnIO if supported, installed and accessible; otherwise native ACPI diagnostics; valid explicit ACPI zone only if configured. Retry PawnIO. |
| Native | Windows native non-temperature metrics only; no PawnIO or WMI. |
| Acpi | Driver-free WMI diagnostics; no PawnIO calls. |
| Pawnio | Strict PawnIO only as temperature source; retry on failure; optional -AcpiCompare is diagnostic only. |

When an ACPI zone has been independently identified and verified as the required
CPU temperature on that particular PC, you can explicitly test its use:

    .\Run-Test.ps1 -Mode Acpi -AcpiZone 'EXACT_INSTANCE_NAME_FROM_LOG'
    .\Run-Test.ps1 -Mode Auto -AcpiZone 'EXACT_INSTANCE_NAME_FROM_LOG' -AcpiCompare

Do NOT enter an arbitrary first zone or assume that TZ00 represents the CPU.
If the selected name is absent, duplicated, or invalid, temperature is N/A.
The probe never automatically trusts an ACPI zone; a selected value is
always labelled ACPI user-selected zone. Selection is a test parameter, not a
saved production setting.

The separate worker polls ACPI approximately every 5 seconds (30 seconds after
a failed query). A successful WMI reading older than 12s is not reused.
The main loop does not wait for WMI provider calls. If PawnIO has recovered,
ACPI queries pause unless comparison is enabled. The COM worker may remain
allocated for the life of the process after it has started. Its WMI provider's
resource usage is not included in the probe's own private bytes.

**Driver-free mode is not a driver uninstaller; an independently installed
and loaded PawnIO driver may still affect anti-cheat.** Do not bypass
Windows security/anti-cheat protections. No driver state is changed by a mode
switch or simulated outage.

CPU temperature remains one package for AMD Zen 17h/19h/1Ah (Tctl, not corrected
Tdie for CPUs with an offset) and supported Intel package sensor (TjMax minus
valid thermal readout). Multi-package and other CPU families are not
implemented. The tested i5-12600K and Ryzen 9 5900X are within these paths.

## GPU metrics

- WDDM temperature (where the graphics driver reports it) and busiest-engine
  PDH utilisation, just as v0.1.
- Dedicated usage compared to reported dedicated video + dedicated system
  capacity. Shared usage compared to the reported shared-system capacity.
  These are WDDM figures; shared capacity is not reserved memory. Dedicated
  capacity does not necessarily represent total GPU-available memory for iGPUs.
- Each distinct render-capable logical adapter is listed (up to 16, physical
  index 0). A missing value is N/A; a reported valid zero remains zero.
  On rescan, a newly created PDH query needs a warm-up interval.
- Optional NVML temperature fallback requires NVIDIA adapter name, unique PCI
  bus/device/function among WDDM adapters, domain zero NVML match, exact
  adapter-name match. Nonmatching configurations safely produce N/A. NVML
  may initialize GPUs and therefore is disabled unless explicitly requested.
  Temperatures can differ between the vendor and WDDM sensor definitions.
- No vendor fallback for Intel or AMD GPUs yet. The UHD 770 may continue to
  report N/A for temperature. Integrated GPU shared usage is the new test.

## Logs & comparison

Run-Test.ps1 writes to logs/ (PowerShell wrapper overhead is not included in
probe resource metrics). The final/periodic summary is cumulative; memory
min/avg/max are sampled, not a guarantee of no leaks. Missing readings count
separately and temperatures are grouped by source. Logs may reveal local PC
hardware/network interface names; review before sharing.

Previous v0.1 sample data (short runs, not a benchmark against the current .NET
service): Intel with PawnIO about 11.35 MiB working set / 5.84 MiB private;
AMD with PawnIO about 11.72 MiB working set / 5.76 MiB private, CPU generally
near zero. Compare equivalent modes and sampling rates with v0.2.

## References / implementation notes

Original source using documented Windows and NVIDIA native APIs, official
PawnIO modules (downloaded separately, not bundled); no third-party monitor
source included.
- Windows WMI connection: https://learn.microsoft.com/en-us/windows/win32/wmisdk/setting-the-security-levels-on-a-wmi-connection
- IWbemServices ExecQuery: https://learn.microsoft.com/en-us/windows/win32/api/wbemcli/nf-wbemcli-iwbemservices-execquery
- IEnumWbemClassObject Next: https://learn.microsoft.com/en-us/windows/win32/api/wbemcli/nf-wbemcli-ienumwbemclassobject-next
- D3DKMT segment sizes: https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3dkmthk/ns-d3dkmthk-_d3dkmt_segmentsizeinfo
- D3DKMT adapter address: https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3dkmthk/ns-d3dkmthk-_d3dkmt_adapteraddress
- D3DKMT graphics perf: https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/d3dkmthk/ns-d3dkmthk-_d3dkmt_adapter_perfdata
- NVML: https://docs.nvidia.com/deploy/nvml-api/latest/nvml-api-reference.html
- PawnIO official: https://pawnio.eu/
- PawnIO modules: https://github.com/namazso/PawnIO.Modules/releases
- Pinned module hashes: https://github.com/midnightheartsgames/MH-Sidebar/blob/codex/mh-sidebar/assets/pawnio/NOTICE.md
- ACPI crate reference: https://docs.rs/tunjukin_suhu_cpu_windows/latest/tunjukin_suhu_cpu_windows/

## Validation and next step

The v0.1 executable was compiled and tested successfully by the user on Intel
i5-12600K/UHD 770 and AMD Ryzen 9 5900X/RTX 3080. The new v0.2 paths (especially
native WMI, optional NVML, error recovery, runtime module hashes and shared GPU
memory) are untested on real Windows hardware. This environment has no Rust
compiler or Windows SDK, so the source was inspected, the manifest/CLI/hash consistency and lexical
bracket checks passed, and the ZIP was checked, but it was not compiled. The build script runs the math/source compilation tests locally.

No automatic kernel-driver install or persistent service. The next stage, after
this test passes, should implement the Windows service lifecycle and then
integrate the existing HID and CDC transport/identity logic without changing
firmware; preserve the working .NET service as a fallback until verified.
