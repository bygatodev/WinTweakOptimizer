//! Дрібніші сторінки: вибір вигляду, пауза оновлень, профіль «Гра», що будить ПК, час запуску, історія.
//! Усе, що міняє значення, спершу записує попереднє й повертається через `undo`.
use crate::engine::{self, St};
use crate::os::good;
use crate::reg::Data;
use crate::tweaks::{self, Pc};
use crate::{Ctx, Error, Result, Step, sys};
use serde::Serialize;
use serde_json::Value;

const ADV: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const START: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Start";

// ---------- Вибір з кількох ----------
/// Від якої збірки це є в Windows
#[derive(Clone, Copy, PartialEq)]
enum From {
    /// Оновлення осені 2026
    Autumn,
    Build(u32, u32),
}
#[derive(Serialize)]
pub struct Choice {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    /// Назва, значення. Перше: звичайне для Windows
    pub options: &'static [(&'static str, u32)],
    #[serde(skip)]
    key: &'static str,
    #[serde(skip)]
    value: &'static str,
    #[serde(skip)]
    from: From,
}
pub static CHOICES: [Choice; 7] = [
    Choice {
        id: "taskpos",
        name: "Де стоїть панель завдань",
        desc: "Знизу, згори чи збоку.",
        options: &[("Знизу", 3), ("Згори", 1), ("Ліворуч", 0), ("Праворуч", 2)],
        key: ADV,
        value: "TaskbarLocation",
        from: From::Autumn,
    },
    Choice {
        id: "tasksize", name: "Висота панелі завдань", desc: "Мала лишає більше місця вікнам.", options: &[("Звичайна", 0), ("Мала", 1)], key: ADV, value: "TaskbarSize", from: From::Autumn
    },
    Choice {
        id: "taskicons",
        name: "Малі кнопки на панелі",
        desc: "Менші значки, щоб умістилося більше програм.",
        options: &[("Коли не вміщуються", 2), ("Завжди", 0), ("Ніколи", 1)],
        key: ADV,
        value: "IconSizePreference",
        from: From::Build(26100, 4484),
    },
    Choice {
        id: "mmglom",
        name: "Кнопки на інших екранах",
        desc: "Чи збирати вікна однієї програми в одну кнопку на другому й наступних екранах.",
        options: &[("Збирати завжди", 0), ("Коли тісно", 1), ("Не збирати", 2)],
        key: ADV,
        value: "MMTaskbarGlomLevel",
        from: From::Build(10240, 0),
    },
    Choice {
        id: "startsize",
        name: "Розмір Пуску",
        desc: "Автоматично залежить від екрана.",
        options: &[("Автоматично", 0), ("Малий", 1), ("Великий", 2)],
        key: START,
        value: "StartMenuSize",
        from: From::Autumn,
    },
    Choice {
        id: "startall",
        name: "Усі програми в Пуску",
        desc: "Як показувати повний перелік.",
        options: &[("За категоріями", 0), ("Сіткою", 1), ("Списком", 2)],
        key: START,
        value: "AllAppsViewMode",
        from: From::Build(26100, 7171),
    },
    Choice {
        id: "altf4",
        name: "Що пропонує Alt+F4 на столі",
        desc: "Яку дію вибрано наперед у вікні вимкнення.",
        options: &[("Вимкнути", 2), ("Перезавантажити", 4), ("Сон", 16), ("Вийти", 1), ("Змінити користувача", 256)],
        key: ADV,
        value: "Start_PowerButtonAction",
        from: From::Build(10240, 0),
    },
];
impl Choice {
    fn fits(&self, ctx: &Ctx) -> bool {
        match self.from {
            From::Autumn => ctx.win.autumn(),
            From::Build(b, u) => (ctx.win.build, ctx.win.ubr) >= (b, u),
        }
    }
}
/// Налаштування й номер вибраного; -1: щось своє
pub fn choices(ctx: &Ctx) -> Vec<(&'static Choice, i32)> {
    CHOICES
        .iter()
        .filter(|c| c.fits(ctx))
        .map(|c| {
            let now = ctx.reg.dword(c.key, c.value);
            (c, now.map_or(0, |n| c.options.iter().position(|o| o.1 == n).map_or(-1, |i| i as i32)))
        })
        .collect()
}
pub fn choose(ctx: &Ctx, id: &str, n: usize) -> Result<()> {
    let c = CHOICES.iter().find(|c| c.id == id && c.fits(ctx)).ok_or_else(|| Error::new("Такого налаштування тут немає."))?;
    let o = c.options.get(n).ok_or_else(|| Error::new("Невідомий вибір."))?;
    engine::save_vals(ctx, &format!("choice_{id}"), &[(c.key.into(), c.value)])?;
    ctx.reg.set(c.key, c.value, &Data::Dword(o.1))?;
    ctx.write_log(&format!("{}: {}", c.name, o.0));
    Ok(())
}

