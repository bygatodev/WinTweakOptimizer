//! Томи з літерами: місце, лад файлової системи, перевірка й оптимізація.
//! Вікно називає лише літеру, і вона має бути у свіжому переліку: у команду потрапляє тільки вона.
use crate::os::{final_words, system32};
use crate::{Ctx, Error, Result, Step};
use serde::Serialize;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOVABLE};
use windows::core::HSTRING;

/// Завдання, яким Windows сама оптимізує диски щотижня
pub const PLAN: &str = r"\Microsoft\Windows\Defrag\ScheduledDefrag";

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Volume {
    /// «C»
    pub id: String,
    pub label: String,
    pub fs: String,
    pub size: u64,
    pub free: u64,
    /// SSD, HDD або порожньо, якщо диск не каже
    pub kind: &'static str,
    pub usb: bool,
    pub system: bool,
    /// Windows позначила том як такий, що має помилки
    pub dirty: bool,
}
impl Volume {
    /// Перевіряти вміємо лише те, що вміє chkdsk
    pub fn can_check(&self) -> bool {
        matches!(self.fs.as_str(), "NTFS" | "FAT" | "FAT32" | "exFAT")
    }
    /// Файлові системи, які бере defrag
    pub fn can_optimize(&self) -> bool {
        !self.dirty && matches!(self.fs.as_str(), "NTFS" | "ReFS" | "FAT" | "FAT32")
    }
}
struct Dev(HANDLE);
impl Drop for Dev {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
impl Dev {
    fn open(c: char, access: u32) -> Option<Dev> {
        unsafe { CreateFileW(&HSTRING::from(format!(r"\\.\{c}:")), access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }.ok().map(Dev)
    }
    /// Властивість накопичувача. `T` має бути простою структурою Windows
    fn ask<T: Default>(&self, what: STORAGE_PROPERTY_ID) -> Option<T> {
        let q = STORAGE_PROPERTY_QUERY { PropertyId: what, QueryType: PropertyStandardQuery, ..Default::default() };
        let mut v = T::default();
        let mut n = 0;
        unsafe {
            DeviceIoControl(self.0, IOCTL_STORAGE_QUERY_PROPERTY, Some(&q as *const _ as _), size_of_val(&q) as u32, Some(&mut v as *mut _ as _), size_of::<T>() as u32, Some(&mut n), None).ok()?;
        }
        (n > 0).then_some(v)
    }
    fn dirty(&self) -> bool {
        let (mut v, mut n) = (0u32, 0);
        unsafe { DeviceIoControl(self.0, FSCTL_IS_VOLUME_DIRTY, None, 0, Some(&mut v as *mut _ as _), 4, Some(&mut n), None) }.is_ok() && n == 4 && v & VOLUME_IS_DIRTY != 0
    }
}
fn one(c: char, system: char) -> Option<Volume> {
    let root = HSTRING::from(format!("{c}:\\"));
    let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
    let (mut label, mut fs) = ([0u16; 261], [0u16; 261]);
    let (mut size, mut free) = (0, 0);
    unsafe {
        if ![DRIVE_FIXED, DRIVE_REMOVABLE].contains(&GetDriveTypeW(&root)) {
            return None;
        }
        // Порожній кардридер чи замкнений BitLocker: показувати нічого
        GetVolumeInformationW(&root, Some(&mut label), None, None, None, Some(&mut fs)).ok()?;
        GetDiskFreeSpaceExW(&root, None, Some(&mut size), Some(&mut free)).ok()?;
    }
    // Властивості диска Windows віддає й без права читати його вміст
    let d = Dev::open(c, 0);
    let bus = d.as_ref().and_then(|d| d.ask::<STORAGE_DEVICE_DESCRIPTOR>(StorageDeviceProperty)).map(|p| p.BusType);
    let slow = d.as_ref().and_then(|d| d.ask::<DEVICE_SEEK_PENALTY_DESCRIPTOR>(StorageDeviceSeekPenaltyProperty)).map(|p| p.IncursSeekPenalty != 0);
    let kind = match slow {
        _ if bus == Some(BusTypeNvme) => "SSD",
        Some(false) => "SSD",
        Some(true) => "HDD",
        None => "",
    };
    let dirty = Dev::open(c, GENERIC_READ.0).is_some_and(|d| d.dirty());
    Some(Volume { id: c.to_string(), label: text(&label), fs: text(&fs), size, free, kind, usb: bus == Some(BusTypeUsb), system: c == system, dirty })
}
pub fn list() -> Vec<Volume> {
    let sys = system32("").display().to_string().chars().next().unwrap_or('C').to_ascii_uppercase();
    let bits = unsafe { GetLogicalDrives() };
    (b'A'..=b'Z').filter(|c| bits >> (c - b'A') & 1 == 1).filter_map(|c| one(c as char, sys)).collect()
}
pub fn find(id: &str) -> Result<Volume> {
    list().into_iter().find(|v| v.id == id).ok_or_else(|| Error::new("Цього диска вже немає. Оновіть список."))
}

/// Чим скінчилося для одного тому
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub id: String,
    /// good, care, risk
    pub mark: &'static str,
    pub text: String,
    /// Дослівно, що написала сама Windows
    pub words: String,
    /// Варто запропонувати виправлення
    pub fix: bool,
}
pub fn check_args(v: &Volume) -> Vec<String> {
    let mut a = vec![format!("{}:", v.id)];
    if v.fs == "NTFS" {
        a.push("/scan".into());
    }
    a
}
/// SSD: лише TRIM. HDD: те, що для нього визначить сама Windows, тобто дефрагментація
pub fn optimize_args(v: &Volume) -> Vec<String> {
    let mut a = vec![format!("{}:", v.id)];
    a.extend(if v.kind == "SSD" { ["/L", "/U"] } else { ["/O", "/U"] }.map(String::from));
    a
}
/// Коди chkdsk описані в документації Microsoft. Невідомий код добрим не вважаємо
pub fn check_verdict(code: i32, dirty: bool) -> (&'static str, &'static str, bool) {
    match code {
        0 | 2 if !dirty => ("good", "Помилок немає", false),
        1 => ("good", "Знайдено помилки, і їх уже виправлено", false),
        0 | 2 => ("care", "Windows позначила цей диск для перевірки", true),
        3 => ("risk", "Є помилки, або диск не вдалося перевірити", true),
        _ => ("care", "Перевірка не завершилася", false),
    }
}
fn remember(ctx: &Ctx, what: &str, id: &str) {
    let _ = ctx.state().save_opt(&format!("{what}_{id}"), crate::now(false));
}
/// Коли востаннє робили це через WinTweakOptimizer
pub fn last(ctx: &Ctx, what: &str, id: &str) -> String {
    ctx.state().opts.get(&format!("{what}_{id}")).and_then(|v| v.as_str()).unwrap_or("").to_string()
}
fn live(ctx: &Ctx, exe: &str, args: &[String], title: &str, at: (f64, f64), step: &Step) -> Result<crate::os::Output> {
    step.go(title, at.0)?;
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    ctx.os.tool_live(exe, &args, step, &|p| {
        let _ = step.go(&format!("{title}: {p}%"), at.0 + at.1 * p as f64 / 100.0);
    })
}
pub fn check(ctx: &Ctx, v: &Volume, at: (f64, f64), step: &Step) -> Result<Report> {
    if !v.can_check() {
        return Err(Error::new(format!("Диск {}: файлову систему {} Windows перевіряє сама.", v.id, v.fs)));
    }
    let o = live(ctx, "chkdsk.exe", &check_args(v), &format!("Диск {}:", v.id), at, step)?;
    let (mark, text, fix) = check_verdict(o.code, find(&v.id).is_ok_and(|v| v.dirty));
    ctx.write_log(&format!("Перевірка диска {}: {text} (код {})", v.id, o.code));
    if o.code <= 3 && o.code >= 0 {
        remember(ctx, "disk_check", &v.id);
    }
    Ok(Report { id: v.id.clone(), mark, text: text.into(), words: final_words(&o.out), fix })
}
pub fn optimize(ctx: &Ctx, v: &Volume, at: (f64, f64), step: &Step) -> Result<Report> {
    if !v.can_optimize() {
        return Err(Error::new(if v.dirty {
            format!("Диск {}: спершу виправте помилки.", v.id)
        } else {
            format!("Диск {}: файлову систему {} не оптимізують.", v.id, v.fs)
        }));
    }
    let o = live(ctx, "defrag.exe", &optimize_args(v), &format!("Диск {}:", v.id), at, step)?;
    let ok = o.code == 0;
    let text = match (ok, v.kind) {
        (true, "SSD") => "TRIM виконано",
        (true, "HDD") => "Дефрагментовано",
        (true, _) => "Оптимізовано",
        _ => "Windows не змогла оптимізувати",
    };
    ctx.write_log(&format!("Оптимізація диска {}: {text} (код {})", v.id, o.code));
    if ok {
        remember(ctx, "disk_opt", &v.id);
    }
    Ok(Report { id: v.id.clone(), mark: if ok { "good" } else { "care" }, text: text.into(), words: final_words(&o.out), fix: false })
}
/// Виправлення веде вікно консолі: Windows може спитати, чи відкласти його до перезавантаження, і відповідає людина
pub fn fix(ctx: &Ctx, v: &Volume) -> Result<()> {
    if !v.can_check() {
        return Err(Error::new("Цю файлову систему Windows виправляє сама."));
    }
    ctx.write_log(&format!("Виправлення диска {}: відкрито вікно", v.id));
    ctx.os.console(&fix_line(v))
}
pub fn fix_line(v: &Volume) -> String {
    format!("chkdsk {}: {}", v.id, if v.fs == "NTFS" { "/spotfix" } else { "/f" })
}
/// Чи оптимізує Windows диски сама. `None`: такого завдання немає
pub fn plan(ctx: &Ctx) -> Option<bool> {
    ctx.os.tasks(PLAN).first().map(|t| t.enabled)
}
pub fn set_plan(ctx: &Ctx, on: bool) -> Result<()> {
    {
        let was = plan(ctx).unwrap_or(true);
        let mut s = ctx.state();
        if !s.saved.contains_key("defrag_plan") {
            s.saved.insert("defrag_plan".into(), was.into());
            s.save()?;
        }
    }
    ctx.os.task_enable(PLAN, on)?;
    ctx.write_log(&format!("Щотижнева оптимізація дисків: {}", if on { "увімкнено" } else { "вимкнено" }));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(fs: &str, kind: &'static str) -> Volume {
        Volume { id: "D".into(), fs: fs.into(), kind, ..Default::default() }
    }
    #[test]
    fn ssd_is_never_defragmented() {
        assert_eq!(optimize_args(&v("NTFS", "SSD")), ["D:", "/L", "/U"]);
        assert_eq!(optimize_args(&v("NTFS", "HDD")), ["D:", "/O", "/U"]);
        assert_eq!(optimize_args(&v("NTFS", "")), ["D:", "/O", "/U"]);
    }
    #[test]
    fn check_only_reads() {
        for fs in ["NTFS", "FAT32", "exFAT"] {
            let a = check_args(&v(fs, ""));
            assert!(!a.iter().any(|a| ["/f", "/r", "/x", "/b", "/spotfix"].contains(&a.to_lowercase().as_str())), "{a:?}");
        }
        assert_eq!(check_args(&v("NTFS", "")), ["D:", "/scan"]);
        assert!(!v("ReFS", "").can_check() && v("ReFS", "").can_optimize() && !v("exFAT", "").can_optimize());
        assert_eq!(fix_line(&v("NTFS", "")), "chkdsk D: /spotfix");
        assert_eq!(fix_line(&v("exFAT", "")), "chkdsk D: /f");
    }
    #[test]
    fn verdicts() {
        assert_eq!(check_verdict(0, false).0, "good");
        assert!(check_verdict(0, true).2, "позначений том варто виправити");
        assert!(check_verdict(3, false).2);
        for c in [-1, 4, 50] {
            assert_ne!(check_verdict(c, false).0, "good", "{c}");
        }
        assert!(!Volume { dirty: true, ..v("NTFS", "HDD") }.can_optimize());
    }
    #[test]
    fn list_has_system_volume() {
        let l = list();
        assert_eq!(l.iter().filter(|v| v.system).count(), 1, "{l:?}");
        assert!(l.iter().all(|v| v.id.len() == 1 && v.free <= v.size));
        assert!(find("C&calc").is_err() && find("").is_err());
    }
}
