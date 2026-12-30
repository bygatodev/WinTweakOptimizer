//! Фізичні накопичувачі напряму: хто він, S.M.A.R.T. (NVMe, SATA і через USB-корпус), оцінка здоровʼя, історія.
//! Тут лише читання. Запис на диск є тільки в `surface`.
use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::*;
use windows::core::HSTRING;

const ATA_PASS: u32 = 0x0004_D02C;
const SCSI_DIRECT: u32 = 0x0004_D014;

fn u16le(b: &[u8], at: usize) -> u64 {
    b.get(at..at + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]]) as u64)
}
fn u32le(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]))
}
/// У NVMe лічильники по 128 біт. Стільки ще ніхто не записав, тож старшу половину відкидаємо
fn u128le(b: &[u8], at: usize) -> u64 {
    b.get(at..at + 8).map_or(0, |x| u64::from_le_bytes(x.try_into().unwrap()))
}
/// Памʼять, вирівняна по 4096: інакше Windows не читає диск повз кеш
pub struct Aligned {
    raw: Vec<u8>,
    at: usize,
    len: usize,
}
impl Aligned {
    pub fn new(len: usize) -> Aligned {
        let raw = vec![0u8; len + 4096];
        let at = raw.as_ptr().align_offset(4096).min(4096);
        Aligned { raw, at, len }
    }
    pub fn get(&mut self) -> &mut [u8] {
        &mut self.raw[self.at..self.at + self.len]
    }
}
pub struct Dev(pub HANDLE);
// Дескриптор ядра можна передати в інший потік
unsafe impl Send for Dev {}
unsafe impl Sync for Dev {}
impl Drop for Dev {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
impl Dev {
    pub fn open(path: &str, write: bool, direct: bool) -> Result<Dev> {
        let access = if write { GENERIC_READ.0 | GENERIC_WRITE.0 } else { GENERIC_READ.0 };
        let flags = if direct { FILE_FLAG_NO_BUFFERING | FILE_FLAG_WRITE_THROUGH } else { FILE_FLAGS_AND_ATTRIBUTES(0) };
        unsafe { CreateFileW(&HSTRING::from(path), access, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, flags, None) }.map(Dev).map_err(|e| Error::new(e.message()))
    }
    pub fn disk(n: u32, write: bool, direct: bool) -> Result<Dev> {
        Dev::open(&format!(r"\\.\PhysicalDrive{n}"), write, direct)
    }
    /// Лише лічильники, без права читати: диск від цього не прокидається
    pub fn watch(n: u32) -> Option<Dev> {
        unsafe { CreateFileW(&HSTRING::from(format!(r"\\.\PhysicalDrive{n}")), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None) }.ok().map(Dev)
    }
    pub fn ctl(&self, code: u32, input: &[u8], out: usize) -> Option<Vec<u8>> {
        let mut b = vec![0u8; out];
        let mut n = 0;
        let i = (!input.is_empty()).then_some(input.as_ptr() as _);
        let o = (out > 0).then_some(b.as_mut_ptr() as _);
        unsafe { DeviceIoControl(self.0, code, i, input.len() as u32, o, out as u32, Some(&mut n), None).ok()? };
        b.truncate(n as usize);
        Some(b)
    }
    fn property(&self, id: u32, out: usize) -> Option<Vec<u8>> {
        let mut q = [0u8; 12];
        q[..4].copy_from_slice(&id.to_le_bytes());
        self.ctl(IOCTL_STORAGE_QUERY_PROPERTY, &q, out)
    }
    pub fn size(&self) -> u64 {
        self.ctl(IOCTL_DISK_GET_LENGTH_INFO, &[], 8).map_or(0, |b| u128le(&b, 0))
    }
    /// Номер фізичного диска, на якому лежить том
    pub fn number(&self) -> Option<u32> {
        self.ctl(IOCTL_STORAGE_GET_DEVICE_NUMBER, &[], 12).filter(|b| b.len() == 12 && u32le(b, 0) == 7).map(|b| u32le(&b, 4))
    }
    /// Сторінка журналу чи паспорт NVMe стандартним запитом Windows
    fn nvme(&self, kind: u32, value: u32, len: usize) -> Option<Vec<u8>> {
        let mut q = vec![0u8; 8 + 40 + len];
        for (i, v) in [50u32, 0, 3, kind, value, 0, 40, len as u32].into_iter().enumerate() {
            q[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        let b = self.ctl(IOCTL_STORAGE_QUERY_PROPERTY, &q, q.len())?;
        let at = 8 + u32le(&b, 24) as usize;
        b.get(at..at + len).map(<[u8]>::to_vec)
    }
    /// Команда ATA, що лише читає 512 байтів
    fn ata(&self, cmd: u8, feature: u8) -> Option<Vec<u8>> {
        let mut b = vec![0u8; 48 + 512];
        b[..2].copy_from_slice(&48u16.to_le_bytes());
        b[2] = 3; // готовий і віддає дані
        b[8..12].copy_from_slice(&512u32.to_le_bytes());
        b[12..16].copy_from_slice(&10u32.to_le_bytes());
        b[24..32].copy_from_slice(&48u64.to_le_bytes());
        b[40..48].copy_from_slice(&[feature, 1, if cmd == 0xB0 { 1 } else { 0 }, if cmd == 0xB0 { 0x4F } else { 0 }, if cmd == 0xB0 { 0xC2 } else { 0 }, 0xA0, cmd, 0]);
        let r = self.ctl(ATA_PASS, &b, b.len())?;
        // Помилка в регістрі стану
        (r.len() == b.len() && r[46] & 1 == 0).then(|| r[48..].to_vec())
    }
    /// Команда SCSI, що лише читає: так говорять із диском у USB-корпусі
    fn scsi(&self, cdb: &[u8], len: usize) -> Option<Vec<u8>> {
        let mut data = Aligned::new(len);
        let mut b = vec![0u8; 56 + 32];
        b[..2].copy_from_slice(&56u16.to_le_bytes());
        b[6] = cdb.len() as u8;
        b[7] = 32;
        b[8] = 1; // дані йдуть від диска
        b[12..16].copy_from_slice(&(len as u32).to_le_bytes());
        b[16..20].copy_from_slice(&10u32.to_le_bytes());
        b[24..32].copy_from_slice(&(data.get().as_mut_ptr() as u64).to_le_bytes());
        b[32..36].copy_from_slice(&56u32.to_le_bytes());
        b[36..36 + cdb.len()].copy_from_slice(cdb);
        let r = self.ctl(SCSI_DIRECT, &b, b.len())?;
        (r.get(2) == Some(&0)).then(|| data.get().to_vec())
    }
    /// ATA всередині SCSI (стандарт SAT), яким користується більшість корпусів
    fn sat(&self, cmd: u8, feature: u8) -> Option<Vec<u8>> {
        let s = cmd == 0xB0;
        self.scsi(&[0xA1, 4 << 1, 0x0E, feature, 1, s as u8, if s { 0x4F } else { 0 }, if s { 0xC2 } else { 0 }, 0xA0, cmd, 0, 0], 512)
    }
}
#[derive(Serialize, Clone, Debug, Default)]
pub struct Id {
    pub n: u32,
    pub model: String,
    #[serde(skip)]
    pub serial: String,
    pub firmware: String,
    /// SATA, NVMe, USB…
    pub bus: &'static str,
    pub usb: bool,
    pub removable: bool,
    /// Віртуальний або зібраний із кількох дисків
    pub pool: bool,
    pub size: u64,
    pub sector: u32,
    pub physical: u32,
    pub ssd: Option<bool>,
    pub trim: bool,
    /// За цим упізнаємо той самий диск між переглядом і дією
    pub key: String,
}
fn text(b: &[u8], at: u32) -> String {
    if at == 0 || at as usize >= b.len() {
        return String::new();
    }
    b[at as usize..].iter().take_while(|c| **c != 0).map(|c| *c as char).filter(|c| !c.is_control()).collect::<String>().trim().to_string()
}
fn bus(n: u32) -> &'static str {
    match n {
        1 | 10 | 9 => "SCSI",
        3 | 2 => "IDE",
        7 => "USB",
        8 => "RAID",
        11 => "SATA",
        12 | 13 => "SD",
        14 | 15 => "віртуальний",
        16 => "простір сховищ",
        17 => "NVMe",
        19 => "UFS",
        _ => "",
    }
}
pub fn key_of(model: &str, serial: &str, size: u64) -> String {
    Sha256::digest(format!("{model}|{serial}|{size}").as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}
pub fn id(n: u32) -> Option<Id> {
    let d = Dev::disk(n, false, false).ok()?;
    let b = d.property(0, 1024)?;
    let (vendor, product) = (text(&b, u32le(&b, 12)), text(&b, u32le(&b, 16)));
    let kind = u32le(&b, 28);
    let model = format!("{vendor} {product}").trim().to_string();
    let serial = text(&b, u32le(&b, 24));
    let size = d.size();
    let flag = |id: u32| d.property(id, 12).filter(|b| b.len() >= 9).map(|b| b[8] != 0);
    let align = d.property(6, 28).unwrap_or_default();
    let sector = Some(u32le(&align, 16)).filter(|s| *s >= 512).unwrap_or(512);
    Some(Id {
        n,
        firmware: text(&b, u32le(&b, 20)),
        bus: bus(kind),
        usb: kind == 7,
        removable: b.get(10).is_some_and(|r| *r != 0),
        pool: matches!(kind, 8 | 14 | 16),
        size,
        sector,
        physical: u32le(&align, 20).max(sector),
        ssd: if kind == 17 { Some(true) } else { flag(7).map(|seek| !seek) },
        trim: flag(8).unwrap_or(false),
        key: key_of(&model, &serial, size),
        model,
        serial,
    })
}
pub fn all() -> Vec<Id> {
    (0..64).filter_map(id).filter(|d| d.size > 0).collect()
}

// ---------- S.M.A.R.T. ----------
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Attr {
    pub id: u8,
    pub cur: u8,
    pub worst: u8,
    /// Нижче цього виробник вважає диск зношеним. 0: межі немає
    pub limit: u8,
    pub raw: u64,
    /// Параметр, що попереджає про близьку відмову
    pub vital: bool,
}
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Smart {
    pub nvme: bool,
    pub temp: Option<i32>,
    pub hours: Option<u64>,
    pub starts: Option<u64>,
    pub written: Option<u64>,
    pub read: Option<u64>,
    /// Скільки ресурсу лишилося, %
    pub life: Option<u8>,
    /// Запасні блоки NVMe: скільки є і скільки має бути, %
    pub spare: Option<(u8, u8)>,
    /// Біти тривоги NVMe
    pub alarm: u8,
    pub errors: u64,
    /// Вимкнення без попередження
    pub cuts: Option<u64>,
    pub moved: Option<u64>,
    pub pending: Option<u64>,
    pub lost: Option<u64>,
    /// Помилки передачі: зазвичай винен кабель
    pub cable: Option<u64>,
    pub attrs: Vec<Attr>,
}
pub fn parse_nvme(b: &[u8]) -> Option<Smart> {
    let kelvin = u16le(b, 1) as i32;
    // Чужа відповідь: корпус повернув щось інше або нулі
    if b.len() < 200 || !(200..=420).contains(&kelvin) || b[3] > 100 {
        return None;
    }
    let units = |at: usize| Some(u128le(b, at).saturating_mul(512_000));
    Some(Smart {
        nvme: true,
        temp: Some(kelvin - 273),
        hours: Some(u128le(b, 128)),
        starts: Some(u128le(b, 112)),
        read: units(32),
        written: units(48),
        life: Some(100 - b[5].min(100)),
        spare: Some((b[3], b[4])),
        alarm: b[0] & 0x1F,
        errors: u128le(b, 160),
        cuts: Some(u128le(b, 144)),
        ..Default::default()
    })
}
/// `ssd`: лише для SSD шукаємо ресурс. Номери параметрів із ресурсом різні в різних виробників
pub fn parse_ata(data: &[u8], limits: &[u8], ssd: bool) -> Option<Smart> {
    if data.len() < 362 || data.iter().all(|b| *b == 0) {
        return None;
    }
    let mut attrs = vec![];
    for a in data[2..362].as_chunks::<12>().0 {
        if a[0] == 0 {
            continue;
        }
        let mut raw = [0u8; 8];
        raw[..6].copy_from_slice(&a[5..11]);
        let limit = limits.get(2..362).and_then(|l| l.as_chunks::<12>().0.iter().find(|t| t[0] == a[0])).map_or(0, |t| t[1]);
        attrs.push(Attr { id: a[0], cur: a[3], worst: a[4], limit, raw: u64::from_le_bytes(raw), vital: a[1] & 1 != 0 });
    }
    if attrs.is_empty() {
        return None;
    }
    let raw = |id: u8| attrs.iter().find(|a| a.id == id).map(|a| a.raw);
    let low = |id: u8| raw(id).map(|r| r & 0xFFFF_FFFF);
    let hours = low(9);
    // Одні виробники рахують секторами по 512, інші гігабайтами. Диск, що працює місяцями й записав мегабайти, рахує гігабайтами
    let volume = |id: u8| raw(id).map(|r| if r.saturating_mul(512) < 1 << 30 && hours.unwrap_or(0) > 100 { r << 30 } else { r.saturating_mul(512) });
    let life = ssd.then(|| [231, 202, 169, 233, 177].into_iter().find_map(|id| attrs.iter().find(|a| a.id == id && a.cur <= 100)).map(|a| a.cur)).flatten();
    Some(Smart {
        temp: low(194).or(low(190)).map(|t| (t & 0xFF) as i32).filter(|t| (1..=120).contains(t)),
        hours,
        starts: low(12),
        written: volume(241),
        read: volume(242),
        life,
        cuts: low(192).or(low(174)),
        moved: low(5),
        pending: low(197),
        lost: low(198),
        cable: low(199),
        attrs,
        ..Default::default()
    })
}
/// Питає диск усіма способами, які він може знати
pub fn smart(d: &Id) -> Option<Smart> {
    // Флешки й картки памʼяті S.M.A.R.T. не мають, а дехто з них від таких команд зависає
    if d.pool || (d.removable && !d.model.to_lowercase().contains("realtek")) || matches!(d.bus, "SD" | "віртуальний") {
        return None;
    }
    let r = Dev::disk(d.n, true, false).or_else(|_| Dev::disk(d.n, false, false)).ok()?;
    if d.bus == "NVMe" {
        return r.nvme(2, 2, 512).and_then(|b| parse_nvme(&b));
    }
    let ssd = d.ssd.unwrap_or(false);
    if d.usb {
        let m = d.model.to_lowercase();
        // Корпуси для NVMe мають власні команди: Realtek E4, ASMedia E6. 02 це «прочитати журнал», лише читання
        let own: Option<[u8; 16]> = if m.contains("realtek") {
            Some([0xE4, 0, 2, 2, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
        } else if m.contains("asmt") || m.contains("asmedia") {
            Some([0xE6, 2, 0, 2, 0, 0, 0, 0x7F, 0, 0, 0, 0, 0, 0, 0, 0])
        } else {
            None
        };
        if let Some(s) = own.and_then(|c| r.scsi(&c, 512)).and_then(|b| parse_nvme(&b)) {
            return Some(s);
        }
        return r.sat(0xB0, 0xD0).and_then(|b| parse_ata(&b, &r.sat(0xB0, 0xD1).unwrap_or_default(), ssd));
    }
    r.ata(0xB0, 0xD0).and_then(|b| parse_ata(&b, &r.ata(0xB0, 0xD1).unwrap_or_default(), ssd))
}

// ---------- Оцінка ----------
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Reason {
    /// care або risk
    pub mark: &'static str,
    pub what: String,
    /// Що робити
    pub act: &'static str,
}
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Health {
    pub score: u8,
    pub mark: &'static str,
    pub why: Vec<Reason>,
}
const COPY: &str = "Скопіюйте важливе на інший диск уже зараз.";
const SWAP: &str = "Скопіюйте важливе й заплануйте заміну диска.";
const SCAN: &str = "Зробіть перевірку поверхні: вона покаже, чи росте кількість поганих місць.";
/// Скільки знімає лічильник: перші випадки важать багато, далі повільніше
fn fine(n: u64, first: f64, more: f64, top: f64) -> f64 {
    if n == 0 { 0.0 } else { (first + more * (n as f64).ln()).min(top) }
}
pub fn health(s: &Smart) -> Health {
    let mut score = s.life.map_or(100.0, f64::from);
    let mut top = 100.0f64;
    let mut why = vec![];
    let mut add = |mark, what: String, act| why.push(Reason { mark, what, act });
    if let Some(l) = s.life {
        if l <= 5 {
            top = top.min(20.0);
            add("risk", format!("Ресурс запису майже вичерпано: лишилося {l}%"), COPY);
        } else if l < 20 {
            add("care", format!("Лишилося {l}% ресурсу запису"), SWAP);
        }
    }
    for (bit, cap, what, act) in [
        (1u8, 20.0, "Запасні блоки закінчуються", COPY),
        (4, 10.0, "Диск сам повідомляє, що став ненадійним", COPY),
        (8, 0.0, "Диск перейшов у режим «лише читання»", COPY),
        (16, 30.0, "Не працює резервне живлення кешу", COPY),
    ] {
        if s.alarm & bit != 0 {
            top = top.min(cap);
            add("risk", what.into(), act);
        }
    }
    if s.nvme && s.errors > 0 {
        score -= fine(s.errors, 8.0, 5.0, 50.0);
        add("care", format!("Не вдалося відновити дані, випадків: {}", s.errors), SCAN);
    }
    if let Some(n) = s.moved.filter(|n| *n > 0) {
        score -= fine(n, 8.0, 7.0, 65.0);
        add(if n >= 50 { "risk" } else { "care" }, format!("Замінено зіпсованих секторів: {n}"), if n >= 50 { COPY } else { SCAN });
    }
    if let Some(n) = s.pending.filter(|n| *n > 0) {
        score -= fine(n, 15.0, 9.0, 75.0);
        add(if n >= 10 { "risk" } else { "care" }, format!("Чекають на заміну, читаються ненадійно: {n}"), if n >= 10 { COPY } else { SCAN });
    }
    if let Some(n) = s.lost.filter(|n| *n > 0) {
        score -= fine(n, 10.0, 7.0, 60.0);
        add(if n >= 10 { "risk" } else { "care" }, format!("Не читаються зовсім: {n}"), if n >= 10 { COPY } else { SCAN });
    }
    if let Some(a) = s.attrs.iter().find(|a| a.vital && a.limit > 0 && a.cur <= a.limit) {
        top = top.min(15.0);
        add("risk", format!("Параметр {:02X} перейшов межу виробника", a.id), COPY);
    }
    if let Some(n) = s.cable.filter(|n| *n > 100) {
        add("care", format!("Помилки передачі даних: {n}"), "Диск може бути справний: замініть кабель або порт.");
    }
    let hot = if s.nvme { 75 } else { 58 };
    if let Some(t) = s.temp.filter(|t| *t >= hot || s.alarm & 2 != 0) {
        add("care", format!("Гарячий: {t} °C"), "Перевірте вентилятори, пил і радіатор.");
    }
    let score = score.min(top).clamp(0.0, 100.0).round() as u8;
    let risk = why.iter().any(|w| w.mark == "risk");
    Health {
        score,
        mark: if risk || score < 40 {
            "risk"
        } else if score < 80 || !why.is_empty() {
            "care"
        } else {
            "good"
        },
        why,
    }
}

// ---------- Історія ----------
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Day {
    /// Дата
    pub t: String,
    /// Оцінка
    pub s: u8,
    /// Температура
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub c: Option<i32>,
    /// Погані сектори разом
    #[serde(default)]
    pub b: u64,
    /// Записано
    #[serde(default)]
    pub w: u64,
}
pub type Past = BTreeMap<String, Vec<Day>>;
const DAYS: usize = 400;
pub fn past(file: &Path) -> Past {
    // Зіпсований файл історії не привід нічого не показати
    std::fs::read(file).ok().filter(|b| b.len() < 4 << 20).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
/// Один запис на день: останній
pub fn remember(p: &mut Past, key: &str, day: Day) {
    let v = p.entry(key.to_string()).or_default();
    match v.last_mut() {
        Some(l) if l.t == day.t => *l = day,
        // Годинник перевели назад: порядок важливіший за один запис
        Some(l) if l.t > day.t => {}
        _ => v.push(day),
    }
    let n = v.len().saturating_sub(DAYS);
    v.drain(..n);
}
pub fn day(date: &str, s: &Smart, h: &Health) -> Day {
    Day { t: date.into(), s: h.score, c: s.temp, b: s.moved.unwrap_or(0) + s.pending.unwrap_or(0) + s.lost.unwrap_or(0) + if s.nvme { s.errors } else { 0 }, w: s.written.unwrap_or(0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn nvme(f: impl Fn(&mut [u8])) -> Vec<u8> {
        let mut b = vec![0u8; 512];
        b[1..3].copy_from_slice(&321u16.to_le_bytes());
        b[3] = 100;
        b[4] = 10;
        b[5] = 7;
        b[48..56].copy_from_slice(&2_000_000u64.to_le_bytes());
        b[128..136].copy_from_slice(&5000u64.to_le_bytes());
        f(&mut b);
        b
    }
    fn ata(list: &[(u8, u16, u8, u64)]) -> Vec<u8> {
        let mut b = vec![0u8; 512];
        for (i, (id, flags, cur, raw)) in list.iter().enumerate() {
            let a = &mut b[2 + i * 12..14 + i * 12];
            a[0] = *id;
            a[1..3].copy_from_slice(&flags.to_le_bytes());
            a[3] = *cur;
            a[4] = *cur;
            a[5..11].copy_from_slice(&raw.to_le_bytes()[..6]);
        }
        b
    }
    #[test]
    fn nvme_log() {
        let s = parse_nvme(&nvme(|_| ())).unwrap();
        assert_eq!((s.temp, s.life, s.hours, s.written), (Some(48), Some(93), Some(5000), Some(1_024_000_000_000)));
        let h = health(&s);
        assert!(h.score == 93 && h.mark == "good" && h.why.is_empty(), "{h:?}");
        assert!(parse_nvme(&[0; 512]).is_none() && parse_nvme(&[0xFF; 512]).is_none() && parse_nvme(&[1; 20]).is_none(), "чужа відповідь");
        for (bit, max) in [(1, 20), (4, 10), (8, 0)] {
            let h = health(&parse_nvme(&nvme(|b| b[0] = bit)).unwrap());
            assert!(h.score <= max && h.mark == "risk", "{bit} {h:?}");
        }
        let h = health(&parse_nvme(&nvme(|b| b[160] = 3)).unwrap());
        assert!(h.mark == "care" && h.score < 90);
        // Зношений понад 100% не стає відʼємним
        assert_eq!(parse_nvme(&nvme(|b| b[5] = 180)).unwrap().life, Some(0));
        let h = health(&parse_nvme(&nvme(|b| b[1..3].copy_from_slice(&353u16.to_le_bytes()))).unwrap());
        assert!(h.mark == "care" && h.score == 93, "спека оцінки не міняє: {h:?}");
    }
    #[test]
    fn sata_disk() {
        let good = ata(&[(1, 0x0B, 100, 0), (5, 0x33, 100, 0), (9, 0x32, 90, 9120), (12, 0x32, 100, 800), (194, 0x22, 60, 0x0014_0005_0024), (197, 0x22, 100, 0), (241, 0x32, 99, 20_000_000_000)]);
        let mut lim = vec![0u8; 512];
        lim[2..4].copy_from_slice(&[1, 16]);
        lim[14..16].copy_from_slice(&[5, 10]);
        let s = parse_ata(&good, &lim, false).unwrap();
        assert_eq!((s.temp, s.hours, s.moved, s.life), (Some(36), Some(9120), Some(0), None));
        assert_eq!(s.written, Some(10_240_000_000_000));
        assert_eq!(s.attrs[1].limit, 10);
        assert_eq!(health(&s).score, 100);
        // Що більше поганих секторів, то нижча оцінка
        let of = |n: u64| health(&parse_ata(&ata(&[(5, 0x33, 100, n), (9, 0x32, 90, 10)]), &lim, false).unwrap());
        let v: Vec<u8> = [0, 1, 8, 100, 5000].into_iter().map(|n| of(n).score).collect();
        assert!(v.windows(2).all(|w| w[0] > w[1]) || v[3] >= v[4] && v[0] > v[1] && v[1] > v[2], "{v:?}");
        assert!(of(1).mark == "care" && of(100).mark == "risk");
        // Перейдена межа виробника
        assert_eq!(health(&parse_ata(&ata(&[(5, 0x33, 9, 0)]), &lim, false).unwrap()).mark, "risk");
        // Кабель оцінки не псує
        let c = health(&parse_ata(&ata(&[(199, 0x32, 100, 900)]), &[], false).unwrap());
        assert!(c.score == 100 && c.mark == "care" && c.why[0].act.contains("кабель"));
        assert!(parse_ata(&[0; 512], &[], false).is_none());
    }
    #[test]
    fn sata_ssd_units() {
        // Записано 9000 «чогось» за рік роботи: це гігабайти, а не сектори
        let s = parse_ata(&ata(&[(9, 0x32, 90, 8000), (231, 0x33, 88, 0), (241, 0x32, 99, 9000)]), &[], true).unwrap();
        assert_eq!((s.life, s.written), (Some(88), Some(9000 << 30)));
        assert_eq!(parse_ata(&ata(&[(231, 0x33, 88, 0)]), &[], false).unwrap().life, None, "HDD ресурсу не має");
    }
    #[test]
    fn history() {
        let mut p = Past::new();
        let d = |t: &str, s| Day { t: t.into(), s, ..Default::default() };
        for (t, s) in [("2026-12-01", 100), ("2026-12-01", 99), ("2026-12-05", 90), ("2026-11-01", 50)] {
            remember(&mut p, "k", d(t, s));
        }
        assert_eq!(p["k"].iter().map(|d| d.s).collect::<Vec<_>>(), [99, 90]);
        for i in 0..900 {
            remember(&mut p, "m", d(&format!("{:05}", i), 1));
        }
        assert!(p["m"].len() == DAYS && p["m"][DAYS - 1].t == "00899");
        let f = std::env::temp_dir().join(format!("wt-past-{}.json", crate::datadir::random_name()));
        assert!(past(&f).is_empty());
        std::fs::write(&f, serde_json::to_vec(&p).unwrap()).unwrap();
        assert_eq!(past(&f), p);
        std::fs::write(&f, "зіпсовано").unwrap();
        assert!(past(&f).is_empty());
        std::fs::remove_file(f).unwrap();
    }
}