// ---------- Пауза оновлень ----------
const WU: &str = r"HKLM\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings";
const PAUSE: [&str; 6] =
    ["PauseUpdatesStartTime", "PauseUpdatesExpiryTime", "PauseFeatureUpdatesStartTime", "PauseFeatureUpdatesEndTime", "PauseQualityUpdatesStartTime", "PauseQualityUpdatesEndTime"];
pub const DAYS: [u32; 4] = [7, 14, 35, 90];
/// Час за Гринвічем, як його пише сама Windows
pub fn iso(secs: u64) -> String {
    let (days, s) = ((secs / 86400) as i64, secs % 86400);
    // Григоріанський календар від 1 березня нульового року
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{:02}T{:02}:{:02}:{:02}Z", doy - (153 * mp + 2) / 5 + 1, s / 3600, s / 60 % 60, s % 60)
}
fn unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs()
}
/// До якого дня діє пауза. Порожньо: паузи немає
pub fn paused(ctx: &Ctx) -> String {
    ctx.reg.text(WU, PAUSE[1]).filter(|t| t.as_str() > iso(unix()).as_str() && t.is_ascii() && t.len() >= 10).map(|t| t[..10].to_string()).unwrap_or_default()
}
/// `days` 0: зняти паузу
pub fn pause(ctx: &Ctx, days: u32) -> Result<()> {
    if days == 0 {
        // Зняти означає «нехай оновлюється», а не «верни попередню паузу»
        PAUSE.iter().try_for_each(|n| ctx.reg.delete(WU, n))?;
        if engine::has_saved(ctx, "pause") {
            // Записане до нас стосувалося лише самих дат і межі
            engine::undo_vals(ctx, "pause", r"HKLM\SOFTWARE\Microsoft\WindowsUpdate", "", "DWord")?;
            PAUSE.iter().try_for_each(|n| ctx.reg.delete(WU, n))?;
        }
        ctx.write_log("Паузу оновлень знято");
        return Ok(());
    }
    if !DAYS.contains(&days) {
        return Err(Error::new("Невідомий строк."));
    }
    let mut all: Vec<(String, &str)> = PAUSE.iter().map(|n| (WU.to_string(), *n)).collect();
    all.push((WU.into(), "FlightSettingsMaxPauseDays"));
    engine::save_vals(ctx, "pause", &all)?;
    let (from, to) = (iso(unix()), iso(unix() + days as u64 * 86400));
    for p in PAUSE.chunks(2) {
        ctx.reg.set(WU, p[0], &Data::Str(from.clone()))?;
        ctx.reg.set(WU, p[1], &Data::Str(to.clone()))?;
    }
    if days > 35 {
        // Без цього Windows обрізає паузу до пʼяти тижнів
        ctx.reg.set(WU, "FlightSettingsMaxPauseDays", &Data::Dword(days))?;
    }
    ctx.write_log(&format!("Оновлення призупинено на {days} днів"));
    Ok(())
}

