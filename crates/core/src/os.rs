//! Усе, що міняє Windows повз реєстр. У тестах замість цього стоїть підставна Windows.
use crate::{CANCELLED, Error, Result, Step};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct Output {
    pub code: i32,
    pub out: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub path: String,
    pub enabled: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Scheme {
    pub guid: String,
    pub name: String,
    pub active: bool,
}

/// Мережева карта
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Adapter {
    pub guid: String,
    pub name: String,
    pub desc: String,
    pub index: u32,
    pub up: bool,
    pub physical: bool,
    pub wifi: bool,
    pub speed: u64,
}

pub trait Os: Send + Sync {
    fn adapters(&self) -> Vec<Adapter>;
    /// Адреси через кому; порожньо: як дає мережа
    fn dns_set(&self, a: &Adapter, v4: &str, v6: &str) -> Result<()>;
    /// Завдання, що стартують зі входом чи запуском ПК, крім самої Windows, і їхні команди
    fn startup_tasks(&self) -> Vec<(Task, String)>;
    fn svc_config(&self, name: &str, mode: &str) -> Result<()>;
    fn svc_stop(&self, name: &str);
    /// Зупиняє службу й ті, що від неї залежать, і чекає. Відповідь: що запустити знову, у потрібному порядку
    fn svc_halt(&self, name: &str) -> Result<Vec<String>>;
    fn svc_start(&self, name: &str) -> Result<()>;
    /// `\Тека\Назва`, у назві дозволено `*` наприкінці
    fn tasks(&self, spec: &str) -> Vec<Task>;
    fn task_enable(&self, path: &str, on: bool) -> Result<()>;
    fn schemes(&self) -> Vec<Scheme>;
    fn power_get(&self, scheme: &str, sub: &str, item: &str) -> Option<(u32, u32)>;
    fn power_set(&self, scheme: &str, sub: &str, item: &str, ac: Option<u32>, dc: Option<u32>) -> Result<()>;
    fn power_activate(&self, scheme: &str) -> Result<()>;
    fn power_clone(&self, from: &str, name: &str) -> Result<String>;
    fn power_delete(&self, scheme: &str) -> Result<()>;
    /// Програма із System32, без командного рядка
    fn tool(&self, exe: &str, args: &[&str]) -> Result<Output>;
    /// Вбудований сценарій; дані йому дістаються лише через змінні середовища `WT_…`
    fn script(&self, code: &str, vars: &[(&str, &str)]) -> Result<Output>;
    /// Те саме, але людина може перервати
    fn tool_step(&self, exe: &str, args: &[&str], step: &Step) -> Result<Output>;
    fn script_step(&self, code: &str, vars: &[(&str, &str)], step: &Step) -> Result<Output>;
    /// Те саме, що `tool_step`, але каже відсоток, який друкує сама програма
    fn tool_live(&self, exe: &str, args: &[&str], step: &Step, _part: &dyn Fn(u32)) -> Result<Output> {
        self.tool_step(exe, args, step)
    }
    fn wallpaper(&self, file: &str);
    /// Куди веде ярлик і з якими параметрами
    fn link(&self, lnk: &Path) -> Option<(String, String)>;
    /// Лише в цьому сеансі
    fn kill(&self, exe: &str);
    /// Стала команда в новому вікні консолі
    fn console(&self, _line: &str) -> Result<()> {
        Err(Error::new("немає консолі"))
    }
    /// Відкриває так, як це зробила б сама людина: без прав адміністратора
    fn open(&self, _what: &str) -> Result<()> {
        Err(Error::new("немає Провідника"))
    }
    /// Запускає програму з нинішніми правами. Відповідь: код, якщо чекали
    fn start(&self, _exe: &Path, _args: &str, _wait: bool) -> Result<i32> {
        Err(Error::new("немає запуску"))
    }
    /// Запускає зі звичайними правами людини, в її сеансі
    fn run_as_user(&self, _sid: &str, _file: &str, _args: &str) -> Result<()> {
        Err(Error::new("немає запуску"))
    }
    /// У Кошик, щоб можна було повернути
    fn recycle(&self, _path: &Path) -> Result<()> {
        Err(Error::new("немає Кошика"))
    }
    /// Показати файл у Провіднику
    fn reveal(&self, _file: &Path) -> Result<()> {
        Err(Error::new("немає Провідника"))
    }
    fn notify(&self, area: &str);
    fn memory(&self) -> u64;
    fn fw_on(&self, rule: &str) -> bool;
    fn fw_block(&self, rule: &str, exe: &str, svc: &str) -> Result<()>;
    fn fw_remove(&self, rule: &str) -> Result<()>;
}

pub struct Windows;

pub fn system32(exe: &str) -> PathBuf {
    use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut b = [0u16; 260];
    let n = unsafe { GetSystemDirectoryW(Some(&mut b)) } as usize;
    let dir = if n > 0 && n < b.len() { String::from_utf16_lossy(&b[..n]) } else { r"C:\Windows\System32".into() };
    PathBuf::from(dir).join(exe)
}
pub fn windir() -> PathBuf {
    system32("").parent().map(PathBuf::from).unwrap_or_else(|| r"C:\Windows".into())
}
/// Програми Windows відповідають у кодуванні консолі
pub fn decode(b: &[u8]) -> String {
    // sfc у переспрямований потік пише UTF-16 без позначки. У тексті решти програм нульових байтів не буває
    if b.contains(&0) {
        let w: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        return String::from_utf16_lossy(&w).trim_start_matches('\u{feff}').to_string();
    }
    if let Ok(s) = std::str::from_utf8(b) {
        return s.trim_start_matches('\u{feff}').to_string();
    }
    use windows::Win32::Globalization::{GetOEMCP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
    unsafe {
        let cp = GetOEMCP();
        let n = MultiByteToWideChar(cp, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, None);
        let mut w = vec![0u16; n.max(0) as usize];
        MultiByteToWideChar(cp, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), b, Some(&mut w));
        String::from_utf16_lossy(&w)
    }
}
pub fn run(mut c: Command) -> Result<Output> {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    let o = c.stdin(Stdio::null()).creation_flags(NO_WINDOW).output().map_err(|e| Error::new(format!("{}: {e}", c.get_program().to_string_lossy())))?;
    let mut out = decode(&o.stdout);
    if !o.status.success() {
        out.push_str(&decode(&o.stderr));
    }
    Ok(Output { code: o.status.code().unwrap_or(-1), out })
}
/// Останній відсоток у виводі: мова Windows може бути будь-яка, а знак один
pub fn percent(t: &str) -> Option<u32> {
    let i = t.rfind('%')?;
    let n: String = t[..i].trim_end().chars().rev().take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',')).collect::<Vec<_>>().into_iter().rev().collect();
    n.split(['.', ',']).next()?.parse().ok().filter(|n| *n <= 100)
}
/// Підсумок словами самої Windows, без рядків поступу
pub fn final_words(t: &str) -> String {
    let mut v: Vec<&str> = t.split(['\r', '\n']).map(str::trim).filter(|l| !l.is_empty() && !l.contains('%')).collect();
    v.dedup();
    let from = v.len().saturating_sub(24);
    v[from..].join("\n")
}
/// Перериває лише власну програму, яку сама ж і запустила
pub fn run_step(c: Command, step: &Step) -> Result<Output> {
    run_live(c, step, &|_| {})
}
pub fn run_live(mut c: Command, step: &Step, part: &dyn Fn(u32)) -> Result<Output> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    let name = c.get_program().to_string_lossy().to_string();
    let bad = |e: std::io::Error| Error::new(format!("{name}: {e}"));
    let mut p = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(0x0800_0000).spawn().map_err(bad)?;
    let (mut a, mut b) = (p.stdout.take().unwrap(), p.stderr.take().unwrap());
    // Обидва потоки читаємо водночас: заповнений другий зупинив би програму назавжди
    let got = std::sync::Arc::new(std::sync::Mutex::new(vec![]));
    let put = got.clone();
    let read = std::thread::spawn(move || {
        let mut b = [0u8; 8192];
        while let Ok(n @ 1..) = a.read(&mut b) {
            put.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&b[..n]);
        }
    });
    let (mut seen, mut said) = (0, None);
    let errs = std::thread::spawn(move || {
        let mut v = vec![];
        let _ = b.read_to_end(&mut v);
        v
    });
    let code = loop {
        if let Some(s) = p.try_wait().map_err(bad)? {
            break s.code().unwrap_or(-1);
        }
        if step.stopped() {
            let _ = p.kill();
            let _ = p.wait();
            return Err(Error::new(CANCELLED));
        }
        let tail = {
            let v = got.lock().unwrap_or_else(|e| e.into_inner());
            // Парне місце: половинка знака UTF-16 зіпсувала б решту
            (v.len() > seen).then(|| {
                seen = v.len();
                v[v.len().saturating_sub(600) & !1..].to_vec()
            })
        };
        if let Some(n) = tail.and_then(|t| percent(&decode(&t))).filter(|n| said != Some(*n)) {
            said = Some(n);
            part(n);
        }
        std::thread::sleep(std::time::Duration::from_millis(40));
    };
    let _ = read.join();
    let mut out = decode(&got.lock().unwrap_or_else(|e| e.into_inner()));
    if code != 0 {
        out.push_str(&decode(&errs.join().unwrap_or_default()));
    }
    Ok(Output { code, out })
}
/// PowerShell без профілю людини й без її модулів
pub fn powershell(code: &str, vars: &[(&str, &str)]) -> Command {
    let pre = "$ErrorActionPreference='Stop';$ProgressPreference='SilentlyContinue';[Console]::OutputEncoding=New-Object Text.UTF8Encoding $false;";
    let full = format!("{pre}try{{{code}\n}}catch{{[Console]::Out.Write($_.Exception.Message);exit 1}}");
    let full: Vec<u8> = full.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut c = Command::new(system32(r"WindowsPowerShell\v1.0\powershell.exe"));
    c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &base64(&full)]);
    clean_env(&mut c);
    for (k, v) in vars {
        c.env(k, v);
    }
    c
}
/// Змінні середовища людини програмам з правами адміністратора не передаємо: `COR_PROFILER`, `PSModulePath`,
/// `windir` чи `PATH` змусили б їх завантажити чужий код
pub fn clean_env(c: &mut Command) {
    let sys = system32("");
    let win = sys.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| r"C:\Windows".into());
    let win = win.to_string_lossy().trim_end_matches('\\').to_string();
    let s32 = format!(r"{win}\System32");
    let drive = win.get(..2).unwrap_or("C:").to_string();
    let pf = format!(r"{drive}\Program Files");
    c.env_clear();
    // Теки профілю Windows дає сама, і програма звідти нічого не запускає
    for k in ["USERPROFILE", "APPDATA", "LOCALAPPDATA", "USERNAME", "USERDOMAIN", "COMPUTERNAME", "HOMEDRIVE", "HOMEPATH", "PROCESSOR_ARCHITECTURE", "NUMBER_OF_PROCESSORS"] {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    c.envs([
        ("SystemRoot", win.clone()),
        ("windir", win.clone()),
        ("SystemDrive", drive.clone()),
        ("ComSpec", format!(r"{s32}\cmd.exe")),
        ("PATHEXT", ".COM;.EXE;.BAT;.CMD".into()),
        ("PATH", format!(r"{s32};{win};{s32}\Wbem;{s32}\WindowsPowerShell\v1.0")),
        ("ProgramData", format!(r"{drive}\ProgramData")),
        ("ALLUSERSPROFILE", format!(r"{drive}\ProgramData")),
        ("ProgramW6432", pf.clone()),
        ("ProgramFiles(x86)", format!(r"{drive}\Program Files (x86)")),
        ("PSModulePath", format!(r"{s32}\WindowsPowerShell\v1.0\Modules;{pf}\WindowsPowerShell\Modules")),
        ("ProgramFiles", pf),
        ("TEMP", format!(r"{win}\Temp")),
        ("TMP", format!(r"{win}\Temp")),
    ]);
}
pub fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { A[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    s
}
/// «@shell32.dll,-8506» → справжня назва мовою Windows
pub fn resolve(t: &str) -> String {
    use windows::Win32::UI::Shell::SHLoadIndirectString;
    use windows::core::HSTRING;
    // Рядок міг написати й звичайний користувач: бібліотеку з мережі чи його теки права адміністратора не завантажать
    if !t.starts_with('@') {
        return t.to_string();
    }
    let low = t.to_lowercase();
    let file = low.trim_start_matches('@').split(',').next().unwrap_or("").trim_matches('"').replace("%systemroot%", &windir().display().to_string().to_lowercase());
    let win = format!("{}\\", windir().display().to_string().to_lowercase());
    let plain = !file.contains(['\\', '/', ':', '%']) && system32(&file).is_file();
    if !(plain || (file.starts_with(&win) && !file.contains(".."))) {
        return String::new();
    }
    let mut b = [0u16; 512];
    if unsafe { SHLoadIndirectString(&HSTRING::from(t), &mut b, None) }.is_err() {
        return String::new();
    }
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)])
}
const ICON: i32 = 32;
/// Точки малюнка: 32×32, байти R, G, B, прозорість
unsafe fn pixels(bmp: windows::Win32::Graphics::Gdi::HBITMAP) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Gdi::*;
    let mut px = vec![0u8; (ICON * ICON * 4) as usize];
    let mut h = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: ICON, biHeight: -ICON, biPlanes: 1, biBitCount: 32, ..Default::default() },
        ..Default::default()
    };
    unsafe {
        let mut b = BITMAP::default();
        if GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _)) == 0 || b.bmWidth != ICON || b.bmHeight.abs() != ICON {
            return None;
        }
        let dc = CreateCompatibleDC(None);
        let got = GetDIBits(dc, bmp, 0, ICON as u32, Some(px.as_mut_ptr() as _), &mut h, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        if got == 0 {
            return None;
        }
    }
    // Старі значки не мають прозорості зовсім
    let solid = px.as_chunks::<4>().0.iter().all(|p| p[3] == 0);
    for p in px.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        if solid {
            p[3] = 255;
        }
    }
    Some(px)
}
/// Забирає значок собі й знищує його
unsafe fn from_icon(i: windows::Win32::UI::WindowsAndMessaging::HICON) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Gdi::DeleteObject;
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        // За масштабу 125-200% Windows дає більший значок: зводимо до одного розміру
        let small = CopyImage(windows::Win32::Foundation::HANDLE(i.0), IMAGE_ICON, ICON, ICON, LR_COPYFROMRESOURCE).ok().map(|h| HICON(h.0));
        let mut ii = ICONINFO::default();
        let ok = GetIconInfo(small.unwrap_or(i), &mut ii).is_ok();
        let r = if ok { pixels(ii.hbmColor) } else { None };
        if ok {
            let _ = DeleteObject(ii.hbmColor.into());
            let _ = DeleteObject(ii.hbmMask.into());
        }
        if let Some(s) = small {
            let _ = DestroyIcon(s);
        }
        let _ = DestroyIcon(i);
        r
    }
}
/// Значок програми, як у Провіднику
pub fn icon(f: &Path) -> Option<Vec<u8>> {
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::*;
    use windows::core::HSTRING;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut i = SHFILEINFOW::default();
        if SHGetFileInfoW(&HSTRING::from(f.as_os_str()), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut i), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON) == 0 || i.hIcon.is_invalid() {
            return None;
        }
        from_icon(i.hIcon)
    }
}
/// Значок із запису `файл,номер`: так його вказують деінсталятори
pub fn icon_at(f: &Path, n: i32) -> Option<Vec<u8>> {
    use windows::Win32::UI::Shell::ExtractIconExW;
    use windows::Win32::UI::WindowsAndMessaging::HICON;
    if n == 0 {
        return icon(f);
    }
    let mut h = HICON::default();
    unsafe {
        ExtractIconExW(&windows::core::HSTRING::from(f.as_os_str()), n, Some(&mut h), None, 1);
        if h.is_invalid() { icon(f) } else { from_icon(h) }
    }
}
/// Значки застосунків зі Store: родина пакета малими літерами й точки. Читає теку «Програми» самої Windows
pub fn store_icons() -> std::collections::HashMap<String, Vec<u8>> {
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::DeleteObject;
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::*;
    use windows::core::{Interface, w};
    let mut out = std::collections::HashMap::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(all) = SHCreateItemFromParsingName::<_, _, IShellItem>(w!("shell:AppsFolder"), None).and_then(|r| r.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems)) else { return out };
        for _ in 0..2000 {
            let mut one = [None];
            if all.Next(&mut one, None).is_err() {
                break;
            }
            let Some(x) = one[0].take() else { break };
            let Ok(p) = x.GetDisplayName(SIGDN_PARENTRELATIVEPARSING) else { continue };
            let name = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as _));
            let Some((family, _)) = name.split_once('!') else { continue };
            let family = family.to_lowercase();
            if out.contains_key(&family) {
                continue;
            }
            if let Ok(b) = x.cast::<IShellItemImageFactory>().and_then(|f| f.GetImage(SIZE { cx: ICON, cy: ICON }, SIIGBF_ICONONLY)) {
                if let Some(px) = pixels(b) {
                    out.insert(family, px);
                }
                let _ = DeleteObject(b.into());
            }
        }
    }
    out
}
/// Опис і видавець із самого файла програми
pub fn file_info(f: &Path) -> (String, String) {
    use windows::Win32::Storage::FileSystem::*;
    use windows::core::{HSTRING, PCWSTR, w};
    let name = HSTRING::from(f.as_os_str());
    unsafe {
        let n = GetFileVersionInfoSizeW(&name, None);
        if n == 0 || n > 1 << 20 {
            return Default::default();
        }
        let mut b = vec![0u8; n as usize];
        if GetFileVersionInfoW(&name, None, n, b.as_mut_ptr() as _).is_err() {
            return Default::default();
        }
        let ask = |what: PCWSTR| {
            let (mut p, mut n) = (std::ptr::null_mut(), 0);
            VerQueryValueW(b.as_ptr() as _, what, &mut p, &mut n).as_bool().then_some((p, n as usize)).filter(|x| !x.0.is_null() && x.1 > 0)
        };
        let Some((p, _)) = ask(w!(r"\VarFileInfo\Translation")).filter(|x| x.1 >= 4) else { return Default::default() };
        let lang = std::slice::from_raw_parts(p as *const u16, 2);
        let get = |k: &str| {
            let q = HSTRING::from(format!(r"\StringFileInfo\{:04x}{:04x}\{k}", lang[0], lang[1]));
            let t = ask(PCWSTR(q.as_ptr())).map(|(p, n)| String::from_utf16_lossy(std::slice::from_raw_parts(p as *const u16, n))).unwrap_or_default();
            // Довжина буває більшою за сам рядок, і далі йде чужий уміст
            t.split('\0').next().unwrap_or("").trim().chars().filter(|c| !c.is_control()).take(120).collect::<String>()
        };
        (get("FileDescription"), get("CompanyName"))
    }
}
/// Помилка, якщо програма повернула не той код
pub fn good(exe: &str, o: Output, ok: &[i32]) -> Result<Output> {
    if ok.contains(&o.code) {
        return Ok(o);
    }
    let what: Vec<&str> = o.out.lines().map(str::trim).filter(|l| !l.is_empty()).take(2).collect();
    Err(Error::new(format!("{}: помилка {}. {}", exe.trim_end_matches(".exe"), o.code, what.join(" "))))
}

