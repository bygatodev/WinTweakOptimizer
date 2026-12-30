//! Програми: перелік, видалення, встановлення через winget.
use crate::clean::human;
use crate::{Ctx, Error, Result, Step, sys, validate};
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const NAMES: &[(&str, &str)] = &[
    ("Microsoft.BingWeather", "Погода"),
    ("Microsoft.BingNews", "Новини"),
    ("Microsoft.BingSearch", "Пошук Bing"),
    ("Microsoft.BingFinance", "Фінанси"),
    ("Microsoft.BingSports", "Спорт"),
    ("Microsoft.GetHelp", "Довідка"),
    ("Microsoft.Getstarted", "Поради"),
    ("Microsoft.MicrosoftOfficeHub", "Microsoft 365 (Copilot)"),
    ("Microsoft.MicrosoftSolitaireCollection", "Пасьянси"),
    ("Microsoft.MicrosoftStickyNotes", "Записки"),
    ("Microsoft.People", "Люди"),
    ("Microsoft.PowerAutomateDesktop", "Power Automate"),
    ("Microsoft.Todos", "Microsoft To Do"),
    ("Microsoft.WindowsAlarms", "Годинник"),
    ("Microsoft.WindowsCamera", "Камера"),
    ("microsoft.windowscommunicationsapps", "Пошта та Календар (стара)"),
    ("Microsoft.WindowsFeedbackHub", "Центр відгуків"),
    ("Microsoft.WindowsMaps", "Карти"),
    ("Microsoft.WindowsSoundRecorder", "Звукозапис"),
    ("Microsoft.Xbox.TCUI", "Xbox: спілкування"),
    ("Microsoft.XboxGameOverlay", "Xbox Game Bar: оверлей"),
    ("Microsoft.XboxGamingOverlay", "Xbox Game Bar"),
    ("Microsoft.XboxIdentityProvider", "Xbox: вхід"),
    ("Microsoft.XboxSpeechToTextOverlay", "Xbox: розпізнавання мовлення"),
    ("Microsoft.GamingApp", "Xbox"),
    ("Microsoft.YourPhone", "Звʼязок із телефоном"),
    ("Microsoft.ZuneMusic", "Медіапрогравач"),
    ("Microsoft.ZuneVideo", "Кіно й ТБ"),
    ("Microsoft.549981C3F5F10", "Cortana"),
    ("Clipchamp.Clipchamp", "Clipchamp"),
    ("Microsoft.AV1VideoExtension", "Кодек відео AV1"),
    ("Microsoft.AVCEncoderVideoExtension", "Кодек запису відео H.264"),
    ("Microsoft.HEIFImageExtension", "Кодек фото HEIF"),
    ("Microsoft.HEVCVideoExtension", "Кодек відео HEVC (H.265)"),
    ("Microsoft.MPEG2VideoExtension", "Кодек відео MPEG-2"),
    ("Microsoft.RawImageExtension", "Кодек фото RAW"),
    ("Microsoft.VP9VideoExtensions", "Кодек відео VP9"),
    ("Microsoft.WebMediaExtensions", "Кодеки для сайтів (OGG, Vorbis, Theora)"),
    ("Microsoft.WebpImageExtension", "Кодек картинок WebP"),
    ("Microsoft.MicrosoftEdge.Stable", "Microsoft Edge: частина для Store"),
    ("MicrosoftWindows.CrossDevice", "Звʼязок між пристроями"),
    ("E046963F.LenovoCompanion", "Lenovo Vantage"),
    ("AppUp.IntelArcSoftware", "Intel Graphics Software"),
    ("AppUp.IntelGraphicsExperience", "Intel Graphics Command Center"),
    ("NVIDIACorp.NVIDIAControlPanel", "Панель керування NVIDIA"),
    ("WinRAR.ShellExtension", "WinRAR: пункти меню"),
    ("AdvancedMicroDevicesInc-2.AMDRadeonSoftware", "AMD Software"),
    ("RealtekSemiconductorCorp.RealtekAudioControl", "Realtek Audio Console"),
    ("Microsoft.Windows.Photos", "Фотографії"),
    ("Microsoft.Paint", "Paint"),
    ("Microsoft.ScreenSketch", "Ножиці"),
    ("Microsoft.WindowsCalculator", "Калькулятор"),
    ("Microsoft.WindowsNotepad", "Блокнот"),
    ("MicrosoftTeams", "Teams (особистий)"),
    ("MSTeams", "Microsoft Teams"),
    ("Microsoft.OutlookForWindows", "Outlook (новий)"),
    ("Microsoft.Windows.DevHome", "Dev Home"),
    ("Microsoft.Copilot", "Copilot"),
    ("Microsoft.MicrosoftJournal", "Journal"),
    ("Microsoft.3DBuilder", "3D Builder"),
    ("Microsoft.Microsoft3DViewer", "Засіб перегляду 3D"),
    ("Microsoft.MixedReality.Portal", "Змішана реальність"),
    ("Microsoft.MSPaint", "Paint 3D"),
    ("Microsoft.SkypeApp", "Skype"),
    ("Microsoft.OneConnect", "Мобільні тарифи"),
    ("Microsoft.Wallet", "Гаманець"),
    ("MicrosoftCorporationII.QuickAssist", "Швидка допомога"),
    ("MicrosoftCorporationII.MicrosoftFamily", "Microsoft Family"),
    ("Microsoft.Messaging", "Повідомлення"),
    ("Microsoft.Print3D", "Print 3D"),
    ("Microsoft.WindowsTerminal", "Термінал"),
    ("MicrosoftWindows.Client.WebExperience", "Віджети"),
    ("Microsoft.WidgetsPlatformRuntime", "Віджети: середовище"),
    ("Microsoft.StartExperiencesApp", "Віджети: новини"),
    ("Microsoft.Edge.GameAssist", "Edge Game Assist"),
    ("5319275A.WhatsAppDesktop", "WhatsApp"),
    ("AdobeSystemsIncorporated.AdobeCreativeCloudExpress", "Adobe Express"),
];
const JUNK: &[&str] = &[
    "Microsoft.Bing*",
    "Microsoft.GetHelp",
    "Microsoft.Getstarted",
    "Microsoft.MicrosoftOfficeHub",
    "Microsoft.MicrosoftSolitaireCollection",
    "Microsoft.People",
    "Microsoft.WindowsFeedbackHub",
    "Microsoft.WindowsMaps",
    "Microsoft.ZuneVideo",
    "Microsoft.549981C3F5F10",
    "Clipchamp.Clipchamp",
    "Microsoft.3DBuilder",
    "Microsoft.Microsoft3DViewer",
    "Microsoft.MixedReality.Portal",
    "Microsoft.SkypeApp",
    "Microsoft.OneConnect",
    "Microsoft.Wallet",
    "MicrosoftTeams",
    "Microsoft.PowerAutomateDesktop",
    "Microsoft.MicrosoftJournal",
    "Microsoft.Windows.DevHome",
    "Microsoft.MSPaint",
    "Microsoft.Messaging",
    "Microsoft.Print3D",
    "Microsoft.Copilot",
    "Microsoft.Edge.GameAssist",
    "Microsoft.StartExperiencesApp",
    "MicrosoftCorporationII.MicrosoftFamily",
    "*CandyCrush*",
    "*BubbleWitch*",
    "*Disney*",
    "*MarchofEmpires*",
    "*.LinkedInforWindows",
    "*TikTok*",
    "*Facebook*",
    "AdobeSystemsIncorporated.AdobeCreativeCloudExpress",
];
/// Без них ламається сама Windows, Store або інші застосунки
const KEEP: &[&str] = &[
    "Microsoft.WindowsStore",
    "Microsoft.DesktopAppInstaller",
    "Microsoft.StorePurchaseApp",
    "Microsoft.SecHealthUI",
    "Microsoft.Winget*",
    "Microsoft.VCLibs*",
    "Microsoft.NET*",
    "Microsoft.UI.Xaml*",
    "Microsoft.WindowsAppRuntime*",
    "Microsoft.WinAppRuntime*",
    "MicrosoftCorporationII.WinAppRuntime*",
    "Microsoft.Services.Store*",
    "Microsoft.LanguageExperiencePack*",
    "Microsoft.ApplicationCompatibility*",
];
fn like(name: &str, list: &[&str]) -> bool {
    let n = name.to_lowercase();
    list.iter().any(|p| {
        let p = p.to_lowercase();
        match (p.strip_prefix('*'), p.strip_suffix('*')) {
            (Some(a), Some(_)) => n.contains(a.trim_end_matches('*')),
            (Some(a), None) => n.ends_with(a),
            (None, Some(b)) => n.starts_with(b),
            _ => n == p,
        }
    })
}

