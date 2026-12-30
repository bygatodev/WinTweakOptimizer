//! Автозапуск: реєстр, теки й Планувальник. Вимикає так само, як Диспетчер завдань, нічого не стираючи.
use crate::reg::Data;
use crate::{Ctx, Error, Result};
use serde::Serialize;
use std::path::PathBuf;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const OK: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Item {
    /// Сталий ідентифікатор для вікна
    pub id: String,
    pub name: String,
    pub cmd: String,
    pub place: &'static str,
    /// Де Windows тримає дозвіл
    pub approved: String,
    pub value: String,
    pub task: String,
    pub on: bool,
    /// Застосунок зі Store: стан веде сама Windows, без StartupApproved
    pub store: bool,
}
/// Що видно лише з самого файла: вікну, а не щоразу
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct More {
    pub file: String,
    pub about: String,
    pub who: String,
    /// Файла немає: запис лишився від видаленої програми
    pub gone: bool,
}
const STORE: &str = r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";

/// Перший байт: непарний означає «вимкнено»
fn is_on(ctx: &Ctx, key: &str, name: &str) -> bool {
    !matches!(ctx.reg.get(key, name), Some(Data::Bin(b)) if b.first().is_some_and(|x| x & 1 == 1))
}
pub fn items(ctx: &Ctx) -> Vec<Item> {
    let mut v = vec![];
    let mut add = |name: String, cmd: String, place, approved: String, value: String| {
        let on = is_on(ctx, &approved, &value);
        v.push(Item { id: format!("{approved}|{value}"), name, cmd, place, approved, value, task: String::new(), on, store: false });
    };
    for (key, ok, place) in [
        (format!("HKCU\\{RUN}"), format!("HKCU\\{OK}\\Run"), "лише для вас"),
        (format!("HKLM\\{RUN}"), format!("HKLM\\{OK}\\Run"), "для всіх"),
        (r"HKLM\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Run".into(), format!("HKLM\\{OK}\\Run32"), "для всіх, 32 біти"),
    ] {
        for n in ctx.reg.values(&key).into_iter().filter(|n| !n.is_empty()) {
            add(n.clone(), ctx.reg.text(&key, &n).unwrap_or_default(), place, ok.clone(), n);
        }
    }
    let menu = r"Microsoft\Windows\Start Menu\Programs\Startup";
    let mine: PathBuf = ctx.user.roam.join(menu);
    for (dir, ok, place) in [(mine, format!("HKCU\\{OK}\\StartupFolder"), "тека, лише для вас"), (ctx.program_data().join(menu), format!("HKLM\\{OK}\\StartupFolder"), "тека, для всіх")]
    {
        if !dir.is_absolute() {
            continue;
        }
        for f in std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|f| f.path().is_file()) {
            let file = f.file_name().to_string_lossy().to_string();
            if !file.eq_ignore_ascii_case("desktop.ini") {
                let stem = f.path().file_stem().unwrap_or_default().to_string_lossy().to_string();
                add(stem, f.path().display().to_string(), place, ok.clone(), file);
            }
        }
    }
    for (t, cmd) in ctx.os.startup_tasks() {
        let name = t.path.rsplit('\\').next().unwrap_or("").to_string();
        v.push(Item { id: format!("task|{}", t.path), name, cmd, place: "Планувальник", approved: String::new(), value: String::new(), task: t.path, on: t.enabled, store: false });
    }
    for pack in ctx.reg.subkeys(STORE) {
        for t in ctx.reg.subkeys(&format!("{STORE}\\{pack}")) {
            let key = format!("{STORE}\\{pack}\\{t}");
            // 0 і 1 вимкнено, 2 увімкнено, 3 і 4 вирішила політика
            let Some(st) = ctx.reg.dword(&key, "State") else { continue };
            v.push(Item {
                id: format!("{key}|State"),
                name: store_name(&pack),
                cmd: pack.clone(),
                place: "застосунок зі Store",
                approved: key,
                value: "State".into(),
                task: String::new(),
                on: matches!(st, 2 | 4),
                store: true,
            });
        }
    }
    v
}
/// `SpotifyAB.SpotifyMusic_zpdnekdrzrea0` → `SpotifyMusic`
fn store_name(pack: &str) -> String {
    let n = pack.split('_').next().unwrap_or(pack);
    n.split_once('.').map_or(n, |x| x.1).to_string()
}
pub fn more(ctx: &Ctx, i: &Item) -> More {
    if i.store {
        return More { who: "Microsoft Store".into(), ..Default::default() };
    }
    let mut file = if i.approved.ends_with("StartupFolder") { i.cmd.clone() } else { crate::apps::split_command(&i.cmd).0 };
    if file.to_lowercase().ends_with(".lnk") {
        file = ctx.os.link(std::path::Path::new(&file)).map(|l| l.0).filter(|f| !f.is_empty()).unwrap_or(file);
    }
    let p = std::path::Path::new(&file);
    // Мережеву теку не чіпаємо: саме звернення до неї віддало б чужому серверу відбиток пароля
    if !file.as_bytes().get(1..3).is_some_and(|x| x == b":\\") || !p.is_absolute() {
        return More { file, ..Default::default() };
    }
    // «Немає доступу» і «немає файла» це різне
    let gone = matches!(p.try_exists(), Ok(false));
    let (about, who) = if gone { Default::default() } else { crate::os::file_info(p) };
    More { file, about: if crate::verbs::russian(&about) { String::new() } else { about }, who, gone }
}
pub fn set(ctx: &Ctx, i: &Item, on: bool) -> Result<()> {
    if i.store {
        if matches!(ctx.reg.dword(&i.approved, &i.value), Some(3 | 4)) {
            return Err(Error::new("Це вирішує політика організації."));
        }
        ctx.reg.set(&i.approved, &i.value, &Data::Dword(if on { 2 } else { 1 }))?;
    } else if i.task.is_empty() {
        let mut b = vec![if on { 2 } else { 3 }, 0, 0, 0];
        b.extend(if on { [0; 8] } else { filetime().to_le_bytes() });
        ctx.reg.set(&i.approved, &i.value, &Data::Bin(b))?;
    } else {
        ctx.os.task_enable(&i.task, on)?;
    }
    ctx.write_log(&format!("Автозавантаження: {}: {}", i.name, if on { "увімкнено" } else { "вимкнено" }));
    Ok(())
}
/// Додає програму до автозапуску людини. Відповідь: під якою назвою
pub fn add(ctx: &Ctx, file: &std::path::Path) -> Result<String> {
    let key = format!("HKCU\\{RUN}");
    let name = file.file_stem().unwrap_or_default().to_string_lossy().to_string();
    if name.is_empty() || !file.is_file() {
        return Err(Error::new("Такого файла немає."));
    }
    if ctx.reg.get(&key, &name).is_some() {
        return Err(Error::new(format!("«{name}» уже є в автозавантаженні.")));
    }
    ctx.reg.set(&key, &name, &Data::Str(format!("\"{}\"", file.display())))?;
    ctx.write_log(&format!("Автозавантаження: додано {name}"));
    Ok(name)
}
/// Вікно називає лише ідентифікатор, а сам запис беремо зі свіжого переліку
pub fn set_id(ctx: &Ctx, id: &str, on: bool) -> Result<()> {
    let i = items(ctx).into_iter().find(|i| i.id == id).ok_or_else(|| Error::new("Цього запису вже немає. Оновіть список."))?;
    set(ctx, &i, on)
}
fn filetime() -> u64 {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    d.as_nanos() as u64 / 100 + 116_444_736_000_000_000
}
