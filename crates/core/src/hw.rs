//! Повна інформація про залізо: лише те, що Windows, прошивка й самі пристрої віддають без власного драйвера.
//! Чого немає, того не пишемо: ні нулів, ні здогадок.
use crate::clean::human;
use crate::drive;
use crate::reg::{Data, Reg};
use serde::Serialize;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Power::*;
use windows::Win32::System::SystemInformation::*;
use windows::core::PCWSTR;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Row {
    pub k: String,
    pub v: String,
    /// Серійний номер та інше, за чим упізнають ПК: наперед сховано
    pub own: bool,
}
#[derive(Serialize, Clone, Debug, Default)]
pub struct Part {
    pub id: &'static str,
    /// Що це саме: модель плати, планки, екрана
    pub name: String,
    pub rows: Vec<Row>,
}
impl Part {
    fn new(id: &'static str, name: impl Into<String>) -> Part {
        Part { id, name: name.into(), rows: vec![] }
    }
    fn put(&mut self, k: &str, v: impl Into<String>) -> &mut Part {
        let v = v.into().trim().to_string();
        if !v.is_empty() {
            self.rows.push(Row { k: k.into(), v, own: false });
        }
        self
    }
    fn own(&mut self, k: &str, v: impl Into<String>) -> &mut Part {
        let n = self.rows.len();
        self.put(k, v);
        if let Some(r) = self.rows.get_mut(n) {
            r.own = true;
        }
        self
    }
}
/// Розділ, який прочитав PowerShell
pub fn part(v: &serde_json::Value) -> Option<Part> {
    let id = ["net", "safe", "devices", "broken"].into_iter().find(|i| v["id"] == *i)?;
    let t = |x: &serde_json::Value| x.as_str().unwrap_or_default().to_string();
    let rows = crate::state::list(&v["rows"]).iter().map(|r| Row { k: t(&r["k"]), v: crate::verbs::ukrainian(&t(&r["v"])), own: r["own"] == true }).filter(|r| !r.v.is_empty()).collect::<Vec<_>>();
    (!rows.is_empty()).then(|| Part { id, name: t(&v["name"]), rows })
}
fn dot(v: f64, n: usize) -> String {
    format!("{v:.n$}").replace('.', ",")
}
/// Заводські заглушки замість справжнього значення
fn real(s: &str) -> &str {
    let l = s.trim().to_lowercase();
    let empty = [
        "",
        "to be filled by o.e.m.",
        "default string",
        "system serial number",
        "system product name",
        "system manufacturer",
        "not specified",
        "none",
        "unknown",
        "o.e.m.",
        "n/a",
        "0000000000",
        "00000000",
        "not applicable",
        "undefined",
        "invalid",
    ];
    if empty.contains(&l.as_str()) || l.chars().all(|c| c == '0' || c == 'f' || c == ' ' || c == '-') { "" } else { s.trim() }
}

