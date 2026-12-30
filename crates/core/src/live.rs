//! Те, що змінюється щосекунди: процесор, памʼять, вільне місце.
use serde::Serialize;
use std::sync::Mutex;
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{GetSystemTimes, OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_SET_QUOTA};
use windows::core::HSTRING;

/// Уся й вільна памʼять
pub fn memory() -> (u64, u64) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut m);
    }
    (m.ullTotalPhys, m.ullAvailPhys)
}
pub fn trim() {
    for (pid, _) in crate::user::processes() {
        unsafe {
            if let Ok(h) = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA, false, pid) {
                let _ = EmptyWorkingSet(h);
                let _ = CloseHandle(h);
            }
        }
    }
}
/// Завантаження процесора від минулого виклику, %. Перший раз немає з чим порівняти
fn cpu() -> Option<u32> {
    static WAS: Mutex<(u64, u64)> = Mutex::new((0, 0));
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
    let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    // Час ядра вже містить час простою
    let (idle, all) = (n(idle), n(kernel) + n(user));
    let was = std::mem::replace(&mut *WAS.lock().unwrap_or_else(|e| e.into_inner()), (idle, all));
    let d = all.checked_sub(was.1).filter(|d| *d > 0 && was.1 > 0)?;
    Some((100 - (100 * idle.saturating_sub(was.0) / d).min(100)) as u32)
}
/// Справжня роздільність і частота кожного екрана
pub fn screens() -> Vec<String> {
    monitors().into_iter().map(|m| m.1).collect()
}
/// Де в реєстрі лежить паспорт екрана (`AUO7EAD\4&…`), його режим і відеокарта. Дубльовані екрани мають один режим на двох
pub fn monitors() -> Vec<(String, String, String)> {
    use windows::Win32::Graphics::Gdi::*;
    use windows::core::PCWSTR;
    let mut v = vec![];
    for i in 0..16 {
        let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
        unsafe {
            if !EnumDisplayDevicesW(None, i, &mut d, 0).as_bool() {
                break;
            }
            if d.StateFlags.contains(DISPLAY_DEVICE_ATTACHED_TO_DESKTOP) && EnumDisplaySettingsW(PCWSTR(d.DeviceName.as_ptr()), ENUM_CURRENT_SETTINGS, &mut m).as_bool() {
                let mode = format!("{}×{}, {} Гц", m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency);
                let card = String::from_utf16_lossy(&d.DeviceString).split('\0').next().unwrap_or("").to_string();
                let before = v.len();
                for k in 0..8 {
                    let mut x = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
                    // 1: назвати пристрій повним шляхом `\\?\DISPLAY#AUO7EAD#4&…#{…}`
                    if !EnumDisplayDevicesW(PCWSTR(d.DeviceName.as_ptr()), k, &mut x, 1).as_bool() {
                        break;
                    }
                    if x.StateFlags.contains(DISPLAY_DEVICE_ACTIVE) {
                        let id = String::from_utf16_lossy(&x.DeviceID);
                        v.push((id.split('#').skip(1).take(2).collect::<Vec<_>>().join("\\"), mode.clone(), card.clone()));
                    }
                }
                if v.len() == before {
                    v.push((String::new(), mode, card));
                }
            }
        }
    }
    v
}
#[derive(Serialize)]
pub struct Live {
    pub cpu: Option<u32>,
    pub mem_all: String,
    pub mem_used: String,
    pub disk_free: String,
    pub disk_all: String,
    /// Памʼять, %
    pub mem: u32,
    /// Байтів за секунду: мережа вниз і вгору, диски читають і пишуть
    pub down: Option<u64>,
    pub up: Option<u64>,
    pub read: Option<u64>,
    pub write: Option<u64>,
}
/// Скільки байтів пройшло через справжні мережеві карти від запуску
fn net() -> (u64, u64) {
    use windows::Win32::NetworkManagement::IpHelper::*;
    let mut t = std::ptr::null_mut();
    unsafe {
        if GetIfTable2(&mut t).0 != 0 || t.is_null() {
            return (0, 0);
        }
        let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        // Перший біт: справжній пристрій. Фільтри й віртуальні карти рахували б те саме вдруге
        let r = rows.iter().filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 1 != 0 && r.OperStatus.0 == 1).fold((0, 0), |a, r| (a.0 + r.InOctets, a.1 + r.OutOctets));
        FreeMibTable(t as _);
        r
    }
}
/// Скільки прочитали й записали всі диски
fn drives() -> (u64, u64) {
    use crate::drive::Dev;
    use windows::Win32::System::Ioctl::IOCTL_DISK_PERFORMANCE;
    static LIST: std::sync::OnceLock<Vec<Dev>> = std::sync::OnceLock::new();
    let n = |b: &[u8], at: usize| b.get(at..at + 8).map_or(0, |x| i64::from_le_bytes(x.try_into().unwrap()).max(0) as u64);
    LIST.get_or_init(|| (0..32).filter_map(Dev::watch).collect()).iter().filter_map(|d| d.ctl(IOCTL_DISK_PERFORMANCE, &[], 88)).fold((0, 0), |a, b| (a.0 + n(&b, 0), a.1 + n(&b, 8)))
}
type Seen = Option<(std::time::Instant, [u64; 4])>;
/// Швидкості від минулого виклику
fn rates() -> [Option<u64>; 4] {
    static WAS: Mutex<Seen> = Mutex::new(None);
    let ((a, b), (c, d)) = (net(), drives());
    let now = (std::time::Instant::now(), [a, b, c, d]);
    let was = WAS.lock().unwrap_or_else(|e| e.into_inner()).replace(now);
    let Some((t, old)) = was else { return [None; 4] };
    let s = now.0.duration_since(t).as_secs_f64();
    // Карту вимкнули чи диск відʼєднали: лічильник зменшився, і різниця нічого не означає
    std::array::from_fn(|i| (s > 0.2 && s < 30.0).then(|| now.1[i].checked_sub(old[i]).map(|d| (d as f64 / s) as u64)).flatten())
}
pub fn now() -> Live {
    use crate::clean::human;
    let (all, free) = memory();
    let (mut df, mut da) = (0, 0);
    let root = crate::os::windir().parent().map(|p| p.to_path_buf()).unwrap_or_default();
    unsafe {
        let _ = GetDiskFreeSpaceExW(&HSTRING::from(root.as_os_str()), Some(&mut df), Some(&mut da), None);
    }
    let [down, up, read, write] = rates();
    Live { mem: ((all - free) * 100 / all.max(1)) as u32, down, up, read, write, cpu: cpu(), mem_all: human(all), mem_used: human(all - free), disk_free: human(df), disk_all: human(da) }
}
