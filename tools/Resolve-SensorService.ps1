[CmdletBinding()]
param(
    [Parameter(Mandatory=$true)][string]$VersionFile,
    [string]$LocalRoot
)
$ErrorActionPreference='Stop'
$version=(Get-Content -LiteralPath $VersionFile -Raw).Trim()
if($version -cnotmatch '^\d+\.\d+\.\d+$'){throw 'Invalid pinned Sensor Service version.'}
$tag="sensor-v$version"
if(-not (Get-Command git -ErrorAction SilentlyContinue)){throw 'Git is required to resolve the shared Sensor Service.'}
if($LocalRoot){
    $root=(Resolve-Path -LiteralPath $LocalRoot).Path
    Write-Host "Using explicit local Sensor Service checkout: $root"
}else{
    # A fresh isolated checkout makes release builds reproducible. Never modify
    # the user's canonical developer checkout, and never silently use main.
    $root=Join-Path ([IO.Path]::GetTempPath()) ('PC-Stats-SensorService-'+[guid]::NewGuid().ToString('N'))
    git clone --depth 1 --single-branch --branch $tag https://github.com/eddwatts/PC-Stats-SensorService.git $root | Out-Host
    if($LASTEXITCODE -ne 0){throw "Could not fetch $tag. Publish the pinned tag first or specify -SensorServiceRoot."}
}
$head=git -C $root rev-parse HEAD
if($LASTEXITCODE -ne 0){throw 'Not a Git checkout.'}
$tagCommit=git -C $root rev-parse "refs/tags/$tag^{commit}"
if($LASTEXITCODE -ne 0 -or "$head".Trim() -ne "$tagCommit".Trim()){throw "Sensor Service checkout must be at exact tag $tag."}
$dirty=git -C $root status --porcelain --untracked-files=normal
if($LASTEXITCODE -ne 0 -or $dirty){throw 'Sensor Service checkout has uncommitted changes. Commit/test/tag it first, or omit the local override.'}
$service=Join-Path $root 'sensor-service'
$manifest=Get-Content -LiteralPath (Join-Path $service 'Cargo.toml') -Raw
$match=[regex]::Match($manifest,'(?m)^version\s*=\s*"([0-9]+\.[0-9]+\.[0-9]+)"\s*$')
if(-not $match.Success -or $match.Groups[1].Value -ne $version){throw 'Pinned tag does not match Cargo.toml version.'}
foreach($name in @('Build.ps1','Cargo.lock','service.conf','modules\AMDFamily17.bin','modules\IntelMSR.bin')){
    if(-not (Test-Path -LiteralPath (Join-Path $service $name) -PathType Leaf)){throw "Incomplete shared source: $name"}
}
Write-Host "Resolved $tag at $head"
# Only output the checkout path. Build consumers keep their existing staging.
$root
