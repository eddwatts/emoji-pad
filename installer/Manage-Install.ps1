# LocalSystem Rust service installation, upgrade and rollback. Run ONLY from elevated, trusted Setup.
[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][ValidateSet('Preflight','CloseApps','Install','UninstallPreflight','Uninstall')][string]$Mode,
    [ValidateSet('auto','native')][string]$CpuMode='auto'
)
$ErrorActionPreference='Stop'
try {
    # Print architecture before the guard, even if Setup launched the wrong host.
    Write-Output ('EmojiPad helper: Mode={0}; Process64Bit={1}; OS64Bit={2}; PSVersion={3}; PSHome={4}' -f $Mode,[Environment]::Is64BitProcess,[Environment]::Is64BitOperatingSystem,$PSVersionTable.PSVersion,$PSHOME)
$principal=[Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
if(-not [Environment]::Is64BitProcess -or -not $principal.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)){
    throw '64-bit administrator required.'
}
$name='EmojiPadSensorService'
$root=Join-Path $env:ProgramFiles 'EmojiPad Rust'
$slots=Join-Path $root 'ServiceSlots'
$legacyRust=Join-Path $env:ProgramFiles 'EmojiPadRustSensorService'
$exeName='EmojiPadSensorService.exe'
$legacyExeName='EmojiPadRustSensorService.exe'
$a=Join-Path $slots 'A'
$b=Join-Path $slots 'B'
function CommandLine([string]$dir,[string]$exe=$exeName){ '"'+(Join-Path $dir $exe)+'" --service' }
$slotA=@((CommandLine $a),(CommandLine $a $legacyExeName))
$slotB=@((CommandLine $b),(CommandLine $b $legacyExeName))
$owned=$slotA+$slotB
$standalone=@((CommandLine $legacyRust),(CommandLine $legacyRust $legacyExeName))
$known=$owned+$standalone
function Service { Get-CimInstance -ClassName Win32_Service -Filter "Name='$name'" }
function Ordinary([string]$path) {
    # Refuse links/junctions and any non-directory ancestor from Program Files down.
    if (Test-Path -LiteralPath $path) {
        $item=Get-Item -LiteralPath $path -Force
        if ($item.Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Refusing reparse point: $path" }
    }
}
function Check-Tree([string]$dir) {
    Ordinary $dir
    if (Test-Path -LiteralPath $dir) {
        foreach($item in (Get-ChildItem -LiteralPath $dir -Force)){
            Ordinary $item.FullName
            if ($item.PSIsContainer) { Check-Tree $item.FullName }
        }
    }
}
function Check-Processes($old) {
    $running=@(Get-Process -Name EmojiPadRustTrayPreview,EmojiPadRustStudio,EmojiPadTray,EmojiPadStudio,EmojiPadVerifiedFlash -ErrorAction SilentlyContinue)
    if ($running.Count) { throw 'Save work and close both EmojiPad trays, Studio, and any firmware helper before continuing.' }
    $console=@(Get-Process -Name EmojiPadRustSensorService,EmojiPadSensorService -ErrorAction SilentlyContinue | Where-Object { -not $old -or $_.Id -ne $old.ProcessId })
    if ($console.Count) {throw 'Close the standalone sensor console before continuing.'}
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
function Check-Existing($old) {
    if ($old) {
        if ($old.PathName -notin $known) {throw "Unrecognised $name path. No service changes made: $($old.PathName)"}
        if ($old.StartName -notin @('LocalSystem','NT AUTHORITY\SYSTEM')) {throw 'Custom service account: migrate manually.'}
        if ($old.State -notin @('Running','Stopped')) {throw 'Service busy. Retry when Running or Stopped.'}
    }
}
function Stop-Current {
    $svc=Get-Service -Name $name -ErrorAction SilentlyContinue
    if ($svc -and $svc.Status -ne 'Stopped') {
        Stop-Service -Name $name -ErrorAction Stop
        $svc.WaitForStatus('Stopped',[TimeSpan]::FromSeconds(30))
    }
}
function Start-Current {
    Start-Service -Name $name -ErrorAction Stop
    (Get-Service -Name $name).WaitForStatus('Running',[TimeSpan]::FromSeconds(25))
    Start-Sleep -Seconds 2
    if ((Get-Service -Name $name).Status -ne 'Running') {throw 'Service exited after startup.'}
}
function Change-ServicePath([string]$path,[string]$startMode) {
    $args=@{PathName=$path}
    if($startMode){$args.StartMode=$startMode}
    $r=Invoke-CimMethod -InputObject (Service) -MethodName Change -Arguments $args
    if($r.ReturnValue -ne 0){throw "Win32_Service.Change failed: $($r.ReturnValue)"}
}
function Remove-OwnedRegistration {
    $s=Service
    if ($s -and $s.PathName -in $owned) {
        Stop-Current
        $r=Invoke-CimMethod -InputObject (Service) -MethodName Delete
        if($r.ReturnValue -ne 0){throw "Service deletion failed: $($r.ReturnValue)"}
    }
}
function Get-CpuConfig([string]$from) {
    Ordinary $from
    if ((Get-Item -LiteralPath $from).Length -gt 16384) {throw 'Service configuration too large.'}
    $raw=[IO.File]::ReadAllText($from)
    # Preserve all other config lines, remove existing active cpu_mode assignments.
    $lines=@($raw -split '\r?\n' | Where-Object { $_ -notmatch '^\s*cpu_mode\s*=' })
    $text=($lines -join "`r`n").TrimEnd()+"`r`ncpu_mode=$CpuMode`r`n"
    return $text
}
function Write-CpuConfig([string]$from,[string]$to) {
    Ordinary $to
    [IO.File]::WriteAllText($to,(Get-CpuConfig $from),[Text.UTF8Encoding]::new($false))
}
function Same-File([string]$one,[string]$two){
    Ordinary $one; Ordinary $two
    if(-not (Test-Path -LiteralPath $one -PathType Leaf) -or -not (Test-Path -LiteralPath $two -PathType Leaf)){return $false}
    return (Get-FileHash -LiteralPath $one -Algorithm SHA256).Hash -eq (Get-FileHash -LiteralPath $two -Algorithm SHA256).Hash
}
    Check-Tree $root; Ordinary $slots
    Check-Tree $a; Check-Tree $b
    Ordinary $legacyRust
    $old=Service
    if($Mode -eq 'CloseApps'){
        Check-Existing $old
        Request-AppClose
        Check-Processes $old
        exit 0
    }
    Check-Processes $old
    if($Mode -in @('UninstallPreflight','Uninstall')){
        if($old -and $old.PathName -notin $owned -and $old.PathName.IndexOf($slots,[StringComparison]::OrdinalIgnoreCase) -ge 0){throw 'Unexpected service command line refers to a managed slot; refusing removal.'}
        if($Mode -eq 'UninstallPreflight'){Write-Output 'Uninstall preflight passed.';exit 0}
        # Never interfere with a standalone/legacy replacement or a custom service.
        Remove-OwnedRegistration
        foreach($slot in @($a,$b)){
            foreach($file in @($exeName,$legacyExeName,'modules\AMDFamily17.bin','modules\IntelMSR.bin')){
                $path=Join-Path $slot $file
                if(Test-Path -LiteralPath $path -PathType Leaf){Remove-Item -LiteralPath $path -Force}
            }
        }
        # Configuration and logs are deliberately kept; no user data or shared driver deletion.
        exit 0
    }
    Check-Existing $old
    if($Mode -eq 'Preflight'){Write-Output 'Installation preflight passed.';exit 0}
    $payload=Join-Path $root 'setup\SensorService'
    Check-Tree $payload
    $dest=if($old -and $old.PathName -in $slotA){$b}else{$a}
    $new=CommandLine $dest
    $sourceConfig=Join-Path $payload 'service.conf'
    if($old -and $old.PathName -in ($owned+$standalone)){
        $prior=if($old.PathName -in $slotA){$a}elseif($old.PathName -in $slotB){$b}else{$legacyRust}
        $candidate=Join-Path $prior 'service.conf'
        if(Test-Path -LiteralPath $candidate -PathType Leaf){$sourceConfig=$candidate}
    } elseif(-not $old) {
        $candidate=Join-Path $dest 'service.conf'
        if(Test-Path -LiteralPath $candidate -PathType Leaf){$sourceConfig=$candidate}
    }
    $hashes=@{ 'AMDFamily17.bin'='DAE74615761B78BDF064DFB3E136252DDCC6FC727D88F14738D0E5800D427A91'; 'IntelMSR.bin'='D6ED85D65AB17A22F813EF98207D6D537155EE2DED5976A21CB48413C9B92E5F' }
    foreach($m in $hashes.Keys){
        $from=Join-Path $payload "modules\$m"
        if((Get-FileHash -LiteralPath $from -Algorithm SHA256).Hash -ne $hashes[$m]){throw "Bad module: $m"}
    }
    if($old -and $old.PathName -in @((CommandLine $a),(CommandLine $b)) -and $old.State -eq 'Running' -and $old.StartMode -eq 'Auto'){
        $active=if($old.PathName -in $slotA){$a}else{$b}
        $identical=Same-File (Join-Path $payload $exeName) (Join-Path $active $exeName)
        foreach($m in $hashes.Keys){
            $identical=$identical -and (Same-File (Join-Path $payload "modules\$m") (Join-Path $active "modules\$m"))
        }
        $config=Join-Path $active 'service.conf'
        if(Test-Path -LiteralPath $config -PathType Leaf){
            $identical=$identical -and ([IO.File]::ReadAllText($config) -ceq (Get-CpuConfig $sourceConfig))
        }else{$identical=$false}
        if($identical){
            Write-Output 'Sensor service is already current and running. No restart or slot switch needed.'
            exit 0
        }
    }
    New-Item -ItemType Directory -Path (Join-Path $dest 'modules') -Force | Out-Null
    Check-Tree $dest
    # The active service's executable/configuration is NEVER overwritten.
    Copy-Item -LiteralPath (Join-Path $payload $exeName) -Destination (Join-Path $dest $exeName) -Force
    Write-CpuConfig $sourceConfig (Join-Path $dest 'service.conf')
    foreach($m in $hashes.Keys){
        $from=Join-Path $payload "modules\$m"
        if((Get-FileHash -LiteralPath $from -Algorithm SHA256).Hash -ne $hashes[$m]){throw "Bad module: $m"}
        Copy-Item -LiteralPath $from -Destination (Join-Path $dest "modules\$m") -Force
    }
    if(-not (Same-File (Join-Path $payload $exeName) (Join-Path $dest $exeName))){throw 'Staged sensor executable differs from payload.'}
    foreach($m in $hashes.Keys){
        if((Get-FileHash -LiteralPath (Join-Path $dest "modules\$m") -Algorithm SHA256).Hash -ne $hashes[$m]){throw "Staged module verification failed: $m"}
    }
    $current=Service
    if ([bool]$current -ne [bool]$old -or ($old -and ($current.PathName -ne $old.PathName -or $current.StartName -ne $old.StartName -or $current.StartMode -ne $old.StartMode -or $current.State -ne $old.State -or $current.ProcessId -ne $old.ProcessId))) {
        throw 'Service registration or state changed during staging; retry installation.'
    }
    Check-Processes $current
    # Only now stop the existing service; preserve SCM identity, account and recovery actions.
    $changed=$false
    $wasRunning=[bool]($old -and $old.State -eq 'Running')
    $reg="HKLM:\SYSTEM\CurrentControlSet\Services\$name"
    $wasDelayed=$null
    if($old){$wasDelayed=Get-ItemPropertyValue -LiteralPath $reg -Name DelayedAutoStart -ErrorAction SilentlyContinue}
    $oldMode=if($old -and $old.StartMode -eq 'Auto'){'Automatic'}elseif($old){[string]$old.StartMode}else{''}
    $receipt=[ordered]@{PreviousPath=if($old){[string]$old.PathName}else{''};PreviousStartMode=$oldMode;PreviousDelayedStart=$wasDelayed;WasRunning=$wasRunning;NewPath=$new}
    $receipt | ConvertTo-Json | Set-Content -LiteralPath (Join-Path $root 'setup\service-switch.json') -Encoding UTF8
    try {
        if($old){
            Stop-Current
            Change-ServicePath $new $(if($oldMode -eq 'Automatic'){''}else{'Automatic'})
            $changed=$true
        }else{
            New-Service -Name $name -BinaryPathName $new -DisplayName 'EmojiPad Sensor Service' -Description 'Read-only native hardware telemetry' -StartupType Automatic | Out-Null
            $changed=$true
        }
        if((Service).PathName -ne $new){throw 'Service path verification failed.'}
        Start-Current
    }catch{
        $failure=$_
        try{
            if($changed){
                Stop-Current
                if($old){
                    Change-ServicePath ([string]$old.PathName) $oldMode
                    if($null -ne $wasDelayed){Set-ItemProperty -LiteralPath $reg -Name DelayedAutoStart -Type DWord -Value $wasDelayed}
                    else{Remove-ItemProperty -LiteralPath $reg -Name DelayedAutoStart -ErrorAction SilentlyContinue}
                }else{Remove-OwnedRegistration}
            }
            if($wasRunning){Start-Current}
        }catch{Write-Warning "Service rollback failed. Previous registration was: $($old.PathName). $_"}
        throw $failure
    }
    Write-Host "EmojiPad sensor service running: $new"
    exit 0
}catch{
    $message=[string]$_
    # The installer captures the real error, including failures before preflight.
    # No persistent stale error file and no additional writes during preflight.
    Write-Output ("EMOJIPAD_ERROR: $message")
    Write-Error -ErrorAction Continue $message
    exit 1
}
