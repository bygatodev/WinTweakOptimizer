$ErrorActionPreference = 'SilentlyContinue'
function Size([double]$b) { $u = 'Б', 'КБ', 'МБ', 'ГБ', 'ТБ'; $i = 0; while ($b -ge 1024 -and $i -lt 4) { $b /= 1024; $i++ }; if ($i -le 1) { return ('{0:N0} {1}' -f $b, $u[$i]) }; return ('{0:N1} {1}' -f $b, $u[$i]).Replace('.', ',') }
$out = New-Object System.Collections.Generic.List[object]
$add = { param($g, $k, $v) if ($v) { $out.Add(@{ g = $g; k = [string]$k; v = [string]$v }) } }
$os = Get-CimInstance Win32_OperatingSystem; $cs = Get-CimInstance Win32_ComputerSystem
$cv = Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$g = 'Windows'
& $add $g 'Редакція' $os.Caption
& $add $g 'Версія' "$(if ($cv.DisplayVersion) { $cv.DisplayVersion } else { $cv.ReleaseId }), збірка $($cv.CurrentBuildNumber).$($cv.UBR), $($os.OSArchitecture)"
if ($os.InstallDate) { & $add $g 'Встановлено' $os.InstallDate.ToString('dd.MM.yyyy') }
if ($os.LastBootUpTime) { $u = (Get-Date) - $os.LastBootUpTime; & $add $g 'Працює без перезапуску' ('{0} дн. {1} год {2} хв' -f $u.Days, $u.Hours, $u.Minutes) }
& $add $g 'Компʼютер' $env:COMPUTERNAME
$g = 'Процесор і памʼять'
foreach ($c in @(Get-CimInstance Win32_Processor)) { & $add $g 'Процесор' ([string]$c.Name).Trim(); & $add $g 'Ядра й потоки' "$($c.NumberOfCores) і $($c.NumberOfLogicalProcessors), $($c.MaxClockSpeed) МГц" }
if ($cs) { & $add $g 'Памʼять' (Size $cs.TotalPhysicalMemory) }
foreach ($m in @(Get-CimInstance Win32_PhysicalMemory)) { $s = if ($m.ConfiguredClockSpeed) { $m.ConfiguredClockSpeed } else { $m.Speed }; & $add $g "Планка $($m.DeviceLocator)" "$(Size $m.Capacity), $s МГц, $($m.Manufacturer) $(([string]$m.PartNumber).Trim())" }
$g = 'Відео'
# Win32_VideoController на ноутбуках із двома відеокартами думає десятки секунд і не показує понад 4 ГБ, тож питаємо драйвер
foreach ($p in @(Get-PnpDevice -Class Display -PresentOnly)) {
    $d = [string](Get-ItemProperty -LiteralPath "HKLM:\SYSTEM\CurrentControlSet\Enum\$($p.InstanceId)").Driver; if (-not $d) { continue }
    $k = Get-Item -LiteralPath "HKLM:\SYSTEM\CurrentControlSet\Control\Class\$d"; $q = $k.GetValue('HardwareInformation.qwMemorySize')
    & $add $g $p.FriendlyName "$(if ($q -and $q -isnot [array]) { (Size $q) + ', ' })драйвер $($k.GetValue('DriverVersion'))"
}
$g = 'Плата й безпека'
$bb = Get-CimInstance Win32_BaseBoard; $bi = Get-CimInstance Win32_BIOS
if ($cs) { & $add $g 'Модель ПК' "$($cs.Manufacturer) $($cs.Model)" }
if ($bb) { & $add $g 'Материнська плата' "$($bb.Manufacturer) $($bb.Product)" }
if ($bi) { & $add $g 'BIOS' ("$($bi.SMBIOSBIOSVersion)" + $(if ($bi.ReleaseDate) { ' від ' + $bi.ReleaseDate.ToString('dd.MM.yyyy') })) }
& $add $g 'Secure Boot' $(try { if (Confirm-SecureBootUEFI -ErrorAction Stop) { 'увімкнено' } else { 'вимкнено' } } catch { 'немає (старий BIOS)' })
$tpm = Get-CimInstance -Namespace 'root\cimv2\security\microsofttpm' -ClassName Win32_Tpm
& $add $g 'TPM' $(if ($tpm) { 'версія ' + ([string]$tpm.SpecVersion).Split(',')[0].Trim() } else { 'не знайдено' })
$g = 'Диски та мережа'
foreach ($d in @(Get-PhysicalDisk | Sort-Object { [int]$_.DeviceId })) { & $add $g "Диск $($d.DeviceId)" "$($d.FriendlyName), $($d.MediaType), $($d.BusType), $(Size $d.Size)" }
foreach ($v in @(Get-Volume | Where-Object { $_.DriveLetter -and [string]$_.DriveType -eq 'Fixed' } | Sort-Object DriveLetter)) { & $add $g "Том $($v.DriveLetter):" "вільно $(Size $v.SizeRemaining) з $(Size $v.Size), $($v.FileSystem)" }
foreach ($n in @(Get-NetAdapter | Where-Object { $_.Status -eq 'Up' })) { & $add $g $n.Name "$($n.InterfaceDescription), $($n.LinkSpeed)" }
ConvertTo-Json -InputObject @($out.ToArray()) -Compress
