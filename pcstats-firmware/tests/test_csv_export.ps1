[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$FixturePath)
$ErrorActionPreference = 'Stop'
$source = Join-Path (Split-Path -Parent $PSScriptRoot) 'Export-PCStatsCsv.ps1'
$dir=if($env:RUNNER_TEMP){$env:RUNNER_TEMP}elseif($env:TEMP){$env:TEMP}else{$PSScriptRoot}
$output = Join-Path $dir 'pcstats-verified.csv'
try {
    & $source -InputPath $FixturePath -OutputPath $output
    if(-not (Test-Path -LiteralPath $output)){throw 'Current firmware fixture did not export.'}
    $text=[IO.File]::ReadAllText($output)
    if($text -notmatch 'gpu_cable_b_c,utc_epoch_ms'){throw 'Extended columns missing.'}
    if($text -notmatch '37[.]5,41[.]2,1760000000623'){throw 'Cable temperatures/UTC missing.'}
    foreach($event in @('cable_fault','cable_gap_warning')){
        if($text -notmatch "(?m)^\d+,\d+,$event,"){throw "Firmware fixture missing $event."}
    }
    Remove-Item $output
    # Continue to reject unknown event names even if all 14 columns are valid.
    $unknownFile=Join-Path ([IO.Path]::GetDirectoryName($output)) 'pcstats-unknown-event-test.csv'
    [IO.File]::WriteAllText($unknownFile,($text -replace ',cable_fault,', ',unexpected_event,'),[Text.Encoding]::ASCII)
    $rejected=$false
    try { & $source -InputPath $unknownFile -OutputPath $output } catch { $rejected=$true }
    if(-not $rejected -or (Test-Path -LiteralPath $output)){throw 'Unknown event was accepted!'}
    $legacy = @(
        'run,boot,event,uptime_ms,reset_reason,cpu_temp_c,cpu_load_pct,gpu_temp_c,gpu_load_pct,ram_pct,vram_pct',
        '1,1,boot,100,3,,,,,,',
        '1,1,sample,1000,,52.0,,60.0,,,',
        '1,1,export_end,,,,,,,,'
    ) -join "`r`n"
    $legacy += "`r`n"
    $legacyFile=Join-Path ([IO.Path]::GetDirectoryName($output)) 'pcstats-legacy-test.csv'
    [IO.File]::WriteAllText($legacyFile,$legacy,[Text.Encoding]::ASCII)
    & $source -InputPath $legacyFile -OutputPath $output
    if(-not (Test-Path -LiteralPath $output)){throw 'Legacy 11-column format rejected.'}
    Remove-Item $output
    $badFile=Join-Path ([IO.Path]::GetDirectoryName($output)) 'pcstats-truncated-test.csv'
    [IO.File]::WriteAllText($badFile,($text -replace '(?m)^\d+,\d+,export_end,.*\r?\n$', ''),[Text.Encoding]::ASCII)
    $rejected=$false
    try { & $source -InputPath $badFile -OutputPath $output } catch { $rejected=$true }
    if(-not $rejected){throw 'Truncated fixture was accepted!'}
    if(Test-Path -LiteralPath $output){throw 'Truncated fixture was saved!'}
    Write-Host 'Real firmware CSV (14) including cable events, legacy CSV (11), unknown-event and incomplete-stream rejection passed.'
} finally {
    foreach($file in @($output,$legacyFile,$badFile,$unknownFile)){
        if($file -and (Test-Path -LiteralPath $file)){Remove-Item -LiteralPath $file -Force}
    }
}
