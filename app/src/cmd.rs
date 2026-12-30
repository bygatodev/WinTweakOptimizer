//! Команди, які може викликати вікно. Жодна не приймає шляху, гілки реєстру чи рядка команди:
//! лише ідентифікатори з наших переліків, номери показаних рядків і пароль, який вводить людина.
use crate::Mode;
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use wt_core::clean::{self, human};
use wt_core::engine::{self, St};
use wt_core::save::{self, Ask, Profile};
use wt_core::setup::{self, Place};
use wt_core::sys::{Driver, Hardware};
use wt_core::tools::TOOLS;
use wt_core::tweaks::{self, Tweak};
use wt_core::validate::{self, Item};
use wt_core::{Ctx, Error, Opened, Step, apps, autoclean, dns, drive, extras, hw, lang::tr, leftovers, live, net, perdisk, restore, shellmenu, special, startup, surface, sys, tools, update, volumes};

type Res<T> = Result<T, String>;

pub struct App {
    ctx: Arc<Ctx>,
    mode: Mode,
    portable: bool,
    here: PathBuf,
    moved: String,
    job: Mutex<Option<Step>>,
    /// Перевірка поверхні: лише читає, тож іде поруч з іншими діями
    scan: Mutex<Option<Step>>,
    ask_open: Mutex<Option<PathBuf>>,
    list: Mutex<Vec<Tweak>>,
    apps: Mutex<Vec<apps::App>>,
    drivers: Mutex<Vec<Driver>>,
    /// Програма, після якої шукаємо хвости, і що знайшли
    snap: Mutex<Option<leftovers::Snap>>,
    left: Mutex<Vec<leftovers::Left>>,
    profile: Mutex<Option<Profile>>,
    save_to: Mutex<Option<PathBuf>>,
    /// Збереження, що лежить поруч із програмою
    found: Mutex<Option<PathBuf>>,
    env: Mutex<(Vec<Item>, Vec<String>)>,
    removed: Mutex<Option<bool>>,
    /// Перевірена нова версія, яка чекає на згоду
    fresh: Mutex<Option<(update::Info, Vec<u8>)>>,
    /// Карта поверхні останнього диска
    map: Arc<Mutex<surface::Map>>,
    nvml: Mutex<Option<hw::Nvml>>,
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
impl App {
    pub fn new(o: Opened, mode: Mode, portable: bool, here: PathBuf, open: Option<PathBuf>) -> App {
        App {
            ctx: Arc::new(o.ctx),
            mode,
            portable,
            here,
            moved: o.moved.map(|p| p.display().to_string()).unwrap_or_default(),
            job: Default::default(),
            scan: Default::default(),
            ask_open: Mutex::new(open),
            list: Default::default(),
            apps: Default::default(),
            drivers: Default::default(),
            snap: Default::default(),
            left: Default::default(),
            profile: Default::default(),
            save_to: Default::default(),
            found: Default::default(),
            env: Default::default(),
            removed: Default::default(),
            fresh: Default::default(),
            map: Default::default(),
            nvml: Default::default(),
        }
    }
    pub fn busy(&self) -> bool {
        lock(&self.job).is_some()
    }
    pub fn removed(&self) -> Option<bool> {
        *lock(&self.removed)
    }
}
/// У власному потоці: вікно не зависає
async fn quiet<T: Send + 'static>(h: AppHandle, f: impl FnOnce(&App) -> wt_core::Result<T> + Send + 'static) -> Res<T> {
    tauri::async_runtime::spawn_blocking(move || f(&h.state::<App>())).await.map_err(|_| "Внутрішня помилка. Подробиці в журналі.".to_string())?.map_err(|e| e.0)
}
struct Free(AppHandle);
impl Drop for Free {
    fn drop(&mut self) {
        *lock(&self.0.state::<App>().job) = None;
    }
}
/// Дія, що щось міняє: одна за раз, із поступом і можливістю скасувати
async fn job<T: Send + 'static>(h: AppHandle, f: impl FnOnce(&App, &Step) -> wt_core::Result<T> + Send + 'static) -> Res<T> {
    let say = h.clone();
    if cfg!(feature = "look") {
        return Err("Це збірка лише для перегляду.".into());
    }
    let step = Step::new(move |text, part| {
        let _ = say.emit("step", json!({ "text": text, "part": part }));
    });
    {
        let s = h.state::<App>();
        let mut j = lock(&s.job);
        if j.is_some() {
            return Err("Зачекайте, доки завершиться попередня дія.".into());
        }
        *j = Some(step.clone());
    }
    let free = Free(h.clone());
    quiet(h, move |a| {
        let _free = free;
        f(a, &step)
    })
    .await
}

fn st(s: St) -> &'static str {
    match s {
        St::On => "on",
        St::Off => "off",
        St::Part => "part",
        St::None => "none",
    }
}
/// Читання йде у вісім потоків: частина перевірок питає PowerShell
fn test_all(ctx: &Ctx, list: &[Tweak]) -> Vec<St> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out: Vec<Mutex<St>> = list.iter().map(|_| Mutex::new(St::None)).collect();
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(t) = list.get(i) else { break };
                    *lock(&out[i]) = engine::test(ctx, t);
                }
            });
        }
    });
    out.into_iter().map(|m| m.into_inner().unwrap_or(St::None)).collect()
}
/// Що змінено через програму: коли, і чи справді вмикалося
fn used(ctx: &Ctx) -> BTreeMap<String, (String, bool)> {
    ctx.state().tweaks.iter().map(|(k, e)| (k.clone(), (e.t.clone(), e.on.is_some()))).collect()
}
#[derive(Serialize)]
struct After {
    st: BTreeMap<String, &'static str>,
    used: BTreeMap<String, (String, bool)>,
    bad: Vec<(String, String)>,
    opts: Value,
}
fn opts(ctx: &Ctx) -> Value {
    let (extra, focus) = (extras::undos(ctx), extras::focus_on(ctx));
    let s = ctx.state();
    let g = |k: &str| s.opts.get(k).cloned().unwrap_or(Value::Null);
    let r = s.saved.get("restore").filter(|r| r.is_object());
    let n = |k: &str| r.map_or(0, |r| wt_core::state::list(&r[k]).len());
    json!({
        "point": g("point") != Value::Bool(false), "dirty": g("dirty").as_i64().unwrap_or(0), "savedAt": g("savedAt"), "savedTo": g("savedTo"),
        "extra": extra, "focus": focus, "updates": g("upd_auto") != Value::Bool(false),
        "dns": s.saved.contains_key("dns"), "restore": r.map(|r| json!({ "t": r["t"], "n": n("reg") + n("power") + n("tasks") })),
    })
}
fn after(a: &App, ids: &[String], bad: Vec<(String, String)>) -> After {
    let list: Vec<Tweak> = lock(&a.list).iter().filter(|t| ids.contains(&t.id)).cloned().collect();
    let r = test_all(&a.ctx, &list);
    After { st: list.iter().zip(r).map(|(t, s)| (t.id.clone(), st(s))).collect(), used: used(&a.ctx), bad, opts: opts(&a.ctx) }
}

