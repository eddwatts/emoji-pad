[CmdletBinding()]
param(
    [ValidateSet('Auto','Native','Acpi','Pawnio')][string]$Mode='Auto',
    [switch]$CpuTemperature, # backwards-compatible alias for strict PawnIO
    [switch]$AcpiCompare,
    [string]$AcpiZone,
    [switch]$Nvml,
    [switch]$NvmlCompare,
    [switch]$NoGpu,
    [ValidateRange(0,100000)][int]$Samples=30,
    [ValidateRange(500,60000)][int]$IntervalMs=2000,
    [ValidateRange(5,3600)][int]$RetrySeconds=30,
    [ValidateRange(5,3600)][int]$RescanSeconds=60,
    [ValidateRange(1,100000)][int]$SummaryEvery=60,
    [ValidateRange(0,100000)][int]$SimulatePawnioLossAfter=0
)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'EmojiPadSensorService.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Run Build.ps1 first.' }
if ($CpuTemperature) { $Mode = 'Pawnio' }
$probeArgs = @('--cpu-mode', $Mode.ToLowerInvariant(), '--samples', "$Samples",
    '--interval-ms', "$IntervalMs", '--retry-seconds', "$RetrySeconds",
    '--rescan-seconds', "$RescanSeconds", '--summary-every', "$SummaryEvery")
if ($AcpiCompare) { $probeArgs += '--acpi-compare' }
if ($AcpiZone) { $probeArgs += @('--acpi-zone', $AcpiZone) }
if ($Nvml) { $probeArgs += '--nvml' }
if ($NvmlCompare) { $probeArgs += '--nvml-compare' }
if ($NoGpu) { $probeArgs += '--no-gpu' }
if ($SimulatePawnioLossAfter -gt 0) { $probeArgs += @('--simulate-pawnio-loss-after', "$SimulatePawnioLossAfter") }
$logs = Join-Path $PSScriptRoot 'logs'
New-Item -ItemType Directory -Path $logs -Force | Out-Null
$file = Join-Path $logs ("probe-v0.3-$Mode-" + (Get-Date -Format 'yyyyMMdd-HHmmss-fff') + ".txt")
Write-Host "Logging to $file"
# Diagnostics only; neither this script nor the executable changes driver state.
$old = $ErrorActionPreference
$ErrorActionPreference = 'Continue'
try { & $exe --probe @probeArgs 2>&1 | ForEach-Object { "$_" } | Tee-Object -FilePath $file }
finally { $ErrorActionPreference = $old }
if ($LASTEXITCODE -ne 0) { throw "Probe returned exit code $LASTEXITCODE." }
