# Збирає в out: програму, інсталятор і портативний архів.
# Програма й інсталятор це той самий файл: за назвою «setup» він відкривається як інсталятор.
# Потрібні Rust і Visual Studio Build Tools. Вікно вже зібране в ui\dist; -Ui збирає його знову (потрібні Node і npm ci у ui).
param([switch]$Ui)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot; $out = Join-Path $here 'out'
$cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
if (-not (Test-Path -LiteralPath $cargo)) { throw 'Немає Rust: https://rustup.rs' }
$env:PATH = "$(Split-Path -Parent $cargo);$env:PATH"
if ($Ui) {
    node "$here\ui\build.mjs"; if ($LASTEXITCODE) { throw 'Вікно не зібралося' }
}
Push-Location $here
try {
    # cargo пише поступ у потік помилок, а PowerShell 5.1 вважає це збоєм
    cmd /c "cargo build --release --locked -p wintweakoptimizer --message-format short 2>&1" | Select-Object -Last 3
    if ($LASTEXITCODE) { throw 'Програма не зібралася' }
} finally { Pop-Location }
if ([IO.File]::ReadAllText("$here\Cargo.toml") -notmatch '(?m)^version = "(\d+\.\d+)\.(\d+)"') { throw 'Не знайдено версію' }
$ver = if ($matches[2] -eq '0') { $matches[1] } else { "$($matches[1]).$($matches[2])" }
$full = "$($matches[1]).$($matches[2])"   # «Підпис» приймає лише назву з трьома числами
$exe = "$here\target\release\WinTweakOptimizer.exe"
[void][IO.Directory]::CreateDirectory($out)
Copy-Item -LiteralPath $exe -Destination "$out\WinTweakOptimizer.exe" -Force
Copy-Item -LiteralPath $exe -Destination "$out\WinTweakOptimizer-setup-$full.exe" -Force

# Портативну теку робить сама програма: так архів завжди такий, як у кнопки «Портативна»
$tmp = Join-Path ([IO.Path]::GetTempPath()) ('wt-build-' + [guid]::NewGuid().ToString('N')); [void][IO.Directory]::CreateDirectory($tmp)
try {
    $p = Start-Process -FilePath $exe -ArgumentList '--portable', "`"$tmp`"" -Wait -PassThru
    if ($p.ExitCode) { throw "Портативна версія: код $($p.ExitCode)" }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = "$out\WinTweakOptimizer-portable-$ver.zip"
    if ([IO.File]::Exists($zip)) { [IO.File]::Delete($zip) }
    [IO.Compression.ZipFile]::CreateFromDirectory($tmp, $zip)
} finally { [IO.Directory]::Delete($tmp, $true) }
Get-ChildItem -LiteralPath $out -File | ForEach-Object { '{0,-34} {1,7:N0} КБ  {2}' -f $_.Name, ($_.Length / 1KB), (Get-FileHash -LiteralPath $_.FullName).Hash }
