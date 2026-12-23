[CmdletBinding()]
param([switch]$TrayOnly, [switch]$SkipTests, [switch]$RefreshLocks)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$bin = Join-Path $root 'bin'
if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    throw 'Cargo not found. Install the stable Rust MSVC toolchain and Visual Studio C++ Build Tools, then reopen PowerShell.'
}
$running = @(Get-Process -Name EmojiPadRustTrayPreview,EmojiPadRustStudio,EmojiPadTray,EmojiPadStudio -ErrorAction SilentlyContinue)
if ($running.Count -gt 0) {
    Write-Host 'These EmojiPad processes are still running:' -ForegroundColor Yellow
    $running | Select-Object ProcessName, Id, Path | Format-Table -AutoSize | Out-Host
    throw 'Save work, exit the listed apps (tray menu > Exit), then rerun Build.ps1. Leave the Rust sensor service running.'
}
if ($TrayOnly -and (Test-Path -LiteralPath (Join-Path $bin 'EmojiPadRustStudio.exe')) -and -not (Test-Path -LiteralPath (Join-Path $bin 'EmojiPadStudio.exe'))) {
    throw 'The release filenames require a full tray and Studio rebuild once. Run Build.ps1 without -TrayOnly.'
}
Write-Host "Building with $(rustc --version)"
New-Item -ItemType Directory -Force $bin | Out-Null
$target = 'x86_64-pc-windows-msvc'
function Build-Component([string]$folder, [string]$exe) {
    Push-Location (Join-Path $root $folder)
    try {
        $lock = @()
        if ((Test-Path Cargo.lock) -and -not $RefreshLocks) { $lock = @('--locked') }
        if (-not $SkipTests) {
            & cargo test --target $target @lock
            if ($LASTEXITCODE -ne 0) { throw "$folder tests/build failed" }
        }
        if ((Test-Path Cargo.lock) -and (-not $RefreshLocks -or -not $SkipTests)) { $lock = @('--locked') }
        & cargo build --release --target $target @lock
        if ($LASTEXITCODE -ne 0) { throw "$folder release build failed" }
        Copy-Item -Force (Join-Path "target/$target/release" $exe) $bin
    } finally { Pop-Location }
}
Build-Component 'tray' 'EmojiPadTray.exe'
Copy-Item -Force (Join-Path $root 'assets/*.ico') $bin
if (-not $TrayOnly) {
    Build-Component 'studio' 'EmojiPadStudio.exe'
    foreach($old in @('EmojiPadRustTrayPreview.exe','EmojiPadRustStudio.exe')){
        $path=Join-Path $bin $old
        if(Test-Path -LiteralPath $path -PathType Leaf){Remove-Item -LiteralPath $path -Force}
    }
}
Get-ChildItem $bin -Filter *.exe | Select-Object Name, @{Name='SizeKiB';Expression={[math]::Round($_.Length/1KB,1)}} | Format-Table -AutoSize
Write-Host "Run: & '$(Join-Path $bin 'EmojiPadTray.exe')'"
