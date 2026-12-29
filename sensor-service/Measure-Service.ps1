# Read-only check of the registered service, CPU utilisation and scheduling log.
[CmdletBinding()]
param([ValidateRange(5,600)][int]$Seconds=30)
$ErrorActionPreference='Stop'
$svc=Get-CimInstance Win32_Service -Filter "Name='EmojiPadSensorService'"
if (-not $svc -or $svc.State -ne 'Running' -or -not $svc.ProcessId) {
    throw 'EmojiPadSensorService is not running.'
}
if ($svc.PathName -notmatch '^"([^"]+\.exe)"\s+--service\s*$') {
    throw 'Unexpected service command line; inspect the registered service manually.'
}
$exePath=[string]$Matches[1]
$dir=[IO.Path]::GetDirectoryName($exePath)
$config=Join-Path $dir 'service.conf'
$log=Join-Path $dir 'service.log'
Write-Host "Active configuration: $config"
if (Test-Path -LiteralPath $config -PathType Leaf) {
    Get-Content -LiteralPath $config | Where-Object { $_ -match '^\s*(interval_ms|efficiency_mode)\s*=' }
} else {
    Write-Host 'No explicit configuration: executable defaults are used.'
}
if (Test-Path -LiteralPath $log -PathType Leaf) {
    Write-Host 'Recent startup policy log (if still retained):'
    Get-Content -LiteralPath $log -Tail 250 |
        Where-Object { $_ -match 'Rust sensor service .* started:|scheduler:' } |
        Select-Object -Last 3
}
$before=Get-Process -Id $svc.ProcessId -ErrorAction Stop
$started=$before.StartTime
$cpuBefore=$before.TotalProcessorTime.TotalSeconds
$clock=[Diagnostics.Stopwatch]::StartNew()
Write-Host "Measuring $Seconds seconds; keep the same monitors and workload active for a fair comparison."
Start-Sleep -Seconds $Seconds
$after=Get-Process -Id $svc.ProcessId -ErrorAction Stop
$clock.Stop()
$check=Get-CimInstance Win32_Service -Filter "Name='EmojiPadSensorService'"
if ($after.StartTime -ne $started -or $check.ProcessId -ne $svc.ProcessId -or $check.State -ne 'Running') {
    throw 'Service restarted during measurement. Retry.'
}
$cpuSeconds=$after.TotalProcessorTime.TotalSeconds-$cpuBefore
$logical=[Environment]::ProcessorCount
$elapsed=$clock.Elapsed.TotalSeconds
[pscustomobject]@{
    Version=[Diagnostics.FileVersionInfo]::GetVersionInfo($exePath).FileVersion
    PID=$after.Id
    Priority=$after.PriorityClass
    MeasurementSeconds=[math]::Round($elapsed,2)
    CPUTimeSeconds=[math]::Round($cpuSeconds,4)
    CPUPercentAllLogicalProcessors=[math]::Round(100*$cpuSeconds/($elapsed*$logical),4)
    WorkingSetMiB=[math]::Round($after.WorkingSet64/1MB,2)
    PrivateBytesMiB=[math]::Round($after.PrivateMemorySize64/1MB,2)
    LogicalProcessors=$logical
} | Format-List
