[CmdletBinding()]
param(
    [ValidateRange(5,3600)][int]$Seconds = 60,
    [ValidateRange(1,60)][int]$Interval = 2,
    [string[]]$Names = @('EmojiPadTray','EmojiPadSensorService','EmojiPadRustSensorService','EmojiPadRustTrayPreview','EmojiPadRustStudio','EmojiPadStudio'),
    [string]$Label = 'idle'
)
$ErrorActionPreference = 'Stop'
$logical = [Environment]::ProcessorCount
$watch = [Diagnostics.Stopwatch]::StartNew()
$prev = @{}
$rows = [Collections.Generic.List[object]]::new()
Write-Host "Measuring $Seconds seconds ($Label). CPU is percent of total logical processor capacity."
do {
    $elapsed = $watch.Elapsed.TotalSeconds
    foreach ($proc in @(Get-Process -Name $Names -ErrorAction SilentlyContinue)) {
        try {
            $key = "$($proc.Id):$($proc.StartTime.Ticks)"
            $cpu = $proc.TotalProcessorTime.TotalSeconds
            $cpuPct = $null
            $cpuMsPerSecond = $null
            if ($prev.ContainsKey($key) -and $elapsed -gt $prev[$key].Time) {
                $cpuPct = [math]::Round(100 * ($cpu - $prev[$key].CPU) / (($elapsed - $prev[$key].Time) * $logical), 4)
                $cpuMsPerSecond = [math]::Round(1000 * ($cpu - $prev[$key].CPU) / ($elapsed - $prev[$key].Time), 4)
            }
            $prev[$key] = @{Time=$elapsed;CPU=$cpu}
            $rows.Add([pscustomobject]@{
                Label=$Label; TimeSeconds=[math]::Round($elapsed,2); Name=$proc.ProcessName; PID=$proc.Id
                WorkingMiB=[math]::Round($proc.WorkingSet64/1MB,2); PrivateMiB=[math]::Round($proc.PrivateMemorySize64/1MB,2)
                CpuPercent=$cpuPct; CpuMsPerSecond=$cpuMsPerSecond; CpuTotalSeconds=$cpu; Threads=$proc.Threads.Count; Handles=$proc.HandleCount
            })
        } catch { Write-Verbose "Process exited or could not be sampled: $_" }
        finally { $proc.Dispose() }
    }
    $remaining = $Seconds - $watch.Elapsed.TotalSeconds
    if ($remaining -gt 0) { Start-Sleep -Milliseconds ([int]([math]::Min($Interval,$remaining)*1000)) }
} while ($remaining -gt 0)
$file = Join-Path $PSScriptRoot ("resources-{0}-{1}.csv" -f ($Label -replace '[^a-zA-Z0-9_-]','_'),(Get-Date -Format 'yyyyMMdd-HHmmss'))
if ($rows.Count -eq 0) { Write-Warning 'None of the selected processes were found.'; return }
$rows | Export-Csv -NoTypeInformation -Path $file
$rows | Group-Object Name,PID | ForEach-Object {
    $g = $_.Group
    $cpuRows = @($g | Where-Object { $null -ne $_.CpuPercent })
    $avgCpu = if ($cpuRows.Count) { [math]::Round(($cpuRows | Measure-Object CpuPercent -Average).Average,4) } else { 'n/a' }
    [pscustomobject]@{
        Process=$g[0].Name; PID=$g[0].PID; Samples=$g.Count
        AvgWorkingMiB=[math]::Round(($g | Measure-Object WorkingMiB -Average).Average,2)
        PeakWorkingMiB=($g | Measure-Object WorkingMiB -Maximum).Maximum
        AvgPrivateMiB=[math]::Round(($g | Measure-Object PrivateMiB -Average).Average,2)
        AvgCpuPercent=$avgCpu
        CpuMsPerSecond=if($g.Count -gt 1 -and $g[-1].TimeSeconds -gt $g[0].TimeSeconds){[math]::Round(1000*($g[-1].CpuTotalSeconds-$g[0].CpuTotalSeconds)/($g[-1].TimeSeconds-$g[0].TimeSeconds),3)}else{'n/a'}
    }
} | Format-Table -AutoSize
Write-Host "Raw measurements: $file"
