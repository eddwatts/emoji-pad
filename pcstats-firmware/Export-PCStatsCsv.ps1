# Download power-loss-safe flash journal over the separate USB CDC COM interface.
# Usage: .\Export-PCStatsCsv.ps1 -Port COM12 [-OutputPath .\PCStats.csv]
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)]
    [ValidatePattern('^COM[1-9][0-9]*$')]
    [string]$Port,
    [string]$OutputPath = (Join-Path (Get-Location).Path ("PCStats_{0}.csv" -f (Get-Date -Format 'yyyy-MM-dd_HHmmss')))
)
$ErrorActionPreference = 'Stop'
$serial = [System.IO.Ports.SerialPort]::new($Port, 115200, [System.IO.Ports.Parity]::None, 8, [System.IO.Ports.StopBits]::One)
$serial.Handshake = [System.IO.Ports.Handshake]::None
$serial.DtrEnable = $true
$serial.ReadTimeout = 100
$serial.WriteTimeout = 2000
$serial.Encoding = [System.Text.Encoding]::ASCII
$expectedHeader = 'run,boot,event,uptime_ms,reset_reason,cpu_temp_c,cpu_load_pct,gpu_temp_c,gpu_load_pct,ram_pct,vram_pct'
$data = [System.Text.StringBuilder]::new()
$tail = ''
$clock = [Diagnostics.Stopwatch]::StartNew()
$lastDataAt = -1
$complete = $false
try {
    $serial.Open()
    Start-Sleep -Milliseconds 300
    $serial.DiscardInBuffer()
    $serial.Write("getcsv`n")
    while ($clock.ElapsedMilliseconds -lt 300000) {
        if ($serial.BytesToRead -gt 0) {
            $chunk = $serial.ReadExisting()
            [void]$data.Append($chunk)
            $lastDataAt = $clock.ElapsedMilliseconds
            $tail += $chunk
            if ($tail.Length -gt 256) { $tail = $tail.Substring($tail.Length - 256) }
            if ($tail.Contains(",export_end,,,,,,,,`r`n")) {
                $complete = $true
                break
            }
        } elseif ($lastDataAt -ge 0 -and ($clock.ElapsedMilliseconds - $lastDataAt) -gt 5000) {
            throw 'Incomplete CSV: USB stream stopped before export_end. No file saved.'
        } elseif ($lastDataAt -lt 0 -and $clock.ElapsedMilliseconds -gt 30000) {
            throw 'No CSV reply. Check the COM port, device and logging status.'
        }
        Start-Sleep -Milliseconds 15
    }
} finally {
    if ($serial.IsOpen) { $serial.Close() }
    $serial.Dispose()
}
if (-not $complete) { throw 'Incomplete CSV: timed out before export_end. No file saved.' }
$csv = $data.ToString()
if (-not $csv.StartsWith($expectedHeader + "`r`n")) {
    throw 'Unexpected response: not a PC Stats v0.5 flash-log CSV.'
}
if (-not $csv.EndsWith("`r`n")) {
    throw 'Incomplete CSV: last line not terminated. No file saved.'
}
$lines = $csv.TrimEnd([char[]]"`r`n") -split "`r`n"
if ($lines.Count -lt 2) { throw 'CSV has no completion row.' }
$samples = 0
$boots = 0
foreach ($line in $lines | Select-Object -Skip 1) {
    $fields = $line.Split(',')
    if ($fields.Count -ne 11) { throw 'Malformed or truncated CSV row.' }
    if ($fields[2] -eq 'sample') { $samples++ }
    elseif ($fields[2] -eq 'boot') { $boots++ }
    elseif ($fields[2] -notin @('new_run', 'telemetry_lost', 'telemetry_resumed', 'export_end')) { throw 'Unexpected record type in CSV.' }
}
if (($lines[-1].Split(','))[2] -ne 'export_end') {
    throw 'Missing final export_end row; no file saved.'
}
$fullPath = [System.IO.Path]::GetFullPath($OutputPath)
[System.IO.File]::WriteAllText($fullPath, $csv, [System.Text.Encoding]::ASCII)
Write-Host ("Saved {0} samples and {1} boot markers to {2}" -f $samples,$boots,$fullPath)
Write-Host 'uptime_ms is per-boot. A power-cut duration and real calendar timestamps are not known to this firmware.'
