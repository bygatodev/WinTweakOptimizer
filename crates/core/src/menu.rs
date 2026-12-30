//! Дії меню правої кнопки: `WinTweakOptimizer.exe --menu own|console|block|unblock "шлях"`.
//! Назва файла приходить окремим параметром і ніколи не стає частиною команди.
use crate::os;
use crate::user;
use std::path::{Path, PathBuf};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::HSTRING;

pub fn say(text: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe { MessageBoxW(None, &HSTRING::from(crate::lang::tr(text)), &HSTRING::from("WinTweakOptimizer"), style | MB_SETFOREGROUND) }
}
fn person(s: &str) -> bool {
    (s.starts_with("S-1-5-21-") || s.starts_with("S-1-12-1-")) && s[9..].split('-').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}
pub fn run(args: &[String]) -> i32 {
    let (Some(mode), Some(target)) = (args.first(), args.last().filter(|_| args.len() > 1)) else { return 1 };
    if !["own", "console", "block", "unblock"].contains(&mode.as_str()) {
        return 1;
    }
    // Мову каже сам пункт меню: далі програму може відкрити інший обліковий запис
    crate::lang::init(Some(if args.iter().any(|a| a == "--en") { "en" } else { "uk" }));
    let Ok(target) = std::path::absolute(target) else { return 1 };
    let sid = args.iter().position(|a| a == "--sid").and_then(|i| args.get(i + 1)).filter(|s| person(s)).cloned().unwrap_or_else(user::my_sid);
    if !user::is_admin() {
        // Хто саме просить, відомо лише зараз: далі програма може працювати від імені іншого адміністратора
        let t = target.to_string_lossy();
        let en: &[&str] = if crate::lang::en() { &["--en"] } else { &[] };
        return !user::elevate(&[&["--menu", mode], en, &["--sid", &sid, &t]].concat()) as i32;
    }
    match mode.as_str() {
        "own" => own(&target, &sid),
        "console" => console(&target),
        "block" => done(os::fw_app(&target, true), "Інтернет для цієї програми заблоковано.", &target),
        _ => done(os::fw_app(&target, false), "Інтернет для цієї програми дозволено.", &target),
    }
}
fn done(r: crate::Result<()>, ok: &str, t: &Path) -> i32 {
    match r {
        Ok(()) => say(&format!("{ok}\n\n{}", t.display()), MB_ICONINFORMATION),
        Err(e) => say(&format!("Не вийшло: {e}\n\n{}", t.display()), MB_ICONWARNING),
    };
    0
}
fn console(t: &Path) -> i32 {
    use std::os::windows::process::CommandExt;
    let mut c = std::process::Command::new(os::system32(r"WindowsPowerShell\v1.0\powershell.exe"));
    os::clean_env(&mut c);
    // Тека стає робочою, а не частиною команди
    !c.args(["-NoProfile", "-NoExit"]).current_dir(t).creation_flags(0x10).spawn().is_ok() as i32
}
/// Сама системна тека, усе в ній і все, що її містить (корінь диска, ProgramData, Users)
pub fn system_place(t: &str, deny: &[PathBuf], users: &str) -> bool {
    let end = |s: &str| format!("{}\\", s.trim_end_matches('\\').to_lowercase());
    let t = end(t.strip_prefix(r"\\?\").unwrap_or(t));
    t.len() <= 3 || t == end(users) || deny.iter().map(|d| end(&d.to_string_lossy())).any(|d| t.starts_with(&d) || d.starts_with(&t))
}
fn own(t: &Path, sid: &str) -> i32 {
    let win = os::windir();
    let root = win.parent().unwrap_or(Path::new(r"C:\")).to_path_buf();
    let deny: Vec<PathBuf> = [
        win.clone(),
        root.join("Program Files"),
        root.join("Program Files (x86)"),
        root.join(r"ProgramData\Microsoft"),
        root.join(r"ProgramData\WinTweakOptimizer"),
        root.join(r"ProgramData\WinTweaker"),
        root.join("Recovery"),
        root.join("System Volume Information"),
    ]
    .into();
    let users = root.join("Users").display().to_string();
    // Короткі імена (PROGRA~1) і посилання ведуть туди ж, тож дивимося й на справжнє місце
    let real = crate::clean::real_path(t).unwrap_or_default();
    let text = t.display().to_string();
    if system_place(&text, &deny, &users) || (!real.is_empty() && system_place(&real, &deny, &users)) {
        say(&format!("Це системне місце, його права міняти не можна: Windows або програми можуть зламатися.\n\n{text}"), MB_ICONWARNING);
        return 1;
    }
    let dir = t.is_dir();
    if dir && say(&format!("Дати вам повний доступ до цієї теки й усього, що в ній?\n\n{text}\n\nПопередніх прав програма не запамʼятовує."), MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2) != IDYES
    {
        return 1;
    }
    match crate::own::take(t, sid) {
        Ok(0) => say(&format!("Готово, доступ є.\n\n{text}"), MB_ICONINFORMATION),
        Ok(n) => say(&format!("Доступ змінено не всюди: {n} файлів чи тек зайнято або захищено.\n\n{text}"), MB_ICONWARNING),
        Err(e) => say(&format!("Не вийшло: {e}\n\n{text}"), MB_ICONWARNING),
    };
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn system_places_are_refused() {
        let deny = [PathBuf::from(r"C:\Windows"), PathBuf::from(r"C:\ProgramData\Microsoft")];
        let s = |t| system_place(t, &deny, r"C:\Users");
        for t in ["C:\\", r"D:\", r"C:\windows", r"C:\Windows\System32\a.dll", r"C:\ProgramData", r"c:\users\", r"\\?\C:\Windows\x"] {
            assert!(s(t), "{t}");
        }
        for t in [r"C:\Users\я\тека", r"D:\Windows", r"C:\WindowsApps2", r"C:\ProgramData\Інше"] {
            assert!(!s(t), "{t}");
        }
    }
    #[test]
    fn only_people() {
        assert!(person("S-1-5-21-1-2-3-1001") && person("S-1-12-1-5-6"));
        assert!(!person("S-1-5-18") && !person("S-1-5-21-1:F /t") && !person("S-1-5-21-"));
    }
}
