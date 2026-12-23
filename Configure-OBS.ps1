[CmdletBinding()]
param([ValidateRange(1,65535)][int]$Port=4455)
$ErrorActionPreference = 'Stop'
# Run as the same ordinary Windows user who runs the tray.
# Password never appears in shell history or on a command line.
Add-Type -AssemblyName System.Security
$secret = Read-Host 'OBS WebSocket password (as shown in OBS settings)' -AsSecureString
$ptr = [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secret)
$bytes = $null
try {
    $plain = [Runtime.InteropServices.Marshal]::PtrToStringBSTR($ptr)
    $bytes = [Text.Encoding]::UTF8.GetBytes($plain)
    $plain = $null
    if ($bytes.Length -eq 0) { throw 'Keep OBS WebSocket authentication enabled; supply its password.' }
    $cipher = [Security.Cryptography.ProtectedData]::Protect($bytes,$null,[Security.Cryptography.DataProtectionScope]::CurrentUser)
    $dest = Join-Path $env:LOCALAPPDATA 'EmojiPadRustPreview\obs-v4.json'
    [IO.Directory]::CreateDirectory((Split-Path -Parent $dest)) | Out-Null
    $json = @{Port=$Port;EncryptedPassword=[Convert]::ToBase64String($cipher)} | ConvertTo-Json
    $tmp = "$dest.$([Guid]::NewGuid().ToString('N')).tmp"
    try {
        [IO.File]::WriteAllText($tmp,$json,(New-Object Text.UTF8Encoding($false)))
        if (Test-Path -LiteralPath $dest) {
            # Backup remains encrypted with CurrentUser DPAPI.
            $backup = "$dest.$([Guid]::NewGuid().ToString('N')).bak"
            [IO.File]::Replace($tmp,$dest,$backup)
            Write-Host "Previous encrypted OBS settings backed up to: $backup"
        } else { [IO.File]::Move($tmp,$dest) }
    } finally { if (Test-Path -LiteralPath $tmp) { Remove-Item -LiteralPath $tmp } }
    Write-Host 'Saved encrypted Rust OBS settings. Restart tray to apply if already connected.'
} finally {
    [Runtime.InteropServices.Marshal]::ZeroFreeBSTR($ptr)
    if ($null -ne $bytes) { [Array]::Clear($bytes,0,$bytes.Length) }
    $secret.Dispose()
}
