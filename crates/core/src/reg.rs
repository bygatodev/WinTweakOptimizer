//! Реєстр. Шляхи пишуться як у 2.x: `HKLM\…`, `HKCU\…`, `HKU\…`.
//! У тестах увесь реєстр переїжджає під одну гілку, тож перевіряється справжній код, а Windows не міняється.
use crate::{Error, Result};
use serde_json::Value;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_PATH_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PWSTR};

#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    Dword(u32),
    Qword(u64),
    Str(String),
    Expand(String),
    Multi(Vec<String>),
    Bin(Vec<u8>),
}

impl Data {
    /// Назва типу така сама, як у файлах 2.x
    pub fn kind(&self) -> &'static str {
        match self {
            Data::Dword(_) => "DWord",
            Data::Qword(_) => "QWord",
            Data::Str(_) => "String",
            Data::Expand(_) => "ExpandString",
            Data::Multi(_) => "MultiString",
            Data::Bin(_) => "Binary",
        }
    }
    /// 2.x писала DWORD зі знаком, тож так само й тут: старі й нові записи взаємозамінні
    pub fn to_json(&self) -> Value {
        match self {
            Data::Dword(n) => Value::from(*n as i32),
            Data::Qword(n) => Value::from(*n as i64),
            Data::Str(s) | Data::Expand(s) => Value::from(s.as_str()),
            Data::Multi(v) => Value::from(v.clone()),
            Data::Bin(b) => Value::from(b.clone()),
        }
    }
    pub fn from_json(kind: &str, v: &Value) -> Option<Data> {
        let int = || match v {
            Value::Number(n) => n.as_i64().or_else(|| n.as_u64().map(|u| u as i64)),
            Value::String(s) => s.trim().parse::<i64>().ok(),
            Value::Bool(b) => Some(*b as i64),
            _ => None,
        };
        let text = || match v {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            Value::Null => Some(String::new()),
            _ => None,
        };
        Some(match kind {
            "DWord" => {
                let n = int()?;
                if n < i32::MIN as i64 || n > u32::MAX as i64 {
                    return None;
                }
                Data::Dword(n as u32)
            }
            "QWord" => Data::Qword(int()? as u64),
            "Binary" => match v {
                Value::Array(a) => Data::Bin(a.iter().map(|x| x.as_u64().and_then(|n| u8::try_from(n).ok())).collect::<Option<_>>()?),
                Value::Number(_) => Data::Bin(vec![u8::try_from(int()?).ok()?]),
                Value::Null => Data::Bin(vec![]),
                _ => return None,
            },
            "MultiString" => match v {
                Value::Array(a) => Data::Multi(a.iter().map(|x| x.as_str().map(str::to_string)).collect::<Option<_>>()?),
                Value::Null => Data::Multi(vec![]),
                _ => Data::Multi(vec![text()?]),
            },
            "ExpandString" => Data::Expand(text()?),
            "String" => Data::Str(text()?),
            _ => return None,
        })
    }
    /// Текст для порівняння: як у 2.x, тип не важить, регістр теж
    pub fn text(&self) -> String {
        match self {
            Data::Dword(n) => (*n as i32).to_string(),
            Data::Qword(n) => (*n as i64).to_string(),
            Data::Str(s) | Data::Expand(s) => s.clone(),
            Data::Multi(v) => v.join(" "),
            Data::Bin(b) => b.iter().map(u8::to_string).collect::<Vec<_>>().join(" "),
        }
    }
    pub fn as_u32(&self) -> Option<u32> {
        match self {
            Data::Dword(n) => Some(*n),
            Data::Qword(n) => u32::try_from(*n).ok(),
            Data::Str(s) | Data::Expand(s) => s.parse().ok(),
            _ => None,
        }
    }
    fn raw(&self) -> (REG_VALUE_TYPE, Vec<u8>) {
        fn wide(s: &str) -> Vec<u8> {
            s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
        }
        match self {
            Data::Dword(n) => (REG_DWORD, n.to_le_bytes().to_vec()),
            Data::Qword(n) => (REG_QWORD, n.to_le_bytes().to_vec()),
            Data::Str(s) => (REG_SZ, wide(s)),
            Data::Expand(s) => (REG_EXPAND_SZ, wide(s)),
            Data::Multi(v) => {
                let mut b: Vec<u8> = v.iter().flat_map(|s| wide(s)).collect();
                b.extend([0, 0]);
                (REG_MULTI_SZ, b)
            }
            Data::Bin(b) => (REG_BINARY, b.clone()),
        }
    }
    fn parse(t: REG_VALUE_TYPE, b: &[u8]) -> Data {
        let wide = || -> Vec<u16> { b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect() };
        let one = || {
            let w = wide();
            let n = w.iter().position(|c| *c == 0).unwrap_or(w.len());
            String::from_utf16_lossy(&w[..n])
        };
        match t {
            REG_DWORD if b.len() >= 4 => Data::Dword(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            REG_QWORD if b.len() >= 8 => Data::Qword(u64::from_le_bytes(b[..8].try_into().unwrap())),
            REG_SZ => Data::Str(one()),
            REG_EXPAND_SZ => Data::Expand(one()),
            REG_MULTI_SZ => {
                let w = wide();
                let mut v: Vec<String> = w.split(|c| *c == 0).map(String::from_utf16_lossy).collect();
                while v.last().is_some_and(String::is_empty) {
                    v.pop();
                }
                Data::Multi(v)
            }
            _ => Data::Bin(b.to_vec()),
        }
    }
}