#[tauri::command]
async fn start(h: AppHandle) -> Res<Value> {
    quiet(h, |a| {
        let ctx = &a.ctx;
        let mut list = tweaks::for_this_pc(ctx);
        let r = test_all(ctx, &list);
        {
            // Те, що подіяло лише після перезавантаження, відтепер вважаємо справді ввімкненим
            let mut s = ctx.state();
            let mut any = false;
            for (t, _) in list.iter().zip(&r).filter(|(_, s)| **s == St::On) {
                if let Some(e) = s.tweaks.get_mut(&t.id).filter(|e| e.on.is_none()) {
                    e.on = Some(1);
                    any = true;
                }
            }
            if any {
                let _ = s.save();
            }
        }
        let u = used(ctx);
        let back: Vec<Value> = apps::returned(ctx).iter().map(|i| json!({ "id": i, "name": apps::nice(i) })).collect();
        let keep: Vec<bool> = list.iter().zip(&r).map(|(t, s)| tweaks::shown(t, *s, u.contains_key(&t.id))).collect();
        let rows: Vec<Value> = list
            .iter()
            .zip(&r)
            .zip(&keep)
            .filter(|x| *x.1)
            .map(|((t, s), _)| {
                let kits: Vec<&str> = tweaks::KITS.iter().map(|k| k.0).filter(|k| tweaks::in_kit(k, t)).collect();
                json!({ "id": t.id, "cat": t.cat, "grp": t.grp, "name": t.name, "desc": t.desc, "level": t.level, "rec": t.rec, "restart": t.restart, "keep": t.keep, "st": st(*s), "kits": kits })
            })
            .collect();
        let mut k = keep.iter();
        list.retain(|_| *k.next().unwrap());
        *lock(&a.list) = list;
        // Поруч може лежати збереження: на новій Windows його й шукають
        let found = std::fs::read_dir(&a.here)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|f| f.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("wtsave")))
            .max_by_key(|f| f.metadata().and_then(|m| m.modified()).ok())
            .map(|f| f.path());
        let last = ctx.state().opts.get("savedTo").and_then(|v| v.as_str()).map(PathBuf::from);
        let found = found.filter(|f| Some(f) != last.as_ref());
        let name = found.as_ref().and_then(|f| f.file_name()).map(|n| n.to_string_lossy().to_string());
        *lock(&a.found) = found;
        let s = ctx.state();
        Ok(json!({
            "version": short(setup::VERSION), "portable": a.portable, "lang": s.opts.get("lang").and_then(|v| v.as_str()).unwrap_or("auto"), "signed": update::ready(), "moved": a.moved, "other": ctx.user.other, "note": s.note, "dropped": s.dropped,
            "os": format!("Windows {} {}", if ctx.win.is11() { 11 } else { 10 }, ctx.win.version), "build": format!("{}.{}", ctx.win.build, ctx.win.ubr), "win11": ctx.win.is11(),
            "tweaks": rows, "used": u, "found": name,
            "unknown": s.tweaks.keys().filter(|k| !tweaks::ALL.iter().any(|t| t.id == **k)).collect::<Vec<_>>(),
            "cats": tweaks::CATS, "kits": tweaks::KITS, "tools": TOOLS.iter().collect::<Vec<_>>(), "parts": save::PARTS,
            "clean": clean::TARGETS.iter().map(|t| json!({ "id": t.id, "grp": t.grp, "name": t.name, "desc": t.desc, "on": t.auto })).collect::<Vec<_>>(),
            "catalog": apps::CATALOG, "returned": back, "oldmenu": special::unsafe_menu(ctx), "drive": wt_core::os::windir().display().to_string()[..2],
        }))
        .map(|mut v: Value| {
            drop(s);
            v["opts"] = opts(ctx);
            v
        })
    })
    .await
}
/// Що повільно: залізо, лад після оновлення програми
#[tauri::command]
async fn hardware(h: AppHandle) -> Res<Value> {
    quiet(h, |a| {
        let hw: Hardware = sys::hardware(&a.ctx);
        let pc = hw.pc(&a.ctx);
        let skip: Vec<String> = lock(&a.list).iter().filter(|t| tweaks::skip(&a.ctx, &pc, t)).map(|t| t.id.clone()).collect();
        if !cfg!(feature = "look") {
            a.ctx.settle();
        }
        let run = startup::items(&a.ctx).iter().filter(|i| i.on).count();
        Ok(json!({ "cpu": hw.cpu, "skip": skip, "run": run }))
    })
    .await
}
#[tauri::command]
async fn now(h: AppHandle) -> Res<Value> {
    quiet(h, |a| {
        let f = a.ctx.data.join("open.txt");
        if let Ok(t) = std::fs::read_to_string(&f) {
            let _ = std::fs::remove_file(&f);
            let p = PathBuf::from(t.trim());
            if p.is_absolute() && p.is_file() {
                *lock(&a.ask_open) = Some(p);
            }
        }
        Ok(json!({ "live": live::now(), "open": lock(&a.ask_open).is_some() }))
    })
    .await
}
#[tauri::command]
fn stop(a: State<App>) {
    if let Some(s) = lock(&a.job).as_ref() {
        s.stop();
    }
}

// ---------- Налаштування ----------
#[tauri::command]
async fn set_tweaks(h: AppHandle, ids: Vec<String>, on: bool) -> Res<After> {
    job(h, move |a, step| {
        let list: Vec<Tweak> = lock(&a.list).iter().filter(|t| ids.contains(&t.id)).cloned().collect();
        let mut bad = vec![];
        let mut done = vec![];
        for (i, t) in list.iter().enumerate() {
            if step.go(&t.name, i as f64 / list.len() as f64).is_err() {
                break;
            }
            if let Err(e) = engine::set(&a.ctx, t, on) {
                bad.push((t.name.clone(), e.0));
            }
            done.push(t.id.clone());
        }
        Ok(after(a, &done, bad))
    })
    .await
}
#[tauri::command]
async fn revert_all(h: AppHandle) -> Res<After> {
    job(h, |a, step| {
        step.go("Повертаю, як було", 0.3)?;
        let bad = engine::revert_all(&a.ctx, &tweaks::for_this_pc(&a.ctx)).into_iter().map(|e| (String::new(), e)).collect();
        let all: Vec<String> = lock(&a.list).iter().map(|t| t.id.clone()).collect();
        Ok(after(a, &all, bad))
    })
    .await
}
#[tauri::command]
async fn undo_restore(h: AppHandle) -> Res<After> {
    job(h, |a, step| {
        step.go("Скасовую відновлення", 0.3)?;
        restore::undo(&a.ctx)?;
        let all: Vec<String> = lock(&a.list).iter().map(|t| t.id.clone()).collect();
        Ok(after(a, &all, vec![]))
    })
    .await
}
#[tauri::command]
async fn point(h: AppHandle, why: String, enable: bool) -> Res<()> {
    job(h, move |a, step| {
        step.go("Це знімок налаштувань Windows на крайній випадок. Зазвичай до хвилини.", 0.3)?;
        let why: String = why.chars().filter(|c| !c.is_control()).take(100).collect();
        sys::restore_point(&a.ctx, &why, enable, step)
    })
    .await
}
#[tauri::command]
async fn point_opt(h: AppHandle, on: bool) -> Res<()> {
    quiet(h, move |a| a.ctx.state().save_opt("point", on)).await
}

