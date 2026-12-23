# Performance and resource use

## Observed historical results

These are real development observations, not a controlled benchmark of the current release. They are published with their limitations so readers can reproduce a fair comparison.

### Task Manager observations

| Date | Build/observation | Tray | Sensor service | Studio | Sum |
|---|---|---:|---:|---:|---:|
| 13 Dec 2026 | Original .NET, Details view | 39,164 K | 46,056 K | Integrated in tray | 85,220 K (≈83.22 MiB) |
| 18 Dec 2026 | Rust, Processes view, tray and service | 2.8 MB | 6.2 MB | Closed in the two-process capture | 9.0 MB |
| 18 Dec 2026 | Rust, separate Studio capture | — | — | 13.4 MB | 22.4 MB when arithmetically combined with the preceding capture |

Source: the project builder's 13 December and 18 December Task Manager crops. The older crop does not show the column heading, so the exact memory metric cannot be established. The Rust captures show the Processes memory column; they are separate snapshots, not a simultaneous trace. Windows' displayed MB/K values are retained rather than treated as a precise matched private-memory metric. The old sum in MiB divides K by 1024. Do not claim an experimentally verified percentage reduction from these figures. Screenshots are not distributed here because they may show personal account/process details.

Later observations of the already optimised .NET service (~5.72 MB) show that the Rust service (~6 MB) should not be advertised as inherently much smaller than that later build. Earlier .NET service observations exceeded 50 MB; the earlier old service was not the only baseline. The largest architectural change is the small tray and non-resident configuration app.

### Recorded Rust 60-second samples (16 December 2026)

The project builder ran the resource sampler on successive development builds. These figures are arithmetic means of 31 process samples per run, rounded as supplied by the CSV columns. CPU is mean of interval samples for each process; suite totals sum the component means. The labels are those used during development.

| Run | Avg resident working set (MiB) | Avg private committed memory (MiB) | Avg CPU (% of all logical CPUs) |
|---|---:|---:|---:|
| Early tray idle, service + tray | 25.31 | 8.18 | 0.0076 |
| Early Studio open, all three | 56.84 | 16.05 | 0.0054 |
| Early tray idle after Studio closed | 31.29 | 8.86 | 0.0043 |
| Stage 3 armed idle, service + tray | 38.83 | 9.66 | 0.0032 |
| Stage 5 connected idle, all three | 63.54 | 20.12 | 0.0130 |

Stage 5 breakdown:

| Process | Average working set (MiB) | Average private memory (MiB) | Average CPU (%) |
|---|---:|---:|---:|
| Sensor service | 14.55 | 6.75 | 0.0000 |
| Tray | 20.12 | 3.70 | 0.0130 |
| Studio | 28.87 | 9.67 | 0.0000 |

Source: user-supplied `resources-tray-idle-20261216-104111.csv`, `resources-studio-open-20261216-104230.csv`, `resources-tray-idle-closed-20261216-104649.csv`, `resources-stage3-armed-idle-20261216-172811.csv` and `resources-stage5-connected-idle-20261216-181833.csv`. Raw files/PIDs are not bundled; the above are aggregate readings. Working set includes resident shared pages, so adding process working sets is not necessarily unique physical RAM used by a suite. Private bytes quantify private committed virtual memory, not necessarily resident physical memory; they can differ substantially from Task Manager's Processes memory column. Values rounded to zero do not prove a process performed no work.

### Disk size

Developer-reported early service executable: approximately 349 KB. A later tray build: approximately 1.5 MB; Studio: approximately 12.5 MB. These are not from the same version and therefore should not be combined as an exact final suite total.

Missing comparable figures: installed .NET executable/dependencies total, final Rust release individual executable sizes, full installed footprint including firmware/updater, service-only installation and downloadable installer sizes. Do not estimate these from source ZIP sizes, .NET apphost sizes, or earlier unrelated builds.

## Repeatable final V1 comparison

