[CmdletBinding(SupportsShouldProcess)]
param()
$ErrorActionPreference='Stop'
$principal=[Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not [Environment]::Is64BitProcess -or -not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw 'Run in 64-bit PowerShell as Administrator.'
}
$name='EmojiPadSensorService'
$root=Join-Path $env:ProgramFiles 'EmojiPadRustSensorService'
$allowed=@(('"'+(Join-Path $root 'EmojiPadRustSensorService.exe')+'" --service'),('"'+(Join-Path $root 'EmojiPadSensorService.exe')+'" --service'))
$meta=Join-Path $root 'rollback.json'
if (-not (Test-Path -LiteralPath $meta -PathType Leaf)) {throw 'No rollback metadata found.'}
$state=Get-Content -LiteralPath $meta -Raw | ConvertFrom-Json
if($state.Schema -ne 1 -or $state.RustPath -notin $allowed){throw 'Invalid rollback metadata.'}
if($state.Existed){throw 'Old migration rollback metadata is not supported by this public release.'}
$svc=Get-CimInstance -ClassName Win32_Service -Filter "Name='$name'"
if(-not $svc -or $svc.PathName -ne $state.RustPath) {throw 'The registered service no longer points to this service installation. Refusing to change it.'}
if(-not $PSCmdlet.ShouldProcess($name,'Remove standalone service registration')){return}
if($svc.State -ne 'Stopped'){
    Stop-Service -Name $name -ErrorAction Stop
    (Get-Service $name).WaitForStatus('Stopped',[TimeSpan]::FromSeconds(25))
}
& sc.exe delete $name | Out-Null
if($LASTEXITCODE -ne 0){throw 'Could not remove Rust service registration.'}
Write-Host 'Rust service registration removed.'
Write-Host "Service files remain at $root for diagnostics. Archive the folder before reinstalling."
