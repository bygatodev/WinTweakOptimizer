//! Пункти меню правої кнопки: і Windows, і чужі. Вимикає так, що сам запис лишається й повертається одним рухом.
use crate::engine::save_vals;
use crate::reg::Data;
use crate::{Ctx, Error, Result};
use serde::Serialize;

const PLACES: [(&str, &str); 8] = [
    ("*", "Файли"),
    ("AllFilesystemObjects", "Файли й теки"),
    ("exefile", "Програми .exe"),
    ("Directory", "Теки"),
    ("Folder", "Теки й розділи"),
    (r"Directory\Background", "Порожнє місце в теці"),
    ("Drive", "Диски"),
    ("DesktopBackground", "Робочий стіл"),
];
const ROOTS: [&str; 2] = [r"HKCU\Software\Classes", r"HKLM\SOFTWARE\Classes"];
const BLOCKED: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";
const BLOCKED_ALL: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";
/// Без них подвійне клацання чи «Запуск від імені адміністратора» перестали б працювати
const CORE: [&str; 9] = ["open", "opennewwindow", "opennewprocess", "opennewtab", "explore", "find", "runas", "runasuser", "pintohome"];

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub place: &'static str,
    pub name: String,
    /// Що пункт робить, якщо знаємо
    pub about: String,
    /// Назва з реєстру, коли показуємо зрозумілішу
    pub was: String,
    /// Команда або файл розширення
    pub what: String,
    pub who: String,
    pub on: bool,
    /// Команда міняє права на все всередині теки
    pub bad: bool,
    /// Видно лише з натиснутим Shift
    pub shift: bool,
    #[serde(skip)]
    key: String,
    #[serde(skip)]
    clsid: String,
}
fn is_clsid(s: &str) -> bool {
    s.len() == 38 && s.starts_with('{') && s.ends_with('}') && s[1..37].bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() })
}
/// Права на всю теку разом із посиланнями: саме так псують Windows
fn harmful(cmd: &str) -> bool {
    let c = cmd.to_lowercase();
    (c.contains("takeown") || c.contains("icacls")) && !c.contains("wintweakoptimizer.exe")
}
fn verb_name(ctx: &Ctx, key: &str, verb: &str) -> String {
    let t = |n: &str| ctx.reg.text(key, n).map(|t| crate::os::resolve(&t)).filter(|t| !t.trim().is_empty());
    t("MUIVerb").or_else(|| t("")).unwrap_or_else(|| verb.into()).replace('&', "").trim().to_string()
}
pub fn list(ctx: &Ctx) -> Vec<Entry> {
    let mut v: Vec<Entry> = vec![];
    for (class, place) in PLACES {
        for root in ROOTS {
            let shell = format!(r"{root}\{class}\shell");
            for verb in ctx.reg.subkeys(&shell) {
                let key = format!(r"{shell}\{verb}");
                if CORE.contains(&verb.to_lowercase().as_str()) && !(verb.eq_ignore_ascii_case("runas") && class != "exefile") {
                    continue;
                }
                // Те, що видно лише іншим програмам або лише з Shift, у звичайному меню й так не показується
                let has = |n: &str| ctx.reg.get(&key, n).is_some();
                if has("ProgrammaticAccessOnly") || verb.starts_with('.') {
                    continue;
                }
                let cmd = ctx.reg.text(&format!(r"{key}\command"), "").unwrap_or_default();
                let file = if cmd.is_empty() { String::new() } else { crate::apps::split_command(&cmd).0 };
                v.push(Entry {
                    id: key.clone(),
                    place,
                    name: verb_name(ctx, &key, &verb),
                    about: String::new(),
                    was: String::new(),
                    who: maker(&file),
                    bad: harmful(&cmd),
                    shift: has("Extended"),
                    what: cmd,
                    on: !has("LegacyDisable"),
                    key,
                    clsid: String::new(),
                });
            }
            let ex = format!(r"{root}\{class}\shellex\ContextMenuHandlers");
            for h in ctx.reg.subkeys(&ex) {
                let c = if is_clsid(&h) { h.clone() } else { ctx.reg.text(&format!(r"{ex}\{h}"), "").unwrap_or_default().trim().to_string() };
                if !is_clsid(&c) || v.iter().any(|e| e.clsid.eq_ignore_ascii_case(&c) && e.place == place) {
                    continue;
                }
                let at = |tail: &str| ROOTS.iter().find_map(|r| ctx.reg.text(&format!(r"{r}\CLSID\{c}{tail}"), "").filter(|t| !t.is_empty()));
                let file = at(r"\InprocServer32").map(|f| crate::apps::split_command(&f).0).unwrap_or_default();
                let (about, who) = info(&file);
                let name = at("").filter(|t| !t.starts_with('@')).or_else(|| (!is_clsid(&h)).then(|| h.clone())).unwrap_or_default();
                // «AccExt Class» людині нічого не каже
                let dull = name.is_empty() || name.ends_with(" Class");
                let name = if dull && !about.is_empty() {
                    about
                } else if dull && !is_clsid(&h) {
                    h.clone()
                } else if name.is_empty() {
                    c.clone()
                } else {
                    name
                };
                let on = [BLOCKED, BLOCKED_ALL].iter().all(|b| ctx.reg.get(b, &c).is_none());
                v.push(Entry { id: format!("{class}|{c}"), place, name, about: String::new(), was: String::new(), what: file, who, on, bad: false, shift: false, key: String::new(), clsid: c });
            }
        }
    }
    for e in &mut v {
        // Наші пункти вже названо як слід, а чужий «Стати власником» від нашого треба відрізнити
        if e.what.to_lowercase().contains("--menu") {
            continue;
        }
        if let Some((name, about)) = crate::verbs::known(&e.name) {
            e.was = std::mem::replace(&mut e.name, name.into());
            e.about = about.into();
        } else if e.bad {
            e.about = "Віддає права на все, що всередині. Додав інший твікер, краще вимкнути.".into();
        }
    }
    v
}
fn info(file: &str) -> (String, String) {
    let p = std::path::Path::new(file);
    // Мережевої теки не чіпаємо
    if file.as_bytes().get(1..3) == Some(b":\\") && p.is_file() { crate::os::file_info(p) } else { Default::default() }
}
/// За cmd.exe чи PowerShell стоїть чужа команда, а не Microsoft
fn maker(file: &str) -> String {
    let n = file.to_lowercase();
    if ["cmd", "cmd.exe", "powershell", "powershell.exe", "wscript.exe"].iter().any(|x| n == *x || n.ends_with(&format!("\\{x}"))) { String::new() } else { info(file).1 }
}
pub fn set(ctx: &Ctx, id: &str, on: bool) -> Result<()> {
    let e = list(ctx).into_iter().find(|e| e.id == id).ok_or_else(|| Error::new("Цього пункту вже немає. Оновіть список."))?;
    if e.clsid.is_empty() {
        let mine = if e.key.starts_with("HKCU") { "menu_cu" } else { "menu_lm" };
        save_vals(ctx, mine, &[(e.key.clone(), "LegacyDisable")])?;
        let r = if on { ctx.reg.delete(&e.key, "LegacyDisable") } else { ctx.reg.set(&e.key, "LegacyDisable", &Data::Str(String::new())) };
        r.map_err(|x| Error::new(format!("Windows захистила цей пункт і не дає його змінити. {x}")))?;
    } else {
        save_vals(ctx, "menu_cu", &[(BLOCKED.into(), &e.clsid)])?;
        if on {
            ctx.reg.delete(BLOCKED, &e.clsid)?;
            if ctx.reg.get(BLOCKED_ALL, &e.clsid).is_some() {
                return Err(Error::new("Цей пункт вимкнено для всіх: своїм перемикачем на сторінці «Вигляд» або іншою програмою."));
            }
        } else {
            ctx.reg.set(BLOCKED, &e.clsid, &Data::Str(String::new()))?;
        }
    }
    ctx.write_log(&format!("Меню правої кнопки: {}: {}", e.name, if on { "увімкнено" } else { "вимкнено" }));
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn guids() {
        assert!(is_clsid("{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}"));
        for b in ["", "{}", "86ca1aa0-34aa-4e8b-a509-50c905bae2a2", "{86ca1aa0-34aa-4e8b-a509-50c905bae2a}}", "{86ca1aa0x34aa-4e8b-a509-50c905bae2a2}"] {
            assert!(!is_clsid(b), "{b}");
        }
        assert!(harmful(r#"cmd.exe /c takeown /f "%1" /r /d y && icacls "%1" /grant x:F /t"#) && !harmful("notepad.exe"));
    }
}