Use the same physical Windows PC, OS build, power mode, hardware, USB displays, sensor sampling interval, audio cache settings, active deck and OBS state for both builds. Record CPU, GPU, RAM, driver/backend and firmware version. Use a clean test environment or an installation backup, and only one version of the tray/sensor service at a time. Do not downgrade a working production pad merely to run a benchmark; use a compatible test board/firmware and test installation.

1. Install/use the original optimised .NET baseline and configure a matching workload. Do not run it concurrently with Rust against the same device.
2. Warm up for two minutes, then measure each scenario below for at least five minutes.
3. Repeat for the release Rust build. Take three runs for each condition if practical.
4. Report each application separately and the combined suite, matching the scenarios, metrics, software versions and hardware. Include mean and peak working set, mean private bytes and CPU usage. Keep raw CSVs for reproducibility (strip private identifiers before publishing).
5. Test a few hours of normal connected idle for stability; test soundboard/OBS use separately rather than mixing that with idle.

| Scenario | Purpose |
|---|---|
| No board, UI closed | Discovery / idle behaviour |
| Connected pad, GUI closed | Normal background resident overhead |
| Same pad and deck, GUI open | Full configuration footprint |
| OBS connected, OBS page visible | Optional integration overhead |
| Sound page cached and playback | Audio latency/cache cost |
| Service only, PC Stats connected | Minimal Rust deployment (not like-for-like if unavailable on old .NET) |

From the release source directory, use the existing sampler. It recognises current and earlier process names:

```powershell
.\Measure-Resources.ps1 -Seconds 300 -Interval 2 -Label dotnet-connected-idle
# After switching to the Rust suite on the same machine:
.\Measure-Resources.ps1 -Seconds 300 -Interval 2 -Label rust-connected-idle
.\Measure-Resources.ps1 -Seconds 300 -Interval 2 -Label rust-studio-open
```

The sampler reports average/peak working set, average private memory, CPU percentage normalized to total logical CPU capacity and CPU milliseconds per second, plus writes the raw CSV. For an earlier .NET executable with a nonstandard process name, add `-Names` with the actual names. Confirm the process list and count before accepting a run.

### File-size comparison

Measure the deployed payloads, not just launch executables: a .NET framework-dependent apphost is not the full application. Show shared .NET Desktop Runtime/WebView2 prerequisites separately where applicable instead of attributing a shared runtime's entire machine-wide installation to EmojiPad.

The following read-only helper measures one specified clean build/payload folder; invoke separately against old tray/service and current tray/Studio/service folders, then a complete clean installed suite if available. Use exact byte totals; distinguish optional driver, firmware and helper payload sizes.

```powershell
function Measure-EmojiPadFolder([string]$Path) {
    $files = @(Get-ChildItem -LiteralPath $Path -File -Recurse -Force -ErrorAction Stop)
    $bytes = ($files | Measure-Object Length -Sum).Sum
    [pscustomobject]@{
        Folder = $Path
        Files = $files.Count
        Bytes = [int64]$bytes
        MiB = [math]::Round($bytes / 1MB, 2)
    }
}
Get-Item .\bin\EmojiPadTray.exe, .\bin\EmojiPadStudio.exe, .\sensor-service\EmojiPadSensorService.exe |
    Select-Object Name, Length, @{n='MiB';e={[math]::Round($_.Length/1MB,3)}}
Measure-EmojiPadFolder '.\installer\payload\App'
Measure-EmojiPadFolder '.\installer\payload\SensorService'
Measure-EmojiPadFolder '.\installer\payload\ThirdParty'
Get-Item '.\installer\output\EmojiPad-Rust-Setup-0.11.9-win-x64.exe' |
    Select-Object Name, Length
```

Use the equivalent published .NET directories for the old build. Keep user-created artwork, caches, log/backups and unrelated runtime installs out of the clean application comparison, and report cold installation size separately if useful. For the installed suite remember the protected service A/B slots may retain an earlier binary for rollback. Avoid counting the same payload twice or making a direct memory-to-disk comparison.

After measurement, publish the individual executable/payload rows, resident total, full suite total, and optional components in the README. A percentage change is meaningful only when its baseline and metric are the same.