// ---------- Профіль «Гра» ----------
/// Лише те, що діє одразу й повертається без перезавантаження
pub const FOCUS: [&str; 7] = ["o_gamemode", "o_gamenotify", "o_gamedvr", "o_ultimate", "o_usb", "r_ducking", "u_quiet"];
pub fn focus_on(ctx: &Ctx) -> bool {
    ctx.state().opts.get("focus").is_some_and(|v| v.is_array())
}
/// Вмикає лише те, чого ще немає, і запамʼятовує саме це: «Звичайний» поверне рівно стільки ж
pub fn focus(ctx: &Ctx, on: bool, step: &Step) -> Vec<String> {
    let all = tweaks::for_this_pc(ctx);
    let mut bad = vec![];
    if on {
        if focus_on(ctx) {
            return bad;
        }
        let pc: Pc = sys::hardware(ctx).pc(ctx);
        let todo: Vec<_> = all.iter().filter(|t| FOCUS.contains(&t.id.as_str()) && engine::test(ctx, t) == St::Off && !tweaks::skip(ctx, &pc, t)).collect();
        let ids: Vec<&str> = todo.iter().map(|t| t.id.as_str()).collect();
        // Спершу запис: обірвана зміна теж має повернутися
        if let Err(e) = ctx.state().save_opt("focus", ids) {
            return vec![e.0];
        }
        for (i, t) in todo.iter().enumerate() {
            let _ = step.go(&t.name, i as f64 / todo.len() as f64);
            if let Err(e) = engine::set(ctx, t, true) {
                bad.push(format!("{}: {e}", t.name));
            }
        }
        ctx.write_log("Профіль: Гра");
        return bad;
    }
    let ids: Vec<String> = ctx.state().opts.get("focus").map(crate::state::list).unwrap_or_default().iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
    for t in all.iter().filter(|t| ids.contains(&t.id) && FOCUS.contains(&t.id.as_str())) {
        let _ = step.go(&t.name, 0.5);
        // Людина могла вимкнути це сама ще під час гри
        if ctx.state().tweaks.contains_key(&t.id)
            && let Err(e) = engine::set(ctx, t, false)
        {
            bad.push(format!("{}: {e}", t.name));
        }
    }
    if bad.is_empty() {
        let mut s = ctx.state();
        s.opts.remove("focus");
        let _ = s.save();
        drop(s);
        ctx.write_log("Профіль: Звичайний");
    }
    bad
}

// ---------- Що будить компʼютер ----------
#[derive(Serialize, Default)]
pub struct Wake {
    /// Пристрої, яким дозволено будити
    pub on: Vec<String>,
    /// Ті, яким ми заборонили
    pub off: Vec<String>,
    /// Відповіді Windows дослівно: остання причина, таймери, хто не дає заснути
    pub last: String,
    pub timers: String,
    pub busy: String,
}
fn lines(t: &str) -> Vec<String> {
    t.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect()
}
fn banned(ctx: &Ctx) -> Vec<String> {
    crate::state::list(ctx.state().saved.get("wake").unwrap_or(&Value::Null)).iter().filter_map(|v| v.as_str().map(str::to_string)).collect()
}
/// Єдиний рядок «НЕМАЄ» мовою Windows пристроєм не є
fn armed(ctx: &Ctx) -> Result<Vec<String>> {
    let v = lines(&good("powercfg", ctx.os.tool("powercfg.exe", &["/devicequery", "wake_armed"])?, &[0])?.out);
    let all = lines(&ctx.os.tool("powercfg.exe", &["/devicequery", "wake_programmable"]).map(|o| o.out).unwrap_or_default());
    Ok(if v.len() == 1 && !all.is_empty() && !all.contains(&v[0]) { vec![] } else { v.into_iter().filter(|x| !["NONE", "НЕМАЄ", "НЕТ"].contains(&x.to_uppercase().as_str())).collect() })
}
pub fn wake(ctx: &Ctx) -> Result<Wake> {
    let raw = |a: &str| ctx.os.tool("powercfg.exe", &[a]).map(|o| lines(&o.out).join("\n")).unwrap_or_default();
    let on = armed(ctx)?;
    Ok(Wake { off: banned(ctx).into_iter().filter(|d| !on.contains(d)).collect(), on, last: raw("/lastwake"), timers: raw("/waketimers"), busy: raw("/requests") })
}
pub fn wake_set(ctx: &Ctx, name: &str, allow: bool) -> Result<()> {
    let mut off = banned(ctx);
    // Назва може бути лише зі свіжого переліку Windows або з нашого запису
    if !(if allow { off.contains(&name.to_string()) } else { armed(ctx)?.iter().any(|d| d == name) }) {
        return Err(Error::new("Такого пристрою вже немає. Відкрийте вікно ще раз."));
    }
    if !allow && !off.contains(&name.to_string()) {
        off.push(name.into());
        let mut s = ctx.state();
        s.saved.insert("wake".into(), off.clone().into());
        s.save()?;
    }
    good("powercfg", ctx.os.tool("powercfg.exe", &[if allow { "/deviceenablewake" } else { "/devicedisablewake" }, name])?, &[0])?;
    if allow {
        off.retain(|d| d != name);
        let mut s = ctx.state();
        if off.is_empty() {
            s.saved.remove("wake")
        } else {
            s.saved.insert("wake".into(), off.into())
        };
        s.save()?;
    }
    ctx.write_log(&format!("{name}: {}", if allow { "може будити ПК" } else { "більше не будить ПК" }));
    Ok(())
}

