# Optional: download ONLY the two official signed modules. Does not install a driver.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$tag = '0.2.11'
$expected = @{
    'AMDFamily17.bin' = 'DAE74615761B78BDF064DFB3E136252DDCC6FC727D88F14738D0E5800D427A91'
    'IntelMSR.bin' = 'D6ED85D65AB17A22F813EF98207D6D537155EE2DED5976A21CB48413C9B92E5F'
}
$dir = Join-Path ([System.IO.Path]::GetTempPath()) ('EmojiProbe-' + [Guid]::NewGuid())
New-Item -ItemType Directory -Path $dir | Out-Null
try {
    $api = "https://api.github.com/repos/namazso/PawnIO.Modules/releases/tags/$tag"
    $release = Invoke-RestMethod -Uri $api -Headers @{'User-Agent'='EmojiPad-TelemetryProbe';'Accept'='application/vnd.github+json'}
    $assets = @($release.assets | Where-Object {$_.name -eq 'release_0_2_11.zip'})
    if ($assets.Count -ne 1) { throw "Expected official module archive not found; see https://github.com/namazso/PawnIO.Modules/releases" }
    $url = [string]$assets[0].browser_download_url
    if (-not $url.StartsWith('https://github.com/namazso/PawnIO.Modules/releases/download/0.2.11/')) { throw 'Unexpected module download URL' }
    $zip = Join-Path $dir 'modules.zip'
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip
    $expanded = Join-Path $dir 'extracted'
    Expand-Archive -LiteralPath $zip -DestinationPath $expanded
    $verified = @{}
    foreach ($name in $expected.Keys) {
        $files = @(Get-ChildItem -LiteralPath $expanded -File -Recurse | Where-Object {$_.Name -eq $name})
        if ($files.Count -ne 1) { throw "Expected exactly one $name in the archive" }
        $actual = (Get-FileHash -LiteralPath $files[0].FullName -Algorithm SHA256).Hash
        if ($actual -ne $expected[$name]) { throw "$name did not match the pinned hash. Nothing copied. Do not bypass this check." }
        $verified[$name] = $files[0].FullName
    }
    $destination = Join-Path $PSScriptRoot 'modules'
    New-Item -ItemType Directory -Path $destination -Force | Out-Null
    foreach ($name in $verified.Keys) {
        Copy-Item -LiteralPath $verified[$name] -Destination (Join-Path $destination $name) -Force
        Write-Host "Verified $name"
    }
    Write-Host 'Module files ready. Install the official signed PawnIO distribution separately only if necessary.'
} finally { Remove-Item -LiteralPath $dir -Recurse -Force -ErrorAction SilentlyContinue }