// ---------- SMBIOS: те, що виробник записав у BIOS ----------
struct Dmi<'a> {
    kind: u8,
    b: &'a [u8],
    text: Vec<String>,
}
impl Dmi<'_> {
    fn u8(&self, at: usize) -> usize {
        self.b.get(at).copied().unwrap_or(0) as usize
    }
    fn u16(&self, at: usize) -> usize {
        self.u8(at) | self.u8(at + 1) << 8
    }
    fn u32(&self, at: usize) -> usize {
        self.u16(at) | self.u16(at + 2) << 16
    }
    fn s(&self, at: usize) -> &str {
        let n = self.u8(at);
        if n == 0 { "" } else { self.text.get(n - 1).map_or("", |t| real(t)) }
    }
}
/// `raw`: таблиця без заголовка Windows. Довжини в ній бувають брехливі, тож кожен крок із перевіркою
fn dmi(raw: &[u8]) -> Vec<Dmi<'_>> {
    let mut v = vec![];
    let mut at = 0;
    while let (Some(kind), Some(len)) = (raw.get(at), raw.get(at + 1)) {
        let Some(b) = raw.get(at..at + *len as usize).filter(|b| b.len() >= 4) else { break };
        let mut end = at + *len as usize;
        let mut text = vec![];
        while let Some(n) = raw.get(end..).and_then(|r| r.iter().position(|c| *c == 0)) {
            if n == 0 {
                break;
            }
            text.push(String::from_utf8_lossy(&raw[end..end + n]).trim().to_string());
            end += n + 1;
        }
        // Без рядків стоять два нулі, після рядків один
        end += if text.is_empty() { 2 } else { 1 };
        v.push(Dmi { kind: *kind, b, text });
        if *kind == 127 || end <= at {
            break;
        }
        at = end;
    }
    v
}
fn firmware() -> Vec<u8> {
    let rsmb = FIRMWARE_TABLE_PROVIDER(u32::from_be_bytes(*b"RSMB"));
    unsafe {
        let n = GetSystemFirmwareTable(rsmb, 0, None) as usize;
        let mut b = vec![0u8; n];
        let got = GetSystemFirmwareTable(rsmb, 0, Some(&mut b)) as usize;
        b.truncate(got.min(n));
        // Спершу вісім байтів від Windows
        if b.len() > 8 { b.split_off(8) } else { vec![] }
    }
}
fn ram_kind(n: usize) -> &'static str {
    match n {
        0x18 => "DDR3",
        0x1A => "DDR4",
        0x1B => "LPDDR",
        0x1C => "LPDDR2",
        0x1D => "LPDDR3",
        0x1E => "LPDDR4",
        0x20 => "HBM",
        0x22 => "DDR5",
        0x23 => "LPDDR5",
        0x13 => "DDR2",
        0x12 => "DDR",
        _ => "",
    }
}
/// Код JEDEC замість назви трапляється часто
fn ram_maker(s: &str) -> String {
    let l = s.to_uppercase();
    for (code, name) in [
        ("80CE", "Samsung"),
        ("CE00", "Samsung"),
        ("80AD", "SK Hynix"),
        ("AD00", "SK Hynix"),
        ("802C", "Micron"),
        ("2C00", "Micron"),
        ("0198", "Kingston"),
        ("9801", "Kingston"),
        ("029E", "Corsair"),
        ("9E02", "Corsair"),
        ("04CD", "G.Skill"),
        ("CD04", "G.Skill"),
        ("059B", "Crucial"),
        ("9B05", "Crucial"),
        ("04CB", "ADATA"),
        ("CB04", "ADATA"),
        ("0B45", "Nanya"),
        ("830B", "Nanya"),
        ("0D9B", "Crucial"),
    ] {
        if l.starts_with(code) && l.chars().all(|c| c.is_ascii_hexdigit()) {
            return name.into();
        }
    }
    s.into()
}
pub fn board(raw: &[u8]) -> Vec<Part> {
    let t = dmi(raw);
    let mut out = vec![];
    let one = |k: u8| t.iter().find(|x| x.kind == k);
    if let Some(s) = one(1) {
        let mut p = Part::new("pc", format!("{} {}", s.s(4), if s.s(6).len() > 3 { s.s(6) } else { s.s(5) }).trim());
        p.put("Виробник", s.s(4)).put("Модель", s.s(5)).put("Версія", s.s(6)).put("Сімейство", s.s(26)).put("Артикул", s.s(25)).own("Серійний номер", s.s(7));
        if let Some(c) = one(3) {
            let kind = match c.u8(5) & 0x7F {
                3..=7 => "настільний",
                8..=10 | 14 => "ноутбук",
                13 => "моноблок",
                30 => "планшет",
                31 | 32 => "ноутбук-планшет",
                35 | 36 => "мініПК",
                17 | 23 => "сервер",
                _ => "",
            };
            p.put("Корпус", kind);
        }
        out.push(p);
    }
    if let Some(s) = one(2) {
        let mut p = Part::new("board", format!("{} {}", s.s(4), s.s(5)).trim());
        p.put("Виробник", s.s(4)).put("Модель", s.s(5)).put("Ревізія", s.s(6)).own("Серійний номер", s.s(7));
        out.push(p);
    }
    if let Some(s) = one(0) {
        let mut p = Part::new("bios", format!("{} {}", s.s(4), s.s(5)).trim());
        let d: Vec<&str> = s.s(8).split('/').collect();
        let date = if let [m, d, y] = d[..] { format!("{d}.{m}.{y}") } else { s.s(8).to_string() };
        p.put("Виробник", s.s(4)).put("Версія", s.s(5)).put("Дата", date);
        if s.b.len() > 0x15 && s.u8(0x14) != 0xFF {
            p.put("Випуск", format!("{}.{}", s.u8(0x14), s.u8(0x15)));
        }
        if s.b.len() > 0x17 && s.u8(0x16) != 0xFF {
            p.put("Прошивка контролера", format!("{}.{}", s.u8(0x16), s.u8(0x17)));
        }
        out.push(p);
    }
    // Масиви планок основної памʼяті: 3 це «системна памʼять»
    let arrays: Vec<&Dmi> = t.iter().filter(|x| x.kind == 16 && x.u8(5) == 3).collect();
    let sticks: Vec<&Dmi> = t.iter().filter(|x| x.kind == 17).collect();
    let used = sticks.iter().filter(|s| s.u16(12) != 0).count();
    if !sticks.is_empty() {
        let mut p = Part::new("ram", "");
        p.put("Гнізд", format!("{}, зайнято {used}", sticks.len()));
        let max: u64 = arrays.iter().map(|a| if a.u32(7) == 0x8000_0000 { a.b.get(15..23).map_or(0, |x| u64::from_le_bytes(x.try_into().unwrap())) } else { (a.u32(7) as u64) << 10 }).sum();
        if max > 0 {
            p.put("Найбільше плата підтримує", human(max));
        }
        p.put(
            "Корекція помилок (ECC)",
            match arrays.first().map_or(0, |a| a.u8(6)) {
                3 => "немає",
                5..=7 => "є",
                _ => "",
            },
        );
        out.push(p);
    }
    for s in sticks.iter().filter(|s| s.u16(12) != 0) {
        let mb = match s.u16(12) {
            0x7FFF => s.u32(28) as u64,
            n if n & 0x8000 != 0 => (n as u64 & 0x7FFF) >> 10,
            n => n as u64,
        };
        let maker = ram_maker(s.s(23));
        let kind = ram_kind(s.u8(18));
        let mut p = Part::new("stick", format!("{} {} {}", human(mb << 20), kind, maker).trim());
        let speed = |at: usize, ext: usize| if s.u16(at) == 0xFFFF { s.u32(ext) } else { s.u16(at) };
        p.put("Гніздо", [s.s(16), s.s(17)].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ")).put("Обсяг", human(mb << 20)).put("Тип", kind);
        p.put(
            "Форма",
            match s.u8(14) {
                9 => "DIMM",
                13 => "SO-DIMM",
                11 | 16 => "розпаяна на платі",
                _ => "",
            },
        );
        p.put("Виробник", maker).put("Код", s.s(26));
        for (k, n) in [("Паспортна швидкість", speed(21, 0x54)), ("Працює на швидкості", speed(32, 0x58))] {
            if n > 0 {
                p.put(k, format!("{n} МТ/с"));
            }
        }
        for (k, at) in [("Напруга", 38), ("Найменша напруга", 34), ("Найбільша напруга", 36)] {
            if s.b.len() > at + 1 && s.u16(at) > 0 {
                p.put(k, format!("{} В", dot(s.u16(at) as f64 / 1000.0, 2)));
            }
        }
        if s.u8(27) & 0xF > 0 {
            p.put("Рангів", (s.u8(27) & 0xF).to_string());
        }
        if s.u16(10) > 0 && s.u16(10) != 0xFFFF {
            p.put("Шина", format!("{} біт", s.u16(10)));
        }
        p.own("Серійний номер", s.s(24));
        out.push(p);
    }
    out
}

// ---------- Дисплей: паспорт EDID ----------
fn maker(id: &str) -> &str {
    match id {
        "AUO" => "AU Optronics",
        "BOE" => "BOE",
        "CMN" => "Innolux (Chi Mei)",
        "CMO" => "Chi Mei",
        "CSO" => "CSOT",
        "CSW" => "CSOT",
        "IVO" => "InfoVision",
        "LGD" => "LG Display",
        "SDC" => "Samsung Display",
        "SHP" => "Sharp",
        "TMA" | "TMX" => "Tianma",
        "HKC" => "HKC",
        "PNP" | "MSI" => "MSI",
        "ACI" | "AUS" => "ASUS",
        "ACR" => "Acer",
        "AOC" => "AOC",
        "BNQ" => "BenQ",
        "DEL" => "Dell",
        "ENC" => "EIZO",
        "GBT" => "Gigabyte",
        "GSM" => "LG",
        "HPN" | "HWP" => "HP",
        "HSD" => "HannStar",
        "IVM" => "iiyama",
        "LEN" => "Lenovo",
        "NEC" => "NEC",
        "PHL" => "Philips",
        "SAM" => "Samsung",
        "SNY" => "Sony",
        "VSC" => "ViewSonic",
        "XMI" => "Xiaomi",
        x => x,
    }
}
pub fn edid(b: &[u8]) -> Option<Part> {
    if b.len() < 128 || b[..8] != [0, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0] {
        return None;
    }
    let m = (b[8] as u16) << 8 | b[9] as u16;
    let id: String = [m >> 10, m >> 5, m].into_iter().map(|x| (64 + (x & 31) as u8) as char).collect();
    let words = |tag: u8| -> Vec<String> {
        (54..126)
            .step_by(18)
            .map(|i| &b[i..i + 18])
            .filter(|d| d[0] == 0 && d[1] == 0 && d[3] == tag)
            .map(|d| d[5..].iter().take_while(|c| **c != 10 && **c != 0).filter(|c| (32..127).contains(*c)).map(|c| *c as char).collect::<String>().trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    };
    let name = words(0xFC).join(" ");
    // У матриць ноутбуків модель лежить серед довільних рядків: «NE156QHM-NY1»
    let panel = words(0xFE).into_iter().find(|s| s.len() >= 6 && s.bytes().any(|c| c.is_ascii_digit()) && s.bytes().any(|c| c.is_ascii_alphabetic())).unwrap_or_default();
    let title = [&name, &panel]
        .into_iter()
        .find(|s| !s.is_empty())
        .map_or_else(|| format!("{} {:02X}{:02X}", maker(&id), b[11], b[10]), |n| if n.to_lowercase().starts_with(&maker(&id).to_lowercase()) { n.clone() } else { format!("{} {n}", maker(&id)) });
    let mut p = Part::new("screen", title);
    p.put("Виробник", maker(&id)).put("Модель", name).put("Матриця", panel).put("Код пристрою", format!("{id}{:02X}{:02X}", b[11], b[10]));
    let year = 1990 + b[17] as u32;
    p.put(
        "Випущено",
        match b[16] {
            0xFF => format!("модель {year} року"),
            1..=54 => format!("{year}, тиждень {}", b[16]),
            _ => year.to_string(),
        },
    );
    // Перший опис таймінгів найточніший: розмір у міліметрах і рідна роздільність
    let d = &b[54..72];
    let clock = (d[0] as f64 + d[1] as f64 * 256.0) * 10_000.0;
    let (mut mm, mut px) = ((b[21] as f64 * 10.0, b[22] as f64 * 10.0), (0u32, 0u32));
    if clock > 0.0 {
        let n = |lo: usize, hi: usize, s: u32| d[lo] as u32 | (d[hi] as u32 >> s & 15) << 8;
        px = (n(2, 4, 4), n(5, 7, 4));
        let size = (n(12, 14, 4) as f64, n(13, 14, 0) as f64);
        if size.0 > 50.0 && size.1 > 30.0 {
            mm = size;
        }
    }
    if mm.0 > 0.0 && mm.1 > 0.0 {
        let inch = mm.0.hypot(mm.1) / 25.4;
        p.put("Розмір", format!("{}″, {:.0}×{:.0} мм", dot(inch, 1), mm.0, mm.1));
        if px.0 > 0 {
            p.put("Щільність", format!("{:.0} точок на дюйм", (px.0 as f64).hypot(px.1 as f64) / inch));
        }
    }
    if px.0 > 0 {
        let blank = (d[3] as f64 + (d[4] & 15) as f64 * 256.0, d[6] as f64 + (d[7] & 15) as f64 * 256.0);
        let hz = clock / ((px.0 as f64 + blank.0) * (px.1 as f64 + blank.1));
        p.put("Рідний режим", format!("{}×{}, {:.0} Гц", px.0, px.1, hz));
    }
    if let Some(r) = (54..126).step_by(18).map(|i| &b[i..i + 18]).find(|d| d[..2] == [0, 0] && d[3] == 0xFD) {
        let up = |bit: u8| if r[4] & bit != 0 { 255u32 } else { 0 };
        p.put("Частота кадрів", format!("{}-{} Гц", r[5] as u32 + if r[4] & 3 == 3 { 255 } else { 0 }, r[6] as u32 + up(2)));
    }
    if b[20] & 0x80 != 0 && b[19] >= 4 {
        let bits = (b[20] >> 4) & 7;
        if (1..=6).contains(&bits) {
            p.put("Глибина кольору", format!("{} біт на канал", 4 + bits as u32 * 2));
        }
        p.put("Підʼєднання", ["", "DVI", "HDMI", "HDMI", "MDDI", "DisplayPort"].get((b[20] & 15) as usize).copied().unwrap_or(""));
    } else if b[20] & 0x80 == 0 {
        p.put("Підʼєднання", "VGA");
    }
    let c = |hi: usize, lo: usize, s: u8| (((b[hi] as u32) << 2 | (b[lo] >> s & 3) as u32) as f64) / 1024.0;
    let (r, g, u) = ((c(27, 25, 6), c(28, 25, 4)), (c(29, 25, 2), c(30, 25, 0)), (c(31, 26, 6), c(32, 26, 4)));
    let area = ((g.0 - r.0) * (u.1 - r.1) - (u.0 - r.0) * (g.1 - r.1)).abs() / 2.0;
    if area > 0.02 {
        // 0,11205 це площа трикутника sRGB. Площа ще не означає, що трикутники збігаються
        p.put("Охоплення кольору", format!("площа {:.0}% від sRGB", area / 0.11205 * 100.0));
    }
    if b[23] != 0xFF {
        p.put("Гамма", dot((b[23] as f64 + 100.0) / 100.0, 1));
    }
    let hdr = b[128..].as_chunks::<128>().0.iter().take(b[126] as usize).any(|x| {
        // Блок CTA-861, у ньому шукаємо «статичні метадані HDR»
        let end = (x[2] as usize).clamp(4, 127);
        let mut i = 4;
        while x[0] == 2 && i < end {
            let len = (x[i] & 31) as usize;
            if x[i] >> 5 == 7 && len >= 2 && i + 2 < end && x[i + 1] == 6 && x[i + 2] & 0b1100 != 0 {
                return true;
            }
            i += len + 1;
        }
        false
    });
    p.put("HDR", if hdr { "підтримує HDR10 або HLG" } else { "про HDR не повідомляє" });
    p.own("Серійний номер", words(0xFF).join(" "));
    Some(p)
}
/// Паспорти екранів, що працюють зараз. У реєстрі є й ті, які колись підʼєднували: їх не беремо
pub fn screens(reg: &Reg) -> Vec<Part> {
    crate::live::monitors()
        .into_iter()
        .filter_map(|(at, mode, card)| {
            let Some(Data::Bin(b)) = reg.get(&format!(r"HKLM\SYSTEM\CurrentControlSet\Enum\DISPLAY\{at}\Device Parameters"), "EDID") else { return None };
            let mut p = edid(&b)?;
            p.put("Працює зараз", mode).put("Відеокарта", card);
            Some(p)
        })
        .collect()
}

// ---------- Акумулятор ----------
struct Handle(HANDLE);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Battery {
    pub name: String,
    pub maker: String,
    #[serde(skip)]
    pub serial: String,
    pub chemistry: String,
    pub made: String,
    /// мВт·год
    pub design: u32,
    pub full: u32,
    pub now: u32,
    pub cycles: u32,
    pub volts: f64,
    /// Вати: менше нуля розряджається
    pub watts: Option<f64>,
    pub temp: Option<f64>,
    /// Хвилин до кінця
    pub left: Option<u32>,
    pub plugged: bool,
    pub charging: bool,
}
impl Battery {
    /// Скільки лишилося від заводської ємності
    pub fn health(&self) -> Option<u32> {
        (self.design > 0 && self.full > 0).then(|| (self.full as f64 / self.design as f64 * 100.0).round().min(100.0) as u32)
    }
    pub fn charge(&self) -> Option<u32> {
        (self.full > 0 && self.now != u32::MAX).then(|| (self.now as f64 / self.full as f64 * 100.0).round().min(100.0) as u32)
    }
    fn part(&self) -> Part {
        let mut p = Part::new("battery", format!("{} {}", self.maker, self.name).trim());
        let wh = |n: u32| if n > 0 && n != u32::MAX { format!("{} Вт·год", dot(n as f64 / 1000.0, 1)) } else { String::new() };
        p.put("Модель", &*self.name).put("Виробник", &*self.maker).put("Хімія", &*self.chemistry).put("Виготовлено", &*self.made);
        p.put("Заводська ємність", wh(self.design)).put("Нинішня повна ємність", wh(self.full));
        if let Some(h) = self.health() {
            p.put("Стан", format!("{h}% від заводської ємності, знос {}%", 100 - h));
        }
        if self.cycles > 0 {
            p.put("Циклів заряджання", self.cycles.to_string());
        }
        if self.volts > 0.0 {
            p.put("Напруга", format!("{} В", dot(self.volts, 2)));
        }
        if let Some(t) = self.temp {
            p.put("Температура", format!("{} °C", dot(t, 1)));
        }
        p.own("Серійний номер", &*self.serial);
        p
    }
}
fn chemistry(c: &[u8]) -> String {
    let t: String = c.iter().take_while(|x| **x != 0).map(|x| *x as char).collect::<String>().trim().to_string();
    match t.to_uppercase().as_str() {
        "LION" | "LI-I" | "LIIO" => "літій-іонний".into(),
        "LIP" | "LIPO" | "LI-P" | "LIPOL" => "літій-полімерний".into(),
        "NIMH" => "нікель-металгідридний".into(),
        "PBAC" => "свинцевий".into(),
        _ => t,
    }
}
pub fn batteries() -> Vec<Battery> {
    use windows::Win32::Devices::DeviceAndDriverInstallation::*;
    let mut out = vec![];
    unsafe {
        let Ok(set) = SetupDiGetClassDevsW(Some(&GUID_DEVICE_BATTERY), PCWSTR::null(), None, DIGCF_PRESENT | DIGCF_DEVICEINTERFACE) else { return out };
        for i in 0..8 {
            let mut d = SP_DEVICE_INTERFACE_DATA { cbSize: size_of::<SP_DEVICE_INTERFACE_DATA>() as u32, ..Default::default() };
            if SetupDiEnumDeviceInterfaces(set, None, &GUID_DEVICE_BATTERY, i, &mut d).is_err() {
                break;
            }
            // Структура зі змінним хвостом: розмір заголовка 8 на 64 бітах
            let mut b = vec![0u64; 130];
            let p = b.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
            (*p).cbSize = size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(set, &d, Some(p), 1040, None, None).is_err() {
                continue;
            }
            let path = PCWSTR(&raw const (*p).DevicePath as *const u16);
            if let Ok(h) = CreateFileW(path, GENERIC_READ.0 | GENERIC_WRITE.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None)
                && let Some(b) = battery(&Handle(h))
            {
                out.push(b);
            }
        }
        let _ = SetupDiDestroyDeviceInfoList(set);
    }
    out
}
fn battery(h: &Handle) -> Option<Battery> {
    fn ask<I, O: Default>(h: &Handle, code: u32, i: &I) -> Option<O> {
        let mut o = O::default();
        let mut n = 0;
        unsafe { DeviceIoControl(h.0, code, Some(i as *const I as _), size_of::<I>() as u32, Some(&mut o as *mut O as _), size_of::<O>() as u32, Some(&mut n), None).ok()? };
        (n > 0).then_some(o)
    }
    let tag: u32 = ask(h, IOCTL_BATTERY_QUERY_TAG, &0u32).filter(|t| *t != 0)?;
    let q = |level| BATTERY_QUERY_INFORMATION { BatteryTag: tag, InformationLevel: level, AtRate: 0 };
    let words = |level| {
        let mut b = [0u16; 128];
        let mut n = 0;
        let i = q(level);
        unsafe { DeviceIoControl(h.0, IOCTL_BATTERY_QUERY_INFORMATION, Some(&i as *const _ as _), size_of_val(&i) as u32, Some(b.as_mut_ptr() as _), 256, Some(&mut n), None) }
            .map(|_| String::from_utf16_lossy(&b[..(n as usize / 2).min(128)]).trim_matches(['\0', ' ']).to_string())
            .unwrap_or_default()
    };
    let i: BATTERY_INFORMATION = ask(h, IOCTL_BATTERY_QUERY_INFORMATION, &q(BatteryInformation))?;
    let s: BATTERY_STATUS = ask(h, IOCTL_BATTERY_QUERY_STATUS, &BATTERY_WAIT_STATUS { BatteryTag: tag, ..Default::default() }).unwrap_or_default();
    // Ємність у відсотках, а не в мВт·год: такі числа людині лише зашкодять
    let relative = i.Capabilities & 0x4000_0000 != 0;
    let mw = |n: u32| if relative || n == u32::MAX { 0 } else { n };
    let made: Option<BATTERY_MANUFACTURE_DATE> = ask(h, IOCTL_BATTERY_QUERY_INFORMATION, &q(BatteryManufactureDate));
    let temp: Option<u32> = ask(h, IOCTL_BATTERY_QUERY_INFORMATION, &q(BatteryTemperature));
    let left: Option<u32> = ask(h, IOCTL_BATTERY_QUERY_INFORMATION, &q(BatteryEstimatedTime));
    Some(Battery {
        name: real(&words(BatteryDeviceName)).into(),
        maker: real(&words(BatteryManufactureName)).into(),
        serial: real(&words(BatterySerialNumber)).into(),
        chemistry: chemistry(&i.Chemistry),
        made: made.filter(|d| d.Year > 2000 && (1..=12).contains(&d.Month)).map(|d| format!("{:02}.{:02}.{}", d.Day, d.Month, d.Year)).unwrap_or_default(),
        design: mw(i.DesignedCapacity),
        full: mw(i.FullChargedCapacity),
        now: s.Capacity,
        cycles: i.CycleCount,
        volts: if s.Voltage == u32::MAX { 0.0 } else { s.Voltage as f64 / 1000.0 },
        // i32::MIN означає «не знаю»
        watts: (!relative && s.Rate != i32::MIN && s.Rate != 0).then_some(s.Rate as f64 / 1000.0),
        temp: temp.map(|t| t as f64 / 10.0 - 273.15).filter(|t| (-20.0..100.0).contains(t)),
        left: left.filter(|l| *l != u32::MAX && *l > 0 && s.PowerState & 2 != 0).map(|l| l / 60),
        plugged: s.PowerState & 1 != 0,
        charging: s.PowerState & 4 != 0,
    })
}

// ---------- Процесор ----------
#[derive(Default, Debug, PartialEq)]
struct Cores {
    /// Ядра за класом: найшвидші останні
    by: std::collections::BTreeMap<u8, u32>,
    threads: u32,
    /// Рівень, вид, розмір, скільки таких
    cache: std::collections::BTreeMap<(u8, u32, u32), u32>,
}
fn cores() -> Cores {
    let mut c = Cores::default();
    let mut n = 0;
    unsafe {
        let _ = GetLogicalProcessorInformationEx(RelationAll, None, &mut n);
        let mut b = vec![0u64; n as usize / 8 + 1];
        if GetLogicalProcessorInformationEx(RelationAll, Some(b.as_mut_ptr() as _), &mut n).is_err() {
            return c;
        }
        let base = b.as_ptr() as *const u8;
        let mut at = 0;
        while at + 8 <= n as usize {
            let x = &*(base.add(at) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX);
            if x.Size == 0 {
                break;
            }
            match x.Relationship {
                r if r == RelationProcessorCore => {
                    let p = &x.Anonymous.Processor;
                    *c.by.entry(p.EfficiencyClass).or_default() += 1;
                    c.threads += p.GroupMask[0].Mask.count_ones();
                }
                r if r == RelationCache => {
                    let k = &x.Anonymous.Cache;
                    *c.cache.entry((k.Level, k.Type.0 as u32, k.CacheSize)).or_default() += 1;
                }
                _ => {}
            }
            at += x.Size as usize;
        }
    }
    c
}
pub fn cpu(reg: &Reg) -> Part {
    use std::arch::x86_64::__cpuid_count;
    const KEY: &str = r"HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    let top = __cpuid_count(0, 0).eax;
    let l = __cpuid_count(1, 0);
    let (seven, one) = if top >= 7 { (__cpuid_count(7, 0), __cpuid_count(7, 1)) } else { (__cpuid_count(0x8000_0000, 0), __cpuid_count(0x8000_0000, 0)) };
    let ext = if __cpuid_count(0x8000_0000, 0).eax >= 0x8000_0001 { __cpuid_count(0x8000_0001, 0).ecx } else { 0 };
    let (mut family, mut model) = (l.eax >> 8 & 15, l.eax >> 4 & 15);
    if family == 6 || family == 15 {
        model += (l.eax >> 16 & 15) << 4;
    }
    if family == 15 {
        family += l.eax >> 20 & 255;
    }
    let name = reg.text(KEY, "ProcessorNameString").unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
    let mut p = Part::new("cpu", name);
    let c = cores();
    let all: u32 = c.by.values().sum();
    let list: Vec<u32> = c.by.values().rev().copied().collect();
    p.put("Ядра", if let [fast, slow] = list[..] { format!("{all}: {fast} швидких (P) і {slow} ощадних (E)") } else { all.to_string() }).put("Потоки", c.threads.to_string());
    if let Some(m) = reg.dword(KEY, "~MHz") {
        p.put("Базова частота", format!("{} ГГц", dot(m as f64 / 1000.0, 2)));
    }
    for level in 1..=3u8 {
        let v: Vec<String> = c
            .cache
            .iter()
            .filter(|(k, _)| k.0 == level)
            .map(|((_, kind, size), n)| {
                format!(
                    "{}{}{}",
                    if *n > 1 { format!("{n}×") } else { String::new() },
                    human(*size as u64),
                    if *kind == 1 {
                        " команди"
                    } else if *kind == 2 {
                        " дані"
                    } else {
                        ""
                    }
                )
            })
            .collect();
        p.put(&format!("Кеш L{level}"), v.join(", "));
    }
    p.put("Сімейство, модель, крок", format!("{family}, {model}, {}", l.eax & 15));
    if let Some(Data::Bin(b)) = reg.get(KEY, "Update Revision")
        && b.len() == 8
    {
        // В Intel версія у старшій половині, в AMD у молодшій
        let (lo, hi) = (u32::from_le_bytes(b[..4].try_into().unwrap()), u32::from_le_bytes(b[4..].try_into().unwrap()));
        p.put("Мікрокод", format!("0x{:X}", if hi != 0 { hi } else { lo }));
    }
    let has: Vec<&str> = [
        (l.ecx >> 19 & 1, "SSE4.1"),
        (l.ecx >> 20 & 1, "SSE4.2"),
        (l.ecx >> 28 & 1, "AVX"),
        (seven.ebx >> 5 & 1, "AVX2"),
        (seven.ebx >> 16 & 1, "AVX-512"),
        (one.eax >> 4 & 1, "AVX-VNNI"),
        (l.ecx >> 12 & 1, "FMA3"),
        (l.ecx >> 25 & 1, "AES"),
        (seven.ebx >> 29 & 1, "SHA"),
        (seven.edx >> 24 & 1, "AMX"),
        (ext >> 5 & 1, "LZCNT"),
    ]
    .into_iter()
    .filter(|x| x.0 == 1)
    .map(|x| x.1)
    .collect();
    p.put("Набори команд", has.join(", "));
    p
}

// ---------- Відеокарти ----------
fn gpus() -> Vec<Part> {
    use windows::Win32::Graphics::Dxgi::*;
    use windows::core::Interface;
    let mut v = vec![];
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return v };
        let mut seen = vec![];
        for i in 0..8 {
            let Ok(a) = f.EnumAdapters1(i) else { break };
            let Ok(d) = a.GetDesc1() else { continue };
            // 2 це програмний адаптер Windows
            if d.Flags & 2 != 0 || seen.contains(&(d.VendorId, d.DeviceId, d.AdapterLuid.LowPart)) {
                continue;
            }
            seen.push((d.VendorId, d.DeviceId, d.AdapterLuid.LowPart));
            let name = String::from_utf16_lossy(&d.Description[..d.Description.iter().position(|c| *c == 0).unwrap_or(128)]);
            let mut p = Part::new("gpu", name.trim());
            p.put(
                "Виробник",
                match d.VendorId {
                    0x10DE => "NVIDIA",
                    0x1002 | 0x1022 => "AMD",
                    0x8086 => "Intel",
                    0x5143 => "Qualcomm",
                    _ => "",
                },
            );
            p.put("Власна памʼять", human(d.DedicatedVideoMemory as u64)).put("Може взяти зі спільної", human(d.SharedSystemMemory as u64));
            if let Ok(n) = a.CheckInterfaceSupport(&IDXGIDevice::IID) {
                p.put("Драйвер", format!("{}.{}.{}.{}", n >> 48 & 0xFFFF, n >> 32 & 0xFFFF, n >> 16 & 0xFFFF, n & 0xFFFF));
            }
            p.put("Код пристрою", format!("{:04X}:{:04X}, ревізія {:02X}", d.VendorId, d.DeviceId, d.Revision));
            v.push(p);
        }
    }
    v
}
/// NVML: бібліотека, що йде з драйвером NVIDIA. Беремо лише з System32
pub struct Nvml {
    lib: windows::Win32::Foundation::HMODULE,
}
unsafe impl Send for Nvml {}
unsafe impl Sync for Nvml {}
type Card = *mut std::ffi::c_void;
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Card1 {
    pub name: String,
    pub temp: Option<u32>,
    pub watts: Option<f64>,
    pub limit: Option<f64>,
    pub load: Option<u32>,
    pub mhz: Option<u32>,
    pub mem_mhz: Option<u32>,
    pub fan: Option<u32>,
    pub used: Option<u64>,
    pub all: Option<u64>,
    pub link: String,
    pub vbios: String,
}
impl Nvml {
    pub fn load() -> Option<Nvml> {
        use windows::Win32::System::LibraryLoader::*;
        let lib = unsafe { LoadLibraryExW(windows::core::w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.ok()?;
        let n = Nvml { lib };
        let init: unsafe extern "C" fn() -> i32 = n.get(windows::core::s!("nvmlInit_v2"))?;
        (unsafe { init() } == 0).then_some(n)
    }
    /// `T` має точно відповідати опису функції в NVML
    fn get<T: Copy>(&self, name: windows::core::PCSTR) -> Option<T> {
        let f = unsafe { windows::Win32::System::LibraryLoader::GetProcAddress(self.lib, name) }?;
        Some(unsafe { std::mem::transmute_copy(&f) })
    }
    fn num(&self, c: Card, name: windows::core::PCSTR) -> Option<u32> {
        let f: unsafe extern "C" fn(Card, *mut u32) -> i32 = self.get(name)?;
        let mut v = 0;
        (unsafe { f(c, &mut v) } == 0).then_some(v)
    }
    fn num2(&self, c: Card, name: windows::core::PCSTR, what: u32) -> Option<u32> {
        let f: unsafe extern "C" fn(Card, u32, *mut u32) -> i32 = self.get(name)?;
        let mut v = 0;
        (unsafe { f(c, what, &mut v) } == 0).then_some(v)
    }
    fn words(&self, c: Card, name: windows::core::PCSTR) -> String {
        let Some(f) = self.get::<unsafe extern "C" fn(Card, *mut u8, u32) -> i32>(name) else { return String::new() };
        let mut b = [0u8; 96];
        if unsafe { f(c, b.as_mut_ptr(), 96) } != 0 {
            return String::new();
        }
        b.iter().take_while(|c| **c != 0).map(|c| *c as char).collect()
    }
    pub fn cards(&self) -> Vec<Card1> {
        use windows::core::s;
        let Some(count) = self.get::<unsafe extern "C" fn(*mut u32) -> i32>(s!("nvmlDeviceGetCount_v2")) else { return vec![] };
        let Some(open) = self.get::<unsafe extern "C" fn(u32, *mut Card) -> i32>(s!("nvmlDeviceGetHandleByIndex_v2")) else { return vec![] };
        let mut n = 0;
        if unsafe { count(&mut n) } != 0 {
            return vec![];
        }
        let mut v = vec![];
        for i in 0..n.min(8) {
            let mut c: Card = std::ptr::null_mut();
            if unsafe { open(i, &mut c) } != 0 {
                continue;
            }
            let pair = |name| {
                let f: unsafe extern "C" fn(Card, *mut [u32; 2]) -> i32 = self.get(name)?;
                let mut v = [0; 2];
                (unsafe { f(c, &mut v) } == 0).then_some(v)
            };
            let mem = || {
                let f: unsafe extern "C" fn(Card, *mut [u64; 3]) -> i32 = self.get(s!("nvmlDeviceGetMemoryInfo"))?;
                let mut v = [0; 3];
                (unsafe { f(c, &mut v) } == 0).then_some(v)
            };
            let m = mem();
            let link = |g, w| self.num(c, g).zip(self.num(c, w)).map(|(g, w)| format!("PCIe {g}.0 ×{w}")).unwrap_or_default();
            let (now, max) =
                (link(s!("nvmlDeviceGetCurrPcieLinkGeneration"), s!("nvmlDeviceGetCurrPcieLinkWidth")), link(s!("nvmlDeviceGetMaxPcieLinkGeneration"), s!("nvmlDeviceGetMaxPcieLinkWidth")));
            v.push(Card1 {
                name: self.words(c, s!("nvmlDeviceGetName")),
                temp: self.num2(c, s!("nvmlDeviceGetTemperature"), 0),
                watts: self.num(c, s!("nvmlDeviceGetPowerUsage")).map(|m| m as f64 / 1000.0),
                limit: self.num(c, s!("nvmlDeviceGetEnforcedPowerLimit")).map(|m| m as f64 / 1000.0),
                load: pair(s!("nvmlDeviceGetUtilizationRates")).map(|u| u[0]),
                mhz: self.num2(c, s!("nvmlDeviceGetClockInfo"), 0),
                mem_mhz: self.num2(c, s!("nvmlDeviceGetClockInfo"), 2),
                fan: self.num(c, s!("nvmlDeviceGetFanSpeed")),
                used: m.map(|m| m[2]),
                all: m.map(|m| m[0]),
                link: if now == max || max.is_empty() { now } else { format!("{now} у спокої, до {max} під навантаженням") },
                vbios: self.words(c, s!("nvmlDeviceGetVbiosVersion")),
            });
        }
        v
    }
}
impl Drop for Nvml {
    fn drop(&mut self) {
        if let Some(f) = self.get::<unsafe extern "C" fn() -> i32>(windows::core::s!("nvmlShutdown")) {
            unsafe { f() };
        }
        unsafe {
            let _ = windows::Win32::Foundation::FreeLibrary(self.lib);
        }
    }
}
/// Те, що міняється: для плиток угорі сторінки
#[derive(Serialize, Clone, Debug, Default)]
pub struct Live {
    pub batteries: Vec<LiveBattery>,
    pub cards: Vec<Card1>,
}
#[derive(Serialize, Clone, Debug, Default)]
pub struct LiveBattery {
    #[serde(flatten)]
    pub b: Battery,
    pub health: Option<u32>,
    pub charge: Option<u32>,
}
pub fn live(nv: Option<&Nvml>) -> Live {
    Live { batteries: batteries().into_iter().map(|b| LiveBattery { health: b.health(), charge: b.charge(), b }).collect(), cards: nv.map(Nvml::cards).unwrap_or_default() }
}
fn disk(d: &drive::Id, s: Option<&drive::Smart>) -> Part {
    let mut p = Part::new("disk", d.model.clone());
    p.put("Обсяг", human(d.size)).put("Підʼєднання", d.bus).put("Тип", d.ssd.map_or("", |s| if s { "SSD" } else { "HDD" })).put("Прошивка", &*d.firmware);
    p.put("Сектор", if d.physical == d.sector { format!("{} Б", d.sector) } else { format!("{} Б, фізичний {} Б", d.sector, d.physical) });
    if d.ssd == Some(true) {
        p.put("TRIM", if d.trim { "підтримує" } else { "не підтримує" });
    }
    if let Some(s) = s {
        for (k, v) in [("Записано", s.written), ("Прочитано", s.read)] {
            if let Some(v) = v.filter(|v| *v > 0) {
                p.put(k, human(v));
            }
        }
        for (k, v) in [("Годин роботи", s.hours), ("Увімкнень", s.starts), ("Раптових вимкнень", s.cuts)] {
            if let Some(v) = v {
                p.put(k, v.to_string());
            }
        }
    }
    p.own("Серійний номер", &*d.serial);
    p
}
/// Усе, що читається без PowerShell: секунда, а не десять
pub fn native(reg: &Reg, nv: Option<&Nvml>) -> Vec<Part> {
    let mut v = board(&firmware());
    let at = v.iter().position(|p| p.id == "ram").unwrap_or(v.len());
    v.insert(at, cpu(reg));
    let mut g = gpus();
    for c in nv.map(Nvml::cards).unwrap_or_default() {
        if let Some(p) = g.iter_mut().find(|p| p.name.contains(&c.name) || c.name.contains(&p.name)) {
            p.put("Шина", c.link).put("VBIOS", c.vbios);
            if let Some(l) = c.limit {
                p.put("Межа споживання", format!("{l:.0} Вт"));
            }
        }
    }
    v.extend(g);
    v.extend(screens(reg));
    v.extend(drive::all().iter().map(|d| disk(d, drive::smart(d).as_ref())));
    v.extend(batteries().iter().map(Battery::part));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn table(kind: u8, body: &[u8], text: &[&str]) -> Vec<u8> {
        let mut v = vec![kind, body.len() as u8 + 4, 1, 0];
        v.extend(body);
        for t in text {
            v.extend(t.as_bytes());
            v.push(0);
        }
        if text.is_empty() {
            v.push(0);
        }
        v.push(0);
        v
    }
    fn get<'a>(p: &'a Part, k: &str) -> &'a str {
        p.rows.iter().find(|r| r.k == k).map_or("", |r| &r.v)
    }
    #[test]
    fn smbios() {
        let mut stick = vec![0u8; 0x5C - 4];
        let mut set = |at: usize, v: &[u8]| stick[at - 4..at - 4 + v.len()].copy_from_slice(v);
        set(8, &64u16.to_le_bytes());
        set(10, &64u16.to_le_bytes());
        set(12, &16384u16.to_le_bytes());
        set(14, &[13]);
        set(16, &[1]);
        set(18, &[0x22]);
        set(21, &4800u16.to_le_bytes());
        set(23, &[2, 3, 0, 4]);
        set(27, &[1]);
        set(32, &4800u16.to_le_bytes());
        set(38, &1100u16.to_le_bytes());
        let mut raw = table(1, &[1, 2, 3, 4], &["LENOVO", "82XV", "LOQ 15IRH8", "Default string"]);
        raw.extend(table(16, &[3, 3, 3, 0, 0, 0, 4, 0, 0, 2, 0], &[]));
        raw.extend(table(17, &stick, &["DIMM 0", "80CE000080CE", "A1B2C3D4", "M425R2GA3BB0-CQKOD"]));
        raw.extend(table(17, &[0; 24], &[]));
        raw.extend(table(127, &[], &[]));
        let v = board(&raw);
        assert_eq!(v[0].name, "LENOVO LOQ 15IRH8");
        assert!(get(&v[0], "Серійний номер").is_empty(), "заглушку виробника не показуємо");
        assert_eq!((get(&v[1], "Гнізд"), get(&v[1], "Найбільше плата підтримує")), ("2, зайнято 1", "64,0 ГБ"));
        let s = &v[2];
        assert_eq!((get(s, "Виробник"), get(s, "Код"), get(s, "Тип")), ("Samsung", "M425R2GA3BB0-CQKOD", "DDR5"));
        assert_eq!((get(s, "Працює на швидкості"), get(s, "Напруга"), get(s, "Форма")), ("4800 МТ/с", "1,10 В", "SO-DIMM"));
        assert!(s.rows.iter().any(|r| r.own && r.v == "A1B2C3D4"));
        // Обірвані й зіпсовані таблиці не валять програму
        for n in 0..raw.len() {
            board(&raw[..n]);
        }
        board(&[0xFF; 300]);
        board(&[0; 300]);
    }
    fn panel() -> Vec<u8> {
        let mut b = vec![0u8; 256];
        b[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
        let m = (2u16) << 10 | 15 << 5 | 5; // BOE
        b[8..12].copy_from_slice(&[(m >> 8) as u8, m as u8, 0x7C, 0x0B]);
        (b[16], b[17], b[18], b[19]) = (32, 33, 1, 4);
        b[20] = 0x80 | 2 << 4 | 5;
        (b[21], b[22], b[23]) = (34, 19, 120);
        // sRGB
        let xy = [0.64, 0.33, 0.30, 0.60, 0.15, 0.06].map(|v: f64| (v * 1024.0).round() as u32);
        for (i, v) in xy.iter().enumerate() {
            b[27 + i] = (v >> 2) as u8;
        }
        b[25] = ((xy[0] & 3) << 6 | (xy[1] & 3) << 4 | (xy[2] & 3) << 2 | (xy[3] & 3)) as u8;
        b[26] = ((xy[4] & 3) << 6 | (xy[5] & 3) << 4) as u8;
        // 1920×1080, 344×194 мм, 144 Гц
        let (hb, vb) = (160u32, 60u32);
        let clock = ((1920 + hb) * (1080 + vb) * 144 / 10_000) as u16;
        let d = &mut b[54..72];
        d[..2].copy_from_slice(&clock.to_le_bytes());
        d[2..8].copy_from_slice(&[(1920 & 255) as u8, hb as u8, (1920 >> 8 << 4) as u8, (1080 & 255) as u8, vb as u8, (1080 >> 8 << 4) as u8]);
        (d[12], d[13], d[14]) = ((344 & 255) as u8, 194, 1 << 4);
        b[72..90].copy_from_slice(b"\0\0\0\xFE\0BOE CQ\n      ");
        b[90..108].copy_from_slice(b"\0\0\0\xFE\0NV156FHM-N4K\n");
        b[108..126].copy_from_slice(b"\0\0\0\xFD\x000\x90\x1e\xAA\x20\0\n      ");
        b[126] = 1;
        b[128..135].copy_from_slice(&[2, 3, 7, 0, 0xE2, 6, 0]);
        b[134] = 4;
        b
    }
    #[test]
    fn screen_passport() {
        let p = edid(&panel()).unwrap();
        assert_eq!((p.name.as_str(), get(&p, "Матриця")), ("BOE NV156FHM-N4K", "NV156FHM-N4K"));
        assert_eq!((get(&p, "Розмір"), get(&p, "Рідний режим")), ("15,5″, 344×194 мм", "1920×1080, 144 Гц"));
        assert_eq!((get(&p, "Глибина кольору"), get(&p, "Підʼєднання"), get(&p, "Частота кадрів")), ("8 біт на канал", "DisplayPort", "48-144 Гц"));
        assert_eq!((get(&p, "Охоплення кольору"), get(&p, "Випущено")), ("площа 100% від sRGB", "2023, тиждень 32"));
        assert_eq!(get(&p, "Код пристрою"), "BOE0B7C");
        assert!(edid(&[0; 128]).is_none() && edid(&panel()[..100]).is_none());
        // Зіпсований паспорт: будь-який байт може бути будь-яким
        for i in 8..256 {
            let mut b = panel();
            b[i] = 0xFF;
            edid(&b);
            b[i] = 0;
            edid(&b);
        }
    }
    #[test]
    fn hdr_flag() {
        let mut b = panel();
        b[128..136].copy_from_slice(&[2, 3, 9, 0, 0xE3, 6, 0b100, 0]);
        assert!(get(&edid(&b).unwrap(), "HDR").contains("HDR10"));
        b[134] = 1;
        assert!(get(&edid(&b).unwrap(), "HDR").contains("не повідомляє"));
    }
    #[test]
    fn battery_words() {
        let b = Battery { design: 60_000, full: 48_000, now: 24_000, volts: 15.44, cycles: 210, ..Default::default() };
        assert_eq!((b.health(), b.charge()), (Some(80), Some(50)));
        let p = b.part();
        assert_eq!((get(&p, "Стан"), get(&p, "Напруга"), get(&p, "Заводська ємність")), ("80% від заводської ємності, знос 20%", "15,44 В", "60,0 Вт·год"));
        assert_eq!((Battery::default().health(), Battery { now: u32::MAX, full: 5, ..Default::default() }.charge()), (None, None));
        // Нова батарея буває трохи більшою за паспорт
        assert_eq!(Battery { design: 100, full: 104, ..Default::default() }.health(), Some(100));
        assert_eq!((chemistry(b"LION"), chemistry(b"LiP\0")), ("літій-іонний".into(), "літій-полімерний".into()));
    }
    #[test]
    fn this_pc_answers() {
        // Читає справжнє залізо, де б тест не йшов: головне не впасти
        let c = cores();
        assert!(c.threads > 0 && !c.by.is_empty());
        let _ = (firmware(), batteries(), Nvml::load().map(|n| n.cards()));
    }
}
