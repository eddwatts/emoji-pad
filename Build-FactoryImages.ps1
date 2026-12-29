[CmdletBinding()]
param([string]$Python='python', [string]$PlatformIO, [string]$FactoryImages, [string]$WebRepo, [switch]$WebFlash, [switch]$Publish)
$ErrorActionPreference='Stop'
$out=Join-Path $PSScriptRoot 'bin\Firmware'
if($Publish -and -not $WebFlash){throw '-Publish requires -WebFlash.'}
if($WebFlash){
    if($FactoryImages){throw '-WebFlash requires fresh builds; do not combine with -FactoryImages.'}
    if(-not $WebRepo){$WebRepo=Join-Path (Split-Path $PSScriptRoot -Parent) 'ESP32-Web-Flasher-Live'}
    $publisher=Join-Path $WebRepo 'tools\build_web_firmware.py'
    if(-not (Test-Path -LiteralPath $publisher -PathType Leaf)){throw 'Update ESP32-Web-Flasher first or specify -WebRepo.'}
    if($Python -eq 'python' -and -not (Get-Command python -ErrorAction SilentlyContinue) -and (Get-Command py -ErrorAction SilentlyContinue)){$Python='py'}
    $arguments=@('-B',$publisher,'--projects','emoji','--emoji',$PSScriptRoot,'--flasher',$WebRepo,'--webflash','--emoji-factory-output',$out)
    if($PlatformIO){$arguments+=@('--pio',$PlatformIO)}
    if($Publish){$arguments+='--publish'}
    & $Python @arguments
    if($LASTEXITCODE -ne 0){throw 'Web flasher release stopped. Do not publish incomplete binaries.'}
    return
}
$argsList=@('--output',$out)
if($PlatformIO){$argsList+=@('--pio',$PlatformIO)}
if($FactoryImages){$argsList+=@('--existing',(Resolve-Path -LiteralPath $FactoryImages).Path)}
& $Python (Join-Path $PSScriptRoot 'firmware-source\Build-FactoryImages.py') @argsList
if($LASTEXITCODE -ne 0){throw 'Factory/upgrade build or validation failed. No installer produced. Check PlatformIO environment.'}
