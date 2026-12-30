//! Дії для одного тому: швидкість, найбільші теки, назва, безпечне витягання, вікно форматування самої Windows.
use crate::clean::{self, human};
use crate::drive::{Aligned, Dev};
use crate::volumes::Volume;
use crate::{Ctx, Error, Result, Step};
use serde::Serialize;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Ioctl::GUID_DEVINTERFACE_DISK;
use windows::core::{HSTRING, PCWSTR};

/// Байтів за секунду
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Speed {
    pub read: u64,
    pub write: u64,
    /// Дрібними шматками по 4 КБ врозкид: так працюють програми
    pub read4: u64,
    pub write4: u64,
}
const MB: usize = 1 << 20;
const FILE: usize = 512 * MB;
/// Тимчасовий файл, який зникає разом із дескриптором, навіть якщо програму закрити
struct Temp(HANDLE);
impl Drop for Temp {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
impl Temp {
    fn at(&self, at: u64) -> Result<()> {
        unsafe { SetFilePointerEx(self.0, at as i64, None, FILE_BEGIN) }.map_err(|e| Error::new(e.message()))
    }
    fn read(&self, at: u64, b: &mut [u8]) -> Result<()> {
        self.at(at)?;
        unsafe { ReadFile(self.0, Some(b), None, None) }.map_err(|e| Error::new(e.message()))
    }
    fn write(&self, at: u64, b: &[u8]) -> Result<()> {
        self.at(at)?;
        unsafe { WriteFile(self.0, Some(b), None, None) }.map_err(|e| Error::new(e.message()))
    }
}
/// Прості випадкові числа: справжня випадковість тут не потрібна, важливо лише, щоб диск не міг стиснути
fn next(x: &mut u64) -> u64 {
    *x ^= *x << 13;
    *x ^= *x >> 7;
    *x ^= *x << 17;
    *x
}
fn rate(bytes: usize, t: Instant) -> u64 {
    (bytes as f64 / t.elapsed().as_secs_f64().max(0.001)) as u64
}
pub fn speed(ctx: &Ctx, v: &Volume, step: &Step) -> Result<Speed> {
    if v.free < 2 * FILE as u64 {
        return Err(Error::new("Замало вільного місця: для виміру треба хоча б 1 ГБ."));
    }
    // На диску з Windows пишемо у власну закриту теку, на решті в корінь
    let own = if v.system { Some(ctx.temp("speed")?) } else { None };
    let dir = own.as_ref().map_or_else(|| PathBuf::from(format!("{}:\\", v.id)), |t| t.0.clone());
    measure(&dir.join(format!("wto-{}.tmp", crate::datadir::random_name())), step)
}
fn measure(f: &std::path::Path, step: &Step) -> Result<Speed> {
    let flags = FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH | FILE_FLAG_DELETE_ON_CLOSE | FILE_ATTRIBUTE_HIDDEN;
    let h = unsafe { CreateFileW(&HSTRING::from(f.as_os_str()), GENERIC_READ.0 | GENERIC_WRITE.0, FILE_SHARE_DELETE, None, CREATE_NEW, flags, None) };
    let t = Temp(h.map_err(|e| Error::new(format!("Windows не дозволила створити тимчасовий файл: {}", e.message())))?);
    let mut buf = Aligned::new(MB);
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    for c in buf.get().as_chunks_mut::<8>().0 {
        *c = next(&mut x).to_le_bytes();
    }
    let long = Duration::from_secs(12);
    let mut out = Speed::default();
    // Повільна флешка весь файл не встигне: далі працюємо лише з тим, що записано
    let from = Instant::now();
    let mut size = 0;
    while size < FILE && (from.elapsed() < long || size < 8 * MB) {
        step.go("Записую великий файл", 0.35 * size as f64 / FILE as f64)?;
        t.write(size as u64, buf.get())?;
        size += MB;
    }
    out.write = rate(size, from);
    let from = Instant::now();
    let mut done = 0;
    while done < size && from.elapsed() < long {
        step.go("Читаю великий файл", 0.35 + 0.35 * done as f64 / size as f64)?;
        t.read(done as u64, buf.get())?;
        done += MB;
    }
    out.read = rate(done, from);
    for write in [false, true] {
        let from = Instant::now();
        let mut n = 0;
        while from.elapsed() < Duration::from_secs(3) {
            if n % 64 == 0 {
                step.go(if write { "Записую врозкид" } else { "Читаю врозкид" }, 0.7 + if write { 0.15 } else { 0.0 } + 0.05 * from.elapsed().as_secs_f64())?;
            }
            let at = next(&mut x) % (size / 4096) as u64 * 4096;
            let b = &mut buf.get()[..4096];
            if write {
                t.write(at, b)?
            } else {
                t.read(at, b)?
            }
            n += 1;
        }
        *(if write { &mut out.write4 } else { &mut out.read4 }) = rate(n * 4096, from);
    }
    Ok(out)
}
/// Найбільші теки в корені тому й скільки займають файли просто в корені
pub fn space(v: &Volume, step: &Step) -> Result<Vec<(String, String, f64)>> {
    let root = PathBuf::from(format!("{}:\\", v.id));
    let all: Vec<_> = std::fs::read_dir(&root)?.flatten().filter_map(|e| Some((e.file_type().ok()?, e))).collect();
    let mut list = vec![];
    for (i, (t, e)) in all.iter().enumerate() {
        step.go(&e.path().display().to_string(), i as f64 / all.len() as f64)?;
        let n = if t.is_dir() {
            clean::size(&e.path(), step)
        } else if t.is_file() {
            e.metadata().map_or(0, |m| m.len())
        } else {
            0
        };
        list.push((n, e.path().display().to_string()));
    }
    if step.stopped() {
        return Err(Error::new(crate::CANCELLED));
    }
    list.sort_by_key(|x| std::cmp::Reverse(x.0));
    let used = v.size.saturating_sub(v.free).max(1) as f64;
    Ok(list.into_iter().filter(|x| x.0 > 0).take(15).map(|(n, p)| (p, human(n), (n as f64 / used).min(1.0))).collect())
}
/// Скільки знаків дозволяє файлова система
fn longest(fs: &str) -> usize {
    if fs == "NTFS" || fs == "ReFS" { 32 } else { 11 }
}
pub fn rename(ctx: &Ctx, v: &Volume, name: &str) -> Result<()> {
    let name = name.trim();
    if name.encode_utf16().count() > longest(&v.fs) || name.chars().any(|c| c.is_control() || r#"*?/\|.,;:+=[]<>""#.contains(c)) {
        return Err(Error::new(format!("Назва задовга або має заборонені знаки. Для {} дозволено до {} знаків.", v.fs, longest(&v.fs))));
    }
    unsafe { SetVolumeLabelW(&HSTRING::from(format!("{}:\\", v.id)), &HSTRING::from(name)) }.map_err(|e| Error::new(e.message()))?;
    ctx.write_log(&format!("Диск {}: нова назва «{name}», була «{}»", v.id, v.label));
    Ok(())
}
/// Те саме, що «Безпечне видалення пристрою»: Windows дописує все й відмовляє, якщо файли ще відкрито
pub fn eject(ctx: &Ctx, v: &Volume) -> Result<()> {
    if !v.usb || v.system {
        return Err(Error::new("Витягнути можна лише диск, підʼєднаний через USB."));
    }
    let n = Dev::open(&format!(r"\\.\{}:", v.id), false, false)?.number().ok_or_else(|| Error::new("Windows не назвала цього диска."))?;
    let node = devnode(n).ok_or_else(|| Error::new("Windows не назвала цього диска."))?;
    unsafe {
        // Витягають не сам диск, а USB-пристрій, у якому він живе
        let mut up = 0;
        if CM_Get_Parent(&mut up, node, 0) != CR_SUCCESS {
            return Err(Error::new("Windows не назвала цього диска."));
        }
        for _ in 0..3 {
            let mut why = PNP_VETO_TYPE::default();
            let mut who = [0u16; 260];
            if CM_Request_Device_EjectW(up, Some(&mut why), Some(&mut who), 0) == CR_SUCCESS && why == PNP_VetoTypeUnknown {
                ctx.write_log(&format!("Диск {} безпечно витягнуто", v.id));
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(400));
        }
    }
    Err(Error::new("Диск ще зайнятий. Закрийте файли, теки й програми, відкриті з нього, і спробуйте ще раз."))
}
fn devnode(n: u32) -> Option<u32> {
    unsafe {
        let set = SetupDiGetClassDevsW(Some(&GUID_DEVINTERFACE_DISK), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE).ok()?;
        let mut found = None;
        for i in 0..64 {
            let mut d = SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
            if SetupDiEnumDeviceInterfaces(set, None, &GUID_DEVINTERFACE_DISK, i, &mut d).is_err() {
                break;
            }
            let mut raw = [0u64; 130];
            let p = raw.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*p).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            let mut info = SP_DEVINFO_DATA { cbSize: size_of::<SP_DEVINFO_DATA>() as u32, ..Default::default() };
            if SetupDiGetDeviceInterfaceDetailW(set, &d, Some(p), 1040, None, Some(&mut info)).is_err() {
                continue;
            }
            let path = PCWSTR(&raw const (*p).DevicePath as *const u16);
            if Dev::open(&path.to_string().unwrap_or_default(), false, false).ok().and_then(|d| d.number()) == Some(n) {
                found = Some(info.DevInst);
                break;
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
        found
    }
}
/// Відкриває вікно «Форматування» самої Windows: вона й питає, і форматує
pub fn format(v: &Volume, owner: isize) -> Result<()> {
    if v.system {
        return Err(Error::new("Диск із Windows форматувати не можна."));
    }
    let n = v.id.bytes().next().filter(u8::is_ascii_uppercase).map(|c| (c - b'A') as u32).ok_or_else(|| Error::new("Невідома дія."))?;
    // 0xFFFF: звичайний розмір. Відповідь не важлива: людина могла просто закрити вікно
    unsafe { windows::Win32::UI::Shell::SHFormatDrive(windows::Win32::Foundation::HWND(owner as _), n, windows::Win32::UI::Shell::SHFMT_ID_DEFAULT, Default::default()) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn speed_leaves_nothing() {
        let d = std::env::temp_dir().join(format!("wt-speed-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let s = Step::silent();
        s.stop();
        assert!(measure(&d.join("a.tmp"), &s).is_err(), "скасовується");
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0, "файла не лишилося");
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn label_limits() {
        assert_eq!((longest("NTFS"), longest("exFAT"), longest("FAT32")), (32, 11, 11));
        let mut x = 1;
        assert!((0..100).map(|_| next(&mut x)).collect::<std::collections::HashSet<_>>().len() == 100);
    }
}
