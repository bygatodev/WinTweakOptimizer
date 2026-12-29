//! Хто сидить за компʼютером і де його теки. Якщо права адміністратора дав інший обліковий запис,
//! налаштування все одно мають дістатися тому, хто увійшов.
use crate::reg::Reg;
use std::path::PathBuf;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TOKEN_USER, TokenElevation, TokenUser};
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::*;
use windows::core::PWSTR;

#[derive(Clone, Debug, Default)]
pub struct User {
    pub sid: String,
    /// Права дав інший обліковий запис
    pub other: bool,
    pub home: PathBuf,
    pub local: PathBuf,
    pub roam: PathBuf,
}

struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
fn token(process: HANDLE) -> Option<Handle> {
    let mut t = HANDLE::default();
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut t).ok()? };
    Some(Handle(t))
}
fn sid_of(process: HANDLE) -> Option<String> {
    let t = token(process)?;
    // Вирівняно під покажчики всередині TOKEN_USER
    let mut b = [0u64; 32];
    let mut n = 0;
    unsafe {
        GetTokenInformation(t.0, TokenUser, Some(b.as_mut_ptr() as _), size_of_val(&b) as u32, &mut n).ok()?;
        let u = &*(b.as_ptr() as *const TOKEN_USER);
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(u.User.Sid, &mut s).ok()?;
        let r = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as _)));
        r
    }
}
pub fn my_sid() -> String {
    sid_of(unsafe { GetCurrentProcess() }).unwrap_or_default()
}
/// Лапки так, як їх розбирає сама Windows: шлях із пробілами чи рискою в кінці лишається одним параметром
pub fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    let mut slashes = 0;
    for c in s.chars() {
        match c {
            '\\' => slashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(slashes + 1));
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
    }
    out + &"\\".repeat(slashes) + "\""
}
/// Запускає цю ж програму з правами адміністратора: Windows спитає людину
pub fn elevate(args: &[&str]) -> bool {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, w};
    let Ok(me) = std::env::current_exe() else { return false };
    let line = args.iter().map(|a| quote(a)).collect::<Vec<_>>().join(" ");
    unsafe { ShellExecuteW(None, w!("runas"), &HSTRING::from(me.as_os_str()), &HSTRING::from(line), None, SW_SHOWNORMAL).0 as isize > 32 }
}
/// Чи працює така програма в цьому сеансі
pub fn mine(exe: &str) -> bool {
    !pids(exe).is_empty()
}
/// Лише власний сеанс: на ПК може працювати ще хтось
pub fn pids(exe: &str) -> Vec<u32> {
    let me = session(std::process::id());
    processes().into_iter().filter(|p| p.1.eq_ignore_ascii_case(exe) && session(p.0) == me).map(|p| p.0).collect()
}
fn image(pid: u32) -> Option<String> {
    unsafe {
        let h = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut b = vec![0u16; 32768];
        let mut n = b.len() as u32;
        QueryFullProcessImageNameW(h.0, PROCESS_NAME_FORMAT(0), PWSTR(b.as_mut_ptr()), &mut n).ok()?;
        Some(String::from_utf16_lossy(&b[..n as usize]))
    }
}
/// Просить закритися копії саме цього файла. Силою не зупиняє: програма може саме міняти Windows.
/// Відповідь: чи всі закрилися
pub fn close(exe: &std::path::Path, wait: std::time::Duration) -> bool {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::BOOL;
    unsafe extern "system" fn each(h: HWND, p: LPARAM) -> BOOL {
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == p.0 as u32 && IsWindowVisible(h).as_bool() {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        true.into()
    }
    let path = exe.to_string_lossy();
    let name = exe.file_name().unwrap_or_default().to_string_lossy().to_string();
    let all: Vec<u32> =
        processes().into_iter().filter(|p| p.0 != std::process::id() && p.1.eq_ignore_ascii_case(&name) && image(p.0).is_some_and(|i| i.eq_ignore_ascii_case(&path))).map(|p| p.0).collect();
    let mut done = true;
    for pid in all {
        unsafe {
            let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else { continue };
            let h = Handle(h);
            let _ = EnumWindows(Some(each), LPARAM(pid as isize));
            done &= WaitForSingleObject(h.0, wait.as_millis() as u32).0 == 0;
        }
    }
    done
}
pub fn is_admin() -> bool {
    let Some(t) = token(unsafe { GetCurrentProcess() }) else {
        return false;
    };
    let mut e = TOKEN_ELEVATION::default();
    let mut n = 0;
    unsafe { GetTokenInformation(t.0, TokenElevation, Some(&mut e as *mut _ as _), size_of::<TOKEN_ELEVATION>() as u32, &mut n).is_ok() && e.TokenIsElevated != 0 }
}
/// Процеси: номер і назва
pub fn processes() -> Vec<(u32, String)> {
    let mut v = vec![];
    unsafe {
        let Ok(h) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return v;
        };
        let h = Handle(h);
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(h.0, &mut e).is_ok();
        while ok {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
            v.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n])));
            ok = Process32NextW(h.0, &mut e).is_ok();
        }
    }
    v
}
fn session(pid: u32) -> Option<u32> {
    let mut s = 0;
    unsafe { ProcessIdToSessionId(pid, &mut s).ok()? };
    Some(s)
}

