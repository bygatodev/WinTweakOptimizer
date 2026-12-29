//! Збереження `.wtsave`: звичайний zip із profile.json, шпалерами, закріпленим, wifi.bin і драйверами.
//! Вигляд той самий, що у 2.x: файли читаються в обидва боки.
use crate::apps::{self, App};
use crate::datadir::TempDir;
use crate::engine::{St, test};
use crate::os::base64;
use crate::reg::Data;
use crate::state::list;
use crate::sys::{self, Lang};
use crate::validate::{self, Item, PERSON};
use crate::{Ctx, Error, Result, Step, dns, now, startup, tweaks, vault};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::fs::{self, File};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

/// id, назва, опис, чи позначено наперед
pub const PARTS: [(&str, &str, &str, bool); 11] = [
    ("tweaks", "Налаштування WinTweakOptimizer", "Усе, що зараз увімкнено на сторінках налаштувань, хоч би хто його вмикав.", true),
    ("person", "Вигляд і звички Windows", "Миша, клавіатура й мови, формати дат, Провідник, панель завдань, кольори, шпалери, часовий пояс.", true),
    ("power", "Живлення", "Коли гасне екран і засинає ПК, що роблять кришка й кнопки.", true),
    ("apps", "Список програм", "Після перевстановлення програми завантажаться самі через winget. Чого там немає, буде в окремому переліку. Налаштування самих програм не зберігаються.", true),
    ("junk", "Видалені застосунки Windows", "Те зайве, що ви вже прибрали, прибереться знову.", true),
    ("start", "Вимкнене автозавантаження", "Програми, яким ви заборонили стартувати з Windows.", true),
    ("dns", "DNS", "Вибрані вручну адреси та шифрування.", true),
    ("pins", "Закріплене в Пуску й на панелі", "Повернеться, якщо версія Windows схожа, а програми вже встановлено. Може повернутися не повністю.", false),
    ("env", "Змінні середовища й Path", "Лежать у файлі відкритим текстом, а в них бувають ключі доступу. Перед збереженням покажемо список.", false),
    ("wifi", "Мережі Wi-Fi з паролями", "Зашифровано паролем, який ви зараз придумаєте.", false),
    ("drivers", "Драйвери", "Усі сторонні драйвери. Файл збільшиться на сотні мегабайтів чи більше.", false),
];
pub const POWER: [(&str, &str); 7] = [
    ("SUB_VIDEO", "VIDEOIDLE"),
    ("SUB_SLEEP", "STANDBYIDLE"),
    ("SUB_SLEEP", "HIBERNATEIDLE"),
    ("SUB_BUTTONS", "LIDACTION"),
    ("SUB_BUTTONS", "PBUTTONACTION"),
    ("SUB_BUTTONS", "SBUTTONACTION"),
    ("SUB_DISK", "DISKIDLE"),
];
pub const PINS: &str = r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar";
pub const START_BIN: &str = r"Packages\Microsoft.Windows.StartMenuExperienceHost_cw5n1h2txyewy\LocalState\start2.bin";
const BAD: &str = "Це не збереження WinTweakOptimizer або файл пошкоджено.";
/// Справжній опис займає десятки кілобайтів
const MAX_TEXT: u64 = 16 << 20;

pub fn to_item(p: &str, n: &str, d: &Data) -> Item {
    let v = if let Data::Bin(b) = d { Value::from(base64(b)) } else { d.to_json() };
    Item { p: p.into(), n: n.into(), k: d.kind().into(), v }
}
pub fn from_item(i: &Item) -> Option<Data> {
    match i.k.as_str() {
        "Binary" => validate::unbase64(i.v.as_str()?).map(Data::Bin),
        k => Data::from_json(k, &i.v),
    }
}
fn branch(ctx: &Ctx, path: &str, names: &str) -> Vec<Item> {
    ctx.reg
        .values(path)
        .into_iter()
        .filter(|n| names == "*" || names.split(',').any(|x| x.eq_ignore_ascii_case(n)))
        // Розміри вікон на новому екрані лише зашкодять
        .filter(|n| !(path.ends_with("Notepad") && n.to_lowercase().starts_with("iwindow")))
        .filter_map(|n| ctx.reg.get(path, &n).map(|d| to_item(path, &n, &d)))
        .collect()
}
/// Змінні людини, які взагалі можна зберегти, і теки з її Path
pub fn env_now(ctx: &Ctx) -> (Vec<Item>, Vec<String>) {
    const K: &str = r"HKCU\Environment";
    let p = ctx.reg.text(K, "Path").unwrap_or_default();
    (branch(ctx, K, "*").into_iter().filter(validate::env).collect(), p.split(';').map(str::trim).filter(|d| validate::path_dir(d)).map(str::to_string).collect())
}