// ---------- Скільки триває запуск ----------
#[derive(Serialize, Default, Debug)]
pub struct Boot {
    /// Останні запуски: коли, мс
    pub boots: Vec<(String, u64)>,
    /// Що їх затримувало: файл, назва, мс
    pub slow: Vec<(String, String, u64)>,
}
pub fn boot(ctx: &Ctx, step: &Step) -> Result<Boot> {
    // Windows пише сюди лише повільні запуски й лише програми, що затримали їх понад звичайне
    const CODE: &str = r"$log='Microsoft-Windows-Diagnostics-Performance/Operational'
function Get-Rows($id,$n){@(Get-WinEvent -FilterHashtable @{LogName=$log;Id=$id;StartTime=(Get-Date).AddDays(-60)} -MaxEvents $n -ErrorAction SilentlyContinue)|ForEach-Object{$h=@{t=$_.TimeCreated.ToString('yyyy-MM-dd HH:mm')};foreach($d in ([xml]$_.ToXml()).Event.EventData.Data){$h[[string]$d.Name]=[string]$d.'#text'};$h}}
$b=@(Get-Rows 100 10|ForEach-Object{@{k='boot';t=$_.t;n='';f='';ms=[long]$_.BootTime}})
$a=@(Get-Rows 101 200|ForEach-Object{@{k='app';t=$_.t;n=[string]$_.Name;f=[string]$_.FriendlyName;ms=[long]$_.TotalTime}})
ConvertTo-Json -Compress -InputObject @($b+$a)";
    Ok(boot_from(&sys::ask(ctx, CODE, &[], step)?))
}
fn boot_from(rows: &[Value]) -> Boot {
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let mut b = Boot::default();
    let mut m: std::collections::BTreeMap<String, (String, u64, u64)> = Default::default();
    for r in rows {
        let ms = r["ms"].as_u64().unwrap_or(0);
        if ms == 0 {
            continue;
        }
        if r["k"] == "boot" {
            b.boots.push((s(r, "t"), ms));
        } else {
            let e = m.entry(s(r, "n").to_lowercase()).or_insert_with(|| (s(r, "f"), 0, 0));
            e.1 += ms;
            e.2 += 1;
        }
    }
    b.slow = m.into_iter().filter(|x| !x.0.is_empty()).map(|(f, (n, sum, k))| (f, n, sum / k)).collect();
    b.slow.sort_by_key(|x| std::cmp::Reverse(x.2));
    b.slow.truncate(40);
    b
}

