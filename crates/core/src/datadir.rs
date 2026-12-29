//! Захищена тека `C:\ProgramData\WinTweakOptimizer`. Писати в неї можуть лише адміністратори: звідти працює
//! автоочищення з найвищими правами, тож чужий файл там означав би чужі права.
use crate::{Error, Result};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::*;
use windows::Win32::Security::*;
use windows::Win32::Storage::FileSystem::CreateDirectoryW;
use windows::core::{BOOL, HSTRING, PWSTR};

const REPARSE: u32 = 0x400;
/// Власник адміністратори; повний доступ їм і системі; решті читання
const OPEN: &str = "O:BAD:PAI(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)(A;OICI;0x1200a9;;;BU)";
/// Те саме без читання для решти: тут коротко лежать паролі Wi-Fi
const PRIVATE: &str = "O:BAD:PAI(A;OICI;FA;;;BA)(A;OICI;FA;;;SY)";

struct Sd(PSECURITY_DESCRIPTOR);
impl Drop for Sd {
    fn drop(&mut self) {
        unsafe {
            let _ = LocalFree(Some(HLOCAL(self.0.0)));
        }
    }
}
fn sd(text: &str) -> Result<Sd> {
    let mut p = PSECURITY_DESCRIPTOR::default();
    unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(text), SDDL_REVISION_1, &mut p, None) }.map_err(|e| Error::new(e.message()))?;
    Ok(Sd(p))
}
/// Права ставляться в ту саму мить, що й створюється тека: проміжку, коли її можна перехопити, немає
fn make(path: &Path, rights: &str) -> Result<()> {
    let s = sd(rights)?;
    let a = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: s.0.0, bInheritHandle: false.into() };
    unsafe { CreateDirectoryW(&HSTRING::from(path.as_os_str()), Some(&a)) }.map_err(|e| Error::new(format!("{}: {}", path.display(), e.message())))
}
pub fn owner(path: &Path) -> Option<String> {
    unsafe {
        let mut sid = PSID::default();
        let mut p = PSECURITY_DESCRIPTOR::default();
        if GetNamedSecurityInfoW(&HSTRING::from(path.as_os_str()), SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION, Some(&mut sid), None, None, None, &mut p).0 != 0 {
            return None;
        }
        let _free = Sd(p);
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(sid, &mut s).ok()?;
        let r = s.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(s.0 as _)));
        r
    }
}
/// Своєю вважаємо лише справжню теку, чий власник адміністратори, система чи встановлювач Windows
pub fn safe(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && m.file_attributes() & REPARSE == 0) && owner(path).is_some_and(|o| o == "S-1-5-32-544" || o == "S-1-5-18" || o.starts_with("S-1-5-80-"))
}
/// Готує теку. Чужу перейменовує, але нічого в ній не читає й не стирає. Відповідь: куди її відсунуто
pub fn prepare(dir: &Path) -> Result<Option<PathBuf>> {
    let mut moved = None;
    if std::fs::symlink_metadata(dir).is_ok() && !safe(dir) {
        let to = crate::state::with(dir, &format!(".чужа-{}", &random_name()[..8]));
        std::fs::rename(dir, &to).map_err(|_| foreign(dir))?;
        moved = Some(to);
    }
    if std::fs::symlink_metadata(dir).is_err() {
        make(dir, OPEN)?;
    }
    if !safe(dir) {
        return Err(foreign(dir));
    }
    protect(dir)?;
    Ok(moved)
}
/// Програма звалася WinTweaker. Її тека переходить під нову назву цілою: у ній записи, за якими все повертається.
/// На старому місці лишається порожня захищена тека, доки меню й завдання вказують туди: інакше її міг би створити хто завгодно
pub fn adopt(old: &Path, new: &Path, close: impl Fn() -> bool) -> Result<bool> {
    if safe(new) || !safe(old) {
        return Ok(false);
    }
    prepare(new)?;
    std::fs::remove_dir(new)?;
    if !close() || std::fs::rename(old, new).is_err() {
        return Err(Error::new("Програма тепер зветься WinTweakOptimizer, і їй треба забрати записи WinTweaker. Закрийте WinTweaker і запустіть ще раз."));
    }
    let _ = std::fs::rename(new.join("WinTweaker.log"), new.join("WinTweakOptimizer.log"));
    let _ = std::fs::remove_file(new.join("WinTweaker.exe"));
    prepare(old)?;
    Ok(true)
}
fn foreign(dir: &Path) -> Error {
    Error::new(format!(
        "Тека {} належить не адміністраторам, і замінити її не вдалося. WinTweakOptimizer не працює з чужою текою: у ній міг лишитися підмінений файл. Видаліть її вручну й запустіть програму знову.",
        dir.display()
    ))
}
/// Повертає правильні права самій теці й усьому, що в ній
pub fn protect(dir: &Path) -> Result<()> {
    fn one(p: &Path, rights: &str) -> Result<()> {
        let s = sd(rights)?;
        unsafe {
            let (mut own, mut acl) = (PSID::default(), std::ptr::null_mut());
            let (mut a, mut b) = (BOOL(0), BOOL(0));
            let bad = |e: windows::core::Error| Error::new(e.message());
            GetSecurityDescriptorOwner(s.0, &mut own, &mut a).map_err(bad)?;
            GetSecurityDescriptorDacl(s.0, &mut a, &mut acl, &mut b).map_err(bad)?;
            let what = OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
            let e = SetNamedSecurityInfoW(&HSTRING::from(p.as_os_str()), SE_FILE_OBJECT, what, Some(own), None, Some(acl), None);
            if e.0 != 0 { Err(Error::new(format!("права на {}: помилка {}", p.display(), e.0))) } else { Ok(()) }
        }
    }
    one(dir, OPEN)?;
    for f in std::fs::read_dir(dir)?.flatten() {
        let Ok(m) = std::fs::symlink_metadata(f.path()) else {
            continue;
        };
        if m.file_attributes() & REPARSE != 0 {
            continue;
        }
        if m.is_dir() {
            // Тимчасові теки з паролями закриті щільніше: їх не послаблюємо
            let name = f.file_name().to_string_lossy().to_string();
            if !name.starts_with("save-") && !name.starts_with("open-") {
                protect(&f.path())?;
            }
        } else {
            one(&f.path(), &OPEN.replace("OICI", ""))?;
        }
    }
    Ok(())
}
/// Теки, що лишилися після раптового вимкнення: у них могли бути паролі Wi-Fi.
/// Кликати, лише коли інших копій програми немає
pub fn sweep(dir: &Path) {
    if !safe(dir) {
        return;
    }
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().to_string();
        let ours = ["save-", "open-", "update-"].iter().any(|p| n.strip_prefix(p).is_some_and(|r| r.len() == 32 && r.bytes().all(|b| b.is_ascii_hexdigit())));
        if ours && f.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir_all(f.path());
        }
    }
}
pub fn random_name() -> String {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("Windows не дала випадкових чисел");
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Закрита тимчасова тека, що стирається сама
pub struct TempDir(pub PathBuf);
impl TempDir {
    pub fn new(data: &Path, name: &str) -> Result<TempDir> {
        let p = data.join(format!("{name}-{}", random_name()));
        make(&p, PRIVATE)?;
        Ok(TempDir(p))
    }
    #[doc(hidden)]
    pub fn plain(data: &Path, name: &str) -> Result<TempDir> {
        let p = data.join(format!("{name}-{}", random_name()));
        std::fs::create_dir(&p)?;
        Ok(TempDir(p))
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
