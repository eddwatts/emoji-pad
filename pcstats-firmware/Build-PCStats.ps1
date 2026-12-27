[CmdletBinding()]
param(
    [switch]$Flipped,
    [ValidateSet('N','R','C')]
    [string]$Board = 'N',
    [ValidatePattern('^COM[1-9][0-9]*$')]
    [string]$UploadPort,
    [string]$Pio
)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
$envName = switch ($Board) {
    'N' { 'pcstats' }
    'R' { 'pcstats_r' }
    'C' { 'pcstats_c' }
}
if ($Flipped) { $envName += '_flipped' }

if (-not $Pio) {
    $command = Get-Command pio, platformio -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($command) { $Pio = $command.Source }
    else {
        $core = if ($env:PLATFORMIO_CORE_DIR) { $env:PLATFORMIO_CORE_DIR } else { Join-Path $HOME '.platformio' }
        $Pio = Join-Path $core 'penv\Scripts\platformio.exe'
    }
}
if (-not (Test-Path -LiteralPath $Pio -PathType Leaf)) {
    throw 'PlatformIO not found. Install PlatformIO or provide -Pio with its full executable path.'
}
& $Pio run -d $root -e $envName
if ($LASTEXITCODE -ne 0) { throw 'PC Stats firmware build failed. Do not flash a previous binary.' }
$buildDir = Join-Path $root ".pio\build\$envName"
$bin = Join-Path $buildDir 'firmware.bin'
if (-not (Test-Path -LiteralPath $bin -PathType Leaf)) { throw 'Build output firmware.bin not found' }
$size = (Get-Item -LiteralPath $bin).Length
Write-Host "Built $envName : $size bytes at $bin"
if ($UploadPort) {
    Write-Host "Uploading the full firmware layout to $UploadPort. Confirm this is the board in ROM download mode." -ForegroundColor Yellow
    # The caller explicitly chose the port; no auto-probing or upload to another device.
    & $Pio run -d $root -e $envName -t upload --upload-port $UploadPort
    if ($LASTEXITCODE -ne 0) { throw 'Upload failed. Check the ROM COM port and retry explicitly.' }
    Write-Host 'Upload finished. Reset or unplug/reconnect the display if it stays in ROM mode.'
}
