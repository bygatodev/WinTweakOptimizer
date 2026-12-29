//! Увімкнути, вимкнути, повернути. Попереднє записується до зміни й стирається лише після вдалого повернення.
use crate::reg::{Data, same};
use crate::state::{Entry, MODES, RegRec, SvcRec, list};
use crate::tweaks::Tweak;
use crate::{Ctx, Error, Result, now, special};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum St {
    On,
    Part,
    Off,
    /// На цьому ПК немає ні такої служби, ні завдання
    None,
}

pub const SVC: &str = r"HKLM\SYSTEM\CurrentControlSet\Services";
pub fn svc_mode(ctx: &Ctx, name: &str) -> Option<&'static str> {
    let k = format!("{SVC}\\{name}");
    Some(match ctx.reg.dword(&k, "Start")? {
        2 if ctx.reg.dword(&k, "DelayedAutostart") == Some(1) => "delayed-auto",
        2 => "auto",
        3 => "demand",
        4 => "disabled",
        _ => "system",
    })
}
pub fn set_svc(ctx: &Ctx, name: &str, mode: &str, stop: bool) -> Result<()> {
    if svc_mode(ctx, name).is_none() {
        return Ok(());
    }
    // Режим може прийти з файла стану
    if !MODES.contains(&mode) {
        return Err(Error::new(format!("служба {name}: невідомий режим запуску")));
    }
    ctx.os.svc_config(name, mode)?;
    if stop {
        ctx.os.svc_stop(name);
    }
    Ok(())
}

pub fn test(ctx: &Ctx, t: &Tweak) -> St {
    if t.special {
        return match special::check(ctx, &t.id) {
            Some(true) => St::On,
            Some(false) => St::Off,
            None => St::None,
        };
    }
    let (mut yes, mut no) = (0, 0);
    let mut add = |on: bool| if on { yes += 1 } else { no += 1 };
    for r in &t.reg {
        add(same(ctx.reg.get(&r.path, &r.name).as_ref(), Some(&r.on)));
    }
    for s in &t.svc {
        if let Some(m) = svc_mode(ctx, &s.name) {
            add(m == "disabled");
        }
    }
    for k in t.tasks.iter().flat_map(|k| ctx.os.tasks(k)) {
        add(!k.enabled);
    }
    match (yes, no) {
        (0, 0) => St::None,
        (_, 0) => St::On,
        (0, _) => St::Off,
        _ => St::Part,
    }
}

fn save_before(ctx: &Ctx, t: &Tweak) -> Result<()> {
    if ctx.state().tweaks.contains_key(&t.id) {
        return Ok(());
    }
    // Усе вже стояло як треба: «як було» вважаємо звичайним станом Windows, інакше вимкнути було б неможливо.
    // Якщо ж збіглася лише частина, це власні значення людини, і повернути треба саме їх.
    let full = test(ctx, t) == St::On;
    let mut e = Entry { t: now(false), full: Some(full as i32), ..Default::default() };
    for r in &t.reg {
        let v = ctx.reg.try_get(&r.path, &r.name)?;
        e.reg.push(if full { RegRec { p: r.path.clone(), n: r.name.clone(), d: true, ..Default::default() } } else { RegRec::of(&r.path, &r.name, v.as_ref()) });
    }
    for s in &t.svc {
        if let Some(m) = svc_mode(ctx, &s.name).filter(|m| !(full && *m == "disabled")) {
            e.svc.push(SvcRec { n: s.name.clone(), m: m.into() });
        }
    }
    e.tsk = t.tasks.iter().flat_map(|k| ctx.os.tasks(k)).filter(|k| k.enabled).map(|k| k.path).collect();
    let mut s = ctx.state();
    s.tweaks.insert(t.id.clone(), e);
    dirty(&mut s);
    // Не записалося попереднє: нічого не міняємо
    if let Err(e) = s.save() {
        s.tweaks.remove(&t.id);
        return Err(Error::new(format!("не вдалося записати попереднє значення, тож нічого не змінено: {e}")));
    }
    Ok(())
}
fn dirty(s: &mut crate::state::State) {
    let n = s.opts.get("dirty").and_then(Value::as_i64).unwrap_or(0) + 1;
    s.opts.insert("dirty".into(), n.into());
}

