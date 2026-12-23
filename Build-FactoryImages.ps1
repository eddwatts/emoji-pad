[CmdletBinding()]
param([string]$Python='python', [string]$PlatformIO, [string]$FactoryImages)
$ErrorActionPreference='Stop'
$out=Join-Path $PSScriptRoot 'bin\Firmware'
$argsList=@('--output',$out)
if($PlatformIO){$argsList+=@('--pio',$PlatformIO)}
if($FactoryImages){$argsList+=@('--existing',(Resolve-Path -LiteralPath $FactoryImages).Path)}
& $Python (Join-Path $PSScriptRoot 'firmware-source\Build-FactoryImages.py') @argsList
if($LASTEXITCODE -ne 0){throw 'Factory/upgrade build or validation failed. No installer produced. Check PlatformIO environment.'}