/// Порівняння «чи стоїть потрібне»
pub fn same(a: Option<&Data>, b: Option<&Data>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => a.text().to_lowercase() == b.text().to_lowercase(),
        _ => false,
    }
}

struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

#[derive(Clone, Default)]
pub struct Reg {
    /// Гілка в HKCU, куди переїжджає весь реєстр під час тестів
    test_root: Option<String>,
    /// SID людини за компʼютером, якщо права дав інший обліковий запис
    other_user: Option<String>,
}

fn check(e: WIN32_ERROR, path: &str) -> Result<()> {
    if e.0 == 0 { Ok(()) } else { Err(Error::new(format!("реєстр, {path}: {}", windows::core::Error::from(e.to_hresult()).message()))) }
}
fn missing(e: WIN32_ERROR) -> bool {
    e == ERROR_FILE_NOT_FOUND || e == ERROR_PATH_NOT_FOUND
}

impl Reg {
    pub fn new(other_user: Option<String>) -> Self {
        Reg { test_root: None, other_user }
    }
    pub fn test(root: &str) -> Self {
        assert!(root.starts_with("Software\\WinTweaker-Test\\"));
        Reg { test_root: Some(root.to_string()), other_user: None }
    }
    fn split(&self, path: &str) -> Result<(HKEY, String)> {
        if let Some(r) = &self.test_root {
            return Ok((HKEY_CURRENT_USER, format!("{r}\\{path}")));
        }
        let (hive, sub) = path.split_once('\\').unwrap_or((path, ""));
        Ok(match hive.to_ascii_uppercase().as_str() {
            "HKLM" => (HKEY_LOCAL_MACHINE, sub.to_string()),
            "HKU" => (HKEY_USERS, sub.to_string()),
            "HKCU" => match &self.other_user {
                Some(sid) => (HKEY_USERS, format!("{sid}\\{sub}").trim_end_matches('\\').to_string()),
                None => (HKEY_CURRENT_USER, sub.to_string()),
            },
            _ => return Err(Error::new(format!("невідомий розділ реєстру: {hive}"))),
        })
    }
    fn open(&self, path: &str, write: bool) -> Result<Option<Key>> {
        let (h, sub) = self.split(path)?;
        let mut k = HKEY::default();
        let sam = if write { KEY_READ | KEY_WRITE } else { KEY_READ } | KEY_WOW64_64KEY;
        let e = unsafe { RegOpenKeyExW(h, &HSTRING::from(sub), None, sam, &mut k) };
        if missing(e) {
            return Ok(None);
        }
        check(e, path)?;
        Ok(Some(Key(k)))
    }
    pub fn create(&self, path: &str) -> Result<()> {
        self.create_key(path).map(drop)
    }
    fn create_key(&self, path: &str) -> Result<Key> {
        let (h, sub) = self.split(path)?;
        let mut k = HKEY::default();
        let e = unsafe { RegCreateKeyExW(h, &HSTRING::from(sub), None, None, REG_OPTION_NON_VOLATILE, KEY_READ | KEY_WRITE | KEY_WOW64_64KEY, None, &mut k, None) };
        check(e, path)?;
        Ok(Key(k))
    }
    pub fn exists(&self, path: &str) -> bool {
        matches!(self.open(path, false), Ok(Some(_)))
    }
    /// Немає значення, гілки чи доступу: None
    pub fn get(&self, path: &str, name: &str) -> Option<Data> {
        self.try_get(path, name).ok().flatten()
    }
    /// Відмову в доступі не плутаємо з «немає»: інакше повернення стерло б чуже значення
    pub fn try_get(&self, path: &str, name: &str) -> Result<Option<Data>> {
        let Some(k) = self.open(path, false)? else {
            return Ok(None);
        };
        let n = HSTRING::from(name);
        let mut buf = vec![0u8; 512];
        loop {
            let mut len = buf.len() as u32;
            let mut t = REG_VALUE_TYPE::default();
            let e = unsafe { RegQueryValueExW(k.0, &n, None, Some(&mut t), Some(buf.as_mut_ptr()), Some(&mut len)) };
            if e == ERROR_MORE_DATA {
                buf.resize((len as usize).max(buf.len() * 2), 0);
                continue;
            }
            if missing(e) {
                return Ok(None);
            }
            check(e, path)?;
            return Ok(Some(Data::parse(t, &buf[..len as usize])));
        }
    }
    pub fn dword(&self, path: &str, name: &str) -> Option<u32> {
        self.get(path, name).and_then(|d| d.as_u32())
    }
    pub fn text(&self, path: &str, name: &str) -> Option<String> {
        self.get(path, name).map(|d| d.text())
    }
    pub fn set(&self, path: &str, name: &str, data: &Data) -> Result<()> {
        let k = self.create_key(path)?;
        let (t, raw) = data.raw();
        check(unsafe { RegSetValueExW(k.0, &HSTRING::from(name), None, t, Some(&raw)) }, path)
    }
    pub fn delete(&self, path: &str, name: &str) -> Result<()> {
        // Гілки немає: стирати нічого. Відкриваємо на запис лише тоді, коли значення є
        if self.try_get(path, name)?.is_none() {
            return Ok(());
        }
        let Some(k) = self.open(path, true)? else {
            return Ok(());
        };
        let e = unsafe { RegDeleteValueW(k.0, &HSTRING::from(name)) };
        if missing(e) { Ok(()) } else { check(e, path) }
    }
    /// Стирає гілку з усім умістом. Коротких шляхів не приймає: помилка в назві не повинна знести пів реєстру
    pub fn delete_tree(&self, path: &str) -> Result<()> {
        if path.split('\\').filter(|s| !s.is_empty()).count() < 4 {
            return Err(Error::new(format!("надто широка гілка для видалення: {path}")));
        }
        self.delete_branch(path)
    }
    /// Без перевірки глибини: лише для гілок, які вже перевірив той, хто кличе
    pub(crate) fn delete_branch(&self, path: &str) -> Result<()> {
        let Some((parent, leaf)) = path.rsplit_once('\\').filter(|x| !x.1.is_empty()) else { return Err(Error::new("порожня назва гілки")) };
        if !self.exists(path) {
            return Ok(());
        }
        let Some(k) = self.open(parent, true)? else {
            return Ok(());
        };
        let e = unsafe { RegDeleteTreeW(k.0, &HSTRING::from(leaf)) };
        if missing(e) { Ok(()) } else { check(e, path) }
    }
    pub fn subkeys(&self, path: &str) -> Vec<String> {
        let Ok(Some(k)) = self.open(path, false) else {
            return vec![];
        };
        let mut out = vec![];
        for i in 0.. {
            let mut b = [0u16; 256];
            let mut n = b.len() as u32;
            let e = unsafe { RegEnumKeyExW(k.0, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) };
            if e == ERROR_NO_MORE_ITEMS || e.0 != 0 {
                break;
            }
            out.push(String::from_utf16_lossy(&b[..n as usize]));
        }
        out
    }
    pub fn values(&self, path: &str) -> Vec<String> {
        let Ok(Some(k)) = self.open(path, false) else {
            return vec![];
        };
        let mut out = vec![];
        let mut b = vec![0u16; 16384];
        for i in 0.. {
            let mut n = b.len() as u32;
            let e = unsafe { RegEnumValueW(k.0, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None) };
            if e.0 != 0 {
                break;
            }
            out.push(String::from_utf16_lossy(&b[..n as usize]));
        }
        out
    }
}
