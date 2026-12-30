# EmojiPad app-only maintenance. The separately installed PC Stats Sensor
# Service is owned solely by the canonical standalone installer.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][ValidateSet('Preflight','CloseApps','SharedServiceStatus','UninstallPreflight','Uninstall')][string]$Mode,
    [string]$TargetVersion='0.3.10'
)
$ErrorActionPreference='Stop'
try {
$principal=[Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if(-not [Environment]::Is64BitProcess -or -not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){throw '64-bit administrator required.'}
$root=Join-Path $env:ProgramFiles 'EmojiPad Rust'
function Check-Apps {
    if(Get-Process -Name EmojiPadRustTrayPreview,EmojiPadRustStudio,EmojiPadTray,EmojiPadStudio,EmojiPadVerifiedFlash -ErrorAction SilentlyContinue){throw 'Save work and close both EmojiPad trays, Studio, and any firmware helper before continuing.'}
}
function Numeric-Version([string]$v){
    if($v -notmatch '^([0-9]+)\.([0-9]+)\.([0-9]+)(?:\.0)?$'){throw "Unrecognised shared service version: $v"}
    [version]("$($Matches[1]).$($Matches[2]).$($Matches[3]).0")
}
function Request-AppClose {
    # Only send close requests to installed, same-session user apps; never
    # kill processes, close a firmware helper or touch a service.
    if(Get-Process -Name EmojiPadVerifiedFlash -ErrorAction SilentlyContinue){throw 'Firmware maintenance is running; finish it before updating.'}
    $session=[Diagnostics.Process]::GetCurrentProcess().SessionId
    foreach($app in @(Get-Process -Name EmojiPadRustStudio,EmojiPadStudio -ErrorAction SilentlyContinue)){
        $path=Join-Path $root ($app.ProcessName+'.exe')
        if($app.SessionId -eq $session -and $app.Path -eq $path) {
            [void]$app.CloseMainWindow()
            if(-not $app.WaitForExit(15000)){throw 'Studio still open. Save or publish any edits, close Studio, then retry Setup.'}
        }
    }
    if(Get-Process -Name EmojiPadRustStudio,EmojiPadStudio,EmojiPadVerifiedFlash -ErrorAction SilentlyContinue){
        throw 'Close Studio and any old tray manually after finishing maintenance.'
    }
    $apps=@(Get-Process -Name EmojiPadRustTrayPreview,EmojiPadTray -ErrorAction SilentlyContinue)
    if($apps.Count -eq 0){return}
    Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class EmojiPadClose {
 [DllImport("user32.dll", EntryPoint="FindWindowW", CharSet=CharSet.Unicode, ExactSpelling=true)] public static extern IntPtr FindWindow(string cls, string title);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
 [DllImport("user32.dll", EntryPoint="PostMessageW", ExactSpelling=true)] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr w, IntPtr l);
}
'@
    foreach($app in $apps){
        $path=Join-Path $root ($app.ProcessName+'.exe')
        if($app.SessionId -ne $session -or $app.Path -ne $path){continue}
        $hwnd=[EmojiPadClose]::FindWindow('EmojiPadRustPreviewTray_v05',$null)
        [uint32]$ownerPid=0
        if($hwnd -eq [IntPtr]::Zero){continue}
        [void][EmojiPadClose]::GetWindowThreadProcessId($hwnd,[ref]$ownerPid)
        if($ownerPid -ne $app.Id){continue}
        # New trays understand this message. Old/busy trays ignore it.
        [void][EmojiPadClose]::PostMessage($hwnd,0x8058,[IntPtr]::Zero,[IntPtr]::Zero)
        [void]$app.WaitForExit(12000)
    }
}

if($Mode -eq 'CloseApps'){Request-AppClose;Check-Apps;exit 0}
Check-Apps
if($Mode -eq 'SharedServiceStatus'){
    $current=Get-CimInstance Win32_Service -Filter "Name='PCStatsSensorService'"
    $legacy=Get-CimInstance Win32_Service -Filter "Name='EmojiPadSensorService'"
    if($current -and $legacy){throw 'Both service registrations exist. Finish the shared service migration/cleanup before installing EmojiPad.'}
    if($current){
        $base=Join-Path $env:ProgramFiles 'PC Stats Sensor Service\ServiceSlots'
        $allowed=@(foreach($slot in @('A','B')){'"'+(Join-Path $base "$slot\PCStatsSensorService.exe")+'" --service'})
        if($current.PathName -notin $allowed -or $current.StartName -notin @('LocalSystem','NT AUTHORITY\SYSTEM')){throw 'Unrecognised shared service registration. No changes made.'}
        if($current.PathName -notmatch '^"([^"]+)" --service$'){throw 'Invalid shared service path.'}
        $p=$Matches[1]; $ancestor=$p
        while($ancestor -and $ancestor -ne $env:ProgramFiles){
            if((Get-Item -LiteralPath $ancestor -Force).Attributes -band [IO.FileAttributes]::ReparsePoint){throw 'Unsafe shared service path.'}
            $ancestor=Split-Path -Parent $ancestor
        }
        $installed=Numeric-Version ((Get-Item -LiteralPath $p).VersionInfo.FileVersion)
        $target=Numeric-Version $TargetVersion
        if($installed -ge $target -and $current.State -eq 'Running' -and $current.ProcessId){
            if($installed -eq $target){
                # Missing DelayedAutoStart is normal. Ask the canonical
                # installer to repair startup policy in place if needed.
                $reg=Get-ItemProperty -LiteralPath 'HKLM:\SYSTEM\CurrentControlSet\Services\PCStatsSensorService' -ErrorAction Stop
                $delayed=$reg.PSObject.Properties['DelayedAutoStart']
                if($current.StartMode -ne 'Auto' -or ($null -ne $delayed -and $delayed.Value -ne 0)){
                    Write-Output 'Shared service startup policy needs correction by its installer.'
                    exit 0
                }
            }
            Write-Output "Shared service $installed already running; keep it."
            exit 10
        }
        if($installed -gt $target){throw 'A newer shared service is installed but not running. Start/repair it separately; downgrade refused.'}
    }
    exit 0
}
# Uninstalling EmojiPad only removes the applications. It must never stop,
# delete or reconfigure the independently installed shared telemetry service.
Write-Output 'EmojiPad app maintenance check passed.'
exit 0
}catch{
    $message=[string]$_
    Write-Output ("EMOJIPAD_ERROR: $message")
    Write-Error -ErrorAction Continue $message
    exit 1
}
