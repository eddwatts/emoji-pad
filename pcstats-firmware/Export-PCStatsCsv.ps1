# Download the persistent journal over USB CDC, or validate a firmware-generated CSV offline.
# Live: .\Export-PCStatsCsv.ps1 -Port COM12 [-OutputPath .\PCStats.csv]
# CI:   .\Export-PCStatsCsv.ps1 -InputPath .\fixture.csv -OutputPath .\checked.csv
[CmdletBinding(DefaultParameterSetName='Serial')]
param(
    [Parameter(Mandatory=$true,ParameterSetName='Serial')]
    [ValidatePattern('^COM[1-9][0-9]*$')][string]$Port,
    [Parameter(Mandatory=$true,ParameterSetName='File')]
    [ValidateScript({ Test-Path -LiteralPath $_ -PathType Leaf })][string]$InputPath,
    [string]$OutputPath = (Join-Path (Get-Location).Path ("PCStats_{0}.csv" -f (Get-Date -Format 'yyyy-MM-dd_HHmmss')))
)
$ErrorActionPreference = 'Stop'
$legacyHeader = 'run,boot,event,uptime_ms,reset_reason,cpu_temp_c,cpu_load_pct,gpu_temp_c,gpu_load_pct,ram_pct,vram_pct'
$extendedHeader = $legacyHeader + ',gpu_cable_a_c,gpu_cable_b_c,utc_epoch_ms'
$csv = ''
if ($PSCmdlet.ParameterSetName -eq 'File') {
    $csv = [System.IO.File]::ReadAllText([IO.Path]::GetFullPath($InputPath),[Text.Encoding]::ASCII)
} else {
    $serial = [System.IO.Ports.SerialPort]::new($Port, 115200, [System.IO.Ports.Parity]::None, 8, [System.IO.Ports.StopBits]::One)
    $serial.Handshake = [System.IO.Ports.Handshake]::None
    $serial.DtrEnable = $true
    $serial.ReadTimeout = 100
    $serial.WriteTimeout = 2000
    $serial.Encoding = [System.Text.Encoding]::ASCII
    $data = [System.Text.StringBuilder]::new()
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $lastDataAt = -1
    $complete = $false
    $tail = ''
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
                # Keep only the tail for detecting the completion record.
                $tail += $chunk
                if($tail.Length -gt 512){$tail = $tail.Substring($tail.Length-512)}
                # Match the complete terminator row (11- and 14-column formats).
                if ($tail -match '(?m)^\d+,\d+,export_end(?:,*)\r?\n$') {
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
}
if (-not $csv.EndsWith("`n")) { throw 'Incomplete CSV: last line not terminated. No file saved.' }
$lines = @($csv -split "`r?`n" | Where-Object { $_ -ne '' })
if ($lines.Count -lt 2) { throw 'CSV has no completion row.' }
$expectedHeader = $lines[0]
if ($expectedHeader -cne $legacyHeader -and $expectedHeader -cne $extendedHeader) {
    throw 'Unexpected response: not a supported PC Stats persistent-log CSV.'
}
$columns = ($expectedHeader.Split(',')).Count
$events = @('sample','boot','new_run','telemetry_lost','telemetry_resumed','export_end')
if ($columns -eq 14) { $events += @('cable_sample','time_sync','cable_fault','cable_gap_warning') }
$samples = 0
$boots = 0
foreach ($line in $lines | Select-Object -Skip 1) {
    $fields = $line.Split(',')
    if ($fields.Count -ne $columns) { throw "Malformed or truncated CSV row: expected $columns fields; got $($fields.Count)." }
    if ($fields[0] -notmatch '^\d+$' -or $fields[1] -notmatch '^\d+$') { throw 'Malformed run or boot identifier.' }
    if ($fields[2] -notin $events) { throw "Unexpected record type in CSV: $($fields[2])." }
    if ($fields[2] -eq 'sample') { $samples++ }
    if ($fields[2] -eq 'boot') { $boots++ }
}
if (($lines[-1].Split(','))[2] -cne 'export_end') { throw 'Missing final export_end row; no file saved.' }
$fullPath = [System.IO.Path]::GetFullPath($OutputPath)
[System.IO.File]::WriteAllText($fullPath, $csv, [System.Text.Encoding]::ASCII)
Write-Host ("Saved {0} samples and {1} boot markers to {2} ({3} columns)" -f $samples,$boots,$fullPath,$columns)
Write-Host 'Uptime is per-boot; UTC columns are populated only where the device has a valid time sync.'
