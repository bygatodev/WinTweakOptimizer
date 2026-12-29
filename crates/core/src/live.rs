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
                v.push(format!("{}×{}, {} Гц", m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency));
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
}
pub fn now() -> Live {
    use crate::clean::human;
    let (all, free) = memory();
    let (mut df, mut da) = (0, 0);
    let root = crate::os::windir().parent().map(|p| p.to_path_buf()).unwrap_or_default();
    unsafe {
        let _ = GetDiskFreeSpaceExW(&HSTRING::from(root.as_os_str()), Some(&mut df), Some(&mut da), None);
    }
    Live { cpu: cpu(), mem_all: human(all), mem_used: human(all - free), disk_free: human(df), disk_all: human(da) }
}
