//! Поверхня диска: перевірка читанням, лікування нечитних секторів, повне стирання.
//! Вікно називає лише номер диска і його ключ. Перед записом ключ звіряється з диском, що справді стоїть під цим номером,
//! а диск із Windows, її завантажувачем, цією програмою чи файлами людини не береться взагалі.
use crate::drive::{self, Aligned, Dev, Id};
use crate::{Ctx, Error, Result, Step};
use serde::Serialize;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
use windows::core::{HSTRING, PCWSTR};

pub const CELLS: usize = 600;
const BLOCK: usize = 1 << 20;
/// Скільки поганих місць памʼятаємо. Більше означає, що диск треба рятувати, а не перевіряти
const MANY: usize = 5000;

/// Диск як довгий файл. У тестах тут памʼять із навмисно зіпсованими місцями
pub trait Disk {
    fn size(&self) -> u64;
    /// Найменше, що диск переписує цілим
    fn sector(&self) -> usize;
    fn read(&self, at: u64, b: &mut [u8]) -> bool;
    fn write(&self, at: u64, b: &[u8]) -> bool;
}
pub struct Real {
    dev: Dev,
    size: u64,
    sector: usize,
}
impl Real {
    pub fn open(d: &Id, write: bool) -> Result<Real> {
        Ok(Real { dev: Dev::disk(d.n, write, true)?, size: d.size, sector: (d.physical as usize).clamp(512, 65536) })
    }
    fn seek(&self, at: u64) -> bool {
        unsafe { SetFilePointerEx(self.dev.0, at as i64, None, FILE_BEGIN) }.is_ok()
    }
}
impl Disk for Real {
    fn size(&self) -> u64 {
        self.size
    }
    fn sector(&self) -> usize {
        self.sector
    }
    fn read(&self, at: u64, b: &mut [u8]) -> bool {
        let mut n = 0;
        self.seek(at) && unsafe { ReadFile(self.dev.0, Some(b), Some(&mut n), None) }.is_ok() && n as usize == b.len()
    }
    fn write(&self, at: u64, b: &[u8]) -> bool {
        let mut n = 0;
        self.seek(at) && unsafe { WriteFile(self.dev.0, Some(b), Some(&mut n), None) }.is_ok() && n as usize == b.len()
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Map {
    /// Ключ диска, до якого належить карта
    pub key: String,
    /// read, erase
    pub mode: &'static str,
    pub size: u64,
    pub pos: u64,
    /// 0 ще ні, 1 добре, 2 повільно, 3 дуже повільно, 4 не читається
    pub cells: Vec<u8>,
    pub slow: u64,
    pub bad: u64,
    /// Байтів за секунду
    pub speed: u64,
    /// Швидкості по ходу: для графіка
    pub line: Vec<u32>,
    pub left: u64,
    pub done: bool,
    #[serde(skip)]
    pub spots: Vec<u64>,
}
impl Map {
    fn new(key: &str, mode: &'static str, size: u64) -> Map {
        Map { key: key.into(), mode, size, cells: vec![0; CELLS], ..Default::default() }
    }
    fn mark(&mut self, at: u64, v: u8) {
        let i = ((at as u128 * CELLS as u128 / self.size.max(1) as u128) as usize).min(CELLS - 1);
        self.cells[i] = self.cells[i].max(v);
    }
}
fn lock(m: &Mutex<Map>) -> MutexGuard<'_, Map> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
/// Лічить швидкість і час, що лишився
struct Pace {
    began: Instant,
    last: Instant,
    bytes: u64,
    all: u64,
}
impl Pace {
    fn new() -> Pace {
        Pace { began: Instant::now(), last: Instant::now(), bytes: 0, all: 0 }
    }
    fn add(&mut self, n: u64, m: &Mutex<Map>, part: f64) {
        self.bytes += n;
        self.all += n;
        let t = self.last.elapsed();
        if t >= Duration::from_millis(500) {
            let mut m = lock(m);
            m.speed = (self.bytes as f64 / t.as_secs_f64()) as u64;
            let mb = (m.speed >> 20) as u32;
            m.line.push(mb);
            if m.line.len() > 240 {
                // Удвічі рідше: графік завжди показує весь шлях
                m.line = m.line.chunks(2).map(|c| c.iter().sum::<u32>() / c.len() as u32).collect();
            }
            m.left = if part > 0.0 { (self.began.elapsed().as_secs_f64() * (1.0 - part) / part) as u64 } else { 0 };
            (self.bytes, self.last) = (0, Instant::now());
        }
    }
}
/// Доки живий, ПК не засинає сам: перевірка й стирання тривають годинами
pub struct Awake;
impl Awake {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Awake {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED) };
        Awake
    }
}
impl Drop for Awake {
    fn drop(&mut self) {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}
/// Читає диск. `quick`: 4000 проб рівномірно по всій поверхні замість кожного сектора
pub fn scan(d: &dyn Disk, key: &str, quick: bool, map: &Mutex<Map>, step: &Step) -> Result<()> {
    let size = d.size();
    *lock(map) = Map::new(key, "read", size);
    let blocks = size.div_ceil(BLOCK as u64).max(1);
    let jump = if quick { (blocks / 4000).max(1) } else { 1 };
    let mut buf = Aligned::new(BLOCK);
    let mut pace = Pace::new();
    let sector = d.sector();
    let mut i = 0;
    while i < blocks {
        let at = i * BLOCK as u64;
        let len = (size - at).min(BLOCK as u64) as usize / sector * sector;
        let part = i as f64 / blocks as f64;
        step.go("Читаю поверхню", part)?;
        if len > 0 {
            let t = Instant::now();
            let fine = d.read(at, &mut buf.get()[..len]);
            // Скільки пішло б на цілий мегабайт
            let ms = t.elapsed().as_millis() as u64 * BLOCK as u64 / len as u64;
            if fine {
                let v = if ms > 600 {
                    3
                } else if ms > 200 {
                    2
                } else {
                    1
                };
                let mut m = lock(map);
                m.mark(at, v);
                m.slow += (v > 1) as u64;
            } else {
                // Зменшуємо крок, щоб знайти саме зіпсоване
                for from in (0..len).step_by(sector) {
                    if step.stopped() {
                        break;
                    }
                    if !d.read(at + from as u64, &mut buf.get()[..sector]) {
                        let mut m = lock(map);
                        m.mark(at, 4);
                        m.bad += 1;
                        if m.spots.len() < MANY {
                            m.spots.push(at + from as u64);
                        } else {
                            return Err(Error::new(format!("Нечитних місць уже понад {MANY}. Далі перевіряти шкідливо: скопіюйте з диска все, що ще читається.")));
                        }
                    }
                }
                lock(map).mark(at, 1);
            }
        }
        lock(map).pos = at + len as u64;
        pace.add(len as u64, map, part);
        i += jump;
    }
    let mut m = lock(map);
    m.done = true;
    m.pos = size;
    m.left = 0;
    Ok(())
}
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Healed {
    /// Прочиталося з кількох спроб і записано знову: дані цілі
    pub saved: u64,
    /// Дані втрачено, сектор знову працює
    pub fixed: u64,
    /// Диск не зміг замінити сектор
    pub dead: u64,
}
/// Лікує нечитні сектори, знайдені перевіркою. Спершу кілька разів пробує прочитати: раптом дані ще є
pub fn heal(d: &dyn Disk, spots: &[u64], step: &Step) -> Result<Healed> {
    let mut r = Healed::default();
    let mut buf = Aligned::new(d.sector());
    for (i, at) in spots.iter().enumerate() {
        step.go(&format!("Лікую сектор {} з {}", i + 1, spots.len()), i as f64 / spots.len() as f64)?;
        let had = (0..8).any(|_| d.read(*at, buf.get()));
        if !had {
            buf.get().fill(0);
        }
        // Запис змушує диск вирішити: сектор ще придатний чи його треба замінити запасним
        let fine = d.write(*at, buf.get()) && d.read(*at, buf.get());
        match (fine, had) {
            (true, true) => r.saved += 1,
            (true, false) => r.fixed += 1,
            _ => r.dead += 1,
        }
    }
    Ok(r)
}
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Erased {
    /// Місць, куди не записалося
    pub failed: u64,
    /// Під час вибіркової перевірки скрізь нулі
    pub clean: bool,
}
/// Заповнює диск нулями. `quick`: лише початок і кінець, де лежать таблиці розділів
pub fn erase(d: &dyn Disk, key: &str, quick: bool, map: &Mutex<Map>, step: &Step) -> Result<Erased> {
    let size = d.size();
    *lock(map) = Map::new(key, "erase", size);
    let sector = d.sector();
    let mut zero = Aligned::new(BLOCK);
    let mut r = Erased::default();
    let blocks = size.div_ceil(BLOCK as u64).max(1);
    let edge = 16;
    let mut pace = Pace::new();
    let mut i = 0;
    while i < blocks {
        if quick && i == edge && blocks > edge * 2 {
            i = blocks - edge;
        }
        let at = i * BLOCK as u64;
        let len = (size - at).min(BLOCK as u64) as usize / sector * sector;
        let part = i as f64 / blocks as f64;
        step.go("Записую нулі", part * 0.98)?;
        if len > 0 {
            let fine = d.write(at, &zero.get()[..len]);
            let mut bad = 0;
            if !fine {
                for from in (0..len).step_by(sector) {
                    if step.stopped() {
                        break;
                    }
                    bad += !d.write(at + from as u64, &zero.get()[..sector]) as u64;
                }
            }
            r.failed += bad;
            let mut m = lock(map);
            m.mark(at, if bad > 0 { 4 } else { 1 });
            m.bad += bad;
            m.pos = at + len as u64;
        }
        if r.failed > MANY as u64 {
            return Err(Error::new("Диск не приймає записів: забагато відмов поспіль. Його треба міняти."));
        }
        pace.add(len as u64, map, part);
        i += 1;
    }
    step.go("Перевіряю, чи скрізь нулі", 0.98)?;
    r.clean = r.failed == 0 && blank(d, quick);
    let mut m = lock(map);
    m.done = true;
    m.left = 0;
    Ok(r)
}
/// Вибіркова перевірка: 64 місця по всьому диску, після швидкого стирання лише краї
fn blank(d: &dyn Disk, edges: bool) -> bool {
    let sector = d.sector() as u64;
    let n = d.size() / sector;
    let mut buf = Aligned::new(sector as usize);
    let last = n.saturating_sub(1);
    let spots: Vec<u64> = if edges { vec![0, 1.min(last), last] } else { (0..64).map(|i| (i * last) / 63).collect() };
    spots.into_iter().all(|s| d.read(s * sector, buf.get()) && buf.get().iter().all(|b| *b == 0))
}

// ---------- Що стерти не можна ----------
fn wide(s: &[u16]) -> String {
    String::from_utf16_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len())])
}
#[derive(Clone, Debug, Default)]
pub struct Vol {
    /// `\\?\Volume{…}`
    pub name: String,
    /// «D:» чи тека, куди підʼєднано
    pub letter: String,
    pub disks: Vec<u32>,
    pub from: u64,
}
fn extents(d: &Dev) -> Vec<(u32, u64)> {
    let b = d.ctl(IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS, &[], 8 + 24 * 32).unwrap_or_default();
    let n = b.get(..4).map_or(0, |x| u32::from_le_bytes(x.try_into().unwrap()) as usize);
    (0..n).filter_map(|i| b.get(8 + i * 24..32 + i * 24)).map(|e| (u32::from_le_bytes(e[..4].try_into().unwrap()), u64::from_le_bytes(e[8..16].try_into().unwrap()))).collect()
}
/// Усі томи, також без літер
pub fn vols() -> Vec<Vol> {
    let mut v = vec![];
    let mut b = [0u16; 260];
    unsafe {
        let Ok(h) = FindFirstVolumeW(&mut b) else { return v };
        loop {
            let name = wide(&b);
            let mut paths = [0u16; 1024];
            let mut n = 0;
            let letter = if GetVolumePathNamesForVolumeNameW(&HSTRING::from(name.as_str()), Some(&mut paths), &mut n).is_ok() { wide(&paths) } else { String::new() };
            let short = name.trim_end_matches('\\').to_string();
            let e = Dev::open(&short, false, false).map(|d| extents(&d)).unwrap_or_default();
            v.push(Vol { name: short, letter: letter.trim_end_matches('\\').to_string(), disks: e.iter().map(|x| x.0).collect(), from: e.first().map_or(0, |x| x.1) });
            if FindNextVolumeW(h, &mut b).is_err() {
                break;
            }
        }
        let _ = FindVolumeClose(h);
    }
    v
}
/// Номери дисків, на яких лежить шлях. Порожньо: дізнатися не вдалося
fn disks_of(path: &std::path::Path) -> Vec<u32> {
    let mut root = [0u16; 260];
    let mut name = [0u16; 64];
    unsafe {
        if GetVolumePathNameW(&HSTRING::from(path.as_os_str()), &mut root).is_err() || GetVolumeNameForVolumeMountPointW(PCWSTR(root.as_ptr()), &mut name).is_err() {
            return vec![];
        }
    }
    Dev::open(wide(&name).trim_end_matches('\\'), false, false).map(|d| extents(&d).into_iter().map(|e| e.0).collect()).unwrap_or_default()
}
/// Чому цей диск не можна писати. Не змогли дізнатися напевно: теж не можна
pub fn forbidden(ctx: &Ctx, d: &Id) -> Option<String> {
    let me = std::env::current_exe().unwrap_or_default();
    for (p, what) in
        [(crate::os::windir(), "на ньому Windows"), (me, "з нього запущено цю програму"), (ctx.data.clone(), "на ньому записи цієї програми"), (ctx.user.home.clone(), "на ньому ваші документи")]
    {
        if !p.is_absolute() {
            continue;
        }
        let v = disks_of(&p);
        // Мережева тека диска не має, і це нормально лише для самої програми
        if v.is_empty() && !p.to_string_lossy().starts_with(r"\\") {
            return Some("не вдалося дізнатися, де лежить Windows".into());
        }
        if v.contains(&d.n) {
            return Some(what.into());
        }
    }
    // Завантажувач буває на іншому диску, ніж сама Windows
    let boot = ctx.reg.text(r"HKLM\SYSTEM\Setup", "SystemPartition").unwrap_or_default();
    let n = Dev::open(&format!(r"\\?\GLOBALROOT{boot}"), false, false).ok().and_then(|v| v.number());
    match n {
        _ if !boot.starts_with(r"\Device\") => return Some("не вдалося дізнатися, де завантажувач Windows".into()),
        None => return Some("не вдалося дізнатися, де завантажувач Windows".into()),
        Some(n) if n == d.n => return Some("на ньому завантажувач Windows".into()),
        _ => {}
    }
    if d.pool {
        return Some("це не окремий диск, а зібраний із кількох".into());
    }
    if vols().iter().any(|v| v.disks.contains(&d.n) && v.disks.iter().any(|x| *x != d.n)) {
        return Some("один із його томів займає кілька дисків".into());
    }
    if d.key.is_empty() || d.model.is_empty() || d.size == 0 {
        return Some("диск не назвав себе".into());
    }
    None
}
/// Той самий диск, що людина бачила у вікні
pub fn same(n: u32, key: &str) -> Result<Id> {
    drive::id(n).filter(|d| d.key == key).ok_or_else(|| Error::new("Диски відтоді змінилися: під цим номером уже інший диск. Оновіть сторінку."))
}
/// Забирає в Windows усі томи диска. Доки `Hold` живий, туди ніхто не пише
pub struct Hold(#[allow(dead_code)] Vec<Dev>);
pub fn hold(d: &Id) -> Result<Hold> {
    let mut v = vec![];
    for x in vols().into_iter().filter(|v| v.disks.contains(&d.n)) {
        let dev = Dev::open(&x.name, true, false)?;
        let mut fine = false;
        for _ in 0..10 {
            fine = dev.ctl(FSCTL_LOCK_VOLUME, &[], 0).is_some();
            if fine {
                break;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
        if !fine {
            return Err(Error::new(format!("Диск {} зайнято. Закрийте програми й теки, відкриті з нього, і спробуйте ще раз.", if x.letter.is_empty() { &d.model } else { &x.letter })));
        }
        dev.ctl(FSCTL_DISMOUNT_VOLUME, &[], 0).ok_or_else(|| Error::new("Windows не віддала диск."))?;
        v.push(dev);
    }
    Ok(Hold(v))
}
/// Після стирання Windows має забути старі розділи
pub fn forget(d: &Id) {
    if let Ok(x) = Dev::disk(d.n, true, false) {
        let _ = x.ctl(IOCTL_DISK_DELETE_DRIVE_LAYOUT, &[], 0);
        let _ = x.ctl(IOCTL_DISK_UPDATE_PROPERTIES, &[], 0);
    }
}
/// Які файли лежать у зіпсованих місцях. Лише NTFS: інші файлові системи цього не кажуть
pub fn victims(d: &Id, spots: &[u64]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for v in vols().into_iter().filter(|v| v.disks == [d.n]) {
        let mut fs = [0u16; 32];
        let (mut per, mut bytes) = (0, 0);
        let root = HSTRING::from(format!("{}\\", v.name));
        unsafe {
            if GetVolumeInformationW(&root, None, None, None, None, Some(&mut fs)).is_err() || wide(&fs) != "NTFS" || GetDiskFreeSpaceW(&root, Some(&mut per), Some(&mut bytes), None, None).is_err() {
                continue;
            }
        }
        let cluster = (per * bytes) as u64;
        let Ok(dev) = Dev::open(&v.name, false, false) else { continue };
        for s in spots.iter().filter(|s| **s >= v.from && cluster > 0).take(200) {
            let mut q = [0u8; 16];
            q[4..8].copy_from_slice(&1u32.to_le_bytes());
            q[8..16].copy_from_slice(&((s - v.from) / cluster).to_le_bytes());
            let Some(b) = dev.ctl(FSCTL_LOOKUP_STREAM_FROM_CLUSTER, &q, 64 << 10) else { continue };
            for n in names(&b) {
                let n = format!("{}{}", v.letter, n.trim_end_matches(":$DATA").trim_end_matches(':'));
                if !out.contains(&n) {
                    out.push(n);
                }
            }
        }
    }
    out
}
fn names(b: &[u8]) -> Vec<String> {
    let n = |at: usize| b.get(at..at + 4).map_or(0, |x| u32::from_le_bytes(x.try_into().unwrap()) as usize);
    let (mut at, count) = (n(0), n(4));
    let mut v = vec![];
    for _ in 0..count.min(1000) {
        let Some(t) = b.get(at + 24..) else { break };
        let w: Vec<u16> = t.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|c| *c != 0).collect();
        if !w.is_empty() {
            v.push(String::from_utf16_lossy(&w));
        }
        match n(at) {
            0 => break,
            next => at += next,
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::{BTreeMap, BTreeSet};
    /// Памʼять замість диска. Погані сектори не читаються, доки їх не перепишуть; мертві не оживають
    struct Fake {
        data: RefCell<Vec<u8>>,
        bad: RefCell<BTreeSet<u64>>,
        dead: BTreeSet<u64>,
        /// Читається лише з такої спроби
        shy: RefCell<BTreeMap<u64, u32>>,
        writes: Cell<u64>,
    }
    const S: usize = 4096;
    impl Fake {
        fn new(mb: usize, bad: &[u64], dead: &[u64]) -> Fake {
            Fake {
                data: RefCell::new(vec![7; mb << 20]),
                bad: RefCell::new(bad.iter().chain(dead).copied().collect()),
                dead: dead.iter().copied().collect(),
                shy: Default::default(),
                writes: Cell::new(0),
            }
        }
        fn sectors(at: u64, len: usize) -> impl Iterator<Item = u64> {
            at / S as u64..(at + len as u64).div_ceil(S as u64)
        }
    }
    impl Disk for Fake {
        fn size(&self) -> u64 {
            self.data.borrow().len() as u64
        }
        fn sector(&self) -> usize {
            S
        }
        fn read(&self, at: u64, b: &mut [u8]) -> bool {
            assert!(at.is_multiple_of(S as u64) && b.len().is_multiple_of(S) && b.as_ptr().align_offset(4096) == 0, "невирівняне читання");
            for s in Self::sectors(at, b.len()) {
                if let Some(n) = self.shy.borrow_mut().get_mut(&s)
                    && *n > 0
                {
                    *n -= 1;
                    return false;
                }
                if self.bad.borrow().contains(&s) {
                    return false;
                }
            }
            b.copy_from_slice(&self.data.borrow()[at as usize..at as usize + b.len()]);
            true
        }
        fn write(&self, at: u64, b: &[u8]) -> bool {
            assert!(at.is_multiple_of(S as u64) && b.len().is_multiple_of(S) && b.as_ptr().align_offset(4096) == 0, "невирівняний запис");
            self.writes.set(self.writes.get() + 1);
            for s in Self::sectors(at, b.len()) {
                if self.dead.contains(&s) {
                    return false;
                }
                self.bad.borrow_mut().remove(&s);
            }
            self.data.borrow_mut()[at as usize..at as usize + b.len()].copy_from_slice(b);
            true
        }
    }
    fn at(s: u64) -> u64 {
        s * S as u64
    }
    #[test]
    fn scan_finds_and_never_writes() {
        let d = Fake::new(20, &[0, 300, 301, 5119], &[]);
        let m = Mutex::new(Map::default());
        scan(&d, "k", false, &m, &Step::silent()).unwrap();
        let m = m.into_inner().unwrap();
        assert_eq!(m.spots, [at(0), at(300), at(301), at(5119)]);
        assert!(m.done && m.bad == 4 && m.key == "k" && m.pos == 20 << 20);
        assert!(m.cells[0] == 4 && *m.cells.last().unwrap() == 0 || m.cells.contains(&4));
        assert_eq!(d.writes.get(), 0, "перевірка лише читає");
    }
    #[test]
    fn scan_stops() {
        let d = Fake::new(8, &[], &[]);
        let s = Step::silent();
        s.stop();
        let m = Mutex::new(Map::default());
        assert!(scan(&d, "k", false, &m, &s).is_err() && !lock(&m).done);
        // Диск, що сиплеться, далі не мучимо
        let all: Vec<u64> = (0..6000).collect();
        let d = Fake::new(32, &all, &[]);
        assert!(scan(&d, "k", false, &m, &Step::silent()).is_err_and(|e| e.0.contains("скопіюйте")));
    }
    #[test]
    fn heal_keeps_what_can_be_read() {
        let d = Fake::new(4, &[10], &[20]);
        d.shy.borrow_mut().insert(5, 3);
        let r = heal(&d, &[at(5), at(10), at(20)], &Step::silent()).unwrap();
        assert_eq!(r, Healed { saved: 1, fixed: 1, dead: 1 });
        let b = d.data.borrow();
        assert!(b[at(5) as usize..at(6) as usize].iter().all(|x| *x == 7), "дані, що прочиталися, цілі");
        assert!(b[at(10) as usize..at(11) as usize].iter().all(|x| *x == 0));
        assert!(b[at(9) as usize] == 7 && b[at(11) as usize] == 7, "сусіди цілі");
    }
    #[test]
    fn erase_all_or_edges() {
        let m = Mutex::new(Map::default());
        let d = Fake::new(40, &[77], &[]);
        assert_eq!(erase(&d, "k", false, &m, &Step::silent()).unwrap(), Erased { failed: 0, clean: true });
        assert!(d.data.borrow().iter().all(|x| *x == 0));
        let d = Fake::new(40, &[], &[]);
        assert!(erase(&d, "k", true, &m, &Step::silent()).unwrap().clean);
        let b = d.data.borrow();
        assert!(b[..16 << 20].iter().chain(&b[24 << 20..]).all(|x| *x == 0) && b[20 << 20] == 7);
        let d = Fake::new(8, &[], &[900]);
        assert_eq!(erase(&d, "k", false, &m, &Step::silent()).unwrap(), Erased { failed: 1, clean: false });
    }
    #[test]
    fn odd_size() {
        // Диск, не кратний мегабайту
        let d = Fake::new(3, &[], &[]);
        d.data.borrow_mut().truncate((2 << 20) + 3 * S);
        let m = Mutex::new(Map::default());
        scan(&d, "k", false, &m, &Step::silent()).unwrap();
        assert!(erase(&d, "k", false, &m, &Step::silent()).unwrap().clean);
        assert!(d.data.borrow().iter().all(|x| *x == 0));
    }
    #[test]
    fn names_of_streams() {
        let mut b = vec![0u8; 200];
        b[0] = 16;
        b[4] = 2;
        b[16] = 60;
        for (at, t) in [(40, "\\a.txt::$DATA"), (100, "\\б")] {
            for (i, c) in t.encode_utf16().enumerate() {
                if at + i * 2 + 2 <= b.len() {
                    b[at + i * 2..at + i * 2 + 2].copy_from_slice(&c.to_le_bytes());
                }
            }
        }
        assert_eq!(names(&b), ["\\a.txt::$DATA", "\\б"]);
        assert!(names(&[1, 2]).is_empty());
    }
}