#[derive(Serialize, Clone, Debug)]
pub struct App {
    pub id: String,
    /// win32 або store
    pub kind: &'static str,
    pub name: String,
    pub info: String,
    pub junk: bool,
    /// Самого деінсталятора вже немає: лишився тільки запис
    pub broken: bool,
    /// Повна назва пакета або команда видалення
    #[serde(skip)]
    pub act: String,
    /// Записано звичайним користувачем, тож і права команді лише його
    #[serde(skip)]
    pub mine: bool,
}
pub fn programs(ctx: &Ctx) -> Vec<App> {
    let mut seen = HashSet::new();
    let mut v = vec![];
    for root in [
        r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall",
    ] {
        for sub in ctx.reg.subkeys(root) {
            let k = format!("{root}\\{sub}");
            let t = |n: &str| ctx.reg.text(&k, n).unwrap_or_default().trim().to_string();
            let (name, act, ver) = (t("DisplayName"), t("UninstallString"), t("DisplayVersion"));
            if name.is_empty() || act.is_empty() || ctx.reg.dword(&k, "SystemComponent") == Some(1) || !t("ParentKeyName").is_empty() || !t("ReleaseType").is_empty() {
                continue;
            }
            if !seen.insert(format!("{name}|{ver}").to_lowercase()) {
                continue;
            }
            let size = ctx.reg.dword(&k, "EstimatedSize").filter(|n| *n > 0).map(|n| human(n as u64 * 1024)).unwrap_or_default();
            let info = [t("Publisher"), ver, size].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
            let file = split_command(&act).0;
            let none = |p: &str| p.as_bytes().get(1..3) == Some(b":\\") && matches!(Path::new(p).try_exists(), Ok(false));
            // Програма може стояти на диску, який зараз не підʼєднано
            let there = file.get(..3).is_some_and(|d| Path::new(d).exists());
            let broken = there && none(&file);
            v.push(App { id: k, kind: "win32", name, info, junk: false, broken, act, mine: root.starts_with("HKCU") });
        }
    }
    v
}
pub fn store(ctx: &Ctx, step: &Step) -> Result<Vec<App>> {
    const CODE: &str = r"$q=@{};if($env:WT_SID){$q.User=$env:WT_SID}
ConvertTo-Json -Compress -InputObject @(Get-AppxPackage @q|Where-Object{-not $_.IsFramework -and -not $_.NonRemovable -and [string]$_.SignatureKind -ne 'System'}|Sort-Object Name -Unique|ForEach-Object{@{n=$_.Name;f=$_.PackageFullName;v=[string]$_.Version}})";
    let sid = if ctx.user.other { ctx.user.sid.as_str() } else { "" };
    Ok(sys::ask(ctx, CODE, &[("WT_SID", sid)], step)?
        .into_iter()
        .filter_map(|x| {
            let id = x["n"].as_str()?.to_string();
            let name = NAMES.iter().find(|n| n.0.eq_ignore_ascii_case(&id)).map_or(id.as_str(), |n| n.1).to_string();
            (!like(&id, KEEP)).then(|| App {
                info: format!("{id}, {}", x["v"].as_str().unwrap_or("")),
                junk: like(&id, JUNK),
                kind: "store",
                broken: false,
                act: x["f"].as_str().unwrap_or("").into(),
                id,
                name,
                mine: false,
            })
        })
        .collect())
}
pub fn all(ctx: &Ctx, step: &Step) -> Result<Vec<App>> {
    let mut v = programs(ctx);
    v.extend(store(ctx, step)?);
    v.sort_by_key(|a| a.name.to_lowercase());
    Ok(v)
}
/// Значок і кілька слів про програму. Окремо від переліку: його видно одразу, а це підтягується
#[derive(Serialize, Clone, Debug, Default)]
pub struct More {
    /// 32×32, base64
    pub pic: String,
    pub about: String,
    /// Опис із самої програми, а не наш
    pub own: bool,
}
pub fn more(ctx: &Ctx, list: &[App]) -> std::collections::BTreeMap<String, More> {
    let shop = if list.iter().any(|a| a.kind == "store") { crate::os::store_icons() } else { Default::default() };
    list.iter()
        .map(|a| {
            let (mut pic, mut said) = (None, String::new());
            if a.kind == "store" {
                pic = family(&a.act).and_then(|f| shop.get(&f.to_lowercase()).cloned());
            } else if let Some((f, n)) = face(ctx, a) {
                pic = crate::os::icon_at(&f, n);
                said = crate::os::file_info(&f).0;
            }
            let note = if a.kind == "store" { String::new() } else { ctx.reg.text(&a.id, "Comments").unwrap_or_default() };
            let ours = crate::about::known(&a.name, if a.kind == "store" { &a.id } else { "" });
            let own = ours.is_none();
            let about = ours.map(str::to_string).or_else(|| [note, said].into_iter().find_map(|t| useful(&t, &a.name))).unwrap_or_default();
            (a.id.clone(), More { pic: pic.map(|b| crate::os::base64(&b)).unwrap_or_default(), own: own && !about.is_empty(), about })
        })
        .collect()
}
/// Опис, який лише повторює назву чи каже «Setup», нічого не дає
fn useful(t: &str, name: &str) -> Option<String> {
    let t: String = t.split(['\r', '\n']).next().unwrap_or("").trim().trim_end_matches('.').chars().take(140).collect();
    let bare = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphabetic()).collect::<String>();
    let (a, b) = (bare(&t), bare(name));
    let dull = ["setup", "uninstall", "install", "launcher", "bootstrapper", "деінстал", "встановлен", "http", "database contains", "удален"];
    // Опис російською не показуємо зовсім
    (!crate::verbs::russian(&t) && a.chars().count() > 5 && !b.contains(&a) && !(a.starts_with(&b) && a.len() < b.len() + 8) && !dull.iter().any(|d| t.to_lowercase().contains(d))).then_some(t)
}
/// Файл, чий значок показує програма: лише з цього компʼютера
fn face(ctx: &Ctx, a: &App) -> Option<(PathBuf, i32)> {
    let here = |p: &str| {
        let p = p.trim().trim_matches('"');
        (p.as_bytes().get(1..3) == Some(b":\\") && Path::new(p).is_file()).then(|| PathBuf::from(p))
    };
    let raw = expand(&ctx.reg.text(&a.id, "DisplayIcon").unwrap_or_default());
    if let Some(f) = here(&raw) {
        return Some((f, 0));
    }
    if let Some((f, n)) = raw.rsplit_once(',')
        && let Some(f) = here(f)
    {
        return Some((f, n.trim().parse().unwrap_or(0)));
    }
    // MSI тримає значок у власному записі, де номер продукту переставлено
    let key = a.id.rsplit('\\').next().unwrap_or("");
    if let Some(p) = packed(key) {
        for root in [r"HKLM\SOFTWARE\Classes\Installer\Products", r"HKCU\Software\Microsoft\Installer\Products"] {
            if let Some(f) = ctx.reg.text(&format!("{root}\\{p}"), "ProductIcon").and_then(|t| here(&expand(&t))) {
                return Some((f, 0));
            }
        }
    }
    // Остання спроба: програма у своїй теці, що зветься так само
    let dir = PathBuf::from(expand(ctx.reg.text(&a.id, "InstallLocation").unwrap_or_default().trim().trim_matches('"')));
    let bare = |s: &str| s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect::<String>();
    let name = bare(&a.name);
    if dir.to_string_lossy().as_bytes().get(1..3) != Some(b":\\") {
        return None;
    }
    std::fs::read_dir(&dir).into_iter().flatten().flatten().take(500).map(|f| f.path()).find_map(|f| {
        let stem = bare(&f.file_stem()?.to_string_lossy());
        (f.extension()?.eq_ignore_ascii_case("exe") && stem.len() > 2 && name.contains(&stem)).then_some((f, 0))
    })
}
/// `{12345678-ABCD-…}` → запис, яким той самий номер пише встановлювач Windows
fn packed(guid: &str) -> Option<String> {
    let g = guid.strip_prefix('{')?.strip_suffix('}')?;
    let p: Vec<&str> = g.split('-').collect();
    if p.iter().map(|x| x.len()).ne([8, 4, 4, 4, 12]) || !g.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') {
        return None;
    }
    let mut s: String = p[..3].iter().map(|x| x.chars().rev().collect::<String>()).collect();
    for x in &p[3..] {
        s.extend(x.as_bytes().chunks(2).flat_map(|c| [c[1] as char, c[0] as char]));
    }
    Some(s.to_uppercase())
}
/// Те зайве, чого тут уже немає: на новій Windows його приберемо знову
pub fn gone_junk(have: &[App]) -> Vec<String> {
    let mut v: Vec<String> = NAMES.iter().map(|n| n.0).filter(|n| like(n, JUNK) && !have.iter().any(|a| a.kind == "store" && a.id.eq_ignore_ascii_case(n))).map(str::to_string).collect();
    v.sort();
    v
}
pub fn remove_store(ctx: &Ctx, a: &App, for_all: bool) -> Result<()> {
    if a.kind != "store" || a.act.is_empty() || like(&a.id, KEEP) {
        return Err(Error::new("Цей застосунок видаляти не можна."));
    }
    const CODE: &str = r"$q=@{};if($env:WT_SID){$q.User=$env:WT_SID}
Remove-AppxPackage -Package $env:WT_PKG @q
if($env:WT_ALL){Get-AppxProvisionedPackage -Online|Where-Object{$_.DisplayName -eq $env:WT_NAME}|ForEach-Object{[void](Remove-AppxProvisionedPackage -Online -PackageName $_.PackageName)}}";
    let sid = if ctx.user.other { ctx.user.sid.as_str() } else { "" };
    let vars = [("WT_SID", sid), ("WT_PKG", &a.act), ("WT_NAME", &a.id), ("WT_ALL", if for_all { "1" } else { "" })];
    // Відповіді нема чого розбирати, важить лише код
    crate::os::good("Windows", ctx.os.script(CODE, &vars)?, &[0])?;
    ctx.write_log(&format!("Видалено застосунок {}", a.id));
    if for_all {
        // За цим ключем Windows не ставить застосунок знову після великого оновлення
        if let Some(f) = family(&a.act) {
            let _ = ctx.reg.create(&format!(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Appx\AppxAllUserStore\Deprovisioned\{f}"));
        }
        let mut gone = removed(ctx);
        if !gone.iter().any(|x| x.eq_ignore_ascii_case(&a.id)) {
            gone.push(a.id.clone());
            let _ = ctx.state().save_opt("gone_apps", gone);
        }
    }
    Ok(())
}
/// `Clipchamp.Clipchamp_3.1_x64__yxz26nhyzhsrt` → `Clipchamp.Clipchamp_yxz26nhyzhsrt`
fn family(full: &str) -> Option<String> {
    let (name, hash) = (full.split('_').next()?, full.rsplit('_').next()?);
    (full.split('_').count() == 5 && hash.len() == 13 && hash.bytes().all(|b| b.is_ascii_alphanumeric()) && validate::package_id(name)).then(|| format!("{name}_{hash}"))
}
fn removed(ctx: &Ctx) -> Vec<String> {
    ctx.state().opts.get("gone_apps").map(crate::state::list).unwrap_or_default().iter().filter_map(|v| v.as_str().map(str::to_string)).collect()
}
pub fn nice(id: &str) -> &str {
    NAMES.iter().find(|n| n.0.eq_ignore_ascii_case(id)).map_or(id, |n| n.1)
}
/// Прибране нами, що Windows повернула. Дивиться лише в реєстр, тож миттєво
pub fn returned(ctx: &Ctx) -> Vec<String> {
    let gone = removed(ctx);
    if gone.is_empty() {
        return vec![];
    }
    let have = ctx.reg.subkeys(r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages");
    gone.into_iter().filter(|g| have.iter().any(|h| h.split('_').next().is_some_and(|n| n.eq_ignore_ascii_case(g)))).collect()
}
/// Людина вирішила лишити те, що повернулося
pub fn forget_returned(ctx: &Ctx) -> Result<()> {
    let back = returned(ctx);
    let left: Vec<String> = removed(ctx).into_iter().filter(|g| !back.contains(g)).collect();
    ctx.state().save_opt("gone_apps", left)
}
/// Запускає власний деінсталятор програми
pub fn remove_program(ctx: &Ctx, a: &App) -> Result<()> {
    let (file, args) = split_command(&a.act);
    ctx.write_log(&format!("Видалення {}: {file} {args}", a.name));
    // Цю команду записано в гілці звичайного користувача, тож і права їй лише його
    if a.mine { ctx.os.run_as_user(&ctx.user.sid, &file, &args) } else { ctx.os.start(Path::new(&file), &args, false).map(drop) }
}
/// «C:\Program Files\X\unins.exe /a» без лапок Windows розуміє як «C:\Program», тож шлях відокремлюємо самі
pub fn split_command(cmd: &str) -> (String, String) {
    let c = expand(cmd.trim());
    let low = c.to_lowercase();
    if low.contains("msiexec")
        && let (Some(i), Some(j)) = (c.find('{'), c.find('}'))
        && i < j
        && c[i + 1..j].chars().all(|x| x.is_ascii_hexdigit() || x == '-')
        && (low.contains("/i") || low.contains("/x"))
    {
        return (crate::os::system32("msiexec.exe").display().to_string(), format!("/X{}", &c[i..=j]));
    }
    if let Some((f, a)) = c.strip_prefix('"').and_then(|r| r.split_once('"')) {
        return (f.into(), a.trim().into());
    }
    let end = [".exe", ".bat", ".cmd"].iter().filter_map(|e| low.match_indices(e).map(|m| m.0 + e.len()).find(|n| low[*n..].is_empty() || low[*n..].starts_with(' '))).min();
    match end {
        Some(n) if c.is_char_boundary(n) => (c[..n].into(), c[n..].trim().into()),
        _ => (c, String::new()),
    }
}
fn expand(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        match tail.find('%').and_then(|j| std::env::var(&tail[..j]).ok().map(|v| (j, v))) {
            Some((j, v)) => {
                out.push_str(&v);
                rest = &tail[j + 1..];
            }
            None => {
                out.push('%');
                rest = tail;
            }
        }
    }
    out + rest
}

// ---------- winget ----------
pub fn winget(ctx: &Ctx) -> Result<PathBuf> {
    // Те, що звичайна програма могла б підкласти в PATH, не беремо: лише справжній ярлик пакета Microsoft
    const CODE: &str = r"$p=Get-AppxPackage Microsoft.DesktopAppInstaller -AllUsers|Sort-Object {[version]$_.Version} -Descending|Select-Object -First 1
if(-not $p -or $p.Publisher -notlike '*O=Microsoft Corporation*'){throw 'no'};ConvertTo-Json -Compress -InputObject @([string]$p.InstallLocation)";
    sys::ask(ctx, CODE, &[], &Step::silent())
        .ok()
        .and_then(|v| v.first().and_then(|x| x.as_str().map(|s| Path::new(s).join("winget.exe"))))
        .filter(|p| p.is_file())
        .ok_or_else(|| Error::new("Немає winget. Оновіть «Інсталятор програм» у Microsoft Store і спробуйте ще раз."))
}
/// Що з установленого знає winget
pub fn winget_ids(ctx: &Ctx, step: &Step) -> Result<Vec<String>> {
    let exe = winget(ctx)?;
    let dir = ctx.temp("save")?;
    let f = dir.0.join("list.json");
    let mut c = std::process::Command::new(exe);
    crate::os::clean_env(&mut c);
    c.args(["export", "-o"]).arg(&f).args(["--accept-source-agreements", "--disable-interactivity"]);
    crate::os::run_step(c, step)?;
    let t = std::fs::read_to_string(&f).map_err(|_| Error::new("winget не віддав переліку"))?;
    let v: serde_json::Value = serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| Error::new(e.to_string()))?;
    let mut out = vec![];
    for s in crate::state::list(&v["Sources"]) {
        if s["SourceDetails"]["Name"] != "msstore" {
            out.extend(crate::state::list(&s["Packages"]).iter().filter_map(|p| p["PackageIdentifier"].as_str().filter(|i| validate::package_id(i)).map(str::to_string)));
        }
    }
    Ok(out)
}
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Found {
    pub id: String,
    pub name: String,
    pub version: String,
    /// Новіша версія, якщо це перелік оновлень
    pub next: String,
}
fn ask_winget(ctx: &Ctx, args: &[&str], step: &Step) -> Result<String> {
    let mut c = std::process::Command::new(winget(ctx)?);
    crate::os::clean_env(&mut c);
    c.args(args).args(["--source", "winget", "--accept-source-agreements", "--disable-interactivity"]);
    Ok(crate::os::run_step(c, step)?.out)
}
/// Пошук у всьому каталозі winget
pub fn search(ctx: &Ctx, q: &str, step: &Step) -> Result<Vec<Found>> {
    let q: String = q.chars().filter(|c| !c.is_control() && *c != '"').take(60).collect();
    let q = q.trim().trim_start_matches('-').trim();
    if q.chars().count() < 2 {
        return Err(Error::new("Напишіть хоча б дві літери."));
    }
    step.go("Питаю winget", 0.0)?;
    let mut v = table(&ask_winget(ctx, &["search", "--query", q], step)?, false);
    v.truncate(60);
    Ok(v)
}
/// Встановлене, для чого є новіша версія
pub fn upgrades(ctx: &Ctx, step: &Step) -> Result<Vec<Found>> {
    step.go("Звіряю версії", 0.0)?;
    Ok(table(&ask_winget(ctx, &["upgrade"], step)?, true))
}
/// Таблиця winget: заголовки мовою Windows, тож стовпець з ідентифікатором упізнаємо за вмістом
fn table(t: &str, next: bool) -> Vec<Found> {
    let mut out: Vec<Found> = vec![];
    // Смужка очікування пишеться в той самий рядок через \r
    let all: Vec<Vec<char>> = t.split('\n').map(|l| l.trim_end_matches('\r').rsplit('\r').next().unwrap_or("").chars().collect()).collect();
    for (i, l) in all.iter().enumerate() {
        if i == 0 || l.len() < 10 || !l.iter().all(|c| *c == '-') {
            continue;
        }
        let head = &all[i - 1];
        let rows: Vec<&Vec<char>> = all[i + 1..].iter().take_while(|r| !r.is_empty() && !r.iter().all(|c| *c == '-')).collect();
        let word = |r: &[char], at: usize| -> Option<String> {
            (at > 0 && r.get(at - 1) == Some(&' '))
                .then(|| r[at.min(r.len())..].iter().take_while(|c| **c != ' ').collect::<String>())
                .filter(|w| w.contains('.') && validate::package_id(w) && w.chars().any(|c| c.is_ascii_alphabetic()))
        };
        let starts = (1..head.len()).filter(|c| head[*c] != ' ' && head[c - 1] == ' ');
        let Some(at) = starts.map(|c| (rows.iter().filter(|r| word(r, c).is_some()).count(), std::cmp::Reverse(c))).max().filter(|x| x.0 > 0).map(|x| x.1.0) else { continue };
        for r in rows {
            let Some(id) = word(r, at) else { continue };
            let rest: String = r[at..].iter().collect();
            // «< 1.2» це одна версія, а не дві
            let rest = rest.replace("< ", "<").replace("> ", ">");
            let w: Vec<&str> = rest.split_whitespace().collect();
            let f = Found {
                name: r[..at].iter().collect::<String>().trim().to_string(),
                version: w.get(1).unwrap_or(&"").to_string(),
                next: if next { w.get(2).unwrap_or(&"").to_string() } else { String::new() },
                id,
            };
            if !out.iter().any(|o| o.id == f.id) {
                out.push(f);
            }
        }
    }
    out
}
#[cfg(test)]
mod winget_tests {
    use super::*;
    #[test]
    fn winget_tables() {
        let t = "\r   - \r   \\ \rІмʼя            ІД                    Версія  Збіг         \r\n---------------------------------------------------------\r\n7-Zip           7zip.7zip             24.09   Moniker: 7z\r\nСтиснений архів Foo.Bar-Baz           < 1.2   \r\nЗанадто довга…  Довгий.Ідентифікатор… 1.0\r\n";
        let v = table(t, false);
        assert_eq!(v.len(), 2, "{v:?}");
        assert_eq!((v[0].id.as_str(), v[0].name.as_str(), v[0].version.as_str()), ("7zip.7zip", "7-Zip", "24.09"));
        assert_eq!((v[1].id.as_str(), v[1].version.as_str()), ("Foo.Bar-Baz", "<1.2"));
        let u = "Name        Id             Version   Available Source\n----------------------------------------------------\nFirefox     Mozilla.Firefox 140.0    146.0     winget\nVisual 2.0  Some.App        1.0      1.1       winget\n2 upgrades available.\n\nThe following packages\nName Id     Version Available\n-----------------------------\nZed  Zed.Zed 1.0    2.0\n";
        let v = table(u, true);
        assert_eq!(v.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["Mozilla.Firefox", "Some.App", "Zed.Zed"]);
        assert_eq!((v[0].version.as_str(), v[0].next.as_str()), ("140.0", "146.0"));
        assert!(table("No package found matching input criteria.", false).is_empty());
    }
    #[test]
    fn families() {
        assert_eq!(family("Clipchamp.Clipchamp_3.1.0.0_x64__yxz26nhyzhsrt").as_deref(), Some("Clipchamp.Clipchamp_yxz26nhyzhsrt"));
        for b in ["", "Foo", "Foo_1_x64__", r"..\x_1_x64__yxz26nhyzhsrt"] {
            assert_eq!(family(b), None, "{b}");
        }
    }
}
/// Окреме вікно: видно поступ, а WinTweakOptimizer можна закрити. Сценарій лежить у захищеній теці
pub fn install_script(ctx: &Ctx, ids: &[String]) -> Result<PathBuf> {
    let mut ids: Vec<&str> = ids.iter().map(String::as_str).filter(|i| validate::package_id(i)).collect();
    ids.dedup();
    if ids.is_empty() {
        return Err(Error::new("Немає чого встановлювати."));
    }
    let exe = winget(ctx)?.display().to_string().replace('\'', "''");
    let list = ids.iter().map(|i| format!("'{i}'")).collect::<Vec<_>>().join(",");
    let n = ids.len();
    let code = format!(
        "\u{feff}$ErrorActionPreference = 'Continue'; [Console]::OutputEncoding = [Text.Encoding]::UTF8; $Host.UI.RawUI.WindowTitle = 'WinTweakOptimizer: програми'\r\n\
         $bad = @(); $n = 0\r\nforeach ($id in @({list})) {{\r\n  $n++; Write-Host ''; Write-Host \"[$n з {n}] $id\" -ForegroundColor Cyan\r\n  \
         & '{exe}' install --id $id --exact --source winget --accept-package-agreements --accept-source-agreements --disable-interactivity\r\n  \
         if ($LASTEXITCODE -notin 0, -1978335189, -1978335135) {{ $bad += $id }}\r\n}}\r\nWrite-Host ''\r\n\
         if ($bad.Count) {{ Write-Host 'Не встановилося:' -ForegroundColor Yellow; $bad }} else {{ Write-Host 'Усе встановлено.' -ForegroundColor Green }}\r\n\
         Read-Host 'Натисніть Enter, щоб закрити'\r\n"
    );
    let f = ctx.data.join("install.ps1");
    std::fs::write(&f, code)?;
    ctx.write_log(&format!("Встановлення програм: {}", ids.join(", ")));
    Ok(f)
}
/// Код winget, назва, пояснення
pub type Pick = (&'static str, &'static str, &'static str);
pub static CATALOG: &[(&str, &[Pick])] = &[
    (
        "Щоб працювало інше",
        &[
            ("Microsoft.VCRedist.2015+.x64", "Visual C++ (64 біти)", "Потрібне майже всім іграм і програмам"),
            ("Microsoft.VCRedist.2015+.x86", "Visual C++ (32 біти)", "Для 32-бітних програм"),
            ("Microsoft.DotNet.DesktopRuntime.8", ".NET Desktop 8", "Для програм на .NET"),
            ("Microsoft.DotNet.DesktopRuntime.10", ".NET Desktop 10", "Найновіший"),
        ],
    ),
    ("Браузери", &[("Google.Chrome", "Chrome", ""), ("Mozilla.Firefox", "Firefox", ""), ("Brave.Brave", "Brave", "Без реклами одразу"), ("Vivaldi.Vivaldi", "Vivaldi", "")]),
    (
        "Щоденне",
        &[
            ("7zip.7zip", "7-Zip", "Архіви"),
            ("M2Team.NanaZip", "NanaZip", "7-Zip у меню Windows 11"),
            ("voidtools.Everything", "Everything", "Миттєвий пошук файлів"),
            ("Microsoft.PowerToys", "PowerToys", "Корисні дрібниці від Microsoft"),
            ("ShareX.ShareX", "ShareX", "Знімки екрана"),
            ("SumatraPDF.SumatraPDF", "Sumatra PDF", "Швидкий читач"),
            ("TheDocumentFoundation.LibreOffice", "LibreOffice", "Документи й таблиці"),
            ("ONLYOFFICE.DesktopEditors", "ONLYOFFICE", "Схожий на Microsoft Office"),
            ("Notepad++.Notepad++", "Notepad++", ""),
            ("KeePassXCTeam.KeePassXC", "KeePassXC", "Паролі у власному файлі"),
            ("Bitwarden.Bitwarden", "Bitwarden", "Паролі з синхронізацією"),
            ("qBittorrent.qBittorrent", "qBittorrent", ""),
        ],
    ),
    (
        "Спілкування",
        &[
            ("Telegram.TelegramDesktop", "Telegram", ""),
            ("OpenWhisperSystems.Signal", "Signal", ""),
            ("Discord.Discord", "Discord", ""),
            ("Rakuten.Viber", "Viber", ""),
            ("Zoom.Zoom", "Zoom", ""),
            ("Mozilla.Thunderbird", "Thunderbird", "Пошта"),
        ],
    ),
    (
        "Відео, звук, графіка",
        &[
            ("VideoLAN.VLC", "VLC", ""),
            ("clsid2.mpc-hc", "MPC-HC", "Легкий програвач"),
            ("OBSProject.OBSStudio", "OBS Studio", "Запис і трансляції"),
            ("Audacity.Audacity", "Audacity", ""),
            ("HandBrake.HandBrake", "HandBrake", "Стискає відео"),
            ("dotPDN.PaintDotNet", "Paint.NET", ""),
            ("GIMP.GIMP.3", "GIMP", ""),
            ("KDE.Krita", "Krita", "Малювання"),
            ("BlenderFoundation.Blender", "Blender", "3D"),
        ],
    ),
    ("Ігри", &[("Valve.Steam", "Steam", ""), ("EpicGames.EpicGamesLauncher", "Epic Games", ""), ("GOG.Galaxy", "GOG Galaxy", "")]),
    (
        "Залізо й диски",
        &[
            ("REALiX.HWiNFO", "HWiNFO", "Температури й датчики"),
            ("CPUID.CPU-Z", "CPU-Z", ""),
            ("TechPowerUp.GPU-Z", "GPU-Z", ""),
            ("CrystalDewWorld.CrystalDiskInfo", "CrystalDiskInfo", ""),
            ("CrystalDewWorld.CrystalDiskMark", "CrystalDiskMark", ""),
            ("AntibodySoftware.WizTree", "WizTree", "Що займає місце"),
            ("Guru3D.Afterburner", "MSI Afterburner", ""),
            ("Rufus.Rufus", "Rufus", "Завантажувальна флешка"),
            ("Ventoy.Ventoy", "Ventoy", "Багато образів на одній флешці"),
        ],
    ),
    (
        "Розробка й доступ",
        &[
            ("Microsoft.VisualStudioCode", "VS Code", ""),
            ("Git.Git", "Git", ""),
            ("Python.Python.3.14", "Python 3.14", ""),
            ("OpenJS.NodeJS.LTS", "Node.js LTS", ""),
            ("Microsoft.PowerShell", "PowerShell 7", ""),
            ("WinSCP.WinSCP", "WinSCP", ""),
            ("PuTTY.PuTTY", "PuTTY", ""),
            ("Tailscale.Tailscale", "Tailscale", ""),
            ("WireGuard.WireGuard", "WireGuard", ""),
        ],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn about_and_face() {
        assert_eq!(packed("{90160000-008C-0000-1000-0000000FF1CE}").as_deref(), Some("00006109C80000000100000000F01FEC"));
        assert!(packed("{90160000}").is_none() && packed("Steam").is_none());
        assert_eq!(useful("Fast file manager.\r\nhttp", "FM 2"), Some("Fast file manager".into()));
        for (t, n) in [("7-Zip", "7-Zip 24.08 (x64)"), ("Foo Setup", "Bar"), ("Foobar App", "Foobar"), ("", "x")] {
            assert_eq!(useful(t, n), None, "{t}");
        }
    }
    #[test]
    fn commands_split() {
        let s = |c: &str| split_command(c);
        assert_eq!(s(r#""C:\Program Files\X\u.exe" /S"#), (r"C:\Program Files\X\u.exe".into(), "/S".into()));
        assert_eq!(s(r"C:\Program Files\X\unins.exe /a b"), (r"C:\Program Files\X\unins.exe".into(), "/a b".into()));
        assert_eq!(s(r"C:\Моє\u.exe"), (r"C:\Моє\u.exe".into(), "".into()));
        assert_eq!(s("MsiExec.exe /I{0A-1B}").1, "/X{0A-1B}");
        assert_eq!(s(r"%SystemRoot%\a.exe").0, format!(r"{}\a.exe", std::env::var("SystemRoot").unwrap()));
        assert_eq!(s("%немає%\\a.exe -x").1, "-x");
    }
    #[test]
    fn lists_are_sound() {
        assert!(like("Microsoft.BingNews", JUNK) && like("king.CandyCrushSaga", JUNK) && !like("Microsoft.WindowsCalculator", JUNK));
        assert!(!NAMES.iter().any(|n| like(n.0, KEEP)));
        assert!(CATALOG.iter().flat_map(|g| g.1).all(|p| validate::package_id(p.0)));
        assert!(gone_junk(&[]).contains(&"Microsoft.People".to_string()));
    }
}
