//! Мова того, що показує сама Windows: пункти меню, повідомлення, вікна вибору файла. Вікно програми перекладає `ui/src/tr.ts`
//! з того самого словника `data/en.json`: українське речення або взірець із `{}` на англійське.
use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

static EN: AtomicBool = AtomicBool::new(false);
type Dict = (HashMap<String, String>, Vec<(Vec<String>, String)>);
static DICT: LazyLock<Dict> = LazyLock::new(|| {
    let all: HashMap<String, String> = serde_json::from_str(include_str!("../data/en.json")).unwrap_or_default();
    let (mut tpl, exact): (Vec<_>, Vec<_>) = all.into_iter().partition(|(k, _)| k.contains("{}"));
    // Довший взірець точніший; за однакової довжини порядок теж сталий
    tpl.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(&b.0)));
    (exact.into_iter().collect(), tpl.into_iter().map(|(k, v)| (k.split("{}").map(String::from).collect(), v)).collect())
});

pub fn en() -> bool {
    EN.load(Ordering::Relaxed)
}
/// Вибір людини або мова Windows: українська для української й російської, для решти англійська
pub fn init(pick: Option<&str>) {
    let en = match pick {
        Some("uk") => false,
        Some("en") => true,
        _ => !home(unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() }),
    };
    EN.store(en, Ordering::Relaxed);
}
fn home(id: u16) -> bool {
    matches!(id & 0x3ff, 0x22 | 0x19)
}
pub fn tr(s: &str) -> String {
    if en() { go(s) } else { s.to_string() }
}
fn cyr(s: &str) -> bool {
    s.chars().any(|c| ('\u{400}'..='\u{4ff}').contains(&c))
}
fn go(s: &str) -> String {
    if !cyr(s) {
        return s.to_string();
    }
    let (exact, tpl) = &*DICT;
    if let Some(v) = exact.get(s) {
        return v.clone();
    }
    if let Some((m, v)) = tpl.iter().filter(|(p, _)| p.iter().map(|x| x.chars().filter(|c| c.is_alphabetic()).count()).sum::<usize>() > 8).find_map(|(p, v)| Some((fit(p, s)?, v))) {
        return fill(v, &m);
    }
    for sep in ["\n", ". ", ": "] {
        if s.contains(sep) {
            let r = s.split(sep).map(go).collect::<Vec<_>>().join(sep);
            if r != s {
                return r;
            }
        }
    }
    s.to_string()
}
/// Що стоїть на місці кожного `{}`
fn fit<'a>(p: &[String], s: &'a str) -> Option<Vec<&'a str>> {
    let mut rest = s.strip_prefix(p[0].as_str())?;
    let mut out = vec![];
    for (i, lit) in p.iter().enumerate().skip(1) {
        let last = i + 1 == p.len();
        let at = if !last { rest.find(lit.as_str())? } else { rest.len().checked_sub(lit.len()).filter(|_| rest.ends_with(lit.as_str()))? };
        out.push(&rest[..at]);
        rest = &rest[at + lit.len()..];
    }
    Some(out)
}
fn fill(v: &str, m: &[&str]) -> String {
    let mut out = String::new();
    let mut rest = v;
    let mut next = 0;
    while let Some(a) = rest.find('{') {
        let Some(b) = rest[a..].find('}') else { break };
        let n = rest[a + 1..a + b].parse::<usize>().ok().map(|n| n.saturating_sub(1)).unwrap_or_else(|| {
            next += 1;
            next - 1
        });
        out.push_str(&rest[..a]);
        out.push_str(&go(m.get(n).copied().unwrap_or_default()));
        rest = &rest[a + b + 1..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words() {
        assert!(home(0x422) && home(0x419) && !home(0x409) && !home(0x415) && !home(0x423));
        assert_eq!(fit(&["а ".into(), " б ".into(), "".into()], "а 1 б 2"), Some(vec!["1", "2"]));
        assert_eq!(fit(&["а ".into(), " б".into()], "а 1 в"), None);
        assert_eq!(fill("{2} of {1}", &["3", "1"]), "1 of 3");
        assert_eq!(fill("{} of {}", &["1", "3"]), "1 of 3");
    }
    /// Словник цілий: місць стільки ж, переклад справді англійський
    #[test]
    fn dictionary() {
        let all: HashMap<String, String> = serde_json::from_str(include_str!("../data/en.json")).unwrap();
        for (k, v) in &all {
            assert!(!cyr(v), "лишилася кирилиця: {v}");
            assert!(v.matches('{').count() <= k.matches("{}").count(), "зайве місце: {v}");
        }
        for t in crate::tweaks::ALL.iter() {
            for s in [&t.name, &t.desc, &t.grp, &t.keep] {
                assert!(!cyr(&go(s)), "немає перекладу: {s}");
            }
        }
    }
}
