//! Відновлення з файла. Перед кожною зміною записує, як було, тож усе скасовується однією кнопкою.
use crate::engine::clear_saved;
use crate::reg::Data;
use crate::save::{PINS, Profile, START_BIN, extract, from_item};
use crate::state::{RegRec, list};
use crate::sys::{self, read_langs};
use crate::validate::{self, Item};
use crate::{CANCELLED, Ctx, Error, Result, Step, dns, now, startup, tweaks, vault};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const DESK: &str = r"HKCU\Control Panel\Desktop";
const ENV: &str = r"HKCU\Environment";
/// Драйвери першими: без них на чистій Windows може не бути ні Wi-Fi, ні мережі для DNS
pub const ORDER: [(&str, &str); 8] = [
    ("drivers", "драйвери"),
    ("person", "вигляд і звички"),
    ("env", "змінні середовища"),
    ("power", "живлення"),
    ("start", "автозавантаження"),
    ("wifi", "мережі Wi-Fi"),
    ("dns", "DNS"),
    ("pins", "закріплене"),
];

/// Змінює запис про стан до відновлення й одразу зберігає його на диск
fn record(ctx: &Ctx, f: impl FnOnce(&mut serde_json::Map<String, Value>)) -> Result<()> {
    let mut s = ctx.state();
    let r = s.saved.entry("restore").or_insert_with(|| json!({ "t": now(false), "reg": [], "power": [], "tasks": [], "zone": "", "wall": "" }));
    if !r.is_object() {
        *r = json!({ "t": now(false) });
    }
    f(r.as_object_mut().unwrap());
    s.save()
}
fn push(r: &mut serde_json::Map<String, Value>, key: &str, add: Vec<Value>) {
    let mut v = list(r.get(key).unwrap_or(&Value::Null));
    v.extend(add);
    r.insert(key.into(), Value::Array(v));
}
fn remember(ctx: &Ctx, items: &[(String, String)]) -> Result<()> {
    let have: Vec<String> = {
        let s = ctx.state();
        list(&s.saved.get("restore").map(|r| r["reg"].clone()).unwrap_or(Value::Null))
            .iter()
            .map(|q| format!("{}|{}", q["p"].as_str().unwrap_or(""), q["n"].as_str().unwrap_or("")).to_lowercase())
            .collect()
    };
    let mut add = vec![];
    for (p, n) in items {
        if !have.contains(&format!("{p}|{n}").to_lowercase()) {
            add.push(serde_json::to_value(RegRec::of(p, n, ctx.reg.try_get(p, n)?.as_ref())).unwrap());
        }
    }
    record(ctx, |r| push(r, "reg", add))
}

pub struct Run<'a> {
    pub p: &'a Profile,
    pub pass: String,
    /// Чи відновлюються й самі перемикачі: тоді їхні значення вирішують вони
    pub by_tweaks: bool,
    pub after_drivers: bool,
    pub wait_net: bool,
    pub notes: Vec<String>,
}

