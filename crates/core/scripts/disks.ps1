$ErrorActionPreference = 'SilentlyContinue'
$names = @{ 5 = 'Перепризначені сектори'; 197 = 'Нестабільні сектори'; 198 = 'Непоправні сектори' }
$norm = { param($s) (([string]$s) -replace '[^A-Za-z0-9]', '').ToLower() }
$wmi = @(Get-CimInstance Win32_DiskDrive)
$fail = @(Get-CimInstance -Namespace root\wmi -ClassName MSStorageDriver_FailurePredictStatus)
$data = @(Get-CimInstance -Namespace root\wmi -ClassName MSStorageDriver_FailurePredictData)
$out = @(foreach ($p in @(Get-PhysicalDisk -ErrorAction Stop | Sort-Object { [int]$_.DeviceId })) {
    $w = $wmi | Where-Object { [string]$_.Index -eq [string]$p.DeviceId } | Select-Object -First 1
    $rc = $null; try { $rc = $p | Get-StorageReliabilityCounter -ErrorAction Stop } catch { }
    $at = @{}; $predict = $false
    if ($w -and $w.PNPDeviceID) {
        $np = & $norm $w.PNPDeviceID
        foreach ($x in $fail) { if ((& $norm ($x.InstanceName -replace '_0$', '')) -eq $np) { $predict = [bool]$x.PredictFailure } }
        foreach ($x in $data) {
            if ((& $norm ($x.InstanceName -replace '_0$', '')) -ne $np) { continue }
            $b = $x.VendorSpecific
            for ($i = 2; $b -and $i + 11 -lt $b.Count -and $i -lt 362; $i += 12) {
                $id = [int]$b[$i]; if (-not $id) { continue }
                [long]$raw = 0; for ($j = 0; $j -lt 6; $j++) { $raw = $raw -bor ([long]$b[$i + 5 + $j] -shl (8 * $j)) }
                $at[$id] = @{ id = $id; cur = [int]$b[$i + 3]; worst = [int]$b[$i + 4]; raw = $raw }
            }
        }
    }
    $low = [long]4294967295
    $temp = if ($rc -and $rc.Temperature -gt 0) { [int]$rc.Temperature } elseif ($at[194]) { [int]($at[194].raw -band 255) } elseif ($at[190]) { [int]($at[190].raw -band 255) } else { 0 }
    $hours = if ($rc -and $rc.PowerOnHours -gt 0) { [long]$rc.PowerOnHours } elseif ($at[9]) { $at[9].raw -band $low } else { $null }
    $kind = [string]$p.MediaType; if ($kind -notin 'SSD', 'HDD') { $kind = if ([string]$p.BusType -eq 'NVMe') { 'SSD' } else { '' } }
    $life = $null
    if ($kind -eq 'SSD') {
        if ($rc -and $null -ne $rc.Wear -and ($rc.Wear -gt 0 -or [string]$p.BusType -eq 'NVMe')) { $life = [math]::Max(0, 100 - [int]$rc.Wear) }
        else { foreach ($id in 231, 202, 233, 177) { if ($at[$id]) { $life = $at[$id].cur; break } } }
        if ($life -gt 100) { $life = $null }
    }
    $why = @()
    foreach ($id in 5, 197, 198) { if ($at[$id] -and ($at[$id].raw -band $low) -gt 0) { $why += "$($names[$id]): $($at[$id].raw -band $low)" } }
    if ($null -ne $life -and $life -lt 10) { $why += "залишок ресурсу $life%" }
    if ($temp -gt 60) { $why += "нагрівся до $temp °C" }
    $mark = 'good'
    if ($why.Count -or [string]$p.HealthStatus -eq 'Warning') { $mark = 'warn' }
    if ($predict -or [string]$p.HealthStatus -eq 'Unhealthy') { $mark = 'bad' }
    @{
        n = [int]$p.DeviceId; name = $(if ($w -and $w.Model) { ([string]$w.Model).Trim() } else { [string]$p.FriendlyName }); kind = $kind; bus = [string]$p.BusType; size = [long]$p.Size
        serial = ([string]$p.SerialNumber).Trim(); firmware = [string]$p.FirmwareVersion; temp = $temp; hours = $hours; life = $life; mark = $mark; why = @($why)
        starts = $(if ($at[12]) { $at[12].raw -band $low } elseif ($rc) { $rc.StartStopCycleCount }); written = $(if ($at[241]) { [double]$at[241].raw * 512 }); attrs = @($at.Values | Sort-Object { $_.id })
    }
})
ConvertTo-Json -InputObject $out -Compress -Depth 5
