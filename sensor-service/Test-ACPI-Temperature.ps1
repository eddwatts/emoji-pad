# Driver-free comparison for tunjukin_suhu_cpu_windows. Lists ALL exposed zones.
# This is a diagnostic, not a validated CPU junction temperature.
[CmdletBinding()]
param([ValidateRange(1,120)][int]$Samples = 1,
      [ValidateRange(1,60)][int]$IntervalSeconds = 2)
for ($i = 1; $i -le $Samples; $i++) {
    Write-Output ("ACPI thermal zones | " + (Get-Date -Format o))
    try {
        $zones = @(Get-CimInstance -Namespace 'root/wmi' -ClassName 'MSAcpi_ThermalZoneTemperature' -ErrorAction Stop)
        if ($zones.Count -eq 0) { Write-Output 'No ACPI zones exposed.' }
        foreach ($z in $zones) {
            $raw = $z.CurrentTemperature
            if ($null -eq $raw -or $raw -eq 0 -or $raw -eq [uint32]::MaxValue) {
                Write-Output "$($z.InstanceName) : N/A (raw $raw)"
            } else {
                $c = [Math]::Round(([double]$raw / 10.0) - 273.15, 2)
                Write-Output "$($z.InstanceName) : $c C (raw $raw)"
            }
        }
    } catch {
        Write-Output "No usable ACPI readings: $($_.Exception.Message)"
    }
    if ($i -lt $Samples) { Start-Sleep -Seconds $IntervalSeconds }
}