mod power {
    use super::*;
    use windows::Win32::Foundation::{HLOCAL, LocalFree, WIN32_ERROR};
    use windows::Win32::System::Power::*;
    use windows::core::GUID;
    pub fn guid(s: &str) -> Result<GUID> {
        let named = match s {
            "SUB_VIDEO" => "7516b95f-f776-4464-8c53-06167f40cc99",
            "VIDEOIDLE" => "3c0bc021-c8a8-4e07-a973-6b14cbcb2b7e",
            "SUB_DISK" => "0012ee47-9041-4b5d-9b77-535fba8b1442",
            "DISKIDLE" => "6738e2c4-e8a5-4a42-b16a-e040e769756e",
            "SUB_SLEEP" => "238c9fa8-0aad-41ed-83f4-97be242c8f20",
            "STANDBYIDLE" => "29f6c1db-86da-48c5-9fdb-f2b67b1f44da",
            "HIBERNATEIDLE" => "9d7815a6-7ee4-497e-8888-515a05f02364",
            "SUB_BUTTONS" => "4f971e89-eebd-4455-a8de-9e59040e7347",
            "LIDACTION" => "5ca83367-6e45-459f-a27b-476b1d01c936",
            "PBUTTONACTION" => "7648efa3-dd9c-4e3e-b566-50f929386280",
            "SBUTTONACTION" => "96996bc0-ad50-47ec-923b-6f41874dd9eb",
            x => x,
        };
        let h: String = named.chars().filter(|c| *c != '-').collect();
        if named.len() != 36 || h.len() != 32 {
            return Err(Error::new(format!("живлення: невідомий параметр {s}")));
        }
        u128::from_str_radix(&h, 16).map(GUID::from_u128).map_err(|_| Error::new(format!("живлення: невідомий параметр {s}")))
    }
    pub fn text(g: &GUID) -> String {
        format!("{g:?}").trim_matches(['{', '}']).to_lowercase()
    }
    pub fn ok(e: WIN32_ERROR) -> Result<()> {
        if e.0 == 0 { Ok(()) } else { Err(Error::new(format!("живлення: {}", windows::core::Error::from(e.to_hresult()).message()))) }
    }
    pub unsafe fn take(p: *mut GUID) -> GUID {
        unsafe {
            let g = *p;
            let _ = LocalFree(Some(HLOCAL(p as _)));
            g
        }
    }
    pub fn active() -> Option<GUID> {
        unsafe {
            let mut p = std::ptr::null_mut();
            if PowerGetActiveScheme(None, &mut p).0 != 0 || p.is_null() { None } else { Some(take(p)) }
        }
    }
    pub fn name(g: &GUID) -> String {
        unsafe {
            let mut n = 0u32;
            let _ = PowerReadFriendlyName(None, Some(g), None, None, None, &mut n);
            let mut b = vec![0u8; n as usize + 2];
            if PowerReadFriendlyName(None, Some(g), None, None, Some(b.as_mut_ptr()), &mut n).0 != 0 {
                return String::new();
            }
            let w: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
            String::from_utf16_lossy(&w)
        }
    }
}