// ---------- Очищення ----------
#[tauri::command]
async fn clean_measure(h: AppHandle) -> Res<BTreeMap<&'static str, (u64, String)>> {
    quiet(h, |a| {
        let s = Step::silent();
        let ctx = &a.ctx;
        Ok(std::thread::scope(|sc| {
            let t: Vec<_> = clean::TARGETS.iter().map(|t| (t.id, sc.spawn(|| clean::measure(ctx, t, &s)))).collect();
            t.into_iter().map(|(id, j)| (id, j.join().unwrap_or(0))).map(|(id, n)| (id, (n, human(n)))).collect()
        }))
    })
    .await
}
#[tauri::command]
async fn clean_run(h: AppHandle, ids: Vec<String>) -> Res<Value> {
    job(h, move |a, step| {
        let all: Vec<_> = clean::TARGETS.iter().filter(|t| ids.iter().any(|i| i == t.id)).collect();
        let (mut sum, mut bad) = (0, vec![]);
        for (i, t) in all.iter().enumerate() {
            if step.go(t.name, i as f64 / all.len() as f64).is_err() {
                break;
            }
            match clean::run(&a.ctx, t, step) {
                Ok(n) => sum += n,
                Err(e) => bad.push(format!("{}: {e}", t.name)),
            }
        }
        Ok(json!({ "sum": human(sum), "bad": bad }))
    })
    .await
}
#[tauri::command]
async fn autoclean_get(h: AppHandle) -> Res<&'static str> {
    quiet(h, |a| Ok(autoclean::status(&a.ctx))).await
}
#[tauri::command]
async fn autoclean_set(h: AppHandle, when: String) -> Res<()> {
    job(h, move |a, _| autoclean::set(&a.ctx, &when)).await
}

// ---------- Програми ----------
#[tauri::command]
async fn apps_list(h: AppHandle) -> Res<Vec<apps::App>> {
    quiet(h, |a| {
        let v = apps::all(&a.ctx, &Step::silent())?;
        *lock(&a.apps) = v.clone();
        // Для пошуку хвостів потрібна справжня назва, а людині показуємо без російських слів
        Ok(v.into_iter().map(|x| apps::App { name: wt_core::verbs::ukrainian(&x.name), ..x }).collect())
    })
    .await
}
/// Значки й описи для останнього переліку
#[tauri::command]
async fn apps_more(h: AppHandle) -> Res<BTreeMap<String, apps::More>> {
    quiet(h, |a| {
        let v = lock(&a.apps).clone();
        Ok(apps::more(&a.ctx, &v))
    })
    .await
}
fn app(a: &App, id: &str) -> wt_core::Result<apps::App> {
    lock(&a.apps).iter().find(|x| x.id == id).cloned().ok_or_else(|| Error::new("Цього в переліку вже немає. Оновіть список."))
}
/// Що саме буде запущено: людина бачить це до згоди
#[tauri::command]
fn app_command(a: State<App>, id: String) -> Res<String> {
    let x = app(&a, &id).map_err(|e| e.0)?;
    let (f, r) = apps::split_command(&x.act);
    Ok(format!("{f} {r}"))
}
#[tauri::command]
async fn app_remove(h: AppHandle, id: String) -> Res<()> {
    job(h, move |a, _| {
        let x = app(a, &id)?;
        if x.kind != "win32" {
            return Err(Error::new("Це застосунок зі Store."));
        }
        // Після видалення цих відомостей уже не буде
        *lock(&a.snap) = Some(leftovers::snap(&a.ctx, &x));
        apps::remove_program(&a.ctx, &x)
    })
    .await
}
/// Деінсталятора вже немає: одразу до хвостів
#[tauri::command]
async fn app_left(h: AppHandle, id: String) -> Res<()> {
    quiet(h, move |a| {
        let x = app(a, &id)?;
        if !x.broken {
            return Err(Error::new("У програми є власний деінсталятор: спершу він."));
        }
        *lock(&a.snap) = Some(leftovers::snap(&a.ctx, &x));
        Ok(())
    })
    .await
}
#[tauri::command]
async fn left_scan(h: AppHandle) -> Res<Value> {
    job(h, |a, step| {
        let s = lock(&a.snap).clone().ok_or_else(|| Error::new("Спершу видаліть програму."))?;
        // Доки деінсталятор на місці, програму не видалено, і її файли не хвости
        let still = leftovers::still(&a.ctx, &s) && apps::programs(&a.ctx).iter().any(|p| p.id == s.key && !p.broken);
        let v = if still { vec![] } else { leftovers::scan(&a.ctx, &s, step)? };
        let rows: Vec<Value> = v.iter().map(|l| json!({ "kind": l.kind, "path": if l.value.is_empty() { l.path.clone() } else { format!("{}: {}", l.path, l.value) }, "sure": l.sure, "data": l.data, "size": if l.bytes > 0 { human(l.bytes) } else { String::new() } })).collect();
        *lock(&a.left) = v;
        Ok(json!({ "name": s.name, "still": still, "rows": rows }))
    })
    .await
}
#[tauri::command]
async fn left_remove(h: AppHandle, pick: Vec<usize>) -> Res<Value> {
    job(h, move |a, step| {
        let s = lock(&a.snap).clone().ok_or_else(|| Error::new("Спершу видаліть програму."))?;
        let all: Vec<_> = lock(&a.left).iter().enumerate().filter(|(i, _)| pick.contains(i)).map(|x| x.1.clone()).collect();
        let name: String = s.name.chars().map(|c| if c.is_alphanumeric() || " .-_".contains(c) { c } else { '_' }).take(60).collect();
        let to = a.ctx.user.folder(&a.ctx.reg, "Personal").join(tr("Залишки програм")).join(format!("{} {}", name.trim(), wt_core::now(true).replace(':', "-")));
        let (n, bad) = leftovers::remove(&a.ctx, &s, &all, &to, step)?;
        lock(&a.left).clear();
        Ok(json!({ "n": n, "bad": bad, "copy": if to.is_dir() { to.display().to_string() } else { String::new() } }))
    })
    .await
}
#[tauri::command]
async fn winget_search(h: AppHandle, q: String) -> Res<Vec<apps::Found>> {
    job(h, move |a, step| apps::search(&a.ctx, &q, step)).await
}
#[tauri::command]
async fn winget_upgrades(h: AppHandle) -> Res<Vec<apps::Found>> {
    job(h, |a, step| apps::upgrades(&a.ctx, step)).await
}
#[tauri::command]
async fn returned_keep(h: AppHandle) -> Res<()> {
    quiet(h, |a| apps::forget_returned(&a.ctx)).await
}
#[tauri::command]
async fn store_remove(h: AppHandle, ids: Vec<String>, all: bool) -> Res<Vec<(String, String)>> {
    job(h, move |a, step| {
        let mut bad = vec![];
        for (i, id) in ids.iter().enumerate() {
            let x = app(a, id)?;
            if step.go(&x.name, i as f64 / ids.len() as f64).is_err() {
                break;
            }
            if let Err(e) = apps::remove_store(&a.ctx, &x, all) {
                bad.push((x.name, e.0));
            }
        }
        Ok(bad)
    })
    .await
}
#[tauri::command]
async fn install_apps(h: AppHandle, ids: Vec<String>) -> Res<()> {
    job(h, move |a, step| {
        step.go("Готую список", 0.3)?;
        let f = apps::install_script(&a.ctx, &ids)?;
        a.ctx.os.console(&format!("powershell.exe -NoProfile -ExecutionPolicy Bypass -File \"{}\" & exit", f.display()))
    })
    .await
}
#[tauri::command]
async fn features(h: AppHandle) -> Res<Vec<sys::Feature>> {
    quiet(h, |a| sys::features(&a.ctx, &Step::silent())).await
}
#[tauri::command]
async fn feature_set(h: AppHandle, id: String, on: bool) -> Res<bool> {
    job(h, move |a, step| {
        step.go("Кілька хвилин. Не вимикайте компʼютер.", 0.4)?;
        sys::set_feature(&a.ctx, &id, on)
    })
    .await
}

