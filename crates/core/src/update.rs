//! Нова версія: з випуску на GitHub або з файла. У випуску назви сталі, `WinTweakOptimizer-setup.exe` і `WinTweakOptimizer.sig`.
//! З файла: Поруч з інсталятором лежить `WinTweakOptimizer.sig` від програми «Підпис»: версія, розмір, відбиток і підпис.
//! Файл міг побувати будь-де, а запуститься він із правами адміністратора, тож вірить програма лише підпису автора.
use crate::{Ctx, Error, Result, setup};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Відкриті половини ключів, основна й запасна. Порожньо: ключів ще немає, і оновлення з файла вимкнено
pub const KEYS: &str = include_str!("../../../update.pub");
const MAX: u64 = 200 << 20;
const HOST: &str = "github.com";
const PAGE: &str = "/bygatodev/WinTweakOptimizer/releases";

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub version: String,
    /// Що нового, по рядку
    pub notes: Vec<String>,
    file: String,
    size: u64,
    sha: Vec<u8>,
}
fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()).collect()
}
fn number(v: &str) -> Option<[u32; 3]> {
    v.split('.').map(|x| x.parse().ok()).collect::<Option<Vec<u32>>>()?.try_into().ok()
}
/// Назва піде в шлях, тож лише проста
fn plain(n: &str) -> bool {
    n.len() < 100 && n.starts_with("WinTweakOptimizer-setup-") && n.ends_with(".exe") && !n.contains("..") && n.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
}
fn keys(t: &str) -> Vec<ed25519_compact::PublicKey> {
    t.split_whitespace().filter_map(|k| ed25519_compact::PublicKey::from_slice(&unhex(k)?).ok()).collect()
}
pub fn ready() -> bool {
    !keys(KEYS).is_empty()
}
/// Без правильного підпису не повертає нічого
pub fn parse(raw: &str, pubs: &str) -> Option<Info> {
    let raw = raw.trim().replace('\r', "");
    let at = raw.rfind("\nsig ")? + 1;
    let (body, sig) = (&raw[..at], raw[at + 4..].trim());
    let sig = ed25519_compact::Signature::from_slice(&unhex(sig)?).ok()?;
    if !keys(pubs).iter().any(|k| k.verify(body, &sig).is_ok()) {
        return None;
    }
    let mut lines = body.lines();
    if lines.next()? != "nas-update 1" {
        return None;
    }
    let mut i = Info { version: String::new(), notes: vec![], file: String::new(), size: 0, sha: vec![] };
    let mut app = "";
    for (k, v) in lines.filter_map(|l| l.split_once(' ')) {
        match k {
            "app" => app = v,
            "version" => i.version = v.into(),
            "file" => i.file = v.into(),
            "size" => i.size = v.parse().ok()?,
            "sha256" => i.sha = unhex(v)?,
            "new" => i.notes.push(v.into()),
            _ => {}
        }
    }
    (app == "WinTweakOptimizer" && number(&i.version).is_some() && plain(&i.file) && i.sha.len() == 32 && (1..MAX).contains(&i.size)).then_some(i)
}
/// Перевіряє вибраний інсталятор. Уміст повертаємо разом із описом: далі працюємо з ним, а не з файлом, який могли підмінити
pub fn read(exe: &Path, pubs: &str, now: &str) -> Result<(Info, Vec<u8>)> {
    let mut t = String::new();
    let sig = exe.with_file_name("WinTweakOptimizer.sig");
    let f = fs::File::open(&sig).map_err(|_| Error::new("Поруч з інсталятором немає файла WinTweakOptimizer.sig. Покладіть обидва файли разом."))?;
    f.take(64 << 10).read_to_string(&mut t).map_err(|_| Error::new("WinTweakOptimizer.sig пошкоджено."))?;
    let i = parse(&t, pubs).ok_or_else(|| Error::new("Підпис не від автора WinTweakOptimizer або файл підпису пошкоджено. Нічого не встановлюю."))?;
    if !newer(&i, now) {
        return Err(Error::new(format!("У файлі версія {}, а у вас {now}. Новішої тут немає.", i.version)));
    }
    let mut b = vec![];
    fs::File::open(exe)?.take(i.size + 1).read_to_end(&mut b)?;
    whole(&i, &b)?;
    Ok((i, b))
}
fn whole(i: &Info, b: &[u8]) -> Result<()> {
    if b.len() as u64 != i.size || Sha256::digest(b).as_slice() != i.sha {
        return Err(Error::new("Інсталятор не збігається з підписом: його змінили або недокачали. Нічого не встановлюю."));
    }
    Ok(())
}
/// Старішої не підсунути, навіть підписаної
pub fn newer(i: &Info, now: &str) -> bool {
    number(&i.version) > number(now)
}
/// Питає GitHub про останній випуск. Порожньо: випуску ще немає. Відповідь уже перевірено за підписом
pub fn ask() -> Result<Option<(Info, String)>> {
    let b = match crate::web::get(HOST, &format!("{PAGE}/latest/download/WinTweakOptimizer.sig"), 64 << 10, &mut |_| true) {
        Ok(b) => b,
        Err(404) => return Ok(None),
        Err(_) => return Err(Error::new("Немає звʼязку з GitHub. Перевірте інтернет і спробуйте ще раз.")),
    };
    let raw = String::from_utf8(b).unwrap_or_default();
    let i = parse(&raw, KEYS).ok_or_else(|| Error::new("Випуск на GitHub має неправильний підпис. Нічого не завантажую."))?;
    Ok(Some((i, raw)))
}
/// Завантажує інсталятор саме тієї версії, яку назвав підпис
pub fn fetch(i: &Info, step: &crate::Step) -> Result<Vec<u8>> {
    step.go("Завантажую оновлення", 0.0)?;
    let r = crate::web::get(HOST, &format!("{PAGE}/download/v{}/WinTweakOptimizer-setup.exe", i.version), i.size, &mut |n| step.go("Завантажую оновлення", n as f64 / i.size as f64).is_ok());
    if step.stopped() {
        return Err(Error::new(crate::CANCELLED));
    }
    let b = r.map_err(|_| Error::new("Не вдалося завантажити оновлення. Спробуйте ще раз або візьміть інсталятор зі сторінки програми на GitHub."))?;
    whole(i, &b)?;
    Ok(b)
}
/// Кладе перевірений інсталятор у захищену теку. Вона зникне, коли програму відкриють наступного разу
pub fn stage(ctx: &Ctx, i: &Info, bytes: &[u8]) -> Result<PathBuf> {
    if !crate::datadir::safe(&ctx.data) {
        return Err(Error::new("Тека даних програми не захищена, тож інсталятор туди не кладемо."));
    }
    let d = ctx.data.join(format!("update-{}", crate::datadir::random_name()));
    fs::create_dir(&d)?;
    let p = d.join(&i.file);
    fs::write(&p, bytes)?;
    Ok(p)
}
/// Портативна міняє власний файл: стан лежить поруч і лишається
pub fn swap(here: &Path, bytes: &[u8]) -> Result<()> {
    setup::replace(&here.join("WinTweakOptimizer.exe"), bytes)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn pair(n: u8) -> (ed25519_compact::KeyPair, String) {
        let k = ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new([n; 32]));
        let p = hex(k.pk.as_ref());
        (k, p)
    }
    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }
    /// Так само складає підпис програма «Підпис»
    fn sign(k: &ed25519_compact::KeyPair, app: &str, version: &str, file: &str, exe: &[u8]) -> String {
        let b = format!("nas-update 1\napp {app}\nversion {version}\nfile {file}\nsize {}\nsha256 {}\nnew Швидше\n", exe.len(), hex(&Sha256::digest(exe)));
        format!("{b}sig {}\n", hex(k.sk.sign(&b, None).as_ref()))
    }
    #[test]
    fn keys_file_is_whole() {
        let n = KEYS.split_whitespace().count();
        assert!(n == keys(KEYS).len() && n <= 2, "update.pub пошкоджено");
    }
    #[test]
    fn only_the_author() {
        let d = std::env::temp_dir().join(format!("wt-upd-{}", crate::datadir::random_name()));
        fs::create_dir_all(&d).unwrap();
        let ((k, main), (s, spare)) = (pair(9), pair(5));
        let both = format!("{main}\r\n{spare}\n");
        let (name, exe) = ("WinTweakOptimizer-setup-3.1.0.exe", b"MZ setup");
        let f = d.join(name);
        fs::write(&f, exe).unwrap();
        let sig = |t: &str| fs::write(d.join("WinTweakOptimizer.sig"), t).unwrap();
        assert!(read(&f, &both, "3.0.0").is_err(), "без підпису");
        let good = sign(&k, "WinTweakOptimizer", "3.1.0", name, exe);
        sig(&good);
        let (i, b) = read(&f, &both, "3.0.0").unwrap();
        assert_eq!((i.version.as_str(), i.notes[0].as_str(), b.as_slice()), ("3.1.0", "Швидше", exe.as_slice()));
        assert!(newer(&i, "3.0.9") && !newer(&i, "3.1.0") && !newer(&i, "3.10.0"));
        assert!(whole(&i, exe).is_ok() && whole(&i, b"MZ").is_err());
        assert!(read(&f, &both, "3.1.0").is_err() && read(&f, &both, "3.2.0").is_err(), "не новіша");
        assert!(read(&f, "", "3.0.0").is_err() && read(&f, &spare, "3.0.0").is_err(), "чужий ключ");
        for (a, b) in [("3.1.0", "9.1.0"), ("size 8", "size 9"), ("new ", "old ")] {
            sig(&good.replacen(a, b, 1));
            assert!(read(&f, &both, "3.0.0").is_err(), "{a}");
        }
        sig(&sign(&s, "WinTweakOptimizer", "3.1.0", name, exe));
        assert!(read(&f, &both, "3.0.0").is_ok(), "запасний ключ");
        sig(&sign(&k, "Potik", "3.1.0", name, exe));
        assert!(read(&f, &both, "3.0.0").is_err(), "інша програма автора");
        sig(&sign(&k, "WinTweakOptimizer", "3.1.0", r"WinTweakOptimizer-setup-..\x.exe", exe));
        assert!(read(&f, &both, "3.0.0").is_err(), "шлях замість назви");
        sig(&good);
        fs::write(&f, b"MZ virus").unwrap();
        assert!(read(&f, &both, "3.0.0").is_err(), "підмінений інсталятор");
        fs::remove_dir_all(d).unwrap();
    }
}