// ---------- Історія ----------
/// Коли, що, чи це помилка. Найновіше перше
pub fn history(ctx: &Ctx, max: usize) -> Vec<(String, String, bool)> {
    let t = std::fs::read(&ctx.log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    t.lines()
        .rev()
        .filter_map(|l| {
            let (t, x) = l.trim_start_matches('\u{feff}').split_once("  ")?;
            (t.len() == 19 && t.as_bytes()[4] == b'-').then(|| {
                let low = x.to_lowercase();
                (t[..16].to_string(), x.trim().to_string(), ["частково", "не вдалося", "помилка", "не вийшло"].iter().any(|w| low.contains(w)))
            })
        })
        .take(max)
        .collect()
}

// ---------- Повернути ----------
/// Що змінено тут і ще не повернуто: ключ і назва для людини
pub fn undos(ctx: &Ctx) -> Vec<(String, String)> {
    let s = ctx.state();
    let mut v: Vec<(String, String)> = CHOICES.iter().filter(|c| s.saved.contains_key(&format!("choice_{}", c.id))).map(|c| (format!("choice_{}", c.id), c.name.to_string())).collect();
    for (k, n) in [("pause", "Пауза оновлень"), ("menu_cu", "Пункти меню правої кнопки"), ("menu_lm", "Пункти меню правої кнопки, для всіх"), ("wake", "Пристрої, що будять ПК")]
    {
        if s.saved.contains_key(k) {
            v.push((k.into(), n.into()));
        }
    }
    if s.saved.contains_key("defrag_plan") {
        v.push(("defrag_plan".into(), "Щотижнева оптимізація дисків".into()));
    }
    v
}
pub fn undo(ctx: &Ctx, key: &str) -> Result<()> {
    let known = undos(ctx).into_iter().find(|u| u.0 == key).ok_or_else(|| Error::new("Це вже повернуто."))?;
    match key {
        "pause" => engine::undo_vals(ctx, key, r"HKLM\SOFTWARE\Microsoft\WindowsUpdate", "", "DWord")?,
        "menu_lm" => engine::undo_vals(ctx, key, r"HKLM\SOFTWARE\Classes", "", "String")?,
        "wake" => banned(ctx).iter().try_for_each(|d| wake_set(ctx, d, true))?,
        "defrag_plan" => {
            let on = ctx.state().saved.get(key).and_then(Value::as_bool).unwrap_or(true);
            ctx.os.task_enable(crate::volumes::PLAN, on)?;
            engine::clear_saved(ctx, key)?;
        }
        _ => engine::undo_vals(ctx, key, r"HKCU\Software", "", "DWord")?,
    }
    ctx.write_log(&format!("Повернуто: {}", known.1));
    Ok(())
}
pub fn undo_all(ctx: &Ctx) -> Vec<String> {
    let mut bad: Vec<String> = undos(ctx).into_iter().filter_map(|(k, n)| undo(ctx, &k).err().map(|e| format!("{n}: {e}"))).collect();
    // Самі налаштування профілю вже повернуто разом з усіма
    let mut s = ctx.state();
    if s.opts.remove("focus").is_some()
        && let Err(e) = s.save()
    {
        bad.push(e.0);
    }
    bad
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dates() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(951_782_399), "2000-02-28T23:59:59Z");
        assert_eq!(iso(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso(1_798_588_800), "2026-12-30T00:00:00Z");
    }
    #[test]
    fn choices_are_sane() {
        for c in &CHOICES {
            let mut v: Vec<_> = c.options.iter().map(|o| o.1).collect();
            v.sort();
            v.dedup();
            assert!(v.len() == c.options.len() && v.len() > 1, "{}", c.id);
        }
        for f in FOCUS {
            let t = tweaks::ALL.iter().find(|t| t.id == f).unwrap_or_else(|| panic!("{f}"));
            assert!(t.restart.is_empty(), "{f} діє лише після перезапуску");
        }
    }
    #[test]
    fn boot_rows() {
        let v: Vec<Value> = serde_json::from_str(
            r#"[{"k":"boot","t":"2026-12-29 08:00","ms":23000},{"k":"app","n":"Steam.exe","f":"Steam","ms":2000},{"k":"app","n":"steam.exe","f":"Steam","ms":4000},{"k":"app","n":"","ms":5}]"#,
        )
        .unwrap();
        let b = boot_from(&v);
        assert_eq!(b.boots, [("2026-12-29 08:00".to_string(), 23000)]);
        assert_eq!(b.slow, [("steam.exe".to_string(), "Steam".to_string(), 3000)]);
    }
}