pub struct Ask {
    pub parts: Vec<String>,
    pub pass: String,
    pub env: Vec<Item>,
    pub path: Vec<String>,
    pub hw: String,
}
#[derive(Debug, Default)]
pub struct Done {
    pub data: Map<String, Value>,
    pub warn: Vec<String>,
}
pub fn write(ctx: &Ctx, file: &Path, ask: &Ask, step: &Step) -> Result<Done> {
    let has = |p: &str| ask.parts.iter().any(|x| x == p);
    if has("wifi") && ask.pass.chars().count() < 8 {
        return Err(Error::new("Пароль закороткий: треба щонайменше 8 знаків."));
    }
    let dir = ctx.temp("save")?;
    let mut warn = vec![];
    let mut d = Map::new();
    let win = crate::os::system32("").parent().unwrap().to_path_buf();
    let mut put = |k: &str, v: Value| {
        d.insert(k.into(), v);
    };
    // Мітка формату, а не назва програми: файли читаються в обидва боки з версією 2.2
    put("app", "WinTweaker".into());
    put("format", 2.into());
    put("version", env!("CARGO_PKG_VERSION").into());
    put("os", format!("Windows {} {}", if ctx.win.is11() { 11 } else { 10 }, ctx.win.version).into());
    put("build", ctx.win.build.into());
    put("pc", std::env::var("COMPUTERNAME").unwrap_or_default().into());
    put("hw", ask.hw.clone().into());
    put("created", now(false).into());
    put("parts", ask.parts.clone().into());
    step.go("Налаштування", 0.05)?;
    if has("tweaks") {
        let on: Vec<String> = tweaks::for_this_pc(ctx).into_iter().filter(|t| test(ctx, t) == St::On).map(|t| t.id).collect();
        put("tweaks", on.into());
    }
    if has("person") {
        let v: Vec<Item> = PERSON.iter().flat_map(|b| branch(ctx, b.0, b.1)).filter(|i| validate::person(i, &win)).collect();
        put("person", json!(v));
        put("zone", sys::zone(ctx).into());
        put("langs", json!(sys::langs(ctx)));
        let wp = PathBuf::from(ctx.reg.text(r"HKCU\Control Panel\Desktop", "WallPaper").unwrap_or_default());
        if wp.is_absolute() && fs::metadata(&wp).is_ok_and(|m| m.is_file() && m.len() < 60 << 20) {
            let name = format!("wallpaper.{}", wp.extension().map_or("jpg".into(), |e| e.to_string_lossy().to_lowercase()));
            if validate::wallpaper(&name) && fs::copy(&wp, dir.0.join(&name)).is_ok() {
                put("wallpaper", name.into());
            }
        }
    }
    if has("env") {
        put("env", json!(ask.env));
        put("path", ask.path.join(";").into());
        put("home", ctx.user.home.display().to_string().into());
    }
    if has("power")
        && let Some(g) = ctx.os.schemes().into_iter().find(|s| s.active)
    {
        let v: Vec<Value> = POWER.iter().filter_map(|(s, n)| ctx.os.power_get(&g.guid, s, n).map(|(a, b)| json!({ "s": s, "n": n, "ac": a, "dc": b }))).collect();
        put("power", v.into());
    }
    if has("start") {
        let v: Vec<Value> = startup::items(ctx).iter().filter(|i| !i.on && !i.store).map(|i| json!({ "name": i.name, "a": i.approved, "v": i.value, "task": i.task })).collect();
        put("start", v.into());
    }
    if has("dns") {
        let v: Vec<Value> = dns::now(ctx, false)
            .iter()
            .filter(|n| !n.v4.is_empty() || !n.v6.is_empty())
            .take(1)
            .map(|n| json!({ "v4": n.v4, "v6": n.v6, "doh": dns::encrypted(ctx, &n.a.guid), "kit": dns::kit_of(n).map_or("", |k| k.id) }))
            .collect();
        put("dns", v.into());
    }
    if has("apps") || has("junk") {
        step.go("Список програм (до хвилини)", 0.2)?;
        let mut all: Vec<App> = apps::programs(ctx);
        let store = apps::store(ctx, step);
        if has("apps") {
            match apps::winget_ids(ctx, step) {
                Ok(v) => put("winget", v.into()),
                Err(_) if step.stopped() => return Err(Error::new(crate::CANCELLED)),
                Err(e) => warn.push(format!("Список для winget не склався: {e}")),
            }
            let text: Vec<String> = all.iter().map(|a| if a.info.is_empty() { a.name.clone() } else { format!("{}, {}", a.name, a.info) }).collect();
            put("programs", text.into());
        }
        if has("junk") {
            match store {
                Ok(s) => {
                    all.extend(s);
                    put("junk", apps::gone_junk(&all).into());
                }
                // Без переліку вийшло б, що прибрано геть усе
                Err(e) => warn.push(format!("Застосунків зі Store не прочитано: {e}")),
            }
        }
    }
    if has("pins") {
        let to = dir.0.join("pins");
        fs::create_dir(&to)?;
        for f in fs::read_dir(ctx.user.roam.join(PINS)).into_iter().flatten().flatten() {
            if f.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
                let _ = fs::copy(f.path(), to.join(f.file_name()));
            }
        }
        let _ = fs::copy(ctx.user.local.join(START_BIN), to.join("start2.bin"));
        put("taskband", json!(branch(ctx, &validate::taskband(), &validate::TASKBAND.join(","))));
    }
    if has("wifi") {
        step.go("Мережі Wi-Fi", 0.4)?;
        let x = wifi_profiles(ctx, step)?;
        if x.is_empty() {
            warn.push("Збережених мереж Wi-Fi немає, або вимкнено їхню службу.".into());
        } else {
            put("wifi", x.len().into());
            fs::write(dir.0.join("wifi.bin"), vault::lock(&serde_json::to_string(&x).unwrap(), &ask.pass)?)?;
        }
    }
    if has("drivers") {
        step.go("Драйвери (кілька хвилин)", 0.5)?;
        let to = dir.0.join("drivers");
        fs::create_dir(&to)?;
        sys::ask(ctx, "[void](Export-WindowsDriver -Online -Destination $env:WT_DIR)", &[("WT_DIR", &to.display().to_string())], step)?;
        let n = fs::read_dir(&to)?.count();
        put("drivers", n.into());
        if n == 0 {
            warn.push("Сторонніх драйверів не знайдено.".into());
        }
    }
    step.go("Складаю файл", 0.85)?;
    fs::write(dir.0.join("profile.json"), serde_json::to_vec_pretty(&d).unwrap())?;
    // Спершу поруч, потім заміна: обрив не зіпсує старе збереження
    let tmp = crate::state::with(file, ".new");
    let r = pack(&dir.0, &tmp, step).and_then(|_| fs::rename(&tmp, file).map_err(Error::from));
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r.map_err(|e| Error::new(format!("Файл не записався: {e}")))?;
    ctx.write_log(&format!("Збережено все у {}: {}", file.display(), ask.parts.join(", ")));
    Ok(Done { data: d, warn })
}
fn wifi_profiles(ctx: &Ctx, step: &Step) -> Result<Vec<String>> {
    // Ці файли з відкритими паролями живуть секунду в теці, куди доступ мають лише адміністратори
    let w = ctx.temp("save")?;
    ctx.os.tool_step("netsh.exe", &["wlan", "export", "profile", "key=clear", &format!("folder={}", w.0.display())], step)?;
    Ok(fs::read_dir(&w.0)?.flatten().filter(|f| f.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("xml"))).filter_map(|f| fs::read_to_string(f.path()).ok()).collect())
}
fn pack(dir: &Path, to: &Path, step: &Step) -> Result<()> {
    fn walk(z: &mut zip::ZipWriter<File>, base: &Path, d: &Path, step: &Step) -> Result<()> {
        for f in fs::read_dir(d)?.flatten() {
            step.go("Складаю файл", 0.9)?;
            let p = f.path();
            if p.is_dir() {
                walk(z, base, &p, step)?;
            } else {
                let name = p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
                let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
                z.start_file(name, o).map_err(|e| Error::new(e.to_string()))?;
                std::io::copy(&mut File::open(&p)?, z)?;
            }
        }
        Ok(())
    }
    let mut z = zip::ZipWriter::new(File::create(to)?);
    walk(&mut z, dir, dir, step)?;
    let f = z.finish().map_err(|e| Error::new(e.to_string()))?;
    f.sync_all()?;
    Ok(())
}

