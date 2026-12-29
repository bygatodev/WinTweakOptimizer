//! Памʼять про те, як було. Файл той самий, що й у 2.x: `state-<SID>.json`.
use crate::reg::Data;
use crate::{Error, Result};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const KINDS: [&str; 6] = ["DWord", "QWord", "String", "ExpandString", "Binary", "MultiString"];
pub const MODES: [&str; 4] = ["auto", "delayed-auto", "demand", "disabled"];

/// PowerShell пише порожній перелік як null, а один запис інколи без дужок
fn many<'de, D: Deserializer<'de>, T: for<'a> Deserialize<'a>>(d: D) -> std::result::Result<Vec<T>, D::Error> {
    let v = Value::deserialize(d)?;
    list(&v).into_iter().map(|x| serde_json::from_value(x).map_err(serde::de::Error::custom)).collect()
}
/// Перелік із запису 2.x у будь-якому з його виглядів
pub fn list(v: &Value) -> Vec<Value> {
    match v {
        Value::Null => vec![],
        Value::Array(a) => a.iter().filter(|x| !x.is_null()).cloned().collect(),
        Value::Object(o) if o.len() == 2 && o.contains_key("value") && o.contains_key("Count") => list(&o["value"]),
        x => vec![x.clone()],
    }
}
fn flag<'de, D: Deserializer<'de>>(d: D) -> std::result::Result<bool, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Bool(b) => b,
        Value::Number(n) => n.as_i64() != Some(0),
        _ => false,
    })
}
fn as_int<S: serde::Serializer>(b: &bool, s: S) -> std::result::Result<S::Ok, S::Error> {
    s.serialize_i32(*b as i32)
}
fn is_false(b: &bool) -> bool {
    !*b
}

/// Одне значення до зміни: `x` його не було, `d` вже стояло потрібне (тоді повертаємо звичайне для Windows)
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct RegRec {
    pub p: String,
    #[serde(default)]
    pub n: String,
    #[serde(default, deserialize_with = "flag", serialize_with = "as_int", skip_serializing_if = "is_false")]
    pub x: bool,
    #[serde(default, deserialize_with = "flag", serialize_with = "as_int", skip_serializing_if = "is_false")]
    pub d: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub k: Option<String>,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub v: Value,
}
impl RegRec {
    pub fn of(path: &str, name: &str, now: Option<&Data>) -> Self {
        let mut r = RegRec { p: path.into(), n: name.into(), ..Default::default() };
        match now {
            None => r.x = true,
            Some(d) => {
                r.k = Some(d.kind().into());
                r.v = d.to_json();
            }
        }
        r
    }
    pub fn data(&self, kind: &str) -> Option<Data> {
        Data::from_json(self.k.as_deref().unwrap_or(kind), &self.v)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SvcRec {
    pub n: String,
    pub m: String,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    #[serde(default)]
    pub t: String,
    #[serde(default, deserialize_with = "many")]
    pub reg: Vec<RegRec>,
    #[serde(default, deserialize_with = "many")]
    pub svc: Vec<SvcRec>,
    #[serde(default, deserialize_with = "many")]
    pub tsk: Vec<String>,
    /// Чи стояло вже все потрібне. У записах до 2.2 поля немає
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub full: Option<i32>,
    /// Справді ввімкнулося: якщо згодом виявиться вимкненим, це зробила Windows
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<i32>,
}
impl Entry {
    /// Далі звідси беруться значення для реєстру й служб, тож чужого не приймаємо
    pub fn valid(&self) -> bool {
        self.reg.iter().all(|r| !r.p.is_empty() && r.k.as_deref().is_none_or(|k| KINDS.contains(&k) || k == "None" || k == "Unknown"))
            && self.svc.iter().all(|s| MODES.contains(&s.m.as_str()) || s.m == "system")
    }
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct State {
    pub tweaks: BTreeMap<String, Entry>,
    /// Попереднє для того, що живе поза переліком: живлення, DNS, мережеві карти, відновлення
    pub saved: Map<String, Value>,
    pub opts: Map<String, Value>,
    #[serde(skip)]
    pub file: PathBuf,
    /// Що сказати людині, якщо файл був пошкоджений
    #[serde(skip)]
    pub note: String,
    #[serde(skip)]
    pub dropped: Vec<String>,
}

impl State {
    pub fn parse(text: &str) -> Result<State> {
        let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| Error::new(e.to_string()))?;
        let Some(Value::Object(tw)) = v.get("tweaks") else {
            return Err(Error::new("не той уміст"));
        };
        let mut s = State::default();
        for (id, e) in tw {
            match serde_json::from_value::<Entry>(e.clone()) {
                Ok(e) if e.valid() => {
                    s.tweaks.insert(id.clone(), e);
                }
                _ => s.dropped.push(id.clone()),
            }
        }
        if let Some(Value::Object(m)) = v.get("saved") {
            s.saved = m.clone();
        }
        if let Some(Value::Object(m)) = v.get("opts") {
            s.opts = m.clone();
        }
        Ok(s)
    }
    /// Немає файла: змін не було. Пошкоджений: беремо попередню копію й кажемо про це.
    pub fn load(file: &Path) -> State {
        let read = |p: &Path| std::fs::read_to_string(p).map_err(Error::from).and_then(|t| State::parse(&t));
        if !file.exists() {
            return State { file: file.into(), ..Default::default() };
        }
        let mut s = match read(file) {
            Ok(s) => s,
            Err(_) => {
                let _ = std::fs::copy(file, with(file, ".bad"));
                match read(&with(file, ".prev")) {
                    Ok(mut s) => {
                        s.note = "Файл із записами про зміни пошкоджено. Узято попередню копію: останньої зміни в ній може не бути.".into();
                        s
                    }
                    Err(_) => State {
                        note: "Файл із записами про зміни пошкоджено, і доброї копії немає. Програма не знає попередніх значень: повертайте через точку відновлення Windows.".into(),
                        ..Default::default()
                    },
                }
            }
        };
        s.file = file.into();
        s
    }
    /// Спершу поруч, потім заміна: обрив посеред запису не зіпсує старий файл
    pub fn save(&self) -> Result<()> {
        if self.file.as_os_str().is_empty() {
            return Ok(());
        }
        let tmp = with(&self.file, ".new");
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(serde_json::to_string(self).map_err(|e| Error::new(e.to_string()))?.as_bytes())?;
        f.sync_all()?;
        drop(f);
        // Зіпсований файл на місце доброї копії не кладемо
        if self.file.exists() && self.note.is_empty() {
            std::fs::copy(&self.file, with(&self.file, ".prev"))?;
        }
        std::fs::rename(&tmp, &self.file)?;
        Ok(())
    }
    pub fn save_opt(&mut self, k: &str, v: impl Into<Value>) -> Result<()> {
        self.opts.insert(k.into(), v.into());
        self.save()
    }
}
pub fn with(p: &Path, tail: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(tail);
    s.into()
}
