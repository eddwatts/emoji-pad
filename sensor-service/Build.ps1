[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
Push-Location $PSScriptRoot
try {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        throw 'Cargo not on PATH. Install Rust via rustup with x86_64-pc-windows-msvc and Visual Studio C++ Build Tools.'
    }
    cargo test --locked --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { throw 'Rust tests failed' }
    cargo build --release --locked --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { throw 'Rust build failed' }
    Copy-Item -LiteralPath '.\target\x86_64-pc-windows-msvc\release\EmojiPadSensorService.exe' -Destination '.\EmojiPadSensorService.exe' -Force
    if(Test-Path -LiteralPath '.\EmojiPadRustSensorService.exe' -PathType Leaf){Remove-Item -LiteralPath '.\EmojiPadRustSensorService.exe' -Force}
    Write-Host 'Build complete: .\EmojiPadSensorService.exe'
} finally { Pop-Location }