mod sched {
    use super::*;
    use windows::Win32::System::Com::*;
    use windows::Win32::System::TaskScheduler::*;
    use windows::Win32::System::Variant::VARIANT;
    use windows::core::BSTR;
    pub struct Com;
    impl Com {
        pub fn new() -> Com {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            Com
        }
    }
    fn folder(dir: &str) -> windows::core::Result<ITaskFolder> {
        unsafe {
            let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
            let e = VARIANT::default();
            s.Connect(&e, &e, &e, &e)?;
            s.GetFolder(&BSTR::from(dir))
        }
    }
    fn info(t: &IRegisteredTask) -> windows::core::Result<Task> {
        unsafe { Ok(Task { path: String::from_utf16_lossy(&t.Path()?), enabled: t.Enabled()?.as_bool() }) }
    }
    pub fn list(spec: &str) -> Vec<Task> {
        let _c = Com::new();
        let (dir, name) = spec.rsplit_once('\\').unwrap_or(("", spec));
        let Ok(f) = folder(if dir.is_empty() { "\\" } else { dir }) else {
            return vec![];
        };
        unsafe {
            let Some(head) = name.strip_suffix('*') else {
                return f.GetTask(&BSTR::from(name)).and_then(|t| info(&t)).into_iter().collect();
            };
            let Ok(all) = f.GetTasks(1) else {
                return vec![];
            };
            let n = all.Count().unwrap_or(0);
            (1..=n)
                .filter_map(|i| all.get_Item(&VARIANT::from(i)).ok())
                .filter_map(|t| info(&t).ok())
                .filter(|t| t.path.rsplit('\\').next().unwrap_or("").to_lowercase().starts_with(&head.to_lowercase()))
                .collect()
        }
    }
    /// Уміст елемента XML, перший такий
    fn tag(xml: &str, name: &str) -> String {
        let Some(i) = xml.find(&format!("<{name}>")) else {
            return String::new();
        };
        let t = &xml[i + name.len() + 2..];
        let t = &t[..t.find("</").unwrap_or(0)];
        t.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
    }
    pub fn startup() -> Vec<(Task, String)> {
        fn walk(f: &ITaskFolder, v: &mut Vec<(Task, String)>) {
            unsafe {
                if let Ok(all) = f.GetTasks(1) {
                    for t in (1..=all.Count().unwrap_or(0)).filter_map(|i| all.get_Item(&VARIANT::from(i)).ok()) {
                        let Ok(xml) = t.Xml() else { continue };
                        let xml = String::from_utf16_lossy(&xml);
                        if !xml.contains("<LogonTrigger") && !xml.contains("<BootTrigger") {
                            continue;
                        }
                        if let Ok(i) = info(&t) {
                            v.push((i, format!("{} {}", tag(&xml, "Command"), tag(&xml, "Arguments")).trim().to_string()));
                        }
                    }
                }
                if let Ok(all) = f.GetFolders(0) {
                    for d in (1..=all.Count().unwrap_or(0)).filter_map(|i| all.get_Item(&VARIANT::from(i)).ok()) {
                        if !d.Path().is_ok_and(|p| String::from_utf16_lossy(&p).eq_ignore_ascii_case("\\Microsoft")) {
                            walk(&d, v);
                        }
                    }
                }
            }
        }
        let _c = Com::new();
        let mut v = vec![];
        if let Ok(f) = folder("\\") {
            walk(&f, &mut v);
        }
        v
    }
    pub fn enable(path: &str, on: bool) -> Result<()> {
        let _c = Com::new();
        let (dir, name) = path.rsplit_once('\\').unwrap_or(("", path));
        let go = || unsafe { folder(if dir.is_empty() { "\\" } else { dir })?.GetTask(&BSTR::from(name))?.SetEnabled(on.into()) };
        go().map_err(|e| Error::new(format!("завдання {name}: {}", e.message())))
    }
}