impl User {
    pub fn detect() -> User {
        let dir = |k: &str| std::env::var_os(k).map(PathBuf::from).unwrap_or_default();
        let mut u = User { sid: sid_of(unsafe { GetCurrentProcess() }).unwrap_or_default(), other: false, home: dir("USERPROFILE"), local: dir("LOCALAPPDATA"), roam: dir("APPDATA") };
        let mine = session(std::process::id());
        // Провідник працює від імені того, хто увійшов
        let shell = processes().into_iter().filter(|p| p.1.eq_ignore_ascii_case("explorer.exe") && session(p.0) == mine).find_map(|p| unsafe {
            let h = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, p.0).ok()?);
            sid_of(h.0)
        });
        if let Some(s) = shell.filter(|s| *s != u.sid && s.starts_with("S-1-")) {
            u.sid = s;
            u.other = true;
            let reg = Reg::new(Some(u.sid.clone()));
            let get = |k| reg.text(r"HKCU\Volatile Environment", k).filter(|p| p.as_bytes().get(1) == Some(&b':')).map(PathBuf::from);
            if let (Some(h), Some(l), Some(r)) = (get("USERPROFILE"), get("LOCALAPPDATA"), get("APPDATA")) {
                (u.home, u.local, u.roam) = (h, l, r);
            } else {
                // Теки адміністратора тут чужі: краще жодних, ніж чистити й міняти не ті
                let h = reg.text(&format!(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\{}", u.sid), "ProfileImagePath").filter(|p| p.as_bytes().get(1) == Some(&b':'));
                u.home = h.map(PathBuf::from).unwrap_or_default();
                (u.local, u.roam) = if u.home.is_absolute() { (u.home.join(r"AppData\Local"), u.home.join(r"AppData\Roaming")) } else { Default::default() };
            }
        }
        u
    }
    pub fn reg(&self) -> Reg {
        Reg::new(self.other.then(|| self.sid.clone()))
    }
    /// «Документи», «Зображення», «Робочий стіл» могли перенести
    pub fn folder(&self, reg: &Reg, name: &str) -> PathBuf {
        let d = reg.text(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders", name).unwrap_or_default();
        let d = if d.to_uppercase().starts_with("%USERPROFILE%") { format!("{}{}", self.home.display(), &d[13..]) } else { d };
        let p = PathBuf::from(&d);
        if d.as_bytes().get(1) == Some(&b':') && !d.contains('%') && p.is_dir() {
            return p;
        }
        self.home.join(match name {
            "Desktop" => "Desktop",
            "My Pictures" => "Pictures",
            _ => "Documents",
        })
    }
}
