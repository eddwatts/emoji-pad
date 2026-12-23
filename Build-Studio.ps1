[CmdletBinding()]
param([switch]$RefreshLock)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) { throw 'Cargo not found.' }
if (Get-Process -Name EmojiPadRustStudio,EmojiPadStudio -ErrorAction SilentlyContinue) { throw 'Close EmojiPad Studio before building.' }
Push-Location (Join-Path $root 'studio')
try {
    if (-not (Test-Path -LiteralPath (Join-Path $root 'bin\EmojiPadTray.exe') -PathType Leaf)) { throw 'Build the current tray using Build.ps1 before a Studio-only build.' }
    $target = 'x86_64-pc-windows-msvc'
    # Refresh the lock once after an explicit Studio version upgrade.
    # Subsequent builds use the existing lock.
    $lock = @()
    if ((Test-Path Cargo.lock) -and -not $RefreshLock) { $lock = @('--locked') }
    & cargo test --target $target @lock
    if ($LASTEXITCODE -ne 0) { throw 'Studio tests/build failed. If the lock needs refreshing, use -RefreshLock once. Build the current tray with Build.ps1 before using this script.' }
    & cargo build --release --target $target --locked
    if ($LASTEXITCODE -ne 0) { throw 'Studio release build failed' }
    $bin = Join-Path $root 'bin'
    New-Item -ItemType Directory -Force $bin | Out-Null
    Copy-Item -Force (Join-Path "target/$target/release" 'EmojiPadStudio.exe') $bin
    $old=Join-Path $bin 'EmojiPadRustStudio.exe'
    if(Test-Path -LiteralPath $old -PathType Leaf){Remove-Item -LiteralPath $old -Force}
    Write-Host 'Studio updated. Requires the current tray for firmware maintenance. Sensor service unchanged.'
} finally { Pop-Location }