// ---------- Автозапуск ----------
#[tauri::command]
async fn startup_list(h: AppHandle) -> Res<Vec<Value>> {
    quiet(h, |a| {
        let one = |i: &startup::Item| {
            let m = startup::more(&a.ctx, i);
            json!({ "id": i.id, "name": i.name, "cmd": i.cmd, "place": i.place, "task": i.task, "store": i.store, "on": i.on, "file": m.file, "about": m.about, "who": m.who, "gone": m.gone })
        };
        Ok(startup::items(&a.ctx).iter().map(one).collect())
    })
    .await
}
#[tauri::command]
async fn startup_set(h: AppHandle, id: String, on: bool) -> Res<()> {
    job(h, move |a, _| startup::set_id(&a.ctx, &id, on)).await
}
/// Значки окремо: перелік видно одразу, а вони підтягуються
#[tauri::command]
async fn startup_icons(h: AppHandle) -> Res<BTreeMap<String, String>> {
    quiet(h, |a| {
        let one = |i: &startup::Item| {
            let m = startup::more(&a.ctx, i);
            let p = std::path::Path::new(&m.file);
            (!m.gone && m.file.as_bytes().get(1..3) == Some(b":\\") && p.is_file()).then(|| wt_core::os::icon(p)).flatten().map(|b| (i.id.clone(), wt_core::os::base64(&b)))
        };
        Ok(startup::items(&a.ctx).iter().filter_map(one).collect())
    })
    .await
}
#[tauri::command]
async fn startup_show(h: AppHandle, id: String) -> Res<()> {
    quiet(h, move |a| {
        let i = startup::items(&a.ctx).into_iter().find(|i| i.id == id).ok_or_else(|| Error::new("Цього запису вже немає. Оновіть список."))?;
        let f = startup::more(&a.ctx, &i).file;
        if f.as_bytes().get(1..3) != Some(b":\\") {
            return Err(Error::new("Файл не на цьому компʼютері."));
        }
        a.ctx.os.reveal(std::path::Path::new(&f))
    })
    .await
}
#[tauri::command]
async fn boot_times(h: AppHandle) -> Res<extras::Boot> {
    quiet(h, |a| extras::boot(&a.ctx, &Step::silent())).await
}

// ---------- Меню правої кнопки, вибір, пауза, профіль, сон, історія ----------
#[tauri::command]
async fn menu_list(h: AppHandle) -> Res<Vec<shellmenu::Entry>> {
    quiet(h, |a| Ok(shellmenu::list(&a.ctx))).await
}
#[tauri::command]
async fn menu_set(h: AppHandle, id: String, on: bool) -> Res<Value> {
    job(h, move |a, _| shellmenu::set(&a.ctx, &id, on).map(|_| opts(&a.ctx))).await
}
#[tauri::command]
async fn choices(h: AppHandle) -> Res<Vec<Value>> {
    quiet(h, |a| {
        Ok(extras::choices(&a.ctx).into_iter().map(|(c, n)| json!({ "id": c.id, "name": c.name, "desc": c.desc, "options": c.options.iter().map(|o| o.0).collect::<Vec<_>>(), "now": n })).collect())
    })
    .await
}
#[tauri::command]
async fn choice_set(h: AppHandle, id: String, n: usize) -> Res<Value> {
    job(h, move |a, _| extras::choose(&a.ctx, &id, n).map(|_| opts(&a.ctx))).await
}
#[tauri::command]
async fn pause_get(h: AppHandle) -> Res<String> {
    quiet(h, |a| Ok(extras::paused(&a.ctx))).await
}
#[tauri::command]
async fn pause_set(h: AppHandle, days: u32) -> Res<Value> {
    job(h, move |a, _| extras::pause(&a.ctx, days).map(|_| opts(&a.ctx))).await
}
#[tauri::command]
async fn focus_set(h: AppHandle, on: bool) -> Res<After> {
    job(h, move |a, step| {
        let bad = extras::focus(&a.ctx, on, step).into_iter().map(|e| (String::new(), e)).collect();
        let ids: Vec<String> = extras::FOCUS.iter().map(|s| s.to_string()).collect();
        Ok(after(a, &ids, bad))
    })
    .await
}
#[tauri::command]
async fn wake_get(h: AppHandle) -> Res<extras::Wake> {
    quiet(h, |a| extras::wake(&a.ctx)).await
}
#[tauri::command]
async fn wake_set(h: AppHandle, name: String, allow: bool) -> Res<Value> {
    job(h, move |a, _| extras::wake_set(&a.ctx, &name, allow).map(|_| opts(&a.ctx))).await
}
#[tauri::command]
async fn history(h: AppHandle) -> Res<Vec<(String, String, bool)>> {
    quiet(h, |a| Ok(extras::history(&a.ctx, 200))).await
}
#[tauri::command]
async fn extra_undo(h: AppHandle, key: String) -> Res<Value> {
    job(h, move |a, _| extras::undo(&a.ctx, &key).map(|_| opts(&a.ctx))).await
}
#[tauri::command]
async fn startup_add(h: AppHandle, w: WebviewWindow) -> Res<String> {
    quiet(h, move |a| {
        let Some(f) = rfd::FileDialog::new().set_parent(&w).add_filter(tr("Програми"), &["exe", "bat", "cmd"]).pick_file() else { return Ok(String::new()) };
        startup::add(&a.ctx, &f)
    })
    .await
}

// ---------- Диски, відомості, інструменти ----------
#[tauri::command]
async fn disks(h: AppHandle) -> Res<Value> {
    quiet(h, |a| {
        let mut v = sys::disks(&a.ctx, &Step::silent())?;
        for d in &mut v {
            for k in ["size", "written", "read"] {
                d[format!("{k}_t")] = d[k].as_f64().filter(|n| *n > 0.0).map(|n| human(n as u64)).unwrap_or_default().into();
            }
        }
        Ok(Value::Array(v))
    })
    .await
}
/// Усе залізо. PowerShell додає лише те, чого немає інакше
#[tauri::command]
async fn hw_all(h: AppHandle) -> Res<Vec<hw::Part>> {
    quiet(h, |a| {
        let mut n = lock(&a.nvml);
        if n.is_none() {
            *n = hw::Nvml::load();
        }
        let mut v = hw::native(&a.ctx.reg, n.as_ref());
        drop(n);
        v.extend(sys::devices(&a.ctx, &Step::silent()).unwrap_or_default());
        Ok(v)
    })
    .await
}
#[tauri::command]
async fn hw_live(h: AppHandle) -> Res<hw::Live> {
    quiet(h, |a| Ok(hw::live(lock(&a.nvml).as_ref()))).await
}
/// Сторінку закрито: NVML відпускаємо, щоб відеокарта ноутбука могла заснути
#[tauri::command]
fn hw_close(a: State<App>) {
    *lock(&a.nvml) = None;
}
#[tauri::command]
async fn text_save(h: AppHandle, w: WebviewWindow, name: String, text: String) -> Res<String> {
    quiet(h, move |_| {
        // Назву файла складає вікно, тож лишаємо від неї тільки безпечне
        let name: String = name.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).take(60).collect();
        let Some(f) = rfd::FileDialog::new().set_parent(&w).add_filter("TXT", &["txt"]).set_file_name(format!("{name}.txt")).save_file() else { return Ok(String::new()) };
        std::fs::write(&f, format!("\u{feff}{text}"))?;
        Ok(f.display().to_string())
    })
    .await
}