pub fn make_link(lnk: &Path, target: &Path) -> Result<()> {
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{HSTRING, Interface};
    let go = || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        l.SetPath(&HSTRING::from(target.as_os_str()))?;
        l.SetWorkingDirectory(&HSTRING::from(target.parent().unwrap_or(target).as_os_str()))?;
        l.SetDescription(&HSTRING::from("Приватність, швидкодія й лад у Windows"))?;
        l.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk.as_os_str()), true)
    };
    go().map_err(|e: windows::core::Error| Error::new(format!("ярлик {}: {}", lnk.display(), e.message())))
}
/// Блокує або звільняє програму в обидва боки
pub fn fw_app(exe: &Path, block: bool) -> Result<()> {
    let e = exe.display().to_string();
    let name = format!("WT Block: {}", exe.file_name().unwrap_or_default().to_string_lossy());
    let r = fw::free(&e).and_then(|_| if block { fw::block(&name, &e, "", false).and_then(|_| fw::block(&name, &e, "", true)) } else { Ok(()) });
    r.map_err(|e| Error::new(format!("брандмауер: {}", e.message())))
}
mod fw {
    use windows::Win32::NetworkManagement::WindowsFirewall::*;
    use windows::Win32::System::Com::*;
    use windows::core::BSTR;
    fn rules() -> windows::core::Result<INetFwRules> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let p: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)?;
            p.Rules()
        }
    }
    pub fn on(name: &str) -> bool {
        unsafe { rules().and_then(|r| r.Item(&BSTR::from(name))?.Enabled()).is_ok_and(|b| b.as_bool()) }
    }
    /// Прибирає всі наші правила саме для цієї програми. Назва правила спільна для різних програм з однаковим іменем,
    /// а прибирати Windows уміє лише за назвою, тож спершу даємо правилу власну
    pub fn free(exe: &str) -> windows::core::Result<()> {
        use windows::Win32::System::Variant::VARIANT;
        use windows::core::Interface;
        unsafe {
            let all = rules()?;
            let e: windows::Win32::System::Ole::IEnumVARIANT = all._NewEnum()?.cast()?;
            let mut mine = vec![];
            loop {
                let mut v = [VARIANT::default()];
                let mut n = 0;
                if e.Next(&mut v, &mut n).is_err() || n == 0 {
                    break;
                }
                let Ok(d) = IDispatch::try_from(&v[0]) else { continue };
                let Ok(r) = d.cast::<INetFwRule>() else { continue };
                let text = |b: windows::core::Result<BSTR>| b.map(|b| String::from_utf16_lossy(&b)).unwrap_or_default();
                if text(r.Name()).starts_with("WT Block: ") && text(r.ApplicationName()).eq_ignore_ascii_case(exe) {
                    mine.push(r);
                }
            }
            for r in mine {
                let own = BSTR::from(format!("WT Block: {}", crate::datadir::random_name()));
                r.SetName(&own)?;
                all.Remove(&own)?;
            }
            Ok(())
        }
    }
    pub fn block(name: &str, exe: &str, svc: &str, inbound: bool) -> windows::core::Result<()> {
        unsafe {
            let all = rules()?;
            if !svc.is_empty() || !name.starts_with("WT Block: ") {
                let _ = all.Remove(&BSTR::from(name));
            }
            let r: INetFwRule = CoCreateInstance(&NetFwRule, None, CLSCTX_INPROC_SERVER)?;
            r.SetName(&BSTR::from(name))?;
            r.SetGrouping(&BSTR::from("WinTweaker"))?;
            r.SetApplicationName(&BSTR::from(exe))?;
            if !svc.is_empty() {
                r.SetServiceName(&BSTR::from(svc))?;
            }
            r.SetDirection(if inbound { NET_FW_RULE_DIR_IN } else { NET_FW_RULE_DIR_OUT })?;
            r.SetAction(NET_FW_ACTION_BLOCK)?;
            r.SetProfiles(i32::MAX)?;
            r.SetEnabled(true.into())?;
            all.Add(&r)
        }
    }
    pub fn remove(name: &str) -> windows::core::Result<()> {
        unsafe { rules()?.Remove(&BSTR::from(name)) }
    }
}

