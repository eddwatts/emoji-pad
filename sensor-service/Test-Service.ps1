[CmdletBinding()]
param()
$ErrorActionPreference='Stop'
$exe=Join-Path $PSScriptRoot 'EmojiPadSensorService.exe'
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { throw 'Run Build.ps1 first.' }
$principal=[Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw 'Run in an elevated PowerShell window.' }
$svc=Get-Service -Name EmojiPadSensorService -ErrorAction SilentlyContinue
$wasRunning=$svc -and $svc.Status -eq 'Running'
if ($svc -and $svc.Status -notin @('Running','Stopped')) {throw 'Wait for the current sensor service to finish starting/stopping.'}
try {
    if ($wasRunning) {
        Stop-Service -Name EmojiPadSensorService -ErrorAction Stop
        $svc.WaitForStatus('Stopped',[TimeSpan]::FromSeconds(20))
    }
    Write-Host 'Starting Rust telemetry. Press Ctrl+C to stop; the previous service will be restarted if it was running.'
    & $exe --console
    if ($LASTEXITCODE -ne 0) { throw "Rust console exited with $LASTEXITCODE" }
} finally {
    if ($wasRunning) { Start-Service -Name EmojiPadSensorService }
}