// ---------- Поверхня дисків ----------
struct NoScan(AppHandle);
impl Drop for NoScan {
    fn drop(&mut self) {
        *lock(&self.0.state::<App>().scan) = None;
    }
}
#[tauri::command]
fn surface_stop(a: State<App>) {
    if let Some(s) = lock(&a.scan).as_ref().or(lock(&a.job).as_ref()) {
        s.stop();
    }
}
#[tauri::command]
fn surface_map(a: State<App>) -> Value {
    let mut v = json!(*lock(&a.map));
    // Сторінку могли перезавантажити: нова має знати, що робота ще йде
    v["on"] = (lock(&a.scan).is_some() || a.busy() && v["mode"] == "erase" && v["done"] == false).into();
    v
}
#[tauri::command]
async fn surface_scan(h: AppHandle, n: u32, key: String, quick: bool) -> Res<()> {
    if cfg!(feature = "look") {
        return Err("Це збірка лише для перегляду.".into());
    }
    let step = Step::silent();
    {
        let s = h.state::<App>();
        let mut w = lock(&s.scan);
        if w.is_some() || s.busy() {
            return Err("Зачекайте, доки завершиться попередня дія.".into());
        }
        *w = Some(step.clone());
    }
    // Перевірка лише читає й триває годинами: решта програми тим часом має працювати
    let free = NoScan(h.clone());
    quiet(h, move |a| {
        let _free = free;
        let _awake = surface::Awake::new();
        let d = surface::same(n, &key)?;
        let r = surface::scan(&surface::Real::open(&d, false)?, &key, quick, &a.map, &step);
        let m = lock(&a.map);
        a.ctx.write_log(&format!("Поверхня {}: прочитано {} з {}, нечитних {}, повільних {}", d.model, human(m.pos), human(m.size), m.bad, m.slow));
        r
    })
    .await
}
/// Чиї файли лежать у нечитних місцях останньої перевірки
#[tauri::command]
async fn surface_victims(h: AppHandle, n: u32, key: String) -> Res<Vec<String>> {
    quiet(h, move |a| {
        let d = surface::same(n, &key)?;
        let m = lock(&a.map).clone();
        Ok(if m.key == key { surface::victims(&d, &m.spots) } else { vec![] })
    })
    .await
}
/// `word`: назва моделі, яку людина ввела власноруч
fn allowed(a: &App, n: u32, key: &str, word: &str) -> wt_core::Result<drive::Id> {
    if lock(&a.scan).is_some() {
        return Err(Error::new("Зачекайте, доки завершиться попередня дія."));
    }
    let d = surface::same(n, key)?;
    if let Some(why) = surface::forbidden(&a.ctx, &d) {
        return Err(Error::new(format!("Цей диск чіпати не можна: {why}.")));
    }
    if word.split_whitespace().collect::<String>().to_lowercase() != d.model.split_whitespace().collect::<String>().to_lowercase() {
        return Err(Error::new("Назву диска введено інакше. Нічого не змінено."));
    }
    Ok(d)
}
#[tauri::command]
async fn surface_heal(h: AppHandle, n: u32, key: String, word: String) -> Res<surface::Healed> {
    job(h, move |a, step| {
        let d = allowed(a, n, &key, &word)?;
        let m = lock(&a.map).clone();
        if m.key != key || m.spots.is_empty() {
            return Err(Error::new("Спершу зробіть перевірку поверхні цього диска."));
        }
        let hold = surface::hold(&d)?;
        let r = surface::heal(&surface::Real::open(&d, true)?, &m.spots, step);
        drop(hold);
        a.ctx.write_log(&format!("Лікування {}: {:?}", d.model, r.as_ref().map_err(|e| e.0.clone())));
        let r = r?;
        *lock(&a.map) = Default::default();
        Ok(r)
    })
    .await
}
#[tauri::command]
async fn surface_erase(h: AppHandle, n: u32, key: String, word: String, quick: bool) -> Res<surface::Erased> {
    job(h, move |a, step| {
        let d = allowed(a, n, &key, &word)?;
        a.ctx.write_log(&format!("Стирання {} ({}), {}: початок", d.model, human(d.size), if quick { "швидке" } else { "повне" }));
        let _awake = surface::Awake::new();
        let hold = surface::hold(&d)?;
        let r = surface::erase(&surface::Real::open(&d, true)?, &key, quick, &a.map, step);
        // Навіть після скасування таблиці розділів уже немає: Windows має перечитати диск
        surface::forget(&d);
        drop(hold);
        a.ctx.write_log(&format!("Стирання {}: {:?}", d.model, r.as_ref().map_err(|e| e.0.clone())));
        r
    })
    .await
}
#[tauri::command]
async fn volumes(h: AppHandle) -> Res<Value> {
    quiet(h, |a| {
        let c = &a.ctx;
        let on = wt_core::surface::vols();
        let one = |v: &volumes::Volume| {
            let mut j = json!(v);
            j["disk"] = on.iter().find(|x| x.letter.eq_ignore_ascii_case(&format!("{}:", v.id))).and_then(|x| x.disks.first().copied()).into();
            j["size_t"] = human(v.size).into();
            j["free_t"] = human(v.free).into();
            j["can_check"] = v.can_check().into();
            j["can_optimize"] = v.can_optimize().into();
            j["checked"] = volumes::last(c, "disk_check", &v.id).into();
            j["optimized"] = volumes::last(c, "disk_opt", &v.id).into();
            j
        };
        Ok(json!({ "list": volumes::list().iter().map(one).collect::<Vec<_>>(), "plan": volumes::plan(c) }))
    })
    .await
}
/// `what`: check або optimize. Диски по черзі: водночас вони лише заважали б один одному
#[tauri::command]
async fn volumes_run(h: AppHandle, what: String, ids: Vec<String>) -> Res<Vec<volumes::Report>> {
    job(h, move |a, step| {
        let mut out = vec![];
        for (i, id) in ids.iter().enumerate() {
            let at = (i as f64 / ids.len() as f64, 1.0 / ids.len() as f64);
            let r = volumes::find(id).and_then(|v| match what.as_str() {
                "check" => volumes::check(&a.ctx, &v, at, step),
                "optimize" => volumes::optimize(&a.ctx, &v, at, step),
                _ => Err(Error::new("Невідома дія.")),
            });
            if step.stopped() {
                // Уже зроблене показуємо, решту не починаємо
                return if out.is_empty() { Err(Error::new(wt_core::CANCELLED)) } else { Ok(out) };
            }
            out.push(r.unwrap_or_else(|e| volumes::Report { id: id.clone(), mark: "care", text: e.0, ..Default::default() }));
        }
        Ok(out)
    })
    .await
}
#[tauri::command]
async fn volume_fix(h: AppHandle, id: String) -> Res<()> {
    job(h, move |a, _| volumes::fix(&a.ctx, &volumes::find(&id)?)).await
}
#[tauri::command]
async fn volume_speed(h: AppHandle, id: String) -> Res<perdisk::Speed> {
    job(h, move |a, step| {
        let _awake = surface::Awake::new();
        let r = perdisk::speed(&a.ctx, &volumes::find(&id)?, step)?;
        a.ctx.write_log(&format!("Швидкість диска {id}: читання {}/с, запис {}/с", human(r.read), human(r.write)));
        Ok(r)
    })
    .await
}
#[tauri::command]
async fn volume_space(h: AppHandle, id: String) -> Res<Vec<(String, String, f64)>> {
    job(h, move |_, step| perdisk::space(&volumes::find(&id)?, step)).await
}
/// `what`: open, rename, eject, format
#[tauri::command]
async fn volume_act(h: AppHandle, w: WebviewWindow, id: String, what: String, name: String) -> Res<()> {
    let owner = w.hwnd().map_or(0, |h| h.0 as isize);
    job(h, move |a, _| {
        let v = volumes::find(&id)?;
        match what.as_str() {
            "open" => a.ctx.os.open(&format!("{}:\\", v.id)),
            "rename" => perdisk::rename(&a.ctx, &v, &name),
            "eject" => perdisk::eject(&a.ctx, &v),
            "format" => perdisk::format(&v, owner),
            _ => Err(Error::new("Невідома дія.")),
        }
    })
    .await
}
#[tauri::command]
async fn volumes_plan(h: AppHandle, on: bool) -> Res<()> {
    job(h, move |a, _| volumes::set_plan(&a.ctx, on)).await
}
#[tauri::command]
async fn info(h: AppHandle) -> Res<Vec<Value>> {
    quiet(h, |a| sys::info(&a.ctx, &Step::silent())).await
}
#[tauri::command]
async fn tool_run(h: AppHandle, id: String) -> Res<tools::Out> {
    job(h, move |a, step| tools::run(&a.ctx, &id, step)).await
}
#[tauri::command]
async fn drivers_find(h: AppHandle) -> Res<Vec<Value>> {
    job(h, |a, step| {
        step.go("До хвилини.", 0.4)?;
        let v = sys::old_drivers(&a.ctx, step)?;
        let r = v.iter().map(|d| json!({ "id": d.inf, "name": d.name, "desc": d.info, "info": human(d.bytes) })).collect();
        *lock(&a.drivers) = v;
        Ok(r)
    })
    .await
}
#[tauri::command]
async fn drivers_drop(h: AppHandle, ids: Vec<String>) -> Res<(usize, usize, usize)> {
    job(h, move |a, step| {
        let all: Vec<Driver> = lock(&a.drivers).iter().filter(|d| ids.contains(&d.inf)).cloned().collect();
        let to = a.ctx.user.folder(&a.ctx.reg, "Personal").join(tr("Старі драйвери")).join(wt_core::now(false).replace(':', "-"));
        let mut n = (0, 0, 0);
        for (i, d) in all.iter().enumerate() {
            if step.go(&d.name, i as f64 / all.len() as f64).is_err() {
                break;
            }
            match sys::drop_driver(&a.ctx, &d.inf, &to)? {
                sys::Dropped::Ok => n.0 += 1,
                sys::Dropped::Busy => n.1 += 1,
                sys::Dropped::NoCopy => n.2 += 1,
            }
        }
        let _ = std::fs::remove_dir(&to); // порожня не потрібна
        Ok(n)
    })
    .await
}
#[tauri::command]
async fn net_check(h: AppHandle) -> Res<Vec<net::Line>> {
    job(h, |a, step| net::check(&a.ctx, step)).await
}
#[tauri::command]
async fn dns_race(h: AppHandle) -> Res<Vec<net::Race>> {
    job(h, |a, step| net::race(&a.ctx, step)).await
}
#[tauri::command]
async fn dns_rows(h: AppHandle) -> Res<Value> {
    quiet(h, |a| {
        let all = dns::now(&a.ctx, false);
        let n = all.first();
        let cur = n.and_then(|n| if n.v4.is_empty() { Some("auto") } else { dns::kit_of(n).map(|k| k.id) }).unwrap_or("");
        let doh = n.is_some_and(|n| dns::encrypted(&a.ctx, &n.a.guid));
        let kits: Vec<Value> = dns::KITS.iter().map(|k| json!({ "id": k.id, "name": k.name, "desc": k.desc })).collect();
        let own = n.filter(|_| cur.is_empty()).map(|n| dns::split(&format!("{} {}", n.v4, n.v6)).iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", ")).unwrap_or_default();
        Ok(json!({ "kits": kits, "cur": cur, "doh": doh, "any": n.is_some(), "own": own }))
    })
    .await
}
#[tauri::command]
async fn dns_set(h: AppHandle, id: String) -> Res<Value> {
    job(h, move |a, step| {
        step.go("Міняю DNS", 0.4)?;
        if id == "back" {
            dns::restore(&a.ctx)?
        } else {
            dns::set_kit(&a.ctx, &id, true)?
        }
        Ok(opts(&a.ctx))
    })
    .await
}
#[tauri::command]
async fn system(h: AppHandle, what: String) -> Res<()> {
    quiet(h, move |a| {
        let c = &a.ctx;
        match what.as_str() {
            "explorer" => tools::restart_explorer(c),
            "reboot" => tools::restart_pc(c),
            "rstrui" => c.os.start(&wt_core::os::system32("rstrui.exe"), "", false).map(drop),
            "log" if c.log.is_file() => c.os.open(&c.log.display().to_string()),
            "log" => Err(Error::new("Журнал ще порожній.")),
            _ => Err(Error::new("Невідома дія.")),
        }
    })
    .await
}