/// Кожна частина окремо: одна невдача не лишає решту недоробленою
pub fn set(ctx: &Ctx, t: &Tweak, on: bool) -> Result<()> {
    if !on && !t.keep.is_empty() {
        let mut s = ctx.state();
        s.tweaks.remove(&t.id);
        return s.save();
    }
    let mut bad: Vec<String> = vec![];
    let mut run = |r: Result<()>| {
        if let Err(e) = r {
            bad.push(e.0)
        }
    };
    if on {
        save_before(ctx, t)?;
        if t.special {
            run(special::apply(ctx, &t.id));
        }
        for r in &t.reg {
            run(ctx.reg.set(&r.path, &r.name, &r.on));
        }
        for s in &t.svc {
            run(set_svc(ctx, &s.name, "disabled", true));
        }
        for k in t.tasks.iter().flat_map(|k| ctx.os.tasks(k)).filter(|k| k.enabled) {
            run(ctx.os.task_enable(&k.path, false));
        }
    } else {
        let was = ctx.state().tweaks.get(&t.id).cloned();
        if t.special {
            run(special::revert(ctx, &t.id));
        }
        for r in &t.reg {
            let old = was.as_ref().and_then(|w| w.reg.iter().find(|o| o.p.eq_ignore_ascii_case(&r.path) && o.n.eq_ignore_ascii_case(&r.name)));
            let to: Option<Data> = match old {
                Some(o) if o.x => None,
                Some(o) if !o.d => match o.data(&r.kind) {
                    Some(d) => Some(d),
                    None => {
                        run(Err(Error::new(format!("{}\\{}: записане попереднє значення зіпсоване", r.path, r.name))));
                        continue;
                    }
                },
                _ => r.off.clone(),
            };
            run(match to {
                Some(d) => ctx.reg.set(&r.path, &r.name, &d),
                None => ctx.reg.delete(&r.path, &r.name),
            });
        }
        for s in &t.svc {
            let mode = was.as_ref().and_then(|w| w.svc.iter().find(|o| o.n.eq_ignore_ascii_case(&s.name))).map_or(s.default.as_str(), |o| o.m.as_str());
            if mode != "system" {
                run(set_svc(ctx, &s.name, mode, false));
            }
        }
        for k in t.tasks.iter().flat_map(|k| ctx.os.tasks(k)).filter(|k| !k.enabled) {
            // Що людина вимкнула сама ще до нас, лишаємо вимкненим
            if was.as_ref().is_some_and(|w| (w.full == Some(0) || !w.tsk.is_empty()) && !w.tsk.contains(&k.path)) {
                continue;
            }
            run(ctx.os.task_enable(&k.path, true));
        }
        if bad.is_empty() {
            let mut s = ctx.state();
            s.tweaks.remove(&t.id);
            dirty(&mut s);
            if let Err(e) = s.save() {
                bad.push(e.0);
            }
        }
    }
    if !t.notify.is_empty() {
        ctx.os.notify(&t.notify);
    }
    let st = if on { Some(test(ctx, t)) } else { None };
    // Програма може повернути «успіх», а Windows залишити все по-старому
    if on && bad.is_empty() && !t.later && !matches!(st, Some(St::On | St::None)) {
        bad.push("Windows не прийняла цієї зміни: значення лишилося попереднім".into());
    }
    let mut word = if on { "Увімкнено" } else { "Повернуто" }.to_string();
    if st == Some(St::On) {
        let mut s = ctx.state();
        if let Some(e) = s.tweaks.get_mut(&t.id).filter(|e| e.on.is_none()) {
            e.on = Some(1);
            let _ = s.save();
        }
    }
    if bad.is_empty() {
        ctx.write_log(&format!("{word}: {} {}", t.id, t.name));
        return Ok(());
    }
    if st == Some(St::Off) && !special::keeps(ctx, &t.id) {
        let mut s = ctx.state();
        s.tweaks.remove(&t.id);
        let _ = s.save();
        word = "Не вдалося увімкнути".into();
    } else {
        word.push_str(" частково");
    }
    ctx.write_log(&format!("{word}: {} {}: {}", t.id, t.name, bad.join("; ")));
    Err(Error::new(if t.hint.is_empty() { bad.join("\n") } else { t.hint.clone() }))
}

