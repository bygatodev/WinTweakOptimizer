//! Що лишила по собі видалена програма: теки, гілки реєстру, ярлики, служби, завдання, автозавантаження.
//! Шукає лише точні збіги й нічого не видаляє без переліку, який бачила людина. Файли йдуть у Кошик, реєстр спершу копіюється.
use crate::apps::{self, App};
use crate::clean;
use crate::os::good;
use crate::{Ctx, Error, Result, Step, engine};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Знімок до видалення: потім цих відомостей уже не буде
#[derive(Clone, Debug, Default)]
pub struct Snap {
    pub name: String,
    pub who: String,
    pub dir: Option<PathBuf>,
    /// Тека названа так само, як програма. Інакше вона може бути спільною
    pub exact: bool,
    /// Гілка Uninstall
    pub key: String,
}
#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Service,
    Task,
    Value,
    Key,
    Link,
    Folder,
}
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Left {
    pub kind: Kind,
    pub path: String,
    /// Імʼя значення реєстру
    #[serde(skip)]
    pub value: String,
    /// Точний збіг: позначено наперед
    pub sure: bool,
    /// Тека налаштувань: тут можуть бути й дані людини
    pub data: bool,
    pub bytes: u64,
}

/// Загальні назви: під ними лежить і чуже
const COMMON: [&str; 34] = [
    "microsoft",
    "windows",
    "google",
    "mozilla",
    "adobe",
    "intel",
    "nvidia",
    "nvidiacorporation",
    "amd",
    "apple",
    "oracle",
    "java",
    "python",
    "commonfiles",
    "packages",
    "programs",
    "temp",
    "system",
    "software",
    "classes",
    "policies",
    "clients",
    "registeredapplications",
    "wow6432node",
    "odbc",
    "default",
    "update",
    "updater",
    "setup",
    "installer",
    "drivers",
    "browser",
    "launcher",
    "wintweakoptimizer",
];
/// «7-Zip 24.08 (x64)» → «7zip»
pub fn norm(s: &str) -> String {
    let mut depth = 0;
    let t: String = s
        .to_lowercase()
        .chars()
        .filter(|c| {
            match c {
                '(' | '[' => depth += 1,
                ')' | ']' => {
                    depth -= 1;
                    return false;
                }
                _ => {}
            }
            depth <= 0
        })
        .collect();
    let mut w: Vec<&str> = t.split([' ', '\t', '_']).filter(|w| !w.is_empty()).collect();
    // Версію прибираємо лише з кінця: «3D Viewer» чи «7-Zip» мають лишитися
    while w.len() > 1 {
        let l = w[w.len() - 1].trim_start_matches('v');
        let ver = !l.is_empty() && l.chars().all(|c| c.is_ascii_digit() || ".-+".contains(c));
        if ver || ["x64", "x86", "64-bit", "32-bit", "version", "версія", "версия", "-"].contains(&w[w.len() - 1]) {
            w.pop();
        } else {
            break;
        }
    }
    w.concat().chars().filter(|c| c.is_alphanumeric()).collect()
}
/// «Igor Pavlov, Inc.» → «igorpavlov»
fn firm(s: &str) -> String {
    let n = norm(s.split(',').next().unwrap_or(s));
    ["inc", "llc", "ltd", "gmbh", "corporation", "corp", "sro", "bv"].iter().find_map(|t| n.strip_suffix(t).filter(|x| x.len() > 3)).unwrap_or(&n).to_string()
}
fn low(p: &Path) -> String {
    p.display().to_string().trim_start_matches(r"\\?\").trim_end_matches('\\').to_lowercase()
}
fn within(p: &str, dir: &str) -> bool {
    p == dir || p.strip_prefix(dir).is_some_and(|r| r.starts_with('\\'))
}

struct Roots {
    /// Де шукаємо теки програм
    find: Vec<PathBuf>,
    /// Самі ці теки й усе, що їх містить, не чіпаємо ніколи
    keep: Vec<String>,
    /// Сюди не заходимо зовсім
    deny: Vec<String>,
}
fn roots(ctx: &Ctx) -> Roots {
    let win = crate::os::windir();
    let pf = crate::setup::program_files();
    let pf86 = win.parent().unwrap_or(Path::new(r"C:\")).join("Program Files (x86)");
    let (data, u) = (ctx.program_data(), &ctx.user);
    let find: Vec<PathBuf> =
        [pf.clone(), pf86.clone(), data.clone(), u.local.clone(), u.roam.clone(), u.local.join("Programs"), u.home.join(r"AppData\LocalLow")].into_iter().filter(|p| p.is_absolute()).collect();
    let mut keep: Vec<String> = find.iter().map(|p| low(p)).collect();
    keep.extend(["", "Desktop", "Documents", "Downloads", "Pictures", "Music", "Videos", "AppData", "OneDrive"].iter().map(|d| low(&u.home.join(d))));
    keep.extend(["Desktop", "Personal"].iter().map(|n| low(&u.folder(&ctx.reg, n))));
    let mut deny = vec![low(&win), low(&ctx.data), low(&pf.join("WinTweakOptimizer")), low(&pf.join("WinTweaker"))];
    for p in [&pf, &pf86] {
        deny.extend(["Common Files", "WindowsApps", "ModifiableWindowsApps", "Windows Defender", "Windows NT", "dotnet", "Microsoft"].iter().map(|d| low(&p.join(d))));
    }
    deny.extend([
        low(&data.join("Microsoft")),
        low(&data.join("Package Cache")),
        low(&u.local.join("Package Cache")),
        low(&u.local.join("Microsoft")),
        low(&u.local.join("Packages")),
        low(&u.roam.join("Microsoft")),
    ]);
    Roots { find, keep, deny }
}
impl Roots {
    /// Чи можна взагалі пропонувати цю теку
    fn safe(&self, p: &Path) -> bool {
        let t = low(p);
        let deep = t.split('\\').count() >= 3 && t.as_bytes().get(1) == Some(&b':') && !t.contains("..");
        deep && !self.keep.iter().any(|k| within(k, &t)) && !self.deny.iter().any(|d| within(&t, d) || within(d, &t)) && std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
            // Справжнє місце збігається з написаним: посилання в чужу теку не приведе
            && clean::real_path(p).is_some_and(|r| r.trim_start_matches(r"\\?\").trim_end_matches('\\').to_lowercase() == t)
    }
}
/// Чи схожа назва теки на назву програми: «STM32CubeIDE_2.2.0» і «STMicroelectronics STM32CubeIDE 2.2.0»
fn akin(dir: &Path, app: &str) -> bool {
    let n = norm(&dir.file_name().unwrap_or_default().to_string_lossy());
    n.chars().count() >= 3 && app.chars().count() >= 3 && !COMMON.contains(&n.as_str()) && (n == app || (n.chars().count() >= 4 && app.contains(&n)) || (app.chars().count() >= 4 && n.contains(app)))
}
fn told(ctx: &Ctx, a: &App) -> Option<PathBuf> {
    let t = ctx.reg.text(&a.id, "InstallLocation").unwrap_or_default();
    let t = t.trim().trim_matches('"').trim_end_matches('\\');
    // Старі інсталятори записують короткі імена: C:\PROGRA~1
    let full = t.contains('~').then(|| crate::clean::real_path(Path::new(t))).flatten();
    (!t.is_empty()).then(|| PathBuf::from(full.as_deref().unwrap_or(t)))
}
fn uninstaller_dir(a: &App) -> Option<PathBuf> {
    PathBuf::from(apps::split_command(&a.act).0).parent().map(Path::to_path_buf).filter(|p| p.is_absolute())
}
/// Тека програми: зі слів інсталятора або за місцем деінсталятора
pub fn snap(ctx: &Ctx, a: &App) -> Snap {
    let r = roots(ctx);
    let app = norm(&a.name);
    let own = told(ctx, a).filter(|p| r.safe(p));
    let near = || {
        // Деінсталятором буває й спільна програма: Chrome для вебзастосунків, Zero Install. Тож назва має збігатися
        let mut p = uninstaller_dir(a)?;
        if ["uninstaller", "uninstall", "uninst", "installer"].contains(&p.file_name()?.to_string_lossy().to_lowercase().as_str()) {
            p.pop();
        }
        (r.safe(&p) && akin(&p, &app) && r.find.iter().any(|x| within(&low(&p), &low(x)))).then_some(p)
    };
    let dir = own.or_else(near);
    Snap { name: a.name.clone(), who: ctx.reg.text(&a.id, "Publisher").unwrap_or_default().trim().to_string(), exact: dir.as_ref().is_some_and(|d| akin(d, &app)), dir, key: a.id.clone() }
}
/// Чи прибрав деінсталятор свій запис
pub fn still(ctx: &Ctx, s: &Snap) -> bool {
    ctx.reg.exists(&s.key)
}
pub fn scan(ctx: &Ctx, s: &Snap, step: &Step) -> Result<Vec<Left>> {
    let r = roots(ctx);
    let (app, who) = (norm(&s.name), firm(&s.who));
    // Дві програми з однаковою назвою за нею не відрізнити: лишаються сама тека й запис
    let twin = apps::programs(ctx).iter().any(|a| a.id != s.key && norm(&a.name) == app);
    let plain = app.chars().count() >= 3 && !COMMON.contains(&app.as_str()) && !twin;
    let same = |n: &str| plain && norm(n) == app;
    // «Google Chrome» від Google лежить як Google\Chrome
    let child = |n: &str| same(n) || (plain && !who.is_empty() && format!("{who}{}", norm(n)) == app);
    let of_firm = |n: &str| who.chars().count() >= 3 && firm(n) == who;
    // Коротка назва частіше збігається випадково
    let sure = app.chars().count() >= 4;
    // Решта встановлених: їхнього не чіпаємо
    let others: Vec<String> =
        apps::programs(ctx).iter().filter(|a| a.id != s.key).flat_map(|a| [told(ctx, a), uninstaller_dir(a)]).flatten().map(|d| low(&d)).filter(|d| d.split('\\').count() >= 3).collect();
    let foreign = |p: &Path| {
        let t = low(p);
        others.iter().any(|d| within(d, &t) || within(&t, d))
    };
    let mut out: Vec<Left> = vec![];
    step.go("Теки", 0.1)?;
    let mut dirs: Vec<(PathBuf, bool)> = vec![];
    if let Some(d) = s.dir.clone().filter(|d| d.is_dir()) {
        dirs.push((d, s.exact));
    }
    let sub = |d: &Path| std::fs::read_dir(d).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect::<Vec<_>>();
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().to_string();
    for root in &r.find {
        for d in sub(root) {
            let n = name(&d);
            if same(&n) {
                dirs.push((d, sure));
            } else if of_firm(&n) {
                dirs.extend(sub(&d).into_iter().filter(|x| child(&name(x))).map(|x| (x, sure)));
            }
        }
    }
    dirs.sort();
    dirs.dedup_by(|a, b| low(&a.0) == low(&b.0));
    let dirs: Vec<_> = dirs.into_iter().filter(|d| r.safe(&d.0) && !foreign(&d.0)).collect();
    for (i, (d, ok)) in dirs.iter().enumerate() {
        // Тека всередині вже знайденої окремо не потрібна
        if dirs[..i].iter().any(|x| within(&low(d), &low(&x.0))) {
            continue;
        }
        step.go(&d.display().to_string(), 0.1 + 0.3 * i as f64 / dirs.len() as f64)?;
        let t = low(d);
        // У профілі браузера чи месенджера лежать паролі, закладки й листування: позначає лише сама людина
        let data = [&ctx.user.local, &ctx.user.roam].iter().any(|r| r.is_absolute() && within(&t, &low(r))) && !within(&t, &low(&ctx.user.local.join("Programs")));
        let dear = data
            && ["chrome", "brave", "firefox", "opera", "vivaldi", "yandex", "chromium", "telegram", "signal", "thunderbird", "keepass", "bitwarden", "wallet", "exodus", "electrum"]
                .iter()
                .any(|w| app.contains(w));
        out.push(Left { kind: Kind::Folder, path: d.display().to_string(), value: String::new(), sure: *ok && !dear, data, bytes: clean::size(d, step) });
    }
    step.go("Реєстр", 0.5)?;
    let key = |k: String, ok: bool| Left { kind: Kind::Key, path: k, value: String::new(), sure: ok, data: false, bytes: 0 };
    if ctx.reg.exists(&s.key) {
        out.push(key(s.key.clone(), true));
    }
    for root in [r"HKCU\Software", r"HKLM\SOFTWARE", r"HKLM\SOFTWARE\WOW6432Node"] {
        for k in ctx.reg.subkeys(root) {
            let full = format!(r"{root}\{k}");
            if same(&k) {
                out.push(key(full, sure));
            } else if of_firm(&k) {
                out.extend(ctx.reg.subkeys(&full).into_iter().filter(|x| child(x)).map(|x| format!(r"{full}\{x}")).filter(|k| safe_key(k)).map(|k| key(k, sure)));
            }
        }
    }
    // Далі лише те, що вказує всередину теки програми
    let Some(dir) = s.dir.as_ref().filter(|d| !foreign(d)).map(|d| low(d)) else { return Ok(out) };
    let points = |cmd: &str| within(&low(Path::new(&apps::split_command(cmd.trim_start_matches(r"\??\")).0)), &dir);
    for root in [r"HKCU\Software", r"HKLM\SOFTWARE", r"HKLM\SOFTWARE\WOW6432Node"] {
        let v = format!(r"{root}\Microsoft\Windows\CurrentVersion");
        let ap = format!(r"{v}\App Paths");
        out.extend(ctx.reg.subkeys(&ap).into_iter().map(|k| format!(r"{ap}\{k}")).filter(|k| ctx.reg.text(k, "").is_some_and(|c| points(&c))).map(|k| key(k, true)));
        let run = format!(r"{v}\Run");
        for n in ctx.reg.values(&run).into_iter().filter(|n| ctx.reg.text(&run, n).is_some_and(|c| points(&c))) {
            out.push(Left { kind: Kind::Value, path: run.clone(), value: n, sure: true, data: false, bytes: 0 });
        }
    }
    step.go("Служби й завдання", 0.7)?;
    for n in ctx.reg.subkeys(engine::SVC) {
        if ctx.reg.text(&format!("{}\\{n}", engine::SVC), "ImagePath").is_some_and(|c| points(&c)) {
            out.push(Left { kind: Kind::Service, path: n, value: String::new(), sure: true, data: false, bytes: 0 });
        }
    }
    for (t, _) in ctx.os.startup_tasks().into_iter().filter(|t| points(&t.1)) {
        out.push(Left { kind: Kind::Task, path: t.path, value: String::new(), sure: true, data: false, bytes: 0 });
    }
    step.go("Ярлики", 0.9)?;
    let menu = r"Microsoft\Windows\Start Menu\Programs";
    let mut todo = vec![(ctx.user.roam.join(menu), 0), (ctx.program_data().join(menu), 0), (ctx.user.folder(&ctx.reg, "Desktop"), 9)];
    while let Some((d, deep)) = todo.pop() {
        if !d.is_absolute() {
            continue;
        }
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let (p, t) = (e.path(), e.file_type());
            if t.as_ref().is_ok_and(|t| t.is_dir()) && deep < 3 {
                todo.push((p, deep + 1));
            } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) && ctx.os.link(&p).is_some_and(|l| within(&low(Path::new(&l.0)), &dir)) {
                out.push(Left { kind: Kind::Link, path: p.display().to_string(), value: String::new(), sure: true, data: false, bytes: 0 });
            }
        }
    }
    Ok(out)
}
/// Гілка має лежати глибше за самі розділи й не бути спільною
fn safe_key(k: &str) -> bool {
    let p: Vec<&str> = k.split('\\').collect();
    let low = k.to_lowercase();
    let system = low.contains(r"\software\microsoft") || low.contains(r"\wow6432node\microsoft") || low.contains(r"\software\classes");
    let ours = [r"\currentversion\uninstall\", r"\currentversion\app paths\"].iter().any(|x| low.split_once(x).is_some_and(|r| !r.1.is_empty() && !r.1.contains('\\')));
    p.len() >= 3 && !p.iter().any(|x| x.is_empty() || *x == "..") && low.split_once('\\').is_some_and(|x| x.1.starts_with("software\\")) && !low.ends_with(r"\wow6432node") && (!system || ours)
}
/// Відповідь: скільки прибрано й що не вдалося
pub fn remove(ctx: &Ctx, s: &Snap, all: &[Left], keep: &Path, step: &Step) -> Result<(usize, Vec<String>)> {
    if all.is_empty() {
        return Ok((0, vec![]));
    }
    let r = roots(ctx);
    let mut list = all.to_vec();
    // Спершу те, що тримає файли
    list.sort_by_key(|l| l.kind as u8);
    std::fs::create_dir_all(keep)?;
    let (mut n, mut bad) = (0, vec![]);
    for (i, l) in list.iter().enumerate() {
        if step.go(&l.path, i as f64 / list.len() as f64).is_err() {
            bad.push("Решту скасовано".into());
            break;
        }
        match one(ctx, &r, l, &keep.join(format!("{:02}", i + 1))) {
            Ok(()) => n += 1,
            Err(e) => bad.push(format!("{}: {e}", l.path)),
        }
    }
    let _ = std::fs::remove_dir(keep); // порожня не потрібна
    ctx.write_log(&format!("Залишки «{}»: прибрано {n}{}", s.name, if bad.is_empty() { String::new() } else { format!(", не вдалося {}", bad.len()) }));
    Ok((n, bad))
}
fn copy_key(ctx: &Ctx, key: &str, to: &Path) -> Result<()> {
    // reg.exe бачить гілку того, хто запустив програму, а не того, хто сидить за ПК
    let k = if ctx.user.other { key.strip_prefix("HKCU\\").map_or(key.to_string(), |r| format!("HKU\\{}\\{r}", ctx.user.sid)) } else { key.to_string() };
    good("reg", ctx.os.tool("reg.exe", &["export", &k, &to.with_extension("reg").display().to_string(), "/y", "/reg:64"])?, &[0])
        .map(drop)
        .map_err(|e| Error::new(format!("копії не зроблено, тож не видалено. {e}")))
}
fn one(ctx: &Ctx, r: &Roots, l: &Left, copy: &Path) -> Result<()> {
    match l.kind {
        Kind::Folder => {
            let p = Path::new(&l.path);
            if !r.safe(p) {
                return Err(Error::new("тека змінилася, тож не чіпаємо"));
            }
            ctx.os.recycle(p)
        }
        Kind::Link => {
            let p = Path::new(&l.path);
            if !l.path.to_lowercase().ends_with(".lnk") {
                return Err(Error::new("це не ярлик"));
            }
            ctx.os.recycle(p)
        }
        Kind::Key => {
            if !safe_key(&l.path) {
                return Err(Error::new("спільну гілку не чіпаємо"));
            }
            copy_key(ctx, &l.path, copy)?;
            ctx.reg.delete_branch(&l.path)
        }
        Kind::Value => {
            copy_key(ctx, &l.path, copy)?;
            ctx.reg.delete(&l.path, &l.value)
        }
        Kind::Service => {
            copy_key(ctx, &format!("{}\\{}", engine::SVC, l.path), copy)?;
            ctx.os.svc_stop(&l.path);
            good("sc", ctx.os.tool("sc.exe", &["delete", &l.path])?, &[0]).map(drop)
        }
        Kind::Task => {
            let o = good("schtasks", ctx.os.tool("schtasks.exe", &["/Query", "/TN", &l.path, "/XML"])?, &[0])?;
            std::fs::write(copy.with_extension("xml"), o.out)?;
            good("schtasks", ctx.os.tool("schtasks.exe", &["/Delete", "/TN", &l.path, "/F"])?, &[0]).map(drop)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        for (a, b) in [
            ("7-Zip 24.08 (x64)", "7zip"),
            ("Notepad++ (64-bit x64)", "notepad"),
            ("VLC media player", "vlcmediaplayer"),
            ("Paint 3D", "paint3d"),
            ("Обліковець 2.1", "обліковець"),
            ("OBS Studio v31.0", "obsstudio"),
            ("2026", "2026"),
        ] {
            assert_eq!(norm(a), b, "{a}");
        }
        assert_eq!(firm("Valve Corporation"), "valve");
        assert_eq!(firm("Igor Pavlov, Inc."), "igorpavlov");
    }
    #[test]
    fn keys() {
        for k in [
            r"HKCU\Software\Foo",
            r"HKLM\SOFTWARE\WOW6432Node\Firm\App",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Foo",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\foo.exe",
        ] {
            assert!(safe_key(k), "{k}");
        }
        for k in [
            "",
            "HKLM",
            r"HKCU\Software",
            r"HKLM\SOFTWARE\",
            r"HKLM\SOFTWARE\WOW6432Node",
            r"HKLM\SOFTWARE\Microsoft",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\",
            r"HKLM\SYSTEM\X\Y",
            r"HKLM\SOFTWARE\Classes\exefile",
            r"HKCU\Software\..\X",
        ] {
            assert!(!safe_key(k), "{k}");
        }
    }
    #[test]
    fn inside() {
        assert!(within(r"c:\a\b", r"c:\a") && within(r"c:\a", r"c:\a") && !within(r"c:\ab", r"c:\a"));
    }
}