// ---------- Збереження ----------
/// Значення, схожі на ключі, у вікно не потрапляють: лише довжина
fn env_rows(env: &[Item], path: &[String]) -> Vec<Value> {
    let one = |i: &Item| {
        let (v, secret) = (i.v.as_str().unwrap_or(""), validate::env_secret(&i.n));
        json!({ "name": i.n, "desc": if secret { format!("значення приховано, знаків: {}", v.chars().count()) } else { v.to_string() }, "secret": secret })
    };
    env.iter().map(one).chain(path.iter().map(|d| json!({ "name": "Path", "desc": d, "secret": false }))).collect()
}
fn pick_env(env: &[Item], path: &[String], pick: &[usize]) -> (Vec<Item>, Vec<String>) {
    let on: HashSet<usize> = pick.iter().copied().collect();
    let e = env.iter().enumerate().filter(|(i, _)| on.contains(i)).map(|x| x.1.clone()).collect();
    (e, path.iter().enumerate().filter(|(i, _)| on.contains(&(i + env.len()))).map(|x| x.1.clone()).collect())
}
#[tauri::command]
async fn save_pick(h: AppHandle, w: WebviewWindow) -> Res<Value> {
    quiet(h, move |a| {
        let pc = std::env::var("COMPUTERNAME").unwrap_or_default();
        let mut d =
            rfd::FileDialog::new().set_parent(&w).add_filter(tr("Збереження WinTweakOptimizer"), &["wtsave"]).set_file_name(format!("WinTweakOptimizer {pc} {}.wtsave", &wt_core::now(false)[..10]));
        if a.portable {
            d = d.set_directory(&a.here);
        }
        let Some(mut f) = d.save_file() else { return Ok(Value::Null) };
        if !f.extension().is_some_and(|e| e.eq_ignore_ascii_case("wtsave")) {
            f = wt_core::state::with(&f, ".wtsave");
        }
        let sys = wt_core::os::windir().components().next() == f.components().next();
        *lock(&a.save_to) = Some(f);
        let e = save::env_now(&a.ctx);
        let rows = env_rows(&e.0, &e.1);
        *lock(&a.env) = e;
        Ok(json!({ "sys": sys, "env": rows }))
    })
    .await
}
#[tauri::command]
async fn save_run(h: AppHandle, parts: Vec<String>, pass: String, env: Vec<usize>) -> Res<Value> {
    job(h, move |a, step| {
        let f = lock(&a.save_to).clone().ok_or_else(|| Error::new("Спершу виберіть, куди зберегти."))?;
        let parts: Vec<String> = parts.into_iter().filter(|p| save::PARTS.iter().any(|x| x.0 == p)).collect();
        if parts.is_empty() {
            return Err(Error::new("Позначте, що зберегти."));
        }
        let e = lock(&a.env).clone();
        let (env, path) = pick_env(&e.0, &e.1, &env);
        let hw = sys::hardware(&a.ctx).id;
        let r = save::write(&a.ctx, &f, &Ask { parts, pass, env, path, hw }, step)?;
        {
            let mut s = a.ctx.state();
            let t = wt_core::now(false);
            s.opts.insert("savedAt".into(), t.into());
            s.opts.insert("savedTo".into(), f.display().to_string().into());
            s.opts.insert("dirty".into(), 0.into());
            s.save()?;
        }
        let n = |k: &str| r.data.get(k).map(|v| v.as_u64().unwrap_or_else(|| wt_core::state::list(v).len() as u64));
        Ok(json!({ "file": f.display().to_string(), "size": human(std::fs::metadata(&f)?.len()), "tweaks": n("tweaks"), "winget": n("winget"), "programs": n("programs"), "wifi": n("wifi"), "drivers": n("drivers"), "warn": r.warn, "opts": opts(&a.ctx) }))
    })
    .await
}

