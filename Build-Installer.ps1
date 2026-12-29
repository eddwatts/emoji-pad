[CmdletBinding()]
param(
    [switch]$RefreshLocks,
    [switch]$ReusePayload,
    [string]$InnoCompiler,
    [string]$PawnIOInstaller,
    [string]$Python = 'python',
    [string]$PlatformIO,
    [string]$FactoryImages,
    [string]$ReleaseRepo,
    [string]$SensorServiceRoot
)
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
foreach ($script in @('Build-Installer.ps1','Build-FactoryImages.ps1','installer\Manage-Install.ps1','installer\Fetch-PawnIO-Installer.ps1','tools\Resolve-SensorService.ps1')) {
    $tokens=$null; $errors=$null
    [void][System.Management.Automation.Language.Parser]::ParseFile((Join-Path $root $script),[ref]$tokens,[ref]$errors)
    if ($errors.Count) { throw ("PowerShell syntax errors in ${script}: "+($errors -join '; ')) }
}
if (-not [Environment]::Is64BitProcess) { throw 'Use 64-bit PowerShell.' }
if (-not $InnoCompiler) {
    $cmd = Get-Command ISCC.exe -ErrorAction SilentlyContinue
    if ($cmd) { $InnoCompiler = $cmd.Source }
    else {
        # Prefer the current major version, either compiler architecture.
        foreach ($major in @(7,6)) {
            foreach ($base in @($env:ProgramFiles,${env:ProgramFiles(x86)})) {
                if (-not $base) { continue }
                $candidate = Join-Path $base "Inno Setup $major\ISCC.exe"
                if (Test-Path -LiteralPath $candidate -PathType Leaf) {
                    $InnoCompiler = $candidate
                    break
                }
            }
            if ($InnoCompiler) { break }
        }
    }
}
if (-not $InnoCompiler -or -not (Test-Path -LiteralPath $InnoCompiler -PathType Leaf)) {
    throw 'Install Inno Setup 6.3+ or 7 from https://jrsoftware.org/isinfo.php or pass -InnoCompiler with the full ISCC.exe path.'
}
if ($ReusePayload -and ($RefreshLocks -or $PawnIOInstaller -or $PlatformIO -or $FactoryImages -or $ReleaseRepo -or $SensorServiceRoot)) {
    throw '-ReusePayload repackages the existing validated 0.11.11 payload. Do not combine it with build or replacement inputs.'
}
Write-Host "Using Inno compiler: $InnoCompiler"
# Remove only this generated release filename so a failed rebuild cannot look successful.
$out=Join-Path $root 'installer\output\EmojiPad-Rust-Setup-0.11.11-win-x64.exe'
if(Test-Path -LiteralPath $out -PathType Leaf){Move-Item -LiteralPath $out -Destination "$out.previous" -Force}
$modules = @{ 'AMDFamily17.bin'='DAE74615761B78BDF064DFB3E136252DDCC6FC727D88F14738D0E5800D427A91'; 'IntelMSR.bin'='D6ED85D65AB17A22F813EF98207D6D537155EE2DED5976A21CB48413C9B92E5F' }
$stage=Join-Path $root 'installer\payload'
$versionFile=Join-Path $root 'sensor-service.version'
$serviceVersion=(Get-Content -LiteralPath $versionFile -Raw).Trim()
if($serviceVersion -cnotmatch '^\d+\.\d+\.\d+$'){throw 'Invalid pinned Sensor Service version.'}
$serviceStamp=Join-Path $stage 'sensor-service-build.json'
if (-not $ReusePayload) {
    & (Join-Path $root 'Build-FactoryImages.ps1') -Python $Python -PlatformIO $PlatformIO -FactoryImages $FactoryImages
    $oldReleaseRepo=$env:EMOJIPAD_RELEASE_REPO
    try {
        if($ReleaseRepo){
            if($ReleaseRepo -cnotmatch '^[a-zA-Z0-9][a-zA-Z0-9_.-]{0,99}/[a-zA-Z0-9][a-zA-Z0-9_.-]{0,99}$'){
                throw 'ReleaseRepo must be the trusted GitHub owner/repository, not a URL.'
            }
            $env:EMOJIPAD_RELEASE_REPO=$ReleaseRepo
        }
        & (Join-Path $root 'Build.ps1') -RefreshLocks:$RefreshLocks
    } finally { $env:EMOJIPAD_RELEASE_REPO=$oldReleaseRepo }
    $sharedRoot=& (Join-Path $root 'tools\Resolve-SensorService.ps1') -VersionFile $versionFile -LocalRoot $SensorServiceRoot
    $service=Join-Path $sharedRoot 'sensor-service'
    & (Join-Path $service 'Build.ps1')
    if($LASTEXITCODE -ne 0){throw 'Shared Sensor Service build failed.'}
    & (Join-Path $root 'Build-FirmwareUpdater.ps1') -Python $Python
    # Do not trust an existing module cache unless both exact hashes match.
    function Test-Modules {
        foreach ($m in $modules.Keys) {
            $p=Join-Path $service "modules\$m"
            if (-not (Test-Path -LiteralPath $p -PathType Leaf)) { return $false }
            if ((Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash -ne $modules[$m]) { return $false }
        }
        return $true
    }
    if (-not (Test-Modules)) { & (Join-Path $service 'Fetch-PawnIO-Modules.ps1') }
    if (-not (Test-Modules)) { throw 'Missing or invalid official PawnIO module(s).' }
    if (Test-Path -LiteralPath $stage) { Remove-Item -LiteralPath $stage -Recurse -Force }
    foreach ($folder in @('App','App\Updater','App\Firmware','SensorService','SensorService\modules','ThirdParty')) {
        New-Item -ItemType Directory -Path (Join-Path $stage $folder) -Force | Out-Null
    }
    foreach ($name in @('EmojiPadTray.exe','EmojiPadStudio.exe','EmojiPad.ico','EmojiPadAmber.ico','EmojiPadGray.ico')) {
        Copy-Item -LiteralPath (Join-Path $root "bin\$name") -Destination (Join-Path $stage 'App')
    }
    Copy-Item -LiteralPath (Join-Path $root 'bin\Updater\EmojiPadVerifiedFlash.exe') -Destination (Join-Path $stage 'App\Updater')
    foreach ($name in @('EmojiPad-JC4827W543C.epfactory','EmojiPad-JC4827W543R.epfactory','EmojiPad-JC4827W543C.epfw','EmojiPad-JC4827W543R.epfw')) {
        $package=Join-Path $root "bin\Firmware\$name"
        Copy-Item -LiteralPath $package -Destination (Join-Path $stage 'App\Firmware')
        $stagedPackage=Join-Path $stage "App\Firmware\$name"
        if ((Get-FileHash -LiteralPath $stagedPackage -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath $package -Algorithm SHA256).Hash) {
            throw "Factory image copy verification failed: $name"
        }
    }
    Copy-Item -LiteralPath (Join-Path $root 'bin\Firmware\version.txt') -Destination (Join-Path $stage 'App\Firmware')
    foreach ($name in @('EmojiPadSensorService.exe','service.conf')) {
        Copy-Item -LiteralPath (Join-Path $service $name) -Destination (Join-Path $stage 'SensorService')
    }
    foreach ($m in $modules.Keys) {
        Copy-Item -LiteralPath (Join-Path $service "modules\$m") -Destination (Join-Path $stage 'SensorService\modules')
    }
    & (Join-Path $root 'installer\Fetch-PawnIO-Installer.ps1') -Destination (Join-Path $stage 'ThirdParty\PawnIO_setup.exe') -LocalInstaller $PawnIOInstaller
    # Mark the pinned service and staged payload only after all copies succeed.
    $serviceBuild=@{
        version=$serviceVersion
        executable=(Get-FileHash -LiteralPath (Join-Path $stage 'SensorService\EmojiPadSensorService.exe') -Algorithm SHA256).Hash
        config=(Get-FileHash -LiteralPath (Join-Path $stage 'SensorService\service.conf') -Algorithm SHA256).Hash
    }
    $serviceBuild | ConvertTo-Json -Compress | Set-Content -LiteralPath $serviceStamp -Encoding ASCII
    # Mark this generation only after all inputs have been copied.
    Set-Content -LiteralPath (Join-Path $stage 'stats-units-v01111.txt') -Value '0.11.11' -Encoding ASCII
} else {
    $stamp=Join-Path $stage 'stats-units-v01111.txt'
    if(-not (Test-Path -LiteralPath $stamp -PathType Leaf) -or (Get-Content -LiteralPath $stamp -Raw).Trim() -ne '0.11.11'){
        throw 'Reuse requires a previously built 0.11.11 payload. Run full Build-Installer.ps1 once.'
    }
    Write-Host 'Reusing existing installer payload; no Rust, firmware or updater rebuild. Only use the trusted 0.11.11 payload.'
}
# Validate the same fixed inputs for both full builds and installer-only builds.
$required = @(
    'App\EmojiPadTray.exe','App\EmojiPadStudio.exe',
    'App\EmojiPad.ico','App\EmojiPadAmber.ico','App\EmojiPadGray.ico',
    'App\Updater\EmojiPadVerifiedFlash.exe',
    'App\Firmware\EmojiPad-JC4827W543C.epfactory','App\Firmware\EmojiPad-JC4827W543R.epfactory',
    'App\Firmware\EmojiPad-JC4827W543C.epfw','App\Firmware\EmojiPad-JC4827W543R.epfw','App\Firmware\version.txt',
    'SensorService\EmojiPadSensorService.exe','SensorService\service.conf',
    'SensorService\modules\AMDFamily17.bin','SensorService\modules\IntelMSR.bin',
    'ThirdParty\PawnIO_setup.exe'
)
foreach ($relative in $required) {
    $path=Join-Path $stage $relative
    if (-not (Test-Path -LiteralPath $path -PathType Leaf) -or (Get-Item -LiteralPath $path).Length -eq 0) {
        throw "Missing or empty installer input: $relative. Run a full Build-Installer.ps1 first."
    }
}
if(-not (Test-Path -LiteralPath $serviceStamp -PathType Leaf)){throw 'Missing shared Sensor Service build stamp. Run a full installer build.'}
$built=Get-Content -LiteralPath $serviceStamp -Raw | ConvertFrom-Json
if($built.version -ne $serviceVersion -or
   $built.executable -ne (Get-FileHash -LiteralPath (Join-Path $stage 'SensorService\EmojiPadSensorService.exe') -Algorithm SHA256).Hash -or
   $built.config -ne (Get-FileHash -LiteralPath (Join-Path $stage 'SensorService\service.conf') -Algorithm SHA256).Hash){
    throw 'Stale or changed shared Sensor Service payload. Run a full installer build.'
}
foreach ($m in $modules.Keys) {
    if ((Get-FileHash -LiteralPath (Join-Path $stage "SensorService\modules\$m") -Algorithm SHA256).Hash -ne $modules[$m]) {
        throw "Invalid staged PawnIO module: $m"
    }
}
if ((Get-FileHash -LiteralPath (Join-Path $stage 'ThirdParty\PawnIO_setup.exe') -Algorithm SHA256).Hash -ne '1F519A22E47187F70A1379A48CA604981C4FCF694F4E65B734AAA74A9FBA3032') {
    throw 'Invalid staged PawnIO installer SHA256.'
}
$firmwareVersion=(Get-Content -LiteralPath (Join-Path $stage 'App\Firmware\version.txt') -Raw).Trim()
$header=Get-Content -LiteralPath (Join-Path $root 'firmware-source\firmware\include\firmware_build.h') -Raw
if ($firmwareVersion -cnotmatch '^\d+\.\d+\.\d+$' -or $firmwareVersion.Length -gt 8 -or $header -notmatch ('(?m)^#define EMOJIPAD_BASE_VERSION "'+[regex]::Escape($firmwareVersion)+'"\s*$')) {
    throw 'Stale or invalid bundled firmware version; run full build.'
}
foreach ($name in @('EmojiPad-JC4827W543C.epfactory','EmojiPad-JC4827W543R.epfactory','EmojiPad-JC4827W543C.epfw','EmojiPad-JC4827W543R.epfw')) {
    $stagedPackage=Join-Path $stage "App\Firmware\$name"
    $digest=(Get-FileHash -LiteralPath $stagedPackage -Algorithm SHA256).Hash.ToLowerInvariant()
    $mode=if($name.EndsWith('.epfactory')){'factory-inspect'}else{'inspect'}
    $board=[IO.Path]::GetFileNameWithoutExtension($name).Substring(9)
    $inspection = & (Join-Path $stage 'App\Updater\EmojiPadVerifiedFlash.exe') $mode $stagedPackage --sha256 $digest
    if($LASTEXITCODE -ne 0 -or $inspection -notcontains 'EMOJIPAD_SUCCESS' -or $inspection -notcontains "VERSION=$firmwareVersion" -or $inspection -notcontains "BOARD=$board"){throw "Packaged updater cannot validate $name"}
}
& $InnoCompiler (Join-Path $root 'installer\EmojiPadRust.iss')
if ($LASTEXITCODE -ne 0) { throw "Inno Setup failed ($LASTEXITCODE)." }
$out=Join-Path $root 'installer\output\EmojiPad-Rust-Setup-0.11.11-win-x64.exe'
if (-not (Test-Path -LiteralPath $out -PathType Leaf)) { throw 'Installer output missing.' }
Get-Item -LiteralPath $out | Select-Object FullName,Length
Get-FileHash -LiteralPath $out -Algorithm SHA256
Write-Host 'Installer complete. Run from normal Explorer, not an elevated shell.'
