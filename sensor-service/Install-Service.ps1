# Standalone developer installation. Use the main installer for normal setup and upgrades.
[CmdletBinding(SupportsShouldProcess)]
param()
$ErrorActionPreference='Stop'
$principal=[Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not [Environment]::Is64BitProcess -or -not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run in 64-bit PowerShell as Administrator.'
}
$name='PCStatsSensorService'
if(Get-Service -Name EmojiPadSensorService -ErrorAction SilentlyContinue){
    throw 'EmojiPad sensor service already exists. Refusing competing service installation.'
}
$root=Join-Path $env:ProgramFiles 'PCStatsSensorServiceDev'
$dest=Join-Path $root 'PCStatsSensorService.exe'
$newPath='"'+$dest+'" --service'
$source=Join-Path $PSScriptRoot 'PCStatsSensorService.exe'
if (-not (Test-Path -LiteralPath $source -PathType Leaf)) {throw 'Run Build.ps1 first.'}
if (Test-Path -LiteralPath $root) {throw "Installation folder already exists: $root. Roll back and archive that folder as Administrator before reinstalling."}
$old=Get-CimInstance -ClassName Win32_Service -Filter "Name='$name'"
if ($old) {throw "A service with this name already exists. Use the standalone PC Stats installer for upgrades; no existing service has been changed."}
if (Get-Process -Name EmojiPadRustSensorService,EmojiPadSensorService,PCStatsSensorService -ErrorAction SilentlyContinue) {throw 'Close the Rust console test first.'}
if (-not $PSCmdlet.ShouldProcess($name,"Install standalone Rust service into $root")) {return}
$state=[ordered]@{Schema=1;Existed=$false;OldPath='';WasRunning=$false;RustPath=$newPath}
New-Item -ItemType Directory -Path $root | Out-Null
# Program Files inherits an admin-controlled DACL; explicitly reject any
# reparse points at the newly created root before copying service code.
if ((Get-Item -LiteralPath $root).Attributes -band [IO.FileAttributes]::ReparsePoint) {throw 'Refusing reparse point installation folder.'}
$state | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $root 'rollback.json') -Encoding UTF8
$changed=$false
try {
    Copy-Item -LiteralPath $source -Destination $dest
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'service.conf') -Destination (Join-Path $root 'service.conf')
    $moduleSource=Join-Path $PSScriptRoot 'modules'
    if (Test-Path -LiteralPath $moduleSource -PathType Container) {
        $mods=Join-Path $root 'modules'
        New-Item -ItemType Directory -Path $mods | Out-Null
        foreach ($m in @('AMDFamily17.bin','IntelMSR.bin')) {
            $p=Join-Path $moduleSource $m
            if (Test-Path -LiteralPath $p -PathType Leaf) { Copy-Item -LiteralPath $p -Destination (Join-Path $mods $m) }
        }
    }
    New-Service -Name $name -BinaryPathName $newPath -DisplayName 'PC Stats Sensor Service' -Description 'Read-only hardware telemetry (Rust)' -StartupType Automatic | Out-Null
    $changed=$true
    $check=Get-CimInstance -ClassName Win32_Service -Filter "Name='$name'"
    if ($check.PathName -ne $newPath) {throw 'Service command line verification failed.'}
    Start-Service -Name $name
    (Get-Service $name).WaitForStatus('Running',[TimeSpan]::FromSeconds(20))
    Start-Sleep -Seconds 3
    if ((Get-Service $name).Status -ne 'Running') {throw 'Rust service stopped after startup; inspect service.log.'}
    Write-Host "Rust service installed and running. Configuration and logs: $root"
    Write-Host 'Use Rollback-Service.ps1 to remove this standalone registration.'
} catch {
    $failure=$_
    Write-Warning "Installation failed: $failure"
    try {
        if ($changed) {
            $check=Get-CimInstance -ClassName Win32_Service -Filter "Name='$name'"
            if (-not $check -or $check.PathName -ne $newPath){throw 'Service registration changed unexpectedly; refusing automatic removal.'}
            $svc=Get-Service -Name $name -ErrorAction SilentlyContinue
            if ($svc -and $svc.Status -ne 'Stopped') {
                Stop-Service -Name $name -ErrorAction Stop
                $svc.WaitForStatus('Stopped',[TimeSpan]::FromSeconds(25))
            }
            & sc.exe delete $name | Out-Null
            if($LASTEXITCODE -ne 0){throw 'Failed to delete standalone service.'}
        }
        Write-Warning 'New service registration removed if created. Files and logs retained.'
    } catch {
        Write-Warning "Automatic rollback failed: $_. Use Rollback-Service.ps1 and inspect rollback.json."
    }
    throw $failure
}
