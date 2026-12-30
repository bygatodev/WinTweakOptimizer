$ErrorActionPreference = 'SilentlyContinue'
$out = New-Object System.Collections.Generic.List[object]
$put = { param($id, $name, $rows) if ($rows.Count) { $out.Add(@{ id = $id; name = [string]$name; rows = @($rows) }) } }
$row = { param($k, $v, $own) @{ k = [string]$k; v = ([string]$v).Trim(); own = [bool]$own } }
# Мережа
foreach ($n in @(Get-NetAdapter -Physical | Sort-Object Status -Descending)) {
    $r = @((& $row 'Стан' $(if ([string]$n.Status -eq 'Up') { 'підʼєднано' } else { 'не підʼєднано' })))
    if ([string]$n.Status -eq 'Up') { $r += (& $row 'Швидкість' $n.LinkSpeed) }
    if ($n.DriverVersion) { $r += (& $row 'Драйвер' "$($n.DriverVersion), $($n.DriverDate)") }
    $ip = @(Get-NetIPAddress -InterfaceIndex $n.ifIndex -AddressFamily IPv4 | ForEach-Object IPAddress) -join ', '
    if ($ip) { $r += (& $row 'Адреса' $ip) }
    $r += (& $row 'MAC-адреса' $n.MacAddress $true)
    & $put 'net' $n.InterfaceDescription $r
}
# Безпека
$tpm = Get-CimInstance -Namespace 'root\cimv2\security\microsofttpm' -ClassName Win32_Tpm
$r = @((& $row 'Secure Boot' $(try { if (Confirm-SecureBootUEFI -ErrorAction Stop) { 'увімкнено' } else { 'вимкнено' } } catch { 'немає (старий BIOS)' })))
$r += (& $row 'TPM' $(if ($tpm) { 'версія ' + ([string]$tpm.SpecVersion).Split(',')[0].Trim() } else { 'не знайдено' }))
if ($tpm.ManufacturerIdTxt) { $r += (& $row 'Виробник TPM' $tpm.ManufacturerIdTxt) }
$dg = Get-CimInstance -Namespace 'root\Microsoft\Windows\DeviceGuard' -ClassName Win32_DeviceGuard
if ($dg) { $r += (& $row 'Ізоляція ядра' $(if (@($dg.SecurityServicesRunning) -contains 2) { 'працює' } else { 'не працює' })) }
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$hv = (Get-CimInstance Win32_ComputerSystem).HypervisorPresent
$r += (& $row 'Віртуалізація' $(if ($hv -or $cpu.VirtualizationFirmwareEnabled) { 'увімкнено' } else { 'вимкнено в BIOS' }))
& $put 'safe' '' $r
# Решта пристроїв за класами
$kinds = [ordered]@{ AudioEndpoint = 'Звук'; Camera = 'Камера'; Image = 'Камера'; Bluetooth = 'Bluetooth'; Biometric = 'Біометрія'; Sensor = 'Датчики'; Mouse = 'Миша'; Keyboard = 'Клавіатура'; HIDClass = ''; Printer = 'Принтери'; USB = 'USB' }
# Службові складники Bluetooth людині нічого не кажуть
$all = @(Get-PnpDevice -PresentOnly | Where-Object { $_.FriendlyName -and -not ($_.Class -eq 'Bluetooth' -and $_.FriendlyName -match 'Enumerator|RFCOMM|Protocol|Service|Transport|Personal Area|Avrcp|Generic A') })
$r = @()
foreach ($k in $kinds.Keys) {
    if (-not $kinds[$k]) { continue }
    foreach ($n in @($all | Where-Object { $_.Class -eq $k } | ForEach-Object FriendlyName | Group-Object | Sort-Object Name | Select-Object -First 25)) { $r += (& $row $kinds[$k] $(if ($n.Count -gt 1) { "$($n.Name) ($($n.Count))" } else { $n.Name })) }
}
& $put 'devices' '' $r
$bad = @(Get-PnpDevice -PresentOnly | Where-Object { [string]$_.Status -eq 'Error' } | ForEach-Object { & $row $(if ($_.FriendlyName) { $_.FriendlyName } else { $_.InstanceId }) ([string]$_.Problem) })
& $put 'broken' '' $bad
ConvertTo-Json -InputObject @($out.ToArray()) -Compress -Depth 5
