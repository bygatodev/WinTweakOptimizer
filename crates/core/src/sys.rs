//! Те, що Windows віддає лише командлетами: відомості, диски, компоненти, драйвери, точка відновлення, мови.
//! Сценарії сталі, вбудовані в програму. Дані йдуть їм через змінні середовища й ніколи не стають частиною коду.
use crate::os::good;
use crate::tweaks::Pc;
use crate::{Ctx, Error, Result, Step};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Запускає сценарій і розбирає його відповідь
pub fn ask(ctx: &Ctx, code: &str, vars: &[(&str, &str)], step: &Step) -> Result<Vec<Value>> {
    let o = good("Windows", ctx.os.script_step(code, vars, step)?, &[0])?;
    let t = o.out.trim();
    if t.is_empty() {
        return Ok(vec![]);
    }
    let v: Value = serde_json::from_str(t).map_err(|_| Error::new(format!("Windows відповіла незрозуміло: {}", t.chars().take(200).collect::<String>())))?;
    Ok(crate::state::list(&v))
}
pub fn info(ctx: &Ctx, step: &Step) -> Result<Vec<Value>> {
    let mut v = ask(ctx, include_str!("../scripts/info.ps1"), &[], step)?;
    let at = v.iter().rposition(|x| x["g"] == "Відео").map_or(v.len(), |i| i + 1);
    for (i, s) in crate::live::screens().into_iter().enumerate() {
        v.insert(at + i, serde_json::json!({ "g": "Відео", "k": "Екран", "v": s }));
    }
    Ok(v)
}
pub fn disks(ctx: &Ctx, step: &Step) -> Result<Vec<Value>> {
    ask(ctx, include_str!("../scripts/disks.ps1"), &[], step)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Hardware {
    pub laptop: bool,
    pub hdd: bool,
    pub cpu: String,
    /// За цим упізнаємо той самий компʼютер: імʼя після перевстановлення Windows зазвичай нове
    pub id: String,
}
pub fn hardware(ctx: &Ctx) -> Hardware {
    const CODE: &str = r"$ErrorActionPreference='SilentlyContinue'
$n=(Get-Partition -DriveLetter $env:SystemDrive[0]).DiskNumber
$hdd=$null -ne $n -and [string](Get-PhysicalDisk|Where-Object{$_.DeviceId -eq [string]$n}).MediaType -eq 'HDD'
$c=Get-CimInstance Win32_ComputerSystem;$b=Get-CimInstance Win32_BaseBoard;$p=Get-CimInstance Win32_Processor|Select-Object -First 1
$id=((('{0}|{1}|{2}|{3}' -f $c.Manufacturer,$c.Model,$b.Manufacturer,$b.Product) -replace '\s+',' ').Trim('| ')).ToLowerInvariant()
ConvertTo-Json -Compress -InputObject @(@{laptop=(@(Get-CimInstance Win32_Battery).Count -gt 0);hdd=[bool]$hdd;cpu=(([string]$p.Name) -replace '\((R|TM)\)|^\d+th Gen ','').Trim();id=$id})";
    ask(ctx, CODE, &[], &Step::silent()).ok().and_then(|v| v.into_iter().next()).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}
impl Hardware {
    pub fn pc(&self, ctx: &Ctx) -> Pc {
        Pc { laptop: self.laptop, sys_hdd: self.hdd, ram_gb: (ctx.os.memory() as f64 / (1u64 << 30) as f64).round() as u64 }
    }
}

// ---------- Компоненти Windows ----------
/// Назва в системі, назва, опис, «on» краще мати, «off» краще вимкнути
pub const FEATURES: [(&str, &str, &str, &str); 13] = [
    ("NetFx3", ".NET Framework 3.5", "Для старих програм та ігор. Завантажується з інтернету.", "on"),
    ("DirectPlay", "DirectPlay", "Для ігор до 2008 року.", "on"),
    ("Containers-DisposableClientVM", "Пісочниця Windows", "Чиста Windows у вікні: відкрити підозрілий файл і забути. Не для Home.", "on"),
    ("Microsoft-Windows-Subsystem-Linux", "Linux у Windows (WSL)", "Разом із «Платформою віртуальних машин».", "on"),
    ("VirtualMachinePlatform", "Платформа віртуальних машин", "Потрібна для WSL 2.", "on"),
    ("Microsoft-Hyper-V-All", "Hyper-V", "Віртуальні машини. Не для Home. Може заважати VirtualBox і деяким античитам.", "on"),
    ("TelnetClient", "Клієнт Telnet", "Для старих роутерів і плат.", "on"),
    ("ServicesForNFS-ClientOnly", "Клієнт NFS", "Мережеві теки Linux і NAS.", "on"),
    ("SMB1Protocol", "SMB 1", "Застарілий і небезпечний. Лише для дуже старих мережевих дисків.", "off"),
    ("MicrosoftWindowsPowerShellV2Root", "PowerShell 2.0", "Застарілий, ним користуються віруси.", "off"),
    ("Printing-XPSServices-Features", "Принтер XPS", "Формат, яким майже не користуються.", "off"),
    ("WorkFolders-Client", "Робочі папки", "Лише для корпоративних мереж.", "off"),
    ("WindowsMediaPlayer", "Старий Windows Media Player", "Потрібен деяким іграм і програмам.", ""),
];
#[derive(Serialize, Clone, Debug)]
pub struct Feature {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub hint: &'static str,
    pub on: bool,
    /// Чекає перезавантаження
    pub wait: bool,
}
pub fn features(ctx: &Ctx, step: &Step) -> Result<Vec<Feature>> {
    // Командлет робить те саме вдвічі довше. /English: відповідь не залежить від мови Windows
    let o = good("dism", ctx.os.tool_step("dism.exe", &["/online", "/english", "/get-features", "/format:table"], step)?, &[0])?;
    let v: Vec<(&str, &str)> = o.out.lines().filter_map(|l| l.split_once('|')).map(|(n, s)| (n.trim(), s.trim())).collect();
    Ok(FEATURES
        .iter()
        .filter_map(|f| {
            let s = v.iter().find(|x| x.0 == f.0)?.1;
            Some(Feature { id: f.0, name: f.1, desc: f.2, hint: f.3, on: s.starts_with("Enable"), wait: s.ends_with("Pending") })
        })
        .collect())
}
/// Відповідь: чи треба перезавантажити. Перервати не можна: Windows лишилася б недоробленою
pub fn set_feature(ctx: &Ctx, id: &str, on: bool) -> Result<bool> {
    if !FEATURES.iter().any(|f| f.0 == id) {
        return Err(Error::new("Невідомий компонент."));
    }
    let code = if on {
        "$q=Enable-WindowsOptionalFeature -Online -FeatureName $env:WT_ID -All -NoRestart;ConvertTo-Json -Compress -InputObject @([bool]$q.RestartNeeded)"
    } else {
        "$q=Disable-WindowsOptionalFeature -Online -FeatureName $env:WT_ID -NoRestart;ConvertTo-Json -Compress -InputObject @([bool]$q.RestartNeeded)"
    };
    let v = ask(ctx, code, &[("WT_ID", id)], &Step::silent())?;
    ctx.write_log(&format!("Компонент {id}: {}", if on { "увімкнено" } else { "вимкнено" }));
    Ok(v.first() == Some(&Value::Bool(true)))
}

// ---------- Старі драйвери ----------
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Driver {
    pub inf: String,
    pub name: String,
    pub info: String,
    pub bytes: u64,
}
/// Старіший, якщо є новіший із того самого файла від того самого виробника
pub fn old_drivers(ctx: &Ctx, step: &Step) -> Result<Vec<Driver>> {
    // pnputil у Windows 11 віддає перелік за частку секунди, Get-WindowsDriver збирає його хвилину
    const CODE: &str = r#"$d=$null;$db='HKLM:\SYSTEM\DriverDatabase\DriverInfFiles\'
try{$x=[xml]((& "$env:windir\System32\pnputil.exe" /enum-drivers /format xml) -join "`n")
if($LASTEXITCODE -eq 0 -and $x.PnpUtil){$d=@(foreach($q in @($x.PnpUtil.Driver)){$v=([string]$q.DriverVersion).Split(' ')
$f=[string](Get-ItemProperty -LiteralPath ($db+$q.DriverName) -ErrorAction SilentlyContinue).'(default)'
@{inf=[string]$q.DriverName;file=[string]$q.OriginalName;who=[string]$q.ProviderName;cls=[string]$q.ClassGuid;date=[datetime]::ParseExact($v[0],'MM/dd/yyyy',[Globalization.CultureInfo]::InvariantCulture);ver=[version]$v[1];dir=$(if($f){"$env:windir\System32\DriverStore\FileRepository\$f"})}})}}catch{$d=$null}
if($null -eq $d){$d=@(Get-WindowsDriver -Online|Where-Object{-not $_.Inbox}|ForEach-Object{@{inf=$_.Driver;file=(Split-Path -Leaf $_.OriginalFileName);who=$_.ProviderName;cls=$_.ClassName;date=[datetime]$_.Date;ver=[version]$_.Version;dir=(Split-Path -Parent $_.OriginalFileName)}})}
$o=@(foreach($g in ($d|Group-Object{"$($_.file)|$($_.who)|$($_.cls)".ToLower()}|Where-Object{$_.Count -gt 1})){
$s=@($g.Group|Sort-Object @{E={$_.date};Descending=$true},@{E={$_.ver};Descending=$true})
foreach($x in ($s|Select-Object -Skip 1)){$n=[long]0;if($x.dir){$n=[long](Get-ChildItem -LiteralPath $x.dir -Recurse -File -ErrorAction SilentlyContinue|Measure-Object Length -Sum).Sum}
@{inf=$x.inf;name="$($x.who): $($x.file)";info="$($x.ver) від $($x.date.ToString('dd.MM.yyyy')), є новіший $($s[0].ver)";bytes=$n}}})
ConvertTo-Json -Compress -InputObject $o"#;
    Ok(ask(ctx, CODE, &[], step)?.into_iter().filter_map(|v| serde_json::from_value(v).ok()).filter(|d: &Driver| oem(&d.inf)).collect())
}
fn oem(inf: &str) -> bool {
    inf.to_lowercase().strip_prefix("oem").and_then(|s| s.strip_suffix(".inf")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}
#[derive(Debug, PartialEq)]
pub enum Dropped {
    Ok,
    /// Не скопіювався, тож і не видалено
    NoCopy,
    /// Ним користується пристрій
    Busy,
}
/// Спершу копія. Без неї не видаляємо. /force не вживаємо: той, що працює, Windows не віддасть
pub fn drop_driver(ctx: &Ctx, inf: &str, to: &std::path::Path) -> Result<Dropped> {
    if !oem(inf) {
        return Err(Error::new("Це не сторонній драйвер."));
    }
    let to = to.join(inf);
    std::fs::create_dir_all(&to)?;
    let t = to.display().to_string();
    let copied = ctx.os.tool("pnputil.exe", &["/export-driver", inf, &t]).is_ok_and(|o| o.code == 0)
        && std::fs::read_dir(&to)?.flatten().any(|f| f.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("inf")));
    let r = if !copied {
        Dropped::NoCopy
    } else if ctx.os.tool("pnputil.exe", &["/delete-driver", inf])?.code == 0 {
        ctx.write_log(&format!("Видалено драйвер {inf}, копія: {t}"));
        Dropped::Ok
    } else {
        Dropped::Busy
    };
    if r != Dropped::Ok {
        // Теку щойно створили самі, під власною назвою
        let _ = std::fs::remove_dir_all(&to);
    }
    Ok(r)
}

// ---------- Точка відновлення ----------
/// Windows робить не більше однієї точки на добу, тож на мить знімаємо цю межу й ставимо, як було
pub fn restore_point(ctx: &Ctx, why: &str, enable: bool, step: &Step) -> Result<()> {
    const K: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore";
    const N: &str = "SystemRestorePointCreationFrequency";
    let was = ctx.reg.try_get(K, N)?;
    ctx.reg.set(K, N, &crate::reg::Data::Dword(0))?;
    let code = if enable {
        "Enable-ComputerRestore -Drive \"$env:SystemDrive\\\";Checkpoint-Computer -Description $env:WT_TEXT -RestorePointType MODIFY_SETTINGS"
    } else {
        "Checkpoint-Computer -Description $env:WT_TEXT -RestorePointType MODIFY_SETTINGS"
    };
    let r = ask(ctx, code, &[("WT_TEXT", &format!("WinTweaker: {why}"))], step);
    match &was {
        Some(d) => ctx.reg.set(K, N, d)?,
        None => ctx.reg.delete(K, N)?,
    }
    r?;
    ctx.write_log("Точку відновлення створено");
    Ok(())
}

// ---------- Мови й розкладки: повним переліком від самої Windows ----------
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Lang {
    pub t: String,
    #[serde(default)]
    pub i: Vec<String>,
}
pub fn langs(ctx: &Ctx) -> Vec<Lang> {
    // Командлет знає лише того, хто запустив програму
    if ctx.user.other {
        return vec![];
    }
    // Командлет віддає весь список одним обʼєктом: конвеєр його не розгортає, а foreach розгортає
    const CODE: &str = "$l=Get-WinUserLanguageList;ConvertTo-Json -Compress -Depth 4 -InputObject @(foreach($x in $l){@{t=[string]$x.LanguageTag;i=@($x.InputMethodTips|ForEach-Object{[string]$_})}})";
    ask(ctx, CODE, &[], &Step::silent()).map(|v| read_langs(&Value::Array(v))).unwrap_or_default()
}
/// Лише справжні позначки мов і розкладок
pub fn read_langs(v: &Value) -> Vec<Lang> {
    crate::state::list(v)
        .iter()
        .filter_map(|l| {
            let t = l["t"].as_str().filter(|t| crate::validate::lang(t))?.to_string();
            let i = crate::state::list(&l["i"]).iter().filter_map(|x| x.as_str().filter(|t| crate::validate::input_tip(t)).map(str::to_string)).collect();
            Some(Lang { t, i })
        })
        .take(30)
        .collect()
}
pub fn set_langs(ctx: &Ctx, l: &[Lang]) -> Result<()> {
    if l.is_empty() {
        return Err(Error::new("жодної мови Windows не розпізнала"));
    }
    const CODE: &str = r"$new=$null
foreach($l in (ConvertFrom-Json $env:WT_LANGS)){$x=New-WinUserLanguageList -Language $l.t;if(-not $x -or -not $x.Count){continue}
if(@($l.i).Count){$x[0].InputMethodTips.Clear();foreach($q in $l.i){$x[0].InputMethodTips.Add($q)}}
if($null -eq $new){$new=$x}else{$new.Add($x[0])}}
if($null -eq $new){throw 'жодної мови Windows не розпізнала'}
Set-WinUserLanguageList -LanguageList $new -Force";
    ask(ctx, CODE, &[("WT_LANGS", &serde_json::to_string(l).unwrap())], &Step::silent()).map(drop)
}
/// Часовий пояс: назва, як її пише сама Windows
pub fn zone(ctx: &Ctx) -> String {
    ctx.reg.text(r"HKLM\SYSTEM\CurrentControlSet\Control\TimeZoneInformation", "TimeZoneKeyName").unwrap_or_default()
}
pub fn set_zone(ctx: &Ctx, id: &str) -> Result<()> {
    if id.contains(['\\', '/', '"']) || !ctx.reg.exists(&format!(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones\{id}")) {
        return Err(Error::new("невідомий часовий пояс"));
    }
    good("tzutil", ctx.os.tool("tzutil.exe", &["/s", id])?, &[0]).map(drop)
}