impl Run<'_> {
    pub fn part(&mut self, ctx: &Ctx, part: &str, step: &Step) -> Result<()> {
        match part {
            "person" => self.person(ctx)?,
            "env" => self.env(ctx)?,
            "power" => self.power(ctx)?,
            "start" => self.start(ctx)?,
            "dns" => self.dns(ctx, step)?,
            "wifi" => self.wifi(ctx, step)?,
            "drivers" => {
                let x = extract(ctx, &self.p.file, "drivers/")?;
                let o = ctx.os.tool_step("pnputil.exe", &["/add-driver", &format!(r"{}\drivers\*.inf", x.0.display()), "/subdirs", "/install"], step)?;
                if ![0, 259, 3010, 1641].contains(&o.code) {
                    return Err(Error::new(format!("pnputil: {}. Частина драйверів могла не підійти цьому ПК.", o.code)));
                }
            }
            "pins" => self.pins(ctx)?,
            _ => return Err(Error::new("невідома частина")),
        }
        ctx.write_log(&format!("Повернуто з файла: {part}"));
        Ok(())
    }
    fn person(&mut self, ctx: &Ctx) -> Result<()> {
        let mine: Vec<String> = if self.by_tweaks { tweaks::ALL.iter().flat_map(|t| &t.reg).map(|r| format!("{}|{}", r.path, r.name).to_lowercase()).collect() } else { vec![] };
        // Панель завдань і Пуск у Windows 10 та 11 різні: чуже для цієї версії не пишемо
        let alien = self.p.build > 0 && (self.p.build >= 22000) != ctx.win.is11();
        const BAR: [&str; 6] = ["taskbar", "start_", "showtaskview", "showcortana", "showcopilot", "mmtaskbar"];
        let items: Vec<&Item> = self
            .p
            .person
            .iter()
            .filter(|i| {
                let (p, n) = (i.p.to_lowercase(), i.n.to_lowercase());
                !mine.contains(&format!("{p}|{n}"))
                    && !(alien && p.ends_with(r"\currentversion\explorer\advanced") && BAR.iter().any(|b| n.starts_with(b)))
                    // Розкладки поставить сама Windows за переліком мов
                    && !(!self.p.langs.is_empty() && p.starts_with(r"hkcu\keyboard layout\") && !p.ends_with(r"\toggle"))
            })
            .collect();
        remember(ctx, &items.iter().map(|i| (i.p.clone(), i.n.clone())).collect::<Vec<_>>())?;
        let (zone, wall) = (sys::zone(ctx), ctx.reg.text(DESK, "WallPaper").unwrap_or_default());
        record(ctx, |r| {
            for (k, v) in [("zone", &zone), ("wall", &wall)] {
                if r.get(k).and_then(Value::as_str).unwrap_or("").is_empty() {
                    r.insert(k.into(), v.as_str().into());
                }
            }
        })?;
        let mut bad = 0;
        for i in items {
            if from_item(i).is_none_or(|d| ctx.reg.set(&i.p, &i.n, &d).is_err()) {
                bad += 1;
            }
        }
        if !self.p.langs.is_empty() && !ctx.user.other {
            let was = json!(sys::langs(ctx));
            record(ctx, |r| {
                r.entry("langs").or_insert(was);
            })?;
            if let Err(e) = sys::set_langs(ctx, &self.p.langs) {
                self.notes.push(format!("Мови й розкладки не повернулися: {e}"));
            }
        }
        if !self.p.zone.is_empty() && self.p.zone != zone && sys::set_zone(ctx, &self.p.zone).is_err() {
            bad += 1;
        }
        if !self.p.wallpaper.is_empty() {
            let x = extract(ctx, &self.p.file, "wallpaper")?;
            let to = ctx.user.folder(&ctx.reg, "My Pictures");
            own_dir(&to)?;
            let to = to.join(format!("WinTweakOptimizer {}", self.p.wallpaper));
            fs::copy(x.0.join(&self.p.wallpaper), &to)?;
            let t = to.display().to_string();
            // Чужому сеансу шпалери одразу не поставити: Windows візьме їх із реєстру під час входу
            if ctx.user.other {
                remember(ctx, &[(DESK.into(), "WallPaper".into())])?;
                ctx.reg.set(DESK, "WallPaper", &Data::Str(t))?;
            } else {
                ctx.os.wallpaper(&t);
            }
        }
        ctx.os.notify("ImmersiveColorSet");
        ctx.os.notify("intl");
        if bad > 0 { Err(Error::new(format!("Не записалося значень: {bad}"))) } else { Ok(()) }
    }
    fn env(&mut self, ctx: &Ctx) -> Result<()> {
        let env: Vec<&Item> = self.p.env.iter().filter(|i| validate::env(i)).collect();
        let mut keys: Vec<(String, String)> = env.iter().map(|i| (ENV.into(), i.n.clone())).collect();
        keys.push((ENV.into(), "Path".into()));
        remember(ctx, &keys)?;
        for i in env {
            if let Some(d) = from_item(i) {
                ctx.reg.set(ENV, &i.n, &d)?;
            }
        }
        let now = ctx.reg.text(ENV, "Path").unwrap_or_default();
        let low = |s: &str| s.trim_end_matches('\\').to_lowercase();
        let have: Vec<String> = now.split(';').map(low).collect();
        let add: Vec<&str> = self.p.path.iter().map(String::as_str).filter(|d| validate::path_dir(d) && !have.contains(&low(d))).collect();
        if !add.is_empty() {
            let all: Vec<&str> = [now.trim_end_matches(';')].into_iter().filter(|s| !s.is_empty()).chain(add).collect();
            ctx.reg.set(ENV, "Path", &Data::Expand(all.join(";")))?;
        }
        ctx.os.notify("Environment");
        Ok(())
    }
    fn power(&mut self, ctx: &Ctx) -> Result<()> {
        let g = ctx.os.schemes().into_iter().find(|s| s.active).map(|s| s.guid).ok_or_else(|| Error::new("немає діючої схеми живлення"))?;
        let have = {
            let s = ctx.state();
            list(&s.saved.get("restore").map(|r| r["power"].clone()).unwrap_or(Value::Null))
        };
        let (mut add, mut todo) = (vec![], vec![]);
        for q in &self.p.power {
            // Кришки, наприклад, на цьому ПК може не бути
            let Some((a, d)) = ctx.os.power_get(&g, &q.0, &q.1) else { continue };
            todo.push(q);
            if !have.iter().any(|h| h["g"] == g.as_str() && h["s"] == q.0.as_str() && h["n"] == q.1.as_str()) {
                add.push(json!({ "g": g, "s": q.0, "n": q.1, "ac": a, "dc": d }));
            }
        }
        record(ctx, |r| push(r, "power", add))?;
        let bad = todo.iter().filter(|q| ctx.os.power_set(&g, &q.0, &q.1, Some(q.2), q.3).is_err()).count();
        if bad > 0 { Err(Error::new(format!("не записалося параметрів: {bad} з {}", todo.len()))) } else { Ok(()) }
    }
    fn start(&mut self, ctx: &Ctx) -> Result<()> {
        let have = startup::items(ctx);
        let mut gone = 0;
        for i in &self.p.start {
            // Лише те, що тут є: запис про відсутню програму чи завдання не потрібен
            if !i.task.is_empty() {
                let Some(p) = validate::task_path(&i.task) else { continue };
                match ctx.os.tasks(&p).first() {
                    None => gone += 1,
                    Some(t) if t.enabled => {
                        record(ctx, |r| push(r, "tasks", vec![p.as_str().into()]))?;
                        ctx.os.task_enable(&p, false)?;
                    }
                    _ => {}
                }
            } else {
                match have.iter().find(|x| x.task.is_empty() && x.approved.eq_ignore_ascii_case(&i.a) && x.value.eq_ignore_ascii_case(&i.v)) {
                    None => gone += 1,
                    Some(x) if x.on => {
                        remember(ctx, &[(x.approved.clone(), x.value.clone())])?;
                        startup::set(ctx, x, false)?;
                    }
                    _ => {}
                }
            }
        }
        if gone > 0 {
            self.notes.push(format!("Програм автозавантаження, яких тут іще немає: {gone}. Коли встановите їх, відкрийте файл ще раз."));
        }
        Ok(())
    }
    fn dns(&mut self, ctx: &Ctx, step: &Step) -> Result<()> {
        let Some(d) = &self.p.dns else { return Ok(()) };
        if self.wait_net {
            wait(30, step, || !dns::now(ctx, false).is_empty())?;
        }
        if d.kit.is_empty() { dns::set(ctx, &d.ips, "") } else { dns::set_kit(ctx, &d.kit, d.doh) }
    }
    fn wifi(&mut self, ctx: &Ctx, step: &Step) -> Result<()> {
        // Після драйверів адаптер зʼявляється не одразу
        if !wait(if self.after_drivers { 40 } else { 3 }, step, || ctx.os.adapters().iter().any(|a| a.wifi && a.physical))? {
            return Err(Error::new("Windows не бачить адаптера Wi-Fi. Встановіть його драйвер і відкрийте файл ще раз"));
        }
        let x = extract(ctx, &self.p.file, "wifi.bin")?;
        let text = vault::unlock(&fs::read(x.0.join("wifi.bin"))?, &self.pass).ok_or_else(|| Error::new("пароль не підійшов"))?;
        let v: Value = serde_json::from_str(&text).map_err(|_| Error::new("перелік мереж зіпсований"))?;
        let all: Vec<String> = list(&v).iter().filter_map(|p| p.as_str().map(str::to_string)).collect();
        let mut bad = 0;
        for (i, p) in all.iter().enumerate() {
            let f = x.0.join(format!("p{i}.xml"));
            fs::write(&f, p)?;
            if !ctx.os.tool("netsh.exe", &["wlan", "add", "profile", &format!("filename={}", f.display()), "user=all"]).is_ok_and(|o| o.code == 0) {
                bad += 1;
            }
        }
        if bad > 0 { Err(Error::new(format!("Не додалося мереж: {bad} з {}. Перевірте, чи ввімкнено Wi-Fi.", all.len()))) } else { Ok(()) }
    }
    fn pins(&mut self, ctx: &Ctx) -> Result<()> {
        let x = extract(ctx, &self.p.file, "pins/")?;
        let to = ctx.user.roam.join(PINS);
        fs::create_dir_all(&to)?;
        own_dir(&to)?;
        for f in fs::read_dir(x.0.join("pins")).into_iter().flatten().flatten().filter(|f| f.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))) {
            if ctx.os.link(&f.path()).is_some_and(|(t, a)| validate::pin(&t, &a)) {
                fs::copy(f.path(), to.join(f.file_name()))?;
            } else {
                ctx.write_log(&format!("Ярлик пропущено: {}", f.file_name().to_string_lossy()));
            }
        }
        remember(ctx, &self.p.taskband.iter().map(|i| (i.p.clone(), i.n.clone())).collect::<Vec<_>>())?;
        for i in &self.p.taskband {
            if let Some(d) = from_item(i) {
                ctx.reg.set(&i.p, &i.n, &d)?;
            }
        }
        let sb: PathBuf = ctx.user.local.join(START_BIN);
        let new = x.0.join(r"pins\start2.bin");
        if let Some(d) = sb.parent().filter(|p| new.is_file() && p.is_dir()) {
            own_dir(d)?;
            // Попереднє беремо раз на відновлення: копія від давнішого вже нічого не варта
            let first = !ctx.state().saved.get("restore").is_some_and(|r| r["menu"] == true);
            if sb.is_file() && first {
                fs::copy(&sb, crate::state::with(&sb, ".wt"))?;
                record(ctx, |r| {
                    r.insert("menu".into(), true.into());
                })?;
            }
            ctx.os.kill("StartMenuExperienceHost.exe");
            fs::copy(&new, &sb)?;
        }
        Ok(())
    }
}
/// Ми пишемо з правами адміністратора, а теки людини вона могла замінити посиланням
fn own_dir(d: &std::path::Path) -> Result<()> {
    if crate::clean::leads_to_system(d) { Err(Error::new(format!("{} веде в системну теку", d.display()))) } else { Ok(()) }
}
fn wait(sec: u64, step: &Step, ready: impl Fn() -> bool) -> Result<bool> {
    let t = Instant::now();
    loop {
        if ready() {
            return Ok(true);
        }
        if step.stopped() {
            return Err(Error::new(CANCELLED));
        }
        if t.elapsed().as_secs() >= sec {
            return Ok(false);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Лише ті гілки, куди пише саме відновлення: файл стану могли підмінити в портативній теці
fn ours(p: &str) -> bool {
    let p = p.to_lowercase();
    let under = |b: &str| p == b || p.starts_with(&format!("{b}\\"));
    if p.contains("..") {
        return false;
    }
    under("hkcu\\environment")
        || under(&validate::taskband().to_lowercase())
        || validate::PERSON.iter().any(|b| p == b.0.to_lowercase())
        || ["hkcu", "hklm"].iter().any(|h| p.starts_with(&format!(r"{h}\software\microsoft\windows\currentversion\explorer\startupapproved\")))
}
pub fn undo(ctx: &Ctx) -> Result<()> {
    let Some(r) = ctx.state().saved.get("restore").filter(|r| r.is_object()).cloned() else { return Ok(()) };
    let mut bad = vec![];
    for q in list(&r["reg"]) {
        let Ok(q) = serde_json::from_value::<RegRec>(q) else { continue };
        if !ours(&q.p) {
            continue;
        }
        let done = if q.x { ctx.reg.delete(&q.p, &q.n) } else { q.data("String").ok_or_else(|| Error::new("запис зіпсований")).and_then(|d| ctx.reg.set(&q.p, &q.n, &d)) };
        if let Err(e) = done {
            bad.push(format!("{}\\{}: {e}", q.p, q.n));
        }
    }
    let all = ctx.os.schemes();
    let num = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
    for q in list(&r["power"]) {
        let (Some(g), Some(s), Some(n)) = (q["g"].as_str(), q["s"].as_str(), q["n"].as_str()) else { continue };
        if all.iter().any(|x| x.guid.eq_ignore_ascii_case(g))
            && crate::save::POWER.contains(&(s, n))
            && let Err(e) = ctx.os.power_set(g, s, n, num(&q["ac"]), num(&q["dc"]))
        {
            bad.push(e.0);
        }
    }
    for q in list(&r["tasks"]).iter().filter_map(|t| t.as_str().and_then(validate::task_path)) {
        if !ctx.os.tasks(&q).is_empty()
            && let Err(e) = ctx.os.task_enable(&q, true)
        {
            bad.push(e.0);
        }
    }
    let l = read_langs(&r["langs"]);
    if !l.is_empty()
        && let Err(e) = sys::set_langs(ctx, &l)
    {
        bad.push(format!("мови: {e}"));
    }
    if let Some(z) = r["zone"].as_str().filter(|z| !z.is_empty() && *z != sys::zone(ctx))
        && let Err(e) = sys::set_zone(ctx, z)
    {
        bad.push(e.0);
    }
    if r["menu"] == true {
        let sb = ctx.user.local.join(START_BIN);
        let old = crate::state::with(&sb, ".wt");
        if old.is_file() && sb.parent().is_some_and(|d| own_dir(d).is_ok()) {
            ctx.os.kill("StartMenuExperienceHost.exe");
            match fs::copy(&old, &sb) {
                Ok(_) => drop(fs::remove_file(&old)),
                Err(e) => bad.push(format!("меню Пуск: {e}")),
            }
        }
    }
    if let Some(w) = r["wall"].as_str().filter(|w| !w.is_empty() && !ctx.user.other) {
        ctx.os.wallpaper(w);
    }
    for a in ["ImmersiveColorSet", "Environment", "intl"] {
        ctx.os.notify(a);
    }
    if !bad.is_empty() {
        return Err(Error::new(bad.join("\n")));
    }
    clear_saved(ctx, "restore")?;
    ctx.write_log("Відновлення з файла скасовано");
    Ok(())
}
/// Теки з Path і змінні, що вели в стару теку людини, ведемо в нинішню
pub fn move_home(p: &mut Profile, home: &str) {
    let old = p.home.trim_end_matches('\\').to_string();
    if old.matches('\\').count() != 2 || old.eq_ignore_ascii_case(home) {
        return;
    }
    let fix = |s: &str| -> String {
        s.split(';')
            .map(|d| match d.get(..old.len()) {
                Some(h) if h.eq_ignore_ascii_case(&old) && matches!(d.as_bytes().get(old.len()), None | Some(b'\\')) => format!("{home}{}", &d[old.len()..]),
                _ => d.to_string(),
            })
            .collect::<Vec<_>>()
            .join(";")
    };
    for i in &mut p.env {
        if let Value::String(v) = &i.v {
            i.v = fix(v).into();
        }
    }
    p.path = p.path.iter().map(|d| fix(d)).collect();
}