mod svc {
    use super::*;
    use windows::Win32::System::Services::*;
    use windows::core::{HSTRING, PCWSTR};
    struct H(SC_HANDLE);
    impl Drop for H {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseServiceHandle(self.0);
            }
        }
    }
    fn open(name: &str, access: u32) -> windows::core::Result<H> {
        unsafe {
            let m = H(OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT)?);
            Ok(H(OpenServiceW(m.0, &HSTRING::from(name), access)?))
        }
    }
    pub fn config(name: &str, mode: &str) -> Result<()> {
        let start = match mode {
            "auto" | "delayed-auto" => SERVICE_AUTO_START,
            "demand" => SERVICE_DEMAND_START,
            "disabled" => SERVICE_DISABLED,
            _ => {
                return Err(Error::new(format!("служба {name}: невідомий режим запуску")));
            }
        };
        let go = || unsafe {
            let h = open(name, SERVICE_CHANGE_CONFIG)?;
            let z = PCWSTR::null();
            ChangeServiceConfigW(h.0, ENUM_SERVICE_TYPE(SERVICE_NO_CHANGE), start, SERVICE_ERROR(SERVICE_NO_CHANGE), z, z, None, z, z, z, z)?;
            if start == SERVICE_AUTO_START {
                let d = SERVICE_DELAYED_AUTO_START_INFO { fDelayedAutostart: (mode == "delayed-auto").into() };
                let r = ChangeServiceConfig2W(h.0, SERVICE_CONFIG_DELAYED_AUTO_START_INFO, Some(&d as *const _ as _));
                // Зняти відкладений запуск там, де його й не могло бути, не помилка
                if d.fDelayedAutostart.as_bool() {
                    r?;
                }
            }
            windows::core::Result::Ok(())
        };
        go().map_err(|e| Error::new(format!("службу {name} захищено, Windows не дозволила змінити її запуск: {}", e.message())))
    }
    fn state(h: &H) -> SERVICE_STATUS_CURRENT_STATE {
        let mut s = SERVICE_STATUS::default();
        unsafe {
            let _ = QueryServiceStatus(h.0, &mut s);
        }
        s.dwCurrentState
    }
    fn wait(h: &H, what: SERVICE_STATUS_CURRENT_STATE) -> bool {
        for _ in 0..100 {
            if state(h) == what {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        false
    }
    fn dependents(h: &H) -> Vec<String> {
        unsafe {
            let (mut need, mut n) = (0, 0);
            let _ = EnumDependentServicesW(h.0, SERVICE_ACTIVE, None, 0, &mut need, &mut n);
            if need == 0 {
                return vec![];
            }
            let mut b = vec![0u64; need as usize / 8 + 1];
            let p = b.as_mut_ptr() as *mut ENUM_SERVICE_STATUSW;
            if EnumDependentServicesW(h.0, SERVICE_ACTIVE, Some(p), need, &mut need, &mut n).is_err() {
                return vec![];
            }
            (0..n as usize).filter_map(|i| (*p.add(i)).lpServiceName.to_string().ok()).collect()
        }
    }
    pub fn halt(name: &str) -> Result<Vec<String>> {
        let bad = |e: windows::core::Error| Error::new(format!("служба {name}: {}", e.message()));
        let h = open(name, SERVICE_STOP | SERVICE_QUERY_STATUS | SERVICE_ENUMERATE_DEPENDENTS).map_err(bad)?;
        if state(&h) != SERVICE_RUNNING {
            return Ok(vec![]);
        }
        let mut was = vec![name.to_string()];
        for d in dependents(&h) {
            if let Ok(x) = open(&d, SERVICE_STOP | SERVICE_QUERY_STATUS) {
                let mut s = SERVICE_STATUS::default();
                unsafe {
                    let _ = ControlService(x.0, SERVICE_CONTROL_STOP, &mut s);
                }
                wait(&x, SERVICE_STOPPED);
                was.insert(1, d);
            }
        }
        let mut s = SERVICE_STATUS::default();
        let sent = unsafe { ControlService(h.0, SERVICE_CONTROL_STOP, &mut s) };
        if sent.is_err() || !wait(&h, SERVICE_STOPPED) {
            // Не зупинилася: повертаємо ті, що вже зупинили
            was.iter().skip(1).for_each(|d| drop(start(d)));
            return Err(sent.map_err(bad).err().unwrap_or_else(|| Error::new(format!("служба {name} не зупинилася"))));
        }
        Ok(was)
    }
    pub fn start(name: &str) -> Result<()> {
        let bad = |e: windows::core::Error| Error::new(format!("служба {name}: {}", e.message()));
        let h = open(name, SERVICE_START | SERVICE_QUERY_STATUS).map_err(bad)?;
        if state(&h) == SERVICE_RUNNING {
            return Ok(());
        }
        unsafe { StartServiceW(h.0, None) }.map_err(bad)?;
        if wait(&h, SERVICE_RUNNING) { Ok(()) } else { Err(Error::new(format!("служба {name} не запустилася"))) }
    }
    pub fn stop(name: &str) {
        unsafe {
            if let Ok(h) = open(name, SERVICE_STOP) {
                let mut s = SERVICE_STATUS::default();
                let _ = ControlService(h.0, SERVICE_CONTROL_STOP, &mut s);
            }
        }
    }
}

mod nic {
    use super::*;
    use windows::Win32::NetworkManagement::IpHelper::*;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::core::{GUID, PWSTR, s, w};
    pub fn all() -> Vec<Adapter> {
        let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
        unsafe {
            let mut p = std::ptr::null_mut();
            if GetIfTable2(&mut p).0 != 0 {
                return vec![];
            }
            let rows = std::slice::from_raw_parts((*p).Table.as_ptr(), (*p).NumEntries as usize);
            let v = rows
                .iter()
                // Біт 1: проміжний фільтр, а не карта
                .filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 2 == 0 && r.Type != 24)
                .map(|r| Adapter {
                    guid: format!("{{{}}}", format!("{:?}", r.InterfaceGuid).trim_matches(['{', '}']).to_uppercase()),
                    name: text(&r.Alias),
                    desc: text(&r.Description),
                    index: r.InterfaceIndex,
                    up: r.OperStatus.0 == 1,
                    // Справжня карта з розʼємом чи антеною
                    physical: r.InterfaceAndOperStatusFlags._bitfield & 5 == 5,
                    wifi: r.Type == 71,
                    speed: r.TransmitLinkSpeed,
                })
                .collect();
            FreeMibTable(p as _);
            v
        }
    }
    type SetDns = unsafe extern "system" fn(GUID, *const DNS_INTERFACE_SETTINGS) -> u32;
    pub fn dns(a: &Adapter, v4: &str, v6: &str) -> Result<()> {
        // Функція є від Windows 10 2004. На старшій лишається netsh
        let f = unsafe { GetModuleHandleW(w!("iphlpapi.dll")).ok().and_then(|m| GetProcAddress(m, s!("SetInterfaceDnsSettings"))) };
        for (six, ips) in [(false, v4), (true, v6)] {
            if let Some(f) = f {
                let f: SetDns = unsafe { std::mem::transmute(f) };
                let mut t: Vec<u16> = ips.encode_utf16().chain([0]).collect();
                let flags = DNS_SETTING_NAMESERVER | if six { DNS_SETTING_IPV6 } else { 0 };
                let s = DNS_INTERFACE_SETTINGS { Version: 1, Flags: flags as u64, NameServer: PWSTR(t.as_mut_ptr()), ..Default::default() };
                let g = super::power::guid(a.guid.trim_matches(['{', '}']))?;
                let e = unsafe { f(g, &s) };
                if e != 0 {
                    let m = windows::core::Error::from(windows::Win32::Foundation::WIN32_ERROR(e).to_hresult()).message();
                    return Err(Error::new(format!("Windows не прийняла адрес DNS: {m}")));
                }
            } else {
                let (n, fam) = (format!("name={}", a.index), if six { "ipv6" } else { "ipv4" });
                let sh = |args: &[&str]| Windows.tool("netsh.exe", args).and_then(|o| good("netsh", o, &[0]));
                if ips.is_empty() {
                    sh(&["interface", fam, "set", "dnsservers", &n, "source=dhcp"])?;
                }
                for (i, ip) in ips.split(',').filter(|s| !s.is_empty()).enumerate() {
                    let ad = format!("address={ip}");
                    if i == 0 {
                        sh(&["interface", fam, "set", "dnsservers", &n, "source=static", &ad, "validate=no"])?;
                    } else {
                        sh(&["interface", fam, "add", "dnsservers", &n, &ad, "validate=no"])?;
                    }
                }
            }
        }
        Ok(())
    }
}