/// Уміст файла збереження, з якого вже відкинуто все недозволене
#[derive(Clone, Debug, Default, Serialize)]
pub struct Profile {
    pub file: PathBuf,
    pub parts: Vec<String>,
    pub os: String,
    pub build: u32,
    pub pc: String,
    pub hw: String,
    pub created: String,
    pub home: String,
    pub tweaks: Vec<String>,
    pub person: Vec<Item>,
    pub zone: String,
    pub langs: Vec<Lang>,
    pub wallpaper: String,
    pub env: Vec<Item>,
    pub path: Vec<String>,
    pub power: Vec<(String, String, u32, Option<u32>)>,
    pub start: Vec<Start>,
    pub dns: Option<Dns>,
    pub winget: Vec<String>,
    pub programs: Vec<String>,
    pub junk: Vec<String>,
    pub taskband: Vec<Item>,
    pub wifi: u64,
    pub drivers: u64,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Start {
    pub name: String,
    pub a: String,
    pub v: String,
    pub task: String,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Dns {
    pub ips: Vec<std::net::IpAddr>,
    pub kit: String,
    pub doh: bool,
}

fn profile_text(file: &Path) -> Option<String> {
    let mut b = vec![];
    if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        File::open(file).ok()?.take(MAX_TEXT + 1).read_to_end(&mut b).ok()?;
    } else {
        let mut z = zip::ZipArchive::new(File::open(file).ok()?).ok()?;
        z.by_name("profile.json").ok()?.take(MAX_TEXT + 1).read_to_end(&mut b).ok()?;
    }
    (b.len() as u64 <= MAX_TEXT).then(|| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string())
}
pub fn read(file: &Path) -> Result<Profile> {
    let v: Value = profile_text(file).and_then(|t| serde_json::from_str(&t).ok()).ok_or_else(|| Error::new(BAD))?;
    if v["app"] != "WinTweaker" {
        return Err(Error::new(BAD));
    }
    let format = v["format"].as_i64().unwrap_or(0);
    if format > 2 {
        return Err(Error::new("Збереження зроблено новішою версією WinTweakOptimizer. Оновіть програму."));
    }
    let win = crate::os::system32("").parent().unwrap().to_path_buf();
    // Назви й підписи показуються людині: без переносів і надміру
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).take(300).collect::<String>();
    let text = |k: &str| clean(v[k].as_str().unwrap_or(""));
    let texts = |k: &str| list(&v[k]).iter().filter_map(|x| x.as_str().map(clean)).take(5000).collect::<Vec<_>>();
    let items = |k: &str| list(&v[k]).into_iter().filter_map(|x| serde_json::from_value::<Item>(x).ok()).collect::<Vec<_>>();
    let mut p = Profile {
        file: file.into(),
        parts: if format == 0 { vec!["tweaks".into()] } else { texts("parts") },
        os: text("os"),
        build: v["build"].as_u64().unwrap_or(0) as u32,
        pc: text("pc"),
        hw: text("hw"),
        created: text("created"),
        home: text("home"),
        zone: text("zone"),
        langs: sys::read_langs(&v["langs"]),
        wallpaper: Some(text("wallpaper")).filter(|w| validate::wallpaper(w)).unwrap_or_default(),
        winget: texts("winget").into_iter().filter(|i| validate::package_id(i)).collect(),
        programs: texts("programs"),
        junk: texts("junk"),
        wifi: v["wifi"].as_u64().unwrap_or(0),
        drivers: v["drivers"].as_u64().unwrap_or(0),
        ..Default::default()
    };
    for t in texts("tweaks") {
        let id = tweaks::old_id(&t).to_string();
        if !p.tweaks.contains(&id) {
            p.tweaks.push(id);
        }
    }
    let all = items("person");
    // У версії 2.1 змінні середовища лежали серед звичок
    p.env = items("env").into_iter().chain(all.iter().filter(|i| i.p.eq_ignore_ascii_case(r"HKCU\Environment")).cloned()).filter(validate::env).collect();
    p.person = all.into_iter().filter(|i| validate::person(i, &win)).collect();
    let dirs = match &v["path"] {
        Value::String(s) => s.split(';').map(str::to_string).collect(),
        x => list(x).iter().filter_map(|d| d.as_str().map(str::to_string)).collect::<Vec<_>>(),
    };
    for d in dirs.iter().map(|d| d.trim()).filter(|d| validate::path_dir(d)) {
        if !p.path.iter().any(|x| x.eq_ignore_ascii_case(d)) {
            p.path.push(d.into());
        }
    }
    if (!p.env.is_empty() || !p.path.is_empty()) && !p.parts.iter().any(|x| x == "env") {
        p.parts.push("env".into());
    }
    let num = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
    for q in list(&v["power"]) {
        if let Some((s, n)) = POWER.iter().find(|x| q["s"] == x.0 && q["n"] == x.1)
            && let Some(ac) = num(&q["ac"])
        {
            p.power.push((s.to_string(), n.to_string(), ac, num(&q["dc"])));
        }
    }
    let field = |q: &Value, k: &str| clean(q[k].as_str().unwrap_or(""));
    p.start = list(&v["start"]).iter().take(1000).map(|q| Start { name: field(q, "name"), a: field(q, "a"), v: field(q, "v"), task: field(q, "task") }).collect();
    p.dns = list(&v["dns"]).first().and_then(|q| {
        let ips = dns::split(&format!("{} {}", field(q, "v4"), field(q, "v6")));
        // Назві набору віримо, лише якщо й адреси його
        let kit = dns::KITS.iter().find(|k| q["kit"] == k.id && k.v4.first().and_then(|s| s.parse().ok()) == ips.first().copied() && k.has(&ips));
        (!ips.is_empty()).then(|| Dns { ips, kit: kit.map_or("", |k| k.id).into(), doh: q["doh"] == true })
    });
    let tb = validate::taskband();
    p.taskband = items("taskband")
        .into_iter()
        .filter(|i| i.p.eq_ignore_ascii_case(&tb) && validate::TASKBAND.contains(&i.n.as_str()) && ["Binary", "DWord"].contains(&i.k.as_str()) && from_item(i).is_some())
        .collect();
    Ok(p)
}
/// Розгортає частину архіву в закриту теку. Чужий архів не запише файл деінде й не заповнить диска
pub fn extract(ctx: &Ctx, file: &Path, prefix: &str) -> Result<TempDir> {
    let to = ctx.temp("open")?;
    let f = File::open(file)?;
    extract_to(f, prefix, &to.0, if prefix.starts_with("drivers") { 8 << 30 } else { 128 << 20 })?;
    Ok(to)
}
#[doc(hidden)]
pub fn extract_to(f: impl Read + Seek, prefix: &str, to: &Path, limit: u64) -> Result<()> {
    let bad = || Error::new("файл збереження завеликий або зіпсований");
    let mut z = zip::ZipArchive::new(f).map_err(|_| Error::new(BAD))?;
    let mut left = limit;
    let mut buf = vec![0u8; 1 << 20];
    if z.len() > 200_000 {
        return Err(bad());
    }
    for i in 0..z.len() {
        let mut e = z.by_index(i).map_err(|_| bad())?;
        let name = e.name().map_err(|_| bad())?.replace('\\', "/");
        if !name.starts_with(prefix) || name.ends_with('/') || e.is_symlink() {
            continue;
        }
        // Лише звичайні назви: без «..», дисків, потоків і назв пристроїв
        let parts: Vec<&str> = name.split('/').collect();
        if parts.iter().any(|p| p.is_empty() || p.chars().all(|c| c == '.' || c == ' ') || p.contains([':', '*', '?', '"', '<', '>', '|']) || p.chars().any(|c| c.is_control()) || device(p)) {
            continue;
        }
        let path = parts.iter().fold(to.to_path_buf(), |a, p| a.join(p));
        fs::create_dir_all(path.parent().unwrap())?;
        let mut out = File::create(&path)?;
        // Рахуємо справжні байти, а не обіцяні в заголовку
        loop {
            let n = e.read(&mut buf).map_err(|_| bad())?;
            if n == 0 {
                break;
            }
            left = left.checked_sub(n as u64).ok_or_else(bad)?;
            out.write_all(&buf[..n])?;
        }
    }
    Ok(())
}
fn device(p: &str) -> bool {
    let s = p.split('.').next().unwrap_or("").trim().to_uppercase();
    ["CON", "PRN", "AUX", "NUL"].contains(&s.as_str()) || ((s.starts_with("COM") || s.starts_with("LPT")) && s.len() == 4 && s.as_bytes()[3].is_ascii_digit())
}
