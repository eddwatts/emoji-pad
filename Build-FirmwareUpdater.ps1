[CmdletBinding()]
param([string]$Python = 'python')
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$venv = Join-Path $root 'updater\.venv'
& $Python -m venv $venv
if ($LASTEXITCODE -ne 0) { throw 'Python venv creation failed' }
$py = Join-Path $venv 'Scripts\python.exe'
& $py -m pip install --no-cache-dir 'esptool==5.5.0' 'pyinstaller==6.16.0'
if ($LASTEXITCODE -ne 0) { throw 'Updater dependency install failed' }
& $py -m unittest discover -s (Join-Path $root 'updater')
if ($LASTEXITCODE -ne 0) { throw 'Firmware helper tests failed' }
$dist = Join-Path $PSScriptRoot 'bin\Updater'
$work = Join-Path $root 'updater\.build'
New-Item -ItemType Directory -Force -Path $work | Out-Null
& $py -m PyInstaller --noconfirm --clean --onefile --name EmojiPadVerifiedFlash --collect-all esptool --distpath $dist --workpath $work --specpath $work (Join-Path $root 'updater\verified_flash.py')
if ($LASTEXITCODE -ne 0 -or -not (Test-Path (Join-Path $dist 'EmojiPadVerifiedFlash.exe'))) { throw 'Updater build failed' }
Write-Host "Updater built: $dist"
