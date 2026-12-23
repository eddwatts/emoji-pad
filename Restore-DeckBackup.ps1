[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$BackupFolder)
$ErrorActionPreference='Stop'
if (Get-Process -Name EmojiPadRustTrayPreview,EmojiPadRustStudio,EmojiPadTray,EmojiPadStudio -ErrorAction SilentlyContinue) {
    throw 'Exit both trays and Studio first. Leave the Rust sensor service running.'
}
$parent = Join-Path $env:LOCALAPPDATA 'EmojiPadRustPreview'
$root = Join-Path $parent 'deck-v5'
$profile = Join-Path $parent 'actions-v3.json'
$backup = (Resolve-Path -LiteralPath $BackupFolder).Path
if ((Split-Path -Parent $backup) -ine $parent -or (Split-Path -Leaf $backup) -notmatch '^deck-v5-[0-9]+\.bak$') {
    throw 'Choose a Stage 5B backup folder inside EmojiPadRustPreview.'
}
$bundle = Get-Content -Raw -LiteralPath (Join-Path $backup 'bundle.json') | ConvertFrom-Json
$oldActions = Join-Path $backup 'previous-actions.json'
if ((Get-FileHash -Algorithm SHA256 -LiteralPath $oldActions).Hash -ine $bundle.actions_sha256) {
    throw 'Backup bundle and action profile do not match.'
}
$tag = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
$stage = Join-Path $parent "restore-$tag.tmp"
$discarded = Join-Path $parent "deck-v5-$tag.bak"
$actionTemp = Join-Path $parent "restore-actions-$tag.tmp"
Copy-Item -LiteralPath $backup -Destination $stage -Recurse
Remove-Item -LiteralPath (Join-Path $stage 'previous-actions.json')
# A restored backup needs fresh review; do not retain its old Studio receipt.
$receipt = Join-Path $stage 'studio-publication-v1.dpapi'
if (Test-Path -LiteralPath $receipt) { Remove-Item -LiteralPath $receipt }
Copy-Item -LiteralPath $oldActions -Destination $actionTemp
if (-not (Test-Path -LiteralPath (Join-Path $parent 'native-edited.guard'))) {
    [IO.File]::WriteAllText((Join-Path $parent 'native-edited.guard'),'Require verified deck sync after restore')
}
$approval = Join-Path $parent 'approval-v4.dpapi'
if (Test-Path -LiteralPath $approval) { Remove-Item -LiteralPath $approval }
try {
    if (Test-Path -LiteralPath $root) {
        Move-Item -LiteralPath $root -Destination $discarded
        if (Test-Path -LiteralPath $profile) {
            Copy-Item -LiteralPath $profile -Destination (Join-Path $discarded 'previous-actions.json') -Force
        }
    }
    Move-Item -LiteralPath $stage -Destination $root
    if (Test-Path -LiteralPath $profile) {
        [IO.File]::Replace($actionTemp,$profile,(Join-Path $parent "discarded-actions-$tag.bak"))
    } else { [IO.File]::Move($actionTemp,$profile) }
} catch {
    Write-Warning "Restore interrupted. Backups retained at $backup and $discarded. Do not approve host actions until restored."
    throw
}
Write-Host 'Restored matching bundle and profile. Start Rust tray, review/approve, then enable automatic sync. No old tray until matching hardware sync succeeds.'
