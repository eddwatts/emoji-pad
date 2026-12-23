[CmdletBinding()]
param([ValidateSet("C","R","Both")][string]$Board = "C", [switch]$PackageOnly, [string]$Python = 'python', [string]$PlatformIO, [string]$Output)
$ErrorActionPreference = 'Stop'
$arguments = @((Join-Path $PSScriptRoot 'Build-FirmwarePackage.py'))
$arguments += @('--board', $Board)
if ($PackageOnly) { $arguments += '--package-only' }
if ($PlatformIO) { $arguments += @('--pio', $PlatformIO) }
if ($Output) { $arguments += @('--output', $Output) }
& $Python @arguments
if ($LASTEXITCODE -ne 0) { throw 'Firmware build/package failed. Do not use an earlier release by mistake.' }