impl Os for Windows {
    fn adapters(&self) -> Vec<Adapter> {
        nic::all()
    }
    fn dns_set(&self, a: &Adapter, v4: &str, v6: &str) -> Result<()> {
        nic::dns(a, v4, v6)
    }
    fn startup_tasks(&self) -> Vec<(Task, String)> {
        sched::startup()
    }
    fn svc_halt(&self, name: &str) -> Result<Vec<String>> {
        svc::halt(name)
    }
    fn svc_start(&self, name: &str) -> Result<()> {
        svc::start(name)
    }
    fn svc_config(&self, name: &str, mode: &str) -> Result<()> {
        svc::config(name, mode)
    }
    fn svc_stop(&self, name: &str) {
        svc::stop(name)
    }
    fn tasks(&self, spec: &str) -> Vec<Task> {
        sched::list(spec)
    }
    fn task_enable(&self, path: &str, on: bool) -> Result<()> {
        sched::enable(path, on)
    }
    fn schemes(&self) -> Vec<Scheme> {
        use windows::Win32::System::Power::*;
        let now = power::active();
        let mut v = vec![];
        for i in 0.. {
            let mut g = windows::core::GUID::zeroed();
            let mut n = 16u32;
            if unsafe { PowerEnumerate(None, None, None, ACCESS_SCHEME, i, Some(&mut g as *mut _ as *mut u8), &mut n) }.0 != 0 {
                break;
            }
            v.push(Scheme { guid: power::text(&g), name: power::name(&g), active: now == Some(g) });
        }
        v
    }
    fn power_get(&self, scheme: &str, sub: &str, item: &str) -> Option<(u32, u32)> {
        use windows::Win32::System::Power::*;
        let (g, s, i) = (power::guid(scheme).ok()?, power::guid(sub).ok()?, power::guid(item).ok()?);
        let (mut a, mut d) = (0, 0);
        unsafe { (PowerReadACValueIndex(None, Some(&g), Some(&s), Some(&i), &mut a).0 == 0 && PowerReadDCValueIndex(None, Some(&g), Some(&s), Some(&i), &mut d) == 0).then_some((a, d)) }
    }
    fn power_set(&self, scheme: &str, sub: &str, item: &str, ac: Option<u32>, dc: Option<u32>) -> Result<()> {
        use windows::Win32::Foundation::WIN32_ERROR;
        use windows::Win32::System::Power::*;
        let (g, s, i) = (power::guid(scheme)?, power::guid(sub)?, power::guid(item)?);
        unsafe {
            if let Some(v) = ac {
                power::ok(PowerWriteACValueIndex(None, &g, Some(&s), Some(&i), v))?;
            }
            if let Some(v) = dc {
                power::ok(WIN32_ERROR(PowerWriteDCValueIndex(None, &g, Some(&s), Some(&i), v)))?;
            }
        }
        // Щоб нові числа подіяли, діючу схему вмикаємо ще раз
        match power::active() {
            Some(a) if a == g => power::ok(unsafe { PowerSetActiveScheme(None, Some(&a)) }),
            _ => Ok(()),
        }
    }
    fn power_activate(&self, scheme: &str) -> Result<()> {
        let g = power::guid(scheme)?;
        power::ok(unsafe { windows::Win32::System::Power::PowerSetActiveScheme(None, Some(&g)) })
    }
    fn power_clone(&self, from: &str, name: &str) -> Result<String> {
        use windows::Win32::System::Power::*;
        let g = power::guid(from)?;
        unsafe {
            let mut p = std::ptr::null_mut();
            power::ok(PowerDuplicateScheme(None, &g, &mut p))?;
            let new = power::take(p);
            let b: Vec<u8> = name.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
            power::ok(PowerWriteFriendlyName(None, &new, None, None, &b))?;
            Ok(power::text(&new))
        }
    }
    fn power_delete(&self, scheme: &str) -> Result<()> {
        let g = power::guid(scheme)?;
        power::ok(unsafe { windows::Win32::System::Power::PowerDeleteScheme(None, &g) })
    }
    fn tool(&self, exe: &str, args: &[&str]) -> Result<Output> {
        let mut c = Command::new(system32(exe));
        clean_env(&mut c);
        c.args(args);
        run(c)
    }
    fn script(&self, code: &str, vars: &[(&str, &str)]) -> Result<Output> {
        run(powershell(code, vars))
    }
    fn tool_step(&self, exe: &str, args: &[&str], step: &Step) -> Result<Output> {
        let mut c = Command::new(system32(exe));
        clean_env(&mut c);
        c.args(args);
        run_step(c, step)
    }
    fn tool_live(&self, exe: &str, args: &[&str], step: &Step, part: &dyn Fn(u32)) -> Result<Output> {
        let mut c = Command::new(system32(exe));
        clean_env(&mut c);
        c.args(args);
        run_live(c, step, part)
    }
    fn script_step(&self, code: &str, vars: &[(&str, &str)], step: &Step) -> Result<Output> {
        run_step(powershell(code, vars), step)
    }
    fn wallpaper(&self, file: &str) {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let w: Vec<u16> = file.encode_utf16().chain([0]).collect();
        unsafe {
            let _ = SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(w.as_ptr() as _), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE);
        }
    }
    fn link(&self, lnk: &Path) -> Option<(String, String)> {
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        use windows::core::{HSTRING, Interface};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(lnk.as_os_str()), STGM_READ).ok()?;
            let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
            let (mut p, mut a) = (vec![0u16; 1024], vec![0u16; 4096]);
            l.GetPath(&mut p, std::ptr::null_mut(), 0).ok()?;
            l.GetArguments(&mut a).ok()?;
            Some((text(&p), text(&a)))
        }
    }
    fn kill(&self, exe: &str) {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::*;
        for pid in crate::user::pids(exe) {
            unsafe {
                if let Ok(h) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                    // Код не нуль: тоді Windows сама піднімає Провідник знову
                    let _ = TerminateProcess(h, 1);
                    let _ = CloseHandle(h);
                }
            }
        }
    }
    fn console(&self, line: &str) -> Result<()> {
        use std::os::windows::process::CommandExt;
        let mut c = Command::new(system32("cmd.exe"));
        clean_env(&mut c);
        c.raw_arg(format!("/d /s /k \"chcp 65001 >nul & {line}\"")).current_dir(system32("")).creation_flags(0x10);
        c.spawn().map(drop).map_err(|e| Error::new(e.to_string()))
    }
    fn open(&self, what: &str) -> Result<()> {
        // Провідник передає прохання своїй уже запущеній копії, а в неї прав адміністратора немає
        let mut c = Command::new(windir().join("explorer.exe"));
        clean_env(&mut c);
        c.arg(what).spawn().map(drop).map_err(|e| Error::new(e.to_string()))
    }
    fn recycle(&self, path: &Path) -> Result<()> {
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Shell::*;
        use windows::core::HSTRING;
        let go = || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            op.SetOperationFlags(FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOFX_RECYCLEONDELETE)?;
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
            op.DeleteItem(&item, None)?;
            op.PerformOperations()
        };
        go().map_err(|e: windows::core::Error| Error::new(e.message()))?;
        // Зайнятий файл Windows пропускає мовчки
        if std::fs::symlink_metadata(path).is_ok() {
            Err(Error::new("щось усередині зайняте або захищене. Перезавантажте ПК і спробуйте ще раз"))
        } else {
            Ok(())
        }
    }
    fn reveal(&self, file: &Path) -> Result<()> {
        use std::os::windows::process::CommandExt;
        // Лапок у назвах файлів Windows не буває, тож дописати сюди ще один параметр неможливо
        let f = file.display().to_string();
        if f.contains('"') || !file.exists() {
            return Err(Error::new("Цього файла вже немає."));
        }
        let mut c = Command::new(windir().join("explorer.exe"));
        clean_env(&mut c);
        c.raw_arg(format!("/select,\"{f}\"")).spawn().map(drop).map_err(|e| Error::new(e.to_string()))
    }
    fn start(&self, exe: &Path, args: &str, wait: bool) -> Result<i32> {
        use windows::Win32::Foundation::CloseHandle;
        use windows::Win32::System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject};
        use windows::Win32::UI::Shell::*;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        use windows::core::{HSTRING, PCWSTR};
        // Деінсталяторами бувають і .bat, і програми з власним запитом прав, тож не CreateProcess
        let (f, a) = (HSTRING::from(exe.as_os_str()), HSTRING::from(args));
        let mut i = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
            lpFile: PCWSTR(f.as_ptr()),
            lpParameters: PCWSTR(a.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        unsafe {
            ShellExecuteExW(&mut i).map_err(|e| Error::new(format!("{}: {}", exe.display(), e.message())))?;
            let mut code = 0;
            if !i.hProcess.is_invalid() {
                if wait {
                    WaitForSingleObject(i.hProcess, INFINITE);
                    let _ = GetExitCodeProcess(i.hProcess, &mut code);
                }
                let _ = CloseHandle(i.hProcess);
            }
            Ok(code as i32)
        }
    }
    fn run_as_user(&self, sid: &str, file: &str, args: &str) -> Result<()> {
        const CODE: &str = r"$n='WinTweakOptimizer '+[guid]::NewGuid().ToString('N');$q=@{Execute=$env:WT_FILE};if($env:WT_ARGS){$q.Argument=$env:WT_ARGS}
try{[void](Register-ScheduledTask -TaskName $n -Action (New-ScheduledTaskAction @q) -Principal (New-ScheduledTaskPrincipal -UserId $env:WT_SID -LogonType Interactive -RunLevel Limited) -Settings (New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries) -Force)
Start-ScheduledTask -TaskName $n;Start-Sleep -Milliseconds 700}finally{Unregister-ScheduledTask -TaskName $n -Confirm:$false}";
        good("Планувальник", self.script(CODE, &[("WT_SID", sid), ("WT_FILE", file), ("WT_ARGS", args)])?, &[0]).map(drop)
    }
    fn notify(&self, area: &str) {
        use windows::Win32::Foundation::{LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::*;
        let w: Vec<u16> = area.encode_utf16().chain([0]).collect();
        unsafe {
            SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), LPARAM(w.as_ptr() as isize), SMTO_ABORTIFHUNG, 1000, None);
        }
    }
    fn fw_on(&self, rule: &str) -> bool {
        fw::on(rule)
    }
    fn fw_block(&self, rule: &str, exe: &str, svc: &str) -> Result<()> {
        fw::block(rule, exe, svc, false).map_err(|e| Error::new(format!("брандмауер: {}", e.message())))
    }
    fn fw_remove(&self, rule: &str) -> Result<()> {
        fw::remove(rule).map_err(|e| Error::new(format!("брандмауер: {}", e.message())))
    }
    fn memory(&self) -> u64 {
        use windows::Win32::System::SystemInformation::*;
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        unsafe {
            let _ = GlobalMemoryStatusEx(&mut m);
        }
        m.ullTotalPhys
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_works() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"a"), "YQ==");
        assert_eq!(super::base64(b"ab"), "YWI=");
        assert_eq!(super::base64(b"abc"), "YWJj");
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;
    #[test]
    fn reads_any_encoding() {
        let w: Vec<u8> = "Перевірка 45% завершена.\r\n".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(percent(&decode(&w)), Some(45));
        assert_eq!(decode("Диск".as_bytes()), "Диск");
    }
    #[test]
    fn percents() {
        assert_eq!(percent("Progress: 1 of 9 done; Stage: 12%; Total:  3%; ETA: 0:01"), Some(3));
        assert_eq!(percent("[====   20.5%    ]"), Some(20));
        assert_eq!(percent("[====   20,5%    ]"), Some(20));
        for t in ["", "%", "готово", "250%"] {
            assert_eq!(percent(t), None, "{t}");
        }
    }
    #[test]
    fn words_without_progress() {
        assert_eq!(final_words("\r\n1%\r2%\rУсе гаразд.\r\nУсе гаразд.\r\nКінець\r\n"), "Усе гаразд.\nКінець");
    }
    #[test]
    fn live_output_is_whole() {
        let mut c = Command::new(system32("cmd.exe"));
        c.args(["/d", "/c", "echo 10% & echo 55% & echo end"]);
        let seen = std::cell::RefCell::new(vec![]);
        let o = run_live(c, &Step::silent(), &|n| seen.borrow_mut().push(n)).unwrap();
        assert_eq!(o.code, 0);
        assert!(final_words(&o.out) == "end" && seen.borrow().iter().all(|n| [10, 55].contains(n)), "{} {seen:?}", o.out);
    }
}
