//! Очищення. За посилання не заходимо ніколи, свіже лишаємо, C:\Temp і корінь диска не чіпаємо.
use crate::{Ctx, Result, Step};
use std::fs::{self, File, Metadata, OpenOptions};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const DIR: u32 = 0x10;
const REPARSE: u32 = 0x400;

fn link(m: &Metadata) -> bool {
    m.file_attributes() & REPARSE != 0
}
/// Відкриває саму теку, а не те, куди вона веде. Доки дескриптор живий, теку не підмінити посиланням
fn hold(path: &Path, top: bool) -> Option<File> {
    const BACKUP_AND_REPARSE: u32 = 0x0220_0000;
    let f = OpenOptions::new().read(true).share_mode(3).custom_flags(BACKUP_AND_REPARSE).open(path).ok()?;
    let m = f.metadata().ok()?;
    if m.file_attributes() & DIR == 0 || link(&m) {
        return None;
    }
    if top {
        // Посиланням могла бути й котрась із тек вище: справжнє місце не повинно опинитися в теках Windows чи програм
        let real = final_path(&f)?;
        let full = std::path::absolute(path).ok()?.to_string_lossy().trim_end_matches('\\').to_lowercase();
        if real != full && (of_system(&real) || real.len() < 4) {
            return None;
        }
    }
    Some(f)
}
/// Теки Windows і програм. Питаємо в самої Windows: змінні середовища могла підмінити звичайна програма
fn of_system(real: &str) -> bool {
    use windows::Win32::UI::Shell::*;
    [FOLDERID_Windows, FOLDERID_ProgramFilesX64, FOLDERID_ProgramFilesX86, FOLDERID_ProgramData]
        .iter()
        .map(|g| crate::setup::known(g).to_string_lossy().to_lowercase())
        .any(|d| !d.is_empty() && format!("{real}\\").starts_with(&format!("{d}\\")))
}
/// Чи не веде тека людини через посилання туди, куди писати можуть лише адміністратори
pub fn leads_to_system(dir: &Path) -> bool {
    real_path(dir).is_none_or(|r| of_system(&r))
}
fn final_path(f: &File) -> Option<String> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{GETFINALPATHNAMEBYHANDLE_FLAGS, GetFinalPathNameByHandleW};
    let mut b = vec![0u16; 32768];
    let n = unsafe { GetFinalPathNameByHandleW(HANDLE(f.as_raw_handle()), &mut b, GETFINALPATHNAMEBYHANDLE_FLAGS(0)) } as usize;
    if n == 0 || n >= b.len() {
        return None;
    }
    let s = String::from_utf16_lossy(&b[..n]);
    Some(s.strip_prefix(r"\\?\").unwrap_or(&s).to_lowercase())
}
/// Справжнє місце: без посилань і коротких імен
pub fn real_path(p: &Path) -> Option<String> {
    const BACKUP: u32 = 0x0200_0000;
    final_path(&OpenOptions::new().access_mode(0).share_mode(7).custom_flags(BACKUP).open(p).ok()?)
}
pub fn size(path: &Path, step: &Step) -> u64 {
    let Ok(m) = fs::symlink_metadata(path) else {
        return 0;
    };
    if link(&m) || step.stopped() {
        return 0;
    }
    if !m.is_dir() {
        return m.len();
    }
    let Ok(d) = fs::read_dir(path) else { return 0 };
    d.flatten()
        .map(|e| match e.metadata() {
            Ok(m) if link(&m) => 0,
            Ok(m) if m.is_dir() => size(&e.path(), step),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}
fn remove(path: &Path, m: &Metadata) -> u64 {
    let mut p = m.permissions();
    if p.readonly() {
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        let _ = fs::set_permissions(path, p);
    }
    if fs::remove_file(path).is_ok() { m.len() } else { 0 }
}
/// Чого торкалися менш ніж `hours` годин тому, лишається. Відповідь: скільки звільнено
pub fn clear(path: &Path, hours: u64, step: &Step) -> u64 {
    clear_in(path, hours, true, step)
}
fn clear_in(path: &Path, hours: u64, top: bool, step: &Step) -> u64 {
    let edge = SystemTime::now() - Duration::from_secs(hours * 3600);
    let old = |m: &Metadata| hours == 0 || (m.modified().is_ok_and(|t| t < edge) && m.created().is_ok_and(|t| t < edge));
    let Ok(m) = fs::symlink_metadata(path) else {
        return 0;
    };
    if !m.is_dir() {
        let Some(_parent) = path.parent().and_then(|p| hold(p, false)) else {
            return 0;
        };
        return if link(&m) || !old(&m) { 0 } else { remove(path, &m) };
    }
    let Some(_guard) = hold(path, top) else {
        return 0;
    };
    let Ok(d) = fs::read_dir(path) else { return 0 };
    let mut n = 0;
    for e in d.flatten() {
        if step.stopped() {
            break;
        }
        let (Ok(m), p) = (e.metadata(), e.path()) else {
            continue;
        };
        if link(&m) {
            // Саме посилання можна прибрати, те, куди воно веде, ні
            if hours == 0 {
                let _ = if m.file_attributes() & DIR != 0 { fs::remove_dir(&p) } else { fs::remove_file(&p) };
            }
        } else if m.is_dir() {
            n += clear_in(&p, hours, false, step);
            if hours == 0 || m.created().is_ok_and(|t| t < edge) {
                let _ = fs::remove_dir(&p); // непорожню Windows не видалить
            }
        } else if old(&m) {
            n += remove(&p, &m);
        }
    }
    n
}

pub struct Target {
    pub id: &'static str,
    pub grp: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    /// Безпечне для автоочищення й позначене наперед
    pub auto: bool,
    pub hours: u64,
    pub stop: &'static [&'static str],
    paths: fn(&Ctx) -> Vec<PathBuf>,
}
const SYS: &str = "Система";
const APP: &str = "Програми та браузери";
const RARE: &str = "Лише за потреби";

fn win(tail: &str) -> PathBuf {
    crate::os::system32("").parent().unwrap().join(tail)
}
fn all(base: &Path, tails: &[&str]) -> Vec<PathBuf> {
    // Порожня основа дала б шлях відносно робочої теки
    if !base.is_absolute() {
        return vec![];
    }
    tails.iter().map(|t| base.join(t)).collect()
}
fn dirs(base: &Path) -> Vec<PathBuf> {
    fs::read_dir(base).into_iter().flatten().flatten().filter(|e| e.metadata().is_ok_and(|m| m.is_dir() && !link(&m))).map(|e| e.path()).collect()
}
fn name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().to_string()
}
fn user_temp(c: &Ctx) -> PathBuf {
    let own = c.user.local.join("Temp");
    let t = std::env::temp_dir();
    let low = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
    if low(&t).starts_with(&(low(&c.user.local) + "\\")) && !low(&t).contains("..") { t } else { own }
}
fn browsers(c: &Ctx) -> Vec<PathBuf> {
    let l = &c.user.local;
    let mut v = vec![];
    if !l.is_absolute() {
        return v;
    }
    for b in [r"Google\Chrome", r"Microsoft\Edge", r"BraveSoftware\Brave-Browser", "Vivaldi", r"Yandex\YandexBrowser"] {
        let u = l.join(b).join("User Data");
        v.extend(all(&u, &["ShaderCache", "GrShaderCache", "GraphiteDawnCache"]));
        for p in dirs(&u).into_iter().filter(|p| name(p) == "Default" || name(p).starts_with("Profile ")) {
            v.extend(all(&p, &["Cache", "Code Cache", "GPUCache"]));
        }
    }
    for o in ["Opera Stable", "Opera GX Stable"] {
        v.extend(all(&l.join("Opera Software").join(o), &["Cache", r"Default\Cache"]));
    }
    v.extend(dirs(&l.join(r"Mozilla\Firefox\Profiles")).iter().map(|p| p.join("cache2")));
    v
}
fn telegram(c: &Ctx) -> Vec<PathBuf> {
    fn walk(d: &Path, deep: u8, v: &mut Vec<PathBuf>) {
        for p in dirs(d) {
            if ["cache", "media_cache"].contains(&name(&p).as_str()) {
                v.push(p);
            } else if deep > 0 {
                walk(&p, deep - 1, v);
            }
        }
    }
    let mut v = vec![];
    if c.user.roam.is_absolute() {
        for b in [r"Telegram Desktop\tdata", r"Kotatogram Desktop\tdata"] {
            walk(&c.user.roam.join(b), 2, &mut v);
        }
    }
    v
}
macro_rules! t {
    ($id:literal, $g:expr, $n:literal, $d:literal, $a:literal, $h:literal, $s:expr, $p:expr) => {
        Target { id: $id, grp: $g, name: $n, desc: $d, auto: $a, hours: $h, stop: &$s, paths: $p }
    };
}
pub static TARGETS: [Target; 18] = [
    t!("usertemp", SYS, "Тимчасові файли програм", "Те, що не міняли понад добу. Свіже й зайняте лишається.", true, 24, [], |c| vec![
        user_temp(c)
    ]),
    t!("wintemp", SYS, "Тимчасові файли Windows", "Тека Windows\\Temp, старіше за добу.", true, 24, [], |_| vec![win("Temp")]),
    t!(
        "wucache",
        SYS,
        "Завантажені оновлення",
        "Пакети, які вже встановлено. Чого бракуватиме, Windows завантажить знову.",
        true,
        0,
        ["wuauserv", "bits"],
        |_| vec![win(r"SoftwareDistribution\Download")]
    ),
    t!("docache", SYS, "Оновлення для інших ПК", "Кеш оптимізації доставки.", true, 0, ["DoSvc"], |_| vec![win(
        r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache"
    )]),
    t!("wer", SYS, "Звіти про збої", "Архів і черга звітів про помилки.", true, 0, [], |c| {
        let mut v = all(&c.program_data(), &[r"Microsoft\Windows\WER\ReportArchive", r"Microsoft\Windows\WER\ReportQueue"]);
        v.extend(all(&c.user.local, &[r"Microsoft\Windows\WER"]));
        v
    }),
    t!("dumps", SYS, "Дампи памʼяті", "Потрібні лише тому, хто шукає причину синього екрана.", true, 0, [], |c| {
        let mut v = vec![win("Minidump"), win("MEMORY.DMP"), win("LiveKernelReports")];
        v.extend(all(&c.user.local, &["CrashDumps"]));
        v
    }),
    t!("logs", SYS, "Старі журнали Windows", "CBS і DISM, старіше за добу.", true, 24, [], |_| vec![win(r"Logs\CBS"), win(r"Logs\DISM")]),
    t!("browsers", APP, "Кеш браузерів", "Chrome, Edge, Brave, Opera, Vivaldi, Firefox. Паролі, історія й вхід на сайти лишаються. Закрийте браузери.", false, 0, [], browsers),
    t!("telegram", APP, "Кеш Telegram", "Переглянуті фото й відео. Листування лишається, потрібне завантажиться знову. Закрийте Telegram.", false, 0, [], telegram),
    t!("chats", APP, "Кеш Discord, Teams і Slack", "Закрийте програми перед очищенням.", false, 0, [], |c| ["discord", "Slack", r"Microsoft\Teams"]
        .iter()
        .flat_map(|b| all(&c.user.roam.join(b), &["Cache", "Code Cache", "GPUCache"]))
        .collect()),
    t!("spotify", APP, "Кеш Spotify", "Прослухане потоком. Завантажене для офлайн може зникнути.", false, 0, [], |c| all(
        &c.user.local,
        &[r"Spotify\Data", r"Spotify\Storage"]
    )),
    t!("steam", APP, "Кеш Steam", "Сторінки крамниці. Ігри та збереження лишаються.", false, 0, [], |c| {
        let mut v = all(&c.user.local, &[r"Steam\htmlcache"]);
        let s = c.reg.text(r"HKCU\Software\Valve\Steam", "SteamPath").unwrap_or_default().replace('/', "\\");
        // Шлях пише сама людина, тож беремо його, лише якщо там справді Steam
        if Path::new(&s).is_absolute() && Path::new(&s).join("steam.exe").is_file() {
            v.push(Path::new(&s).join(r"appcache\httpcache"));
        }
        v
    }),
    t!("dev", APP, "Кеш розробника", "npm, pip, NuGet, Yarn і VS Code. Пакети завантажаться знову.", false, 0, [], |c| {
        let mut v = all(&c.user.local, &["npm-cache", r"pip\Cache", r"NuGet\Cache", r"NuGet\v3-cache", r"Yarn\Cache"]);
        v.extend(all(&c.user.roam, &["npm-cache", r"Code\Cache", r"Code\CachedData", r"Code\Code Cache", r"Code\GPUCache"]));
        v
    }),
    t!(
        "shaders",
        RARE,
        "Кеш шейдерів",
        "Допомагає, коли гра малює сміття. Перший запуск ігор після цього буде з ривками.",
        false,
        0,
        [],
        |c| all(&c.user.local, &["D3DSCache", r"NVIDIA\DXCache", r"NVIDIA\GLCache", r"AMD\DxCache", r"AMD\DxcCache", r"AMD\VkCache"])
    ),
    t!("thumbs", RARE, "Ескізи картинок", "Windows намалює їх знову. Зайняті Провідником лишаються.", false, 0, [], |c| {
        let d = c.user.local.join(r"Microsoft\Windows\Explorer");
        fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| name(p).starts_with("thumbcache_") && name(p).ends_with(".db")).collect()
    }),
    t!("fontcache", RARE, "Кеш шрифтів", "Допомагає, коли літери показуються неправильно.", false, 0, ["FontCache"], |_| vec![win(
        r"ServiceProfiles\LocalService\AppData\Local\FontCache"
    )]),
    t!("recycle", RARE, "Кошик", "Файли з Кошика зникнуть назавжди, на всіх дисках.", false, 0, [], |_| vec![]),
    t!("winold", RARE, "Попередня Windows", "Тека Windows.old після великого оновлення. Повернутися до старої версії потім не вийде.", false, 0, [], |_| vec![]),
];
fn bin_size() -> u64 {
    use windows::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW};
    let mut i = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    unsafe {
        let _ = SHQueryRecycleBinW(windows::core::PCWSTR::null(), &mut i);
    }
    i.i64Size.max(0) as u64
}
fn win_old() -> PathBuf {
    let mut p = win("");
    p.pop();
    p.join("Windows.old")
}
pub fn measure(ctx: &Ctx, t: &Target, step: &Step) -> u64 {
    match t.id {
        "recycle" => bin_size(),
        "winold" => size(&win_old(), step),
        _ => (t.paths)(ctx).iter().map(|p| size(p, step)).sum(),
    }
}
pub fn run(ctx: &Ctx, t: &Target, step: &Step) -> Result<u64> {
    let mut again = vec![];
    for s in t.stop {
        again.extend(ctx.os.svc_halt(s).unwrap_or_default());
    }
    let freed = match t.id {
        "recycle" => {
            use windows::Win32::UI::Shell::SHEmptyRecycleBinW;
            let was = bin_size();
            // Без вікон, без поступу, без звуку
            unsafe {
                let _ = SHEmptyRecycleBinW(None, windows::core::PCWSTR::null(), 7);
            }
            Ok(was.saturating_sub(bin_size()))
        }
        // Власник тих файлів сама Windows, тож просимо її власне «Очищення диска»
        "winold" => win_old_clean(ctx, step),
        _ => Ok((t.paths)(ctx).iter().map(|p| clear(p, t.hours, step)).sum()),
    };
    for s in again {
        if let Err(e) = ctx.os.svc_start(&s) {
            ctx.write_log(&format!("Служба {s} не запустилася знову: {e}"));
        }
    }
    if let Ok(n) = &freed {
        ctx.write_log(&format!("Очищення «{}»: {}", t.name, human(*n)));
    }
    freed
}
fn win_old_clean(ctx: &Ctx, step: &Step) -> Result<u64> {
    const K: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\VolumeCaches\Previous Installations";
    if !win_old().is_dir() {
        return Ok(0);
    }
    let was = size(&win_old(), step);
    ctx.reg.set(K, "StateFlags0322", &crate::reg::Data::Dword(2))?;
    let r = ctx.os.tool("cleanmgr.exe", &["/sagerun:322"]);
    ctx.reg.delete(K, "StateFlags0322")?;
    r?;
    Ok(was.saturating_sub(size(&win_old(), step)))
}
pub fn human(n: u64) -> String {
    let (mut x, mut i) = (n as f64, 0);
    while x >= 1024.0 && i < 4 {
        x /= 1024.0;
        i += 1;
    }
    let u = ["Б", "КБ", "МБ", "ГБ", "ТБ"][i];
    if i < 2 { format!("{x:.0} {u}") } else { format!("{x:.1} {u}").replace('.', ",") }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wt-clean-{tag}-{}", crate::datadir::random_name()));
        fs::create_dir(&d).unwrap();
        d
    }
    fn junction(at: &Path, to: &Path) {
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(at).arg(to).output().unwrap().status.success();
        assert!(ok);
    }
    #[test]
    fn never_follows_links() {
        let d = dir("link");
        let (a, keep) = (d.join("a"), d.join("keep"));
        fs::create_dir_all(a.join("sub")).unwrap();
        fs::create_dir(&keep).unwrap();
        fs::write(keep.join("моє.txt"), "дорогі дані").unwrap();
        fs::write(a.join("sub/x"), [0u8; 100]).unwrap();
        fs::write(a.join("ro"), [0u8; 50]).unwrap();
        let mut p = fs::metadata(a.join("ro")).unwrap().permissions();
        p.set_readonly(true);
        fs::set_permissions(a.join("ro"), p).unwrap();
        junction(&a.join("j"), &keep);
        let s = Step::silent();
        assert_eq!(size(&a, &s), 150, "посилання не рахуємо");
        assert_eq!(clear(&a, 0, &s), 150);
        assert!(keep.join("моє.txt").exists());
        assert_eq!(fs::read_dir(&a).unwrap().count(), 0);
        // Сама тека є посиланням
        junction(&d.join("top"), &keep);
        assert_eq!(clear(&d.join("top"), 0, &s), 0);
        assert!(keep.join("моє.txt").exists());
        fs::remove_dir(d.join("top")).unwrap();
        fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn fresh_stays_and_cancel_works() {
        let d = dir("fresh");
        fs::write(d.join("new"), "1").unwrap();
        assert_eq!(clear(&d, 24, &Step::silent()), 0);
        let s = Step::silent();
        s.stop();
        assert_eq!(clear(&d, 0, &s), 0);
        assert!(d.join("new").exists());
        fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn sizes_are_readable() {
        assert_eq!(human(0), "0 Б");
        assert_eq!(human(1536), "2 КБ");
        assert_eq!(human(1536 * 1024 * 1024), "1,5 ГБ");
    }
}
