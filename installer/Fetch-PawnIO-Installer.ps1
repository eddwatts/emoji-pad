# Fetch the vendor's unchanged official installer; never execute it at build time.
[CmdletBinding()]
param([Parameter(Mandatory=$true)][string]$Destination, [string]$LocalInstaller)
$ErrorActionPreference = 'Stop'
$expected = '1F519A22E47187F70A1379A48CA604981C4FCF694F4E65B734AAA74A9FBA3032'
$url = 'https://github.com/namazso/PawnIO.Setup/releases/download/2.2.0/PawnIO_setup.exe'
# Hash independently published with the 2.2.0 Chocolatey package verification.
if ($LocalInstaller) {
    Copy-Item -LiteralPath $LocalInstaller -Destination $Destination -Force
} else {
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $Destination
}
if ((Get-FileHash -LiteralPath $Destination -Algorithm SHA256).Hash -ne $expected) {
    Remove-Item -LiteralPath $Destination -Force
    throw 'PawnIO 2.2.0 SHA256 mismatch. Do not bypass this check.'
}
Write-Host 'Official PawnIO 2.2.0 installer verified against the pinned SHA256.'
