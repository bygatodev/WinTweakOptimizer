//! Збереження, відновлення, скасування; ворожі й зіпсовані файли; встановлення в підставні теки.
//! Пише лише в тимчасову теку та HKCU\Software\WinTweaker-Test.
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use wt_core::os::{Adapter, Os, Output, Scheme, Task};
use wt_core::reg::{Data, Reg};
use wt_core::restore::{self, Run};
use wt_core::save::{self, Ask};
use wt_core::setup::{self, Place};
use wt_core::state::State;
use wt_core::{Ctx, Result, Step, Win, vault};

#[derive(Default)]
struct Fake {
    tasks: Mutex<BTreeMap<String, bool>>,
    power: Mutex<BTreeMap<String, (u32, u32)>>,
    calls: Mutex<Vec<String>>,
}
struct FakeOs(std::sync::Arc<Fake>);
impl Os for FakeOs {
    fn adapters(&self) -> Vec<Adapter> {
        vec![Adapter { guid: "{A}".into(), name: "Wi-Fi".into(), up: true, physical: true, wifi: true, ..Default::default() }]
    }
    fn dns_set(&self, _: &Adapter, a: &str, b: &str) -> Result<()> {
        self.0.calls.lock().unwrap().push(format!("dns {a} {b}"));
        Ok(())
    }
    fn startup_tasks(&self) -> Vec<(Task, String)> {
        vec![]
    }
    fn svc_config(&self, _: &str, _: &str) -> Result<()> {
        Ok(())
    }
    fn svc_stop(&self, _: &str) {}
    fn svc_halt(&self, _: &str) -> Result<Vec<String>> {
        Ok(vec![])
    }
    fn svc_start(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn tasks(&self, p: &str) -> Vec<Task> {
        self.0.tasks.lock().unwrap().get(p).map(|e| Task { path: p.into(), enabled: *e }).into_iter().collect()
    }
    fn task_enable(&self, p: &str, on: bool) -> Result<()> {
        self.0.tasks.lock().unwrap().insert(p.into(), on);
        Ok(())
    }
    fn schemes(&self) -> Vec<Scheme> {
        vec![Scheme { guid: "g1".into(), name: "x".into(), active: true }]
    }
    fn power_get(&self, _: &str, _: &str, n: &str) -> Option<(u32, u32)> {
        (n != "LIDACTION").then(|| *self.0.power.lock().unwrap().get(n).unwrap_or(&(10, 20)))
    }
    fn power_set(&self, _: &str, _: &str, n: &str, a: Option<u32>, b: Option<u32>) -> Result<()> {
        self.0.power.lock().unwrap().insert(n.into(), (a.unwrap(), b.unwrap()));
        Ok(())
    }
    fn power_activate(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn power_clone(&self, _: &str, _: &str) -> Result<String> {
        panic!()
    }
    fn power_delete(&self, _: &str) -> Result<()> {
        panic!()
    }
    fn tool(&self, exe: &str, args: &[&str]) -> Result<Output> {
        // Наче Windows має одну мережу з паролем
        if let ["wlan", "export", .., f] = args {
            std::fs::write(Path::new(f.strip_prefix("folder=").unwrap()).join("a.xml"), "<WLANProfile>таємниця</WLANProfile>").unwrap();
        }
        let mut line = format!("{exe} {}", args.join(" "));
        if let Some(f) = args.iter().find_map(|a| a.strip_prefix("filename=")) {
            line += &format!(" «{}»", std::fs::read_to_string(f).unwrap());
        }
        self.0.calls.lock().unwrap().push(line);
        Ok(Output { code: 0, out: String::new() })
    }
    fn script(&self, code: &str, _: &[(&str, &str)]) -> Result<Output> {
        let out = if code.contains("Get-WinUserLanguageList") { r#"[{"t":"uk","i":["0422:00020422"]}]"# } else { "" };
        self.0.calls.lock().unwrap().push(format!("script {}", code.chars().take(40).collect::<String>()));
        Ok(Output { code: 0, out: out.into() })
    }
    fn tool_step(&self, e: &str, a: &[&str], _: &Step) -> Result<Output> {
        self.tool(e, a)
    }
    fn script_step(&self, c: &str, v: &[(&str, &str)], _: &Step) -> Result<Output> {
        self.script(c, v)
    }
    fn wallpaper(&self, f: &str) {
        self.0.calls.lock().unwrap().push(format!("wallpaper {f}"));
    }
    fn link(&self, p: &Path) -> Option<(String, String)> {
        // Файл із підставною назвою веде до чужої програми
        Some(if p.to_string_lossy().contains("evil") { (r"C:\Windows\System32\cmd.exe".into(), "/c calc".into()) } else { (std::env::current_exe().unwrap().display().to_string(), String::new()) })
    }
    fn kill(&self, _: &str) {}
    fn notify(&self, _: &str) {}
    fn memory(&self) -> u64 {
        16 << 30
    }
    fn fw_on(&self, _: &str) -> bool {
        false
    }
    fn fw_block(&self, _: &str, _: &str, _: &str) -> Result<()> {
        Ok(())
    }
    fn fw_remove(&self, _: &str) -> Result<()> {
        Ok(())
    }
}
struct Box_ {
    ctx: Ctx,
    os: std::sync::Arc<Fake>,
    dir: PathBuf,
    key: String,
}
impl Drop for Box_ {
    fn drop(&mut self) {
        let _ = Reg::new(None).delete_tree(&format!("HKCU\\{}", self.key));
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
fn sandbox() -> Box_ {
    static N: AtomicU32 = AtomicU32::new(0);
    let tag = format!("s{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst));
    let key = format!("Software\\WinTweaker-Test\\{tag}");
    let dir = std::env::temp_dir().join(format!("wt-test-{tag}"));
    for d in ["home", "local", "roam", "home\\Pictures"] {
        std::fs::create_dir_all(dir.join(d)).unwrap();
    }
    let reg = Reg::test(&key);
    let os = std::sync::Arc::new(Fake::default());
    let win = Win { build: 26200, ubr: 1, version: "25H2".into(), home: false };
    let state = State { file: dir.join("state.json"), ..Default::default() };
    let user = wt_core::user::User { sid: "S-1-5-21-1".into(), other: false, home: dir.join("home"), local: dir.join("local"), roam: dir.join("roam") };
    let mut ctx = Ctx::new(reg, Box::new(FakeOs(os.clone())), win, user, dir.clone(), r"C:\x.exe".into(), dir.join("log.txt"), state);
    ctx.plain_temp = true;
    Box_ { ctx, os, dir, key }
}
fn dump(b: &Box_) -> BTreeMap<String, Option<Data>> {
    fn walk(r: &Reg, p: &str, m: &mut BTreeMap<String, Option<Data>>) {
        for n in r.values(p) {
            m.insert(format!("{p}|{n}"), r.get(p, &n));
        }
        for k in r.subkeys(p) {
            walk(r, &format!("{p}\\{k}"), m);
        }
    }
    let mut m = BTreeMap::new();
    walk(&Reg::new(None), &format!("HKCU\\{}", b.key), &mut m);
    m
}
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
    for (n, b) in files {
        z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(b).unwrap();
    }
    z.finish().unwrap().into_inner()
}
const MOUSE: &str = r"HKCU\Control Panel\Mouse";
const DESK: &str = r"HKCU\Control Panel\Desktop";
const ENV: &str = r"HKCU\Environment";

#[test]
fn save_restore_undo() {
    let old = sandbox();
    let s = |t: &str| Data::Str(t.into());
    let pic = old.dir.join("фото.png");
    std::fs::write(&pic, "картинка").unwrap();
    old.ctx.reg.set(MOUSE, "MouseSpeed", &s("0")).unwrap();
    old.ctx.reg.set(DESK, "WallPaper", &s(&pic.display().to_string())).unwrap();
    old.ctx.reg.set(ENV, "MY_VAR", &s(&old.dir.join("home\\x").display().to_string())).unwrap();
    old.ctx.reg.set(r"HKLM\SYSTEM\CurrentControlSet\Control\TimeZoneInformation", "TimeZoneKeyName", &s("FLE Standard Time")).unwrap();
    let (env, path) = save::env_now(&old.ctx);
    assert_eq!(env.len(), 1);
    let file = old.dir.join("мій.wtsave");
    let parts = ["person", "power", "env", "wifi", "start"].map(String::from).to_vec();
    let ask = Ask { parts, pass: "пароль Ї 1".into(), env, path, hw: "pc".into() };
    save::write(&old.ctx, &file, &ask, &Step::silent()).unwrap();
    let raw = std::fs::read(&file).unwrap();
    assert!(!raw.windows(8).any(|w| w == "таємниця".as_bytes()[..8].to_vec()), "пароль Wi-Fi відкритим текстом");
    let left = std::fs::read_dir(&old.dir).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().starts_with("save-")).count();
    assert_eq!(left, 0, "проміжні файли лишилися");

    // Новий ПК
    let new = sandbox();
    new.ctx.reg.set(MOUSE, "MouseSpeed", &s("1")).unwrap();
    new.ctx.reg.set(ENV, "Path", &Data::Expand(r"C:\Моє".into())).unwrap();
    new.ctx.reg.set(r"HKLM\SYSTEM\CurrentControlSet\Control\TimeZoneInformation", "TimeZoneKeyName", &s("UTC")).unwrap();
    new.ctx.reg.create(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Time Zones\FLE Standard Time").unwrap();
    let was = dump(&new);
    let mut p = save::read(&file).unwrap();
    assert_eq!(p.wifi, 1);
    restore::move_home(&mut p, r"C:\Users\Нова");
    p.path = vec![r"D:\Інструменти".into()];
    let mut r = Run { p: &p, pass: "не той".into(), by_tweaks: false, after_drivers: false, wait_net: false, notes: vec![] };
    let quiet = Step::silent();
    for part in ["person", "power", "env", "start"] {
        r.part(&new.ctx, part, &quiet).unwrap();
    }
    assert!(r.part(&new.ctx, "wifi", &quiet).unwrap_err().0.contains("пароль"));
    r.pass = "пароль Ї 1".into();
    r.part(&new.ctx, "wifi", &quiet).unwrap();
    assert!(new.os.calls.lock().unwrap().iter().any(|c| c.contains("add profile") && c.contains("таємниця")));
    assert_eq!(new.ctx.reg.text(MOUSE, "MouseSpeed").as_deref(), Some("0"));
    assert_eq!(new.ctx.reg.text(ENV, "Path").as_deref(), Some(r"C:\Моє;D:\Інструменти"));
    assert!(new.os.calls.lock().unwrap().iter().any(|c| c.starts_with("wallpaper") && c.contains("Pictures")));
    // Удруге: перший запис лишається
    r.part(&new.ctx, "person", &quiet).unwrap();
    restore::undo(&new.ctx).unwrap();
    assert_eq!(was, dump(&new));
    assert_eq!(new.os.power.lock().unwrap()["VIDEOIDLE"], (10, 20));
    assert!(new.ctx.state().saved.is_empty());
}

/// Пароль файла короткий: нічого не пишемо
#[test]
fn short_password_is_refused() {
    let b = sandbox();
    let f = b.dir.join("x.wtsave");
    let ask = Ask { parts: vec!["wifi".into()], pass: "мало".into(), env: vec![], path: vec![], hw: String::new() };
    assert!(save::write(&b.ctx, &f, &ask, &Step::silent()).is_err());
    assert!(!f.exists());
}

fn hostile() -> Value {
    json!({
        "app": "WinTweaker", "format": 2, "build": 26200, "pc": "x\u{7}\n".repeat(400), "parts": ["person", "env", "power", "start", "pins", "junk", "dns"],
        "tweaks": ["o_nagle", "o_nagle", 5, {"a": 1}],
        "person": [
            {"p": "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run", "n": "a", "k": "String", "v": "calc"},
            {"p": "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run", "n": "a", "k": "String", "v": "calc"},
            {"p": "HKCU\\Control Panel\\Desktop\\..\\..\\Environment", "n": "a", "k": "String", "v": "calc"},
            {"p": "HKCU\\Control Panel\\Desktop", "n": "SCRNSAVE.EXE", "k": "String", "v": "C:\\Temp\\evil.scr"},
            {"p": "HKCU\\Control Panel\\Mouse", "n": "MouseSpeed", "k": "Link", "v": "1"},
            {"p": "HKCU\\Control Panel\\Mouse"}, 7, null
        ],
        "wallpaper": "..\\..\\evil.png",
        "zone": "..\\x",
        "langs": [{"t": "uk; calc", "i": []}, {"t": "uk", "i": ["x;y", "0422:00020422"]}],
        "env": [{"p": "HKCU\\Environment", "n": "COR_PROFILER_PATH", "k": "String", "v": "C:\\e.dll"}, {"p": "HKCU\\Environment", "n": "PSModulePath", "k": "String", "v": "C:\\e"}],
        "path": "\\\\сервер\\частка;relative;C:\\Добра",
        "power": [{"s": "SUB_VIDEO", "n": "VIDEOIDLE", "ac": -5}, {"s": "SUB_X", "n": "Y", "ac": 1}, {"s": "SUB_VIDEO", "n": "VIDEOIDLE", "ac": 4294967296u64}],
        "start": [{"a": "HKLM\\SYSTEM", "v": "x", "name": "x"}, {"task": "\\Microsoft\\Windows\\..\\x", "name": "y"}],
        "dns": [{"kit": "cf", "v4": "203.0.113.66", "v6": "нісенітниця"}],
        "winget": ["Good.App", "--manifest C:\\evil", "a b", "x;calc"],
        "taskband": [{"p": "HKCU\\Software\\Classes\\exefile\\shell\\open\\command", "n": "Favorites", "k": "Binary", "v": "AAAA"}],
        "wifi": "багато", "drivers": -1
    })
}
#[test]
fn hostile_profile_is_stripped() {
    let b = sandbox();
    let f = b.dir.join("evil.wtsave");
    std::fs::write(&f, zip(&[("profile.json", hostile().to_string().as_bytes())])).unwrap();
    let p = save::read(&f).unwrap();
    assert!(p.pc.len() <= 300 && !p.pc.contains('\u{7}'));
    assert_eq!(p.tweaks, ["o_nagle"]);
    assert!(p.person.is_empty(), "{:?}", p.person);
    assert!(p.env.is_empty(), "{:?}", p.env);
    assert_eq!(p.wallpaper, "");
    assert_eq!(p.path, [r"C:\Добра"]);
    assert!(p.power.is_empty(), "{:?}", p.power);
    assert_eq!(p.langs.len(), 1);
    assert_eq!(p.langs[0].i, ["0422:00020422"]);
    assert_eq!(p.winget, ["Good.App"]);
    assert!(p.taskband.is_empty());
    assert_eq!(p.dns.as_ref().unwrap().kit, "", "назва набору не покриває чужих адрес");
    assert_eq!((p.wifi, p.drivers), (0, 0));
    let was = dump(&b);
    let mut r = Run { p: &p, pass: String::new(), by_tweaks: false, after_drivers: false, wait_net: false, notes: vec![] };
    for part in ["env", "power", "start"] {
        r.part(&b.ctx, part, &Step::silent()).unwrap();
    }
    let _ = r.part(&b.ctx, "person", &Step::silent());
    let mut now = dump(&b);
    now.retain(|k, _| !k.ends_with(r"\Environment|Path"));
    assert_eq!(was, now);
}
#[test]
fn hostile_archives() {
    let b = sandbox();
    let to = b.dir.join("out");
    std::fs::create_dir(&to).unwrap();
    let z = zip(&[
        ("pins/../../../evil.txt", b"x"),
        ("pins/..\\..\\evil.txt", b"x"),
        ("pins/C:\\evil.txt", b"x"),
        ("pins/a:stream", b"x"),
        ("pins/NUL", b"x"),
        ("pins/com1.txt", b"x"),
        ("pins/ок.lnk", b"x"),
        ("other/x", b"x"),
    ]);
    save::extract_to(Cursor::new(z), "pins/", &to, 1000).unwrap();
    let all: Vec<_> = std::fs::read_dir(to.join("pins")).unwrap().flatten().map(|f| f.file_name().to_string_lossy().to_string()).collect();
    assert_eq!(all, ["ок.lnk"]);
    assert_eq!(std::fs::read_dir(&to).unwrap().count(), 1);
    assert!(!b.dir.join("evil.txt").exists());
    // Стиснуті нулі, що розгортаються в більше за дозволене
    let bomb = zip(&[("pins/x", &vec![0u8; 3 << 20])]);
    assert!(bomb.len() < 1 << 20);
    assert!(save::extract_to(Cursor::new(bomb), "pins/", &to, 1 << 20).is_err());
    assert!(std::fs::metadata(to.join("pins/x")).unwrap().len() <= 1 << 20);
}
#[test]
fn broken_files_are_refused() {
    let b = sandbox();
    let f = b.dir.join("x.wtsave");
    let long = format!("{{\"app\":\"WinTweaker\",\"x\":\"{}\"}}", "я".repeat(9 << 20));
    let good = zip(&[("profile.json", hostile().to_string().as_bytes())]);
    for (why, bytes) in [
        ("порожній", vec![]),
        ("не архів", b"MZ hello".to_vec()),
        ("обрізаний", good[..good.len() / 2].to_vec()),
        ("без опису", zip(&[("a", b"b")])),
        ("не JSON", zip(&[("profile.json", b"{\"app\":")])),
        ("чужий", zip(&[("profile.json", b"{\"app\":\"Other\"}")])),
        ("новіший", zip(&[("profile.json", b"{\"app\":\"WinTweaker\",\"format\":3}")])),
        ("завеликий", zip(&[("profile.json", long.as_bytes())])),
    ] {
        std::fs::write(&f, bytes).unwrap();
        assert!(save::read(&f).is_err(), "{why}");
    }
}
#[test]
fn old_profiles_open() {
    let b = sandbox();
    let f = b.dir.join("старий.json");
    std::fs::write(&f, "\u{feff}{\"app\":\"WinTweaker\",\"tweaks\":[\"o_nagle\",\"немає\"]}").unwrap();
    let p = save::read(&f).unwrap();
    assert_eq!(p.parts, ["tweaks"]);
    assert_eq!(p.tweaks[0], "o_nagle");
}
#[test]
fn hostile_pins_and_state() {
    let b = sandbox();
    let f = b.dir.join("p.wtsave");
    let j = json!({"app": "WinTweaker", "format": 2, "parts": ["pins"]}).to_string();
    std::fs::write(&f, zip(&[("profile.json", j.as_bytes()), ("pins/evil.lnk", b"1"), ("pins/good.lnk", b"2")])).unwrap();
    let p = save::read(&f).unwrap();
    let mut r = Run { p: &p, pass: String::new(), by_tweaks: false, after_drivers: false, wait_net: false, notes: vec![] };
    r.part(&b.ctx, "pins", &Step::silent()).unwrap();
    let to = b.dir.join("roam").join(save::PINS);
    assert!(to.join("good.lnk").exists() && !to.join("evil.lnk").exists());
    // Запис стану, який міг підмінити хтось у портативній теці
    b.ctx.state().saved.insert("restore".into(), json!({"t": "", "reg": [{"p": "HKLM\\SOFTWARE\\Evil\\X", "n": "a", "k": "String", "v": "calc"}, {"p": "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run", "n": "a", "k": "String", "v": "calc"}]}));
    restore::undo(&b.ctx).unwrap();
    assert!(!dump(&b).keys().any(|k| k.contains("Evil") || k.contains("Run|")));
}
/// Скасування йде в тому порядку, у якому міняли
#[test]
fn revert_all_order() {
    use wt_core::{engine, tweaks::ALL};
    let b = sandbox();
    let t = ALL
        .iter()
        .find(|t| !t.special && t.svc.is_empty() && t.tasks.is_empty() && t.keep.is_empty() && t.reg.len() == 1 && t.reg[0].path == MOUSE)
        .or_else(|| ALL.iter().find(|t| !t.special && t.svc.is_empty() && t.tasks.is_empty() && t.keep.is_empty() && !t.reg.is_empty()))
        .unwrap();
    let was = dump(&b);
    engine::set(&b.ctx, t, true).unwrap();
    b.ctx.state().saved.insert("restore".into(), json!({"t": "2099-01-01 00:00", "reg": [{"p": MOUSE, "n": "MouseSpeed", "x": 1}]}));
    b.ctx.reg.set(MOUSE, "MouseSpeed", &Data::Str("2".into())).unwrap();
    assert!(engine::revert_all(&b.ctx, &ALL).is_empty());
    assert_eq!(was, dump(&b));
}
#[test]
fn vault_in_archive_needs_password() {
    let v = vault::lock("[]", "п").unwrap();
    assert_eq!(vault::unlock(&v, "інший"), None);
    assert_eq!(vault::unlock(&v[..40], "п"), None);
    assert_eq!(vault::unlock(&[], "п"), None);
}

#[test]
fn install_and_remove() {
    let b = sandbox();
    let p = Place { dir: b.dir.join("PF"), start: b.dir.join("a.lnk"), desk: b.dir.join("d.lnk"), data: b.dir.join("data") };
    std::fs::create_dir_all(&p.dir).unwrap();
    std::fs::create_dir_all(&p.data).unwrap();
    std::fs::write(p.dir.join("setup.exe"), "2.2").unwrap();
    let was = dump(&b);
    setup::install(&b.ctx.reg, &p, b"MZ1", true).unwrap();
    setup::install(&b.ctx.reg, &p, b"MZ22", true).unwrap();
    assert_eq!(std::fs::read(p.app()).unwrap(), b"MZ22");
    assert!(p.start.exists() && p.desk.exists() && !p.dir.join("setup.exe").exists());
    assert_eq!(setup::installed(&b.ctx.reg), setup::VERSION);
    setup::install(&b.ctx.reg, &p, b"MZ22", false).unwrap();
    assert!(!p.desk.exists());
    std::fs::write(p.dir.join("моє.txt"), "не чіпати").unwrap();
    std::fs::write(p.data.join("state-1.json"), "{}").unwrap();
    setup::uninstall(&b.ctx.reg, &p, true).unwrap();
    assert!(!p.app().exists() && !p.start.exists());
    assert!(p.dir.join("моє.txt").exists(), "чуже лишається");
    assert!(p.data.join("state-1.json").exists(), "записи іншої людини лишаються");
    assert_eq!(was, dump(&b));
    // Стара назва: програма, ярлики й записи зникають, чужий файл у теці лишається
    let (old, un) = (b.dir.join("WinTweaker"), r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\WinTweaker");
    std::fs::create_dir_all(&old).unwrap();
    for f in [old.join("WinTweaker.exe"), old.join("моє.txt"), b.dir.join("WinTweaker.lnk")] {
        std::fs::write(f, "2.2").unwrap();
    }
    b.ctx.reg.set(un, "DisplayVersion", &Data::Str("2.2".into())).unwrap();
    assert!(setup::installed(&b.ctx.reg) == "2.2" && p.has_desk());
    setup::install(&b.ctx.reg, &p, b"MZ3", true).unwrap();
    assert!(!old.join("WinTweaker.exe").exists() && old.join("моє.txt").exists() && !b.dir.join("WinTweaker.lnk").exists() && !b.ctx.reg.exists(un));
    assert_eq!(setup::installed(&b.ctx.reg), setup::VERSION);
    let d = setup::portable(&b.dir, b"MZ").unwrap();
    assert!(d.join("portable.txt").exists());
}
