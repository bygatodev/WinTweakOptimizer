# Усі перевірки 3.0: збирає тести й запускає кожен набір водночас, в окремому процесі.
# Пишуть вони лише в тимчасові теки та HKCU\Software\WinTweaker-Test.
param([string]$Only = '')
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
$root = Split-Path -Parent $PSScriptRoot
Push-Location $root
try {
    $list = cmd /c "cargo test --workspace --no-run --message-format short 2>&1"
    if ($LASTEXITCODE) { $list | Where-Object { $_ -match 'error|warning' } | Select-Object -First 60; exit 1 }
    $list | Where-Object { $_ -match 'warning' }
    $exes = @($list | ForEach-Object { if ($_ -match 'Executable.*\((.+\.exe)\)') { Join-Path $root $matches[1] } } | Where-Object { $_ -match $Only })
    $jobs = foreach ($e in $exes) {
        $i = New-Object Diagnostics.ProcessStartInfo $e
        $i.UseShellExecute = $false; $i.RedirectStandardOutput = $true; $i.CreateNoWindow = $true
        $i.StandardOutputEncoding = [Text.Encoding]::UTF8; $i.WorkingDirectory = Join-Path $root 'crates\core'
        $p = [Diagnostics.Process]::Start($i); @{ N = Split-Path -Leaf $e; P = $p; T = $p.StandardOutput.ReadToEndAsync() }
    }
    $bad = 0
    foreach ($j in $jobs) {
        $j.P.WaitForExit(); $t = $j.T.Result; $r = ($t -split "`n" | Where-Object { $_ -match '^test result' }) -join ''
        "$($j.N): $r"; if ($j.P.ExitCode) { $bad++; ($t -split "`n" | Where-Object { $_ -notmatch '\.\.\. ok' } | Select-Object -First 60) -join "`n" }
    }
    $left = @(Get-ChildItem 'HKCU:\Software\WinTweaker-Test' -ErrorAction SilentlyContinue).Count
    "Лишків у HKCU\Software\WinTweaker-Test: $left"
    exit $bad
} finally { Pop-Location }