// ---------- Відновлення ----------
/// `from`: pick (вибрати файл), found (поруч із програмою), asked (відкрито подвійним клацанням)
#[tauri::command]
async fn open_save(h: AppHandle, w: WebviewWindow, from: String) -> Res<Value> {
    quiet(h, move |a| {
        let f = match from.as_str() {
            "pick" => rfd::FileDialog::new().set_parent(&w).add_filter(tr("Збереження WinTweakOptimizer"), &["wtsave", "json"]).pick_file(),
            "found" => lock(&a.found).clone(),
            "asked" => lock(&a.ask_open).take(),
            _ => None,
        };
        let Some(f) = f else { return Ok(Value::Null) };
        let mut p = save::read(&f)?;
        restore::move_home(&mut p, &a.ctx.user.home.display().to_string());
        let drv = p.parts.iter().any(|x| x == "drivers") && p.drivers > 0;
        // Драйвери чужого компʼютера не позначаємо
        let same_pc = if !drv || p.hw.is_empty() { p.pc == std::env::var("COMPUTERNAME").unwrap_or_default() } else { sys::hardware(&a.ctx).id == p.hw };
        let known: Vec<String> = lock(&a.list).iter().map(|t| t.id.clone()).filter(|t| p.tweaks.contains(t)).collect();
        let (d, kit) = p.dns.as_ref().map_or((String::new(), String::new()), |d| {
            let k = dns::KITS.iter().find(|k| k.id == d.kit);
            (d.ips.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", "), k.map_or("", |k| k.name).into())
        });
        let v = json!({
            "pc": p.pc, "os": p.os, "created": p.created, "other": p.build > 0 && (p.build >= 22000) != a.ctx.win.is11(), "parts": p.parts,
            "n": { "tweaks": p.tweaks.len(), "person": p.person.len(), "power": p.power.len(), "apps": p.winget.len(), "junk": p.junk.len(), "start": p.start.len(), "dns": p.dns.is_some() as u8,
                   "env": p.env.len() + p.path.len(), "wifi": p.wifi, "drivers": p.drivers, "pins": p.parts.iter().any(|x| x == "pins") as u8 },
            "tweaks": known, "dnsIp": d, "dnsKit": kit, "start": p.start.iter().map(|s| s.name.clone()).collect::<Vec<_>>(), "samePc": same_pc, "env": env_rows(&p.env, &p.path), "junk": p.junk, "programs": p.programs.len(),
        });
        *lock(&a.profile) = Some(p);
        Ok(v)
    })
    .await
}
fn profile(a: &App) -> wt_core::Result<Profile> {
    lock(&a.profile).clone().ok_or_else(|| Error::new("Спершу відкрийте файл збереження."))
}
#[tauri::command]
async fn restore_run(h: AppHandle, parts: Vec<String>, pass: String, env: Vec<usize>, by_tweaks: bool) -> Res<Value> {
    job(h, move |a, step| {
        let mut p = profile(a)?;
        (p.env, p.path) = pick_env(&p.env, &p.path, &env);
        let has = |x: &str| parts.iter().any(|q| q == x);
        let mut r = restore::Run { p: &p, pass, by_tweaks, after_drivers: has("drivers"), wait_net: has("wifi") && has("dns"), notes: vec![] };
        let all: Vec<_> = restore::ORDER.iter().filter(|o| has(o.0) && p.parts.iter().any(|x| x == o.0)).collect();
        let (mut ok, mut bad) = (vec![], vec![]);
        for (i, (id, name)) in all.iter().enumerate() {
            if step.go(name, i as f64 / all.len() as f64).is_err() {
                bad.push(format!("{name}: скасовано"));
                continue;
            }
            match r.part(&a.ctx, id, step) {
                Ok(()) => ok.push(*name),
                Err(e) => {
                    a.ctx.write_log(&format!("Відновлення {id}: {e}"));
                    bad.push(format!("{name}: {e}"));
                }
            }
        }
        let notes = r.notes;
        let ids: Vec<String> = lock(&a.list).iter().map(|t| t.id.clone()).collect();
        Ok(json!({ "ok": ok, "bad": bad, "notes": notes, "after": after(a, &ids, vec![]) }))
    })
    .await
}
/// Чого з переліку програм тут іще немає
#[tauri::command]
async fn restore_apps(h: AppHandle) -> Res<Value> {
    job(h, |a, step| {
        step.go("Дивлюся, що вже встановлено", 0.4)?;
        let p = profile(a)?;
        let have = apps::winget_ids(&a.ctx, step).unwrap_or_default();
        let need: Vec<&String> = p.winget.iter().filter(|i| !have.iter().any(|x| x.eq_ignore_ascii_case(i))).collect();
        let mut listed = false;
        if !p.programs.is_empty() {
            let f = a.ctx.user.folder(&a.ctx.reg, "Desktop").join(tr("Програми зі збереження.txt"));
            listed = std::fs::write(f, format!("\u{feff}{}\r\n", p.programs.join("\r\n"))).is_ok();
        }
        Ok(json!({ "need": need, "listed": listed }))
    })
    .await
}

