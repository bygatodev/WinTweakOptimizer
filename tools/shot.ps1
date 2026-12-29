# Відкриває програму лише для знімка: нічого не натискає й закриває сама.
param([string]$Exe, [string]$Out, [int]$Wait = 9, [string]$Arguments = '')
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition 'using System;using System.Text;using System.Runtime.InteropServices;public static class Sh{public struct R{public int L,T,Rt,B;}
[DllImport("user32.dll")]public static extern bool GetWindowRect(IntPtr h,out R r);[DllImport("user32.dll")]public static extern bool PrintWindow(IntPtr h,IntPtr d,uint f);
[DllImport("user32.dll")]public static extern bool PostMessage(IntPtr h,uint m,IntPtr w,IntPtr l);[DllImport("user32.dll")]public static extern bool SetProcessDPIAware();[DllImport("user32.dll")]public static extern uint GetDpiForWindow(IntPtr h);}'
[void][Sh]::SetProcessDPIAware()
$q = @{ FilePath = $Exe; PassThru = $true }; if ($Arguments) { $q.ArgumentList = $Arguments }
$p = Start-Process @q; $began = Get-Date; $net = @{}
# Чи ходить вікно в мережу: дивимося на зʼєднання самої програми та її WebView2
function Get-Family([int]$Id) { $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId; $new = @($Id); while ($new) { $new; $new = @($all | Where-Object { $_.ParentProcessId -in $new } | ForEach-Object { [int]$_.ProcessId }) } }
while (((Get-Date) - $began).TotalSeconds -lt $Wait) {
    Start-Sleep -Milliseconds 700; $ids = @(Get-Family $p.Id)
    Get-NetTCPConnection -ErrorAction SilentlyContinue | Where-Object { $_.OwningProcess -in $ids -and $_.RemoteAddress -notin '0.0.0.0', '::', '127.0.0.1', '::1' } | ForEach-Object { $net["$($_.RemoteAddress):$($_.RemotePort)"] = 1 }
}
"мережа: $(if ($net.Count) { $net.Keys -join ', ' } else { 'жодного зʼєднання' })"; $p.Refresh()
if ($p.HasExited) { "закрилася сама, код $($p.ExitCode)"; exit 1 }
$h = $p.MainWindowHandle; $r = New-Object Sh+R; [void][Sh]::GetWindowRect($h, [ref]$r)
$b = New-Object Drawing.Bitmap ($r.Rt - $r.L), ($r.B - $r.T); $gr = [Drawing.Graphics]::FromImage($b); $d = $gr.GetHdc(); [void][Sh]::PrintWindow($h, $d, 2); $gr.ReleaseHdc($d); $b.Save($Out); $gr.Dispose(); $b.Dispose()
"вікно «$($p.MainWindowTitle)» $($r.Rt - $r.L)x$($r.B - $r.T), DPI $([Sh]::GetDpiForWindow($h)), памʼять $([math]::Round($p.WorkingSet64/1MB)) МБ"
[void][Sh]::PostMessage($h, 0x10, 0, 0)
if ($p.WaitForExit(10000)) { "закрито, код $($p.ExitCode)" } else { 'НЕ закрилося, зупиняю власний процес'; $p.Kill() }
# Дані збірки для перегляду (WebView2 тримає їх ще мить після закриття)
Start-Sleep -Seconds 2
Get-ChildItem ([IO.Path]::GetTempPath()) -Filter 'wt-look-*' -Directory | Where-Object { $_.CreationTime -ge $began.AddSeconds(-1) } | ForEach-Object { try { [IO.Directory]::Delete($_.FullName, $true) } catch { "лишилося: $($_.Exception.InnerException.Message)" } }