/// Повертає все. Відповідь: що не вдалося
pub fn revert_all(ctx: &Ctx, list: &[Tweak]) -> Vec<String> {
    let mut bad = vec![];
    let (note, mut ids) = {
        let s = ctx.state();
        (s.note.clone(), s.tweaks.iter().map(|(k, e)| (e.t.clone(), k.clone())).collect::<Vec<_>>())
    };
    if !note.is_empty() {
        bad.push(note);
    }
    ids.sort();
    // Відновлення з файла скасовуємо в його черзі: що змінили після нього, раніше, що до нього, пізніше
    let mut back = {
        let s = ctx.state();
        s.saved.get("restore").map(|r| r["t"].as_str().unwrap_or("").to_string())
    };
    let undo = |bad: &mut Vec<String>| {
        if let Err(e) = crate::restore::undo(ctx) {
            bad.push(format!("відновлення з файла: {e}"));
        }
    };
    for (t, id) in ids.into_iter().rev() {
        if back.as_ref().is_some_and(|b| t <= *b) {
            back = None;
            undo(&mut bad);
        }
        match list.iter().find(|t| t.id == id) {
            Some(t) => {
                if let Err(e) = set(ctx, t, false) {
                    bad.push(format!("{}: {e}", t.name));
                }
            }
            None => bad.push(format!("невідомий запис: {id}")),
        }
    }
    if back.is_some() {
        undo(&mut bad);
    }
    if has_saved(ctx, "dns")
        && let Err(e) = crate::dns::restore(ctx)
    {
        bad.push(format!("DNS: {e}"));
    }
    bad.extend(crate::extras::undo_all(ctx));
    bad
}

// ---------- Кілька значень, шляхи яких відомі лише під час роботи (мережеві карти тощо) ----------

/// Дописує те, чого ще немає в записі. Старих записів не чіпає
pub fn save_vals(ctx: &Ctx, key: &str, items: &[(String, &str)]) -> Result<()> {
    let mut have = list(ctx.state().saved.get(key).unwrap_or(&Value::Null));
    let mut add = false;
    for (p, n) in items {
        let known = have.iter().any(|o| {
            let op = o["p"].as_str().unwrap_or("");
            !op.is_empty() && p.to_lowercase().ends_with(&op.to_lowercase()) && o["n"].as_str().is_none_or(|x| x.is_empty() || x.eq_ignore_ascii_case(n))
        });
        if !known {
            have.push(serde_json::to_value(RegRec::of(p, n, ctx.reg.try_get(p, n)?.as_ref())).unwrap());
            add = true;
        }
    }
    let mut s = ctx.state();
    if add || !s.saved.contains_key(key) {
        s.saved.insert(key.into(), Value::Array(have));
        s.save()?;
    }
    Ok(())
}
/// Повертає лише всередині своєї гілки. Імʼя й тип потрібні записам версій до 2.2
pub fn undo_vals(ctx: &Ctx, key: &str, root: &str, name: &str, kind: &str) -> Result<()> {
    let mut bad = vec![];
    for o in list(ctx.state().saved.get(key).unwrap_or(&Value::Null)) {
        let mut p = o["p"].as_str().unwrap_or("").to_string();
        if !p.to_uppercase().starts_with("HK") {
            p = format!("{root}\\{p}");
        }
        let n = o["n"].as_str().filter(|n| !n.is_empty()).unwrap_or(name);
        let inside = p.to_lowercase() == root.to_lowercase() || p.to_lowercase().starts_with(&format!("{}\\", root.to_lowercase()));
        if !inside || p.contains("..") || !ctx.reg.exists(&p) {
            continue; // карти чи гілки вже немає
        }
        let absent = o["x"].as_i64() == Some(1) || o["x"].as_bool() == Some(true) || o["v"].is_null();
        let r = if absent {
            ctx.reg.delete(&p, n)
        } else {
            match Data::from_json(o["k"].as_str().unwrap_or(kind), &o["v"]) {
                Some(d) => ctx.reg.set(&p, n, &d),
                None => Err(Error::new("записане значення зіпсоване")),
            }
        };
        if let Err(e) = r {
            bad.push(format!("{p}: {e}"));
        }
    }
    if !bad.is_empty() {
        return Err(Error::new(bad.join("\n")));
    }
    clear_saved(ctx, key)
}
pub fn clear_saved(ctx: &Ctx, key: &str) -> Result<()> {
    let mut s = ctx.state();
    if s.saved.remove(key).is_some() { s.save() } else { Ok(()) }
}
pub fn has_saved(ctx: &Ctx, key: &str) -> bool {
    ctx.state().saved.contains_key(key)
}