// ---------- Встановлення ----------
/// 3.0.0 людині показуємо як 3.0
fn short(s: &str) -> String {
    s.strip_suffix(".0").filter(|x| x.contains('.')).unwrap_or(s).to_string()
}
#[tauri::command]
fn setup_info(a: State<App>) -> Value {
    let mode = match a.mode {
        Mode::App => "app",
        Mode::Install => "install",
        Mode::Remove => "remove",
    };
    json!({ "mode": mode, "version": short(setup::VERSION), "was": short(&setup::installed(&a.ctx.reg)), "desk": Place::real().is_ok_and(|p| p.has_desk()), "lang": if wt_core::lang::en() { "en" } else { "uk" } })
}
/// auto: як у Windows
#[tauri::command]
async fn lang_set(h: AppHandle, lang: String) -> Res<()> {
    job(h, move |a, _| {
        if !["auto", "uk", "en"].contains(&lang.as_str()) {
            return Err(Error::new("Невідома дія."));
        }
        a.ctx.state().save_opt("lang", lang.as_str())?;
        wt_core::lang::init(Some(&lang));
        special::retitle(&a.ctx)
    })
    .await
}
#[tauri::command]
async fn setup_install(h: AppHandle, desk: bool) -> Res<()> {
    job(h, move |a, _| {
        let p = Place::real()?;
        setup::close_app(&p)?;
        setup::install(&a.ctx.reg, &p, &std::fs::read(std::env::current_exe()?)?, desk)?;
        a.ctx.write_log(&format!("Встановлено версію {}", setup::VERSION));
        Ok(())
    })
    .await
}
/// Відкриває встановлену програму, коли це вікно вже зникне: дві копії разом не працюють
#[tauri::command]
async fn setup_open(h: AppHandle) -> Res<()> {
    let app = Place::real().map_err(|e| e.0)?.app();
    // Права вже дано, тож удруге Windows не питає
    h.state::<App>().ctx.os.start(&app, "", false).map_err(|e| e.0)?;
    h.exit(0);
    Ok(())
}
#[tauri::command]
async fn setup_portable(h: AppHandle, w: WebviewWindow) -> Res<String> {
    quiet(h, move |_| {
        let Some(d) = rfd::FileDialog::new().set_parent(&w).set_title(tr("Куди покласти теку WinTweakOptimizer: флешка, інший диск, NAS")).pick_folder() else {
            return Ok(String::new());
        };
        Ok(setup::portable(&d, &std::fs::read(std::env::current_exe()?)?)?.display().to_string())
    })
    .await
}
/// Вибраний інсталятор і підпис поруч із ним. Порожньо: людина передумала
#[tauri::command]
async fn update_pick(h: AppHandle, w: WebviewWindow) -> Res<Value> {
    quiet(h, move |a| {
        *lock(&a.fresh) = None;
        let Some(f) =
            rfd::FileDialog::new().set_parent(&w).set_title(tr("Інсталятор нової версії, поруч має лежати WinTweakOptimizer.sig")).add_filter(tr("Інсталятор WinTweakOptimizer"), &["exe"]).pick_file()
        else {
            return Ok(Value::Null);
        };
        let new = update::read(&f, update::KEYS, setup::VERSION)?;
        let v = json!({ "version": short(&new.0.version), "notes": new.0.notes });
        *lock(&a.fresh) = Some(new);
        Ok(v)
    })
    .await
}
/// Нова версія, яку вже знайшли: опис лежить разом із підписом, тож перевіряється щоразу
fn found(ctx: &Ctx) -> Option<update::Info> {
    let raw = ctx.state().opts.get("upd_found").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    update::parse(&raw, update::KEYS).filter(|i| update::newer(i, setup::VERSION))
}
fn news(i: Option<update::Info>) -> Value {
    i.map_or(Value::Null, |i| json!({ "version": short(&i.version), "notes": i.notes }))
}
/// `asked`: людина натиснула кнопку. Інакше раз на день і лише якщо перевірку не вимкнено
#[tauri::command]
async fn update_check(h: AppHandle, asked: bool) -> Res<Value> {
    quiet(h, move |a| {
        let day = wt_core::now(false)[..10].to_string();
        let (auto, last) = {
            let s = a.ctx.state();
            (s.opts.get("upd_auto") != Some(&Value::Bool(false)), s.opts.get("upd_last").and_then(|v| v.as_str()).unwrap_or_default().to_string())
        };
        let go = update::ready() && !cfg!(feature = "look") && (asked || auto && last != day);
        if go {
            let r = update::ask();
            let mut s = a.ctx.state();
            s.save_opt("upd_last", day)?;
            match r {
                Ok(x) => s.save_opt("upd_found", x.map(|x| x.1).unwrap_or_default())?,
                Err(e) if asked => return Err(e),
                Err(_) => {}
            }
        }
        Ok(news(found(&a.ctx)))
    })
    .await
}
#[tauri::command]
async fn update_auto(h: AppHandle, on: bool) -> Res<Value> {
    job(h, move |a, _| {
        a.ctx.state().save_opt("upd_auto", on)?;
        Ok(opts(&a.ctx))
    })
    .await
}
#[tauri::command]
async fn update_get(h: AppHandle) -> Res<()> {
    job(h, |a, step| {
        let i = found(&a.ctx).ok_or_else(|| Error::new("Новішої версії немає."))?;
        let b = update::fetch(&i, step)?;
        *lock(&a.fresh) = Some((i, b));
        Ok(())
    })
    .await
}
#[tauri::command]
async fn update_run(h: AppHandle) -> Res<()> {
    let gone = job(h.clone(), |a, _| {
        let (i, b) = lock(&a.fresh).take().ok_or_else(|| Error::new("Спершу виберіть файл."))?;
        a.ctx.write_log(&format!("Оновлення: {} -> {}", setup::VERSION, i.version));
        if a.portable {
            update::swap(&a.here, &b)?;
            return Ok(false);
        }
        a.ctx.os.start(&update::stage(&a.ctx, &i, &b)?, "", false)?;
        Ok(true)
    })
    .await?;
    // Далі працює інсталятор нової версії
    if gone {
        h.exit(0);
    }
    Ok(())
}
#[tauri::command]
async fn setup_remove(h: AppHandle, revert: bool) -> Res<()> {
    job(h, move |a, _| {
        if a.mode != Mode::Remove {
            return Err(Error::new("Видалення починають із «Параметрів» Windows."));
        }
        let p = Place::real()?;
        setup::close_app(&p)?;
        let data = crate::remove(&a.ctx, &p, revert)?;
        *lock(&a.removed) = Some(data);
        Ok(())
    })
    .await
}

pub fn all() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        start,
        hardware,
        now,
        stop,
        set_tweaks,
        revert_all,
        undo_restore,
        point,
        point_opt,
        clean_measure,
        clean_run,
        autoclean_get,
        autoclean_set,
        apps_list,
        apps_more,
        app_command,
        app_remove,
        store_remove,
        install_apps,
        features,
        feature_set,
        startup_list,
        startup_set,
        startup_add,
        startup_icons,
        startup_show,
        boot_times,
        menu_list,
        menu_set,
        choices,
        choice_set,
        pause_get,
        pause_set,
        focus_set,
        wake_get,
        wake_set,
        history,
        extra_undo,
        app_left,
        left_scan,
        left_remove,
        winget_search,
        winget_upgrades,
        returned_keep,
        disks,
        hw_all,
        hw_live,
        hw_close,
        text_save,
        surface_map,
        surface_scan,
        surface_stop,
        surface_victims,
        surface_heal,
        surface_erase,
        volumes,
        volumes_run,
        volume_fix,
        volume_speed,
        volume_space,
        volume_act,
        volumes_plan,
        info,
        tool_run,
        drivers_find,
        drivers_drop,
        net_check,
        dns_race,
        dns_rows,
        dns_set,
        system,
        save_pick,
        save_run,
        open_save,
        restore_run,
        restore_apps,
        setup_info,
        lang_set,
        setup_install,
        setup_open,
        setup_portable,
        update_pick,
        update_run,
        update_check,
        update_auto,
        update_get,
        setup_remove
    ]
}
