[CmdletBinding()]
param([ValidateSet("C","R","Both")][string]$Board = "C", [switch]$PackageOnly, [string]$Python = 'python', [string]$PlatformIO, [string]$Output, [string]$WebRepo, [switch]$WebFlash, [switch]$Publish)
$ErrorActionPreference = 'Stop'
if ($Publish -and -not $WebFlash) { throw '-Publish requires -WebFlash.' }
if ($WebFlash) {
    if ($PackageOnly -or $Output) { throw '-WebFlash always builds both boards freshly; do not combine with -PackageOnly or -Output.' }
    $project = Split-Path $PSScriptRoot -Parent
    if (-not $WebRepo) { $WebRepo = Join-Path (Split-Path $project -Parent) 'ESP32-Web-Flasher-Live' }
    $publisher = Join-Path $WebRepo 'tools\build_web_firmware.py'
    if (-not (Test-Path -LiteralPath $publisher -PathType Leaf)) { throw 'Update the ESP32-Web-Flasher repository first or specify -WebRepo.' }
    if ($Python -eq 'python' -and -not (Get-Command python -ErrorAction SilentlyContinue) -and (Get-Command py -ErrorAction SilentlyContinue)) { $Python = 'py' }
    Write-Host 'WebFlash: building both C/R targets and their usual application packages.'
    $arguments = @('-B', $publisher, '--projects', 'emoji', '--emoji', $project, '--flasher', $WebRepo, '--webflash', '--emoji-packages')
    if ($PlatformIO) { $arguments += @('--pio', $PlatformIO) }
    if ($Publish) { $arguments += '--publish' }
    & $Python @arguments
    if ($LASTEXITCODE -ne 0) { throw 'Web flasher release stopped. Do not publish incomplete binaries.' }
    return
}
$arguments = @((Join-Path $PSScriptRoot 'Build-FirmwarePackage.py'))
$arguments += @('--board', $Board)
if ($PackageOnly) { $arguments += '--package-only' }
if ($PlatformIO) { $arguments += @('--pio', $PlatformIO) }
if ($Output) { $arguments += @('--output', $Output) }
& $Python @arguments
if ($LASTEXITCODE -ne 0) { throw 'Firmware build/package failed. Do not use an earlier release by mistake.' }
