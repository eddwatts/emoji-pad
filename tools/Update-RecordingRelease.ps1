[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
# Retain the user's current shared-service and WebFlash integration. Only
# update release metadata in existing tracked files, not the build logic.
$paths = @(
    (Join-Path $root 'Build-Installer.ps1'),
    (Join-Path $root 'installer\EmojiPadRust.iss')
)
$changes = @()
foreach ($path in $paths) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "Missing $path" }
    $old = [IO.File]::ReadAllText($path)
    if ($old -notmatch '0\.11\.11|0\.11\.12') { throw "Unexpected version in $path; inspect it manually." }
    $new = $old.Replace('0.11.11','0.11.12').Replace('stats-units-v01111.txt','stats-history-v01112.txt')
    if ($path.EndsWith('Build-Installer.ps1') -and (-not $new.Contains('stats-history-v01112.txt'))) {
        throw 'Unexpected installer payload stamp. Update it manually; never reuse the old payload.'
    }
    $changes += [pscustomobject]@{ Path=$path; Before=$old; After=$new }
}
foreach ($change in $changes) {
    if ($change.Before -ne $change.After) {
        # Write UTF-8 with BOM for Windows PowerShell 5.1.
        [IO.File]::WriteAllText($change.Path,$change.After,[Text.UTF8Encoding]::new($true))
        Write-Host "Updated release metadata: $($change.Path)"
    }
}
Write-Host 'Build full installer with -RefreshLocks. Do not use -ReusePayload for this version.'
