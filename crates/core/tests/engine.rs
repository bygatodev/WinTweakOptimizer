//! «Увімкнути, вимкнути, порівняти» для кожного налаштування. Пише лише в HKCU\Software\WinTweaker-Test.
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use wt_core::engine::{self, St};
use wt_core::os::{Adapter, Os, Output, Scheme, Task};
use wt_core::reg::{Data, Reg};
use wt_core::state::State;
use wt_core::tweaks::{ALL, Tweak, lint};
use wt_core::{Ctx, Error, Result, Win};

const A: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
const B: &str = "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c";

#[derive(Default, Clone, PartialEq, Debug)]
struct Fake {
    tasks: BTreeMap<String, bool>,
    schemes: Vec<(String, String)>,
    active: String,
    power: BTreeMap<(String, String), (u32, u32)>,
    fw: Vec<String>,
    memcomp: bool,
    reserved: bool,
    f8: bool,
    /// Пристрої, яким заборонено будити
    nowake: Vec<String>,
    /// Служби, які Windows не дає міняти
    deny: Vec<String>,
}
struct FakeOs(Arc<Mutex<Fake>>, Reg);
impl Os for FakeOs {
    fn adapters(&self) -> Vec<Adapter> {
        vec![Adapter { guid: "{A}".into(), name: "Ethernet".into(), index: 1, up: true, physical: true, ..Default::default() }]
    }
    fn dns_set(&self, a: &Adapter, v4: &str, v6: &str) -> Result<()> {
        for (r, v) in [("Tcpip", v4), ("Tcpip6", v6)] {
            let k = format!(r"{}\{r}\Parameters\Interfaces\{}", engine::SVC, a.guid);
            self.1.set(&k, "NameServer", &Data::Str(v.into()))?;
        }
        Ok(())
    }
    fn recycle(&self, p: &std::path::Path) -> Result<()> {
        if p.is_dir() {
            std::fs::remove_dir_all(p)?
        } else {
            std::fs::remove_file(p)?
        }
        Ok(())
    }
    fn startup_tasks(&self) -> Vec<(Task, String)> {
        vec![(Task { path: r"\Моє\Старт".into(), enabled: self.0.lock().unwrap().tasks.get(r"\Моє\Старт").copied().unwrap_or(true) }, "a.exe".into())]
    }
    fn svc_config(&self, name: &str, mode: &str) -> Result<()> {
        if self.0.lock().unwrap().deny.iter().any(|d| d == name) {
            return Err(Error::new("відмовлено"));
        }
        let k = format!("{}\\{name}", engine::SVC);
        let n = match mode {
            "disabled" => 4,
            "demand" => 3,
            _ => 2,
        };
        // Так само відповідає Windows: служба з групи завантаження відкладеною бути не може
        if mode == "delayed-auto" && self.1.text(&k, "Group").is_some_and(|g| !g.is_empty()) {
            return Err(Error::new("The parameter is incorrect."));
        }
        self.1.set(&k, "Start", &Data::Dword(n))?;
        if n == 2 { self.1.set(&k, "DelayedAutostart", &Data::Dword((mode == "delayed-auto") as u32)) } else { Ok(()) }
    }
    fn svc_stop(&self, _: &str) {}
    fn svc_halt(&self, _: &str) -> Result<Vec<String>> {
        Ok(vec![])
    }
    fn svc_start(&self, _: &str) -> Result<()> {
        Ok(())
    }
    fn tasks(&self, spec: &str) -> Vec<Task> {
        let f = self.0.lock().unwrap();
        f.tasks
            .iter()
            .filter(|(k, _)| match spec.strip_suffix('*') {
                Some(h) => k.starts_with(h),
                None => *k == spec,
            })
            .map(|(k, e)| Task { path: k.clone(), enabled: *e })
            .collect()
    }
    fn task_enable(&self, path: &str, on: bool) -> Result<()> {
        self.0.lock().unwrap().tasks.insert(path.into(), on);
        Ok(())
    }
    fn schemes(&self) -> Vec<Scheme> {
        let f = self.0.lock().unwrap();
        f.schemes.iter().map(|(g, n)| Scheme { guid: g.clone(), name: n.clone(), active: *g == f.active }).collect()
    }
    fn power_get(&self, scheme: &str, _: &str, item: &str) -> Option<(u32, u32)> {
        Some(*self.0.lock().unwrap().power.get(&(scheme.into(), item.into())).unwrap_or(&(77, 55)))
    }
    fn power_set(&self, scheme: &str, sub: &str, item: &str, ac: Option<u32>, dc: Option<u32>) -> Result<()> {
        let was = self.power_get(scheme, sub, item).unwrap();
        self.0.lock().unwrap().power.insert((scheme.into(), item.into()), (ac.unwrap_or(was.0), dc.unwrap_or(was.1)));
        Ok(())
    }
    fn power_activate(&self, scheme: &str) -> Result<()> {
        self.0.lock().unwrap().active = scheme.into();
        Ok(())
    }
    fn power_clone(&self, _: &str, name: &str) -> Result<String> {
        let g = "11111111-2222-3333-4444-555555555555".to_string();
        self.0.lock().unwrap().schemes.push((g.clone(), name.into()));
        Ok(g)
    }
    fn power_delete(&self, scheme: &str) -> Result<()> {
        self.0.lock().unwrap().schemes.retain(|s| s.0 != scheme);
        Ok(())
    }
    fn tool(&self, exe: &str, args: &[&str]) -> Result<Output> {
        let ok = |out: &str| Ok(Output { code: 0, out: out.into() });
        match (exe, args) {
            ("powercfg.exe", ["/hibernate", m]) => {
                self.1.set(r"HKLM\SYSTEM\CurrentControlSet\Control\Power", "HibernateEnabled", &Data::Dword((*m == "on") as u32))?;
                ok("")
            }
            ("bcdedit.exe", ["/enum", ..]) => ok(if self.0.lock().unwrap().f8 { "bootmenupolicy          Legacy" } else { "bootmenupolicy          Standard" }),
            ("bcdedit.exe", ["/set", .., m]) => {
                self.0.lock().unwrap().f8 = *m == "Legacy";
                ok("")
            }
            ("fsutil.exe", _) => {
                self.1.set(r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem", "DisableDeleteNotification", &Data::Dword(0))?;
                ok("")
            }
            ("ipconfig.exe", _) => ok(""),
            ("powercfg.exe", ["/devicequery", "wake_armed"]) => {
                let f = self.0.lock().unwrap();
                ok(&["Миша", "Клавіатура"].iter().filter(|d| !f.nowake.contains(&d.to_string())).map(|d| format!("{d}\r\n")).collect::<String>())
            }
            ("powercfg.exe", ["/devicequery", _]) => ok("Миша\r\nКлавіатура\r\n"),
            ("powercfg.exe", ["/devicedisablewake", d]) => {
                self.0.lock().unwrap().nowake.push(d.to_string());
                ok("")
            }
            ("powercfg.exe", ["/deviceenablewake", d]) => {
                self.0.lock().unwrap().nowake.retain(|x| x != d);
                ok("")
            }
            ("powercfg.exe", [_]) => ok("слова Windows"),
            ("reg.exe", ["export", _, f, ..]) => {
                std::fs::write(f, "копія").unwrap();
                ok("")
            }
            ("sc.exe", ["delete", n]) => {
                self.1.delete_tree(&format!("{}\\{n}", engine::SVC))?;
                ok("")
            }
            _ => panic!("незнайома програма {exe} {args:?}"),
        }
    }
    fn script(&self, code: &str, _: &[(&str, &str)]) -> Result<Output> {
        let mut f = self.0.lock().unwrap();
        let out = match code {
            c if c.starts_with("Disable-MMAgent") => {
                f.memcomp = false;
                ""
            }
            c if c.starts_with("Enable-MMAgent") => {
                f.memcomp = true;
                ""
            }
            c if c.contains("Get-MMAgent") => {
                if f.memcomp {
                    "True"
                } else {
                    "False"
                }
            }
            c if c.contains("-State Disabled") => {
                f.reserved = false;
                ""
            }
            c if c.contains("-State Enabled") => {
                f.reserved = true;
                ""
            }
            c if c.contains("ReservedStorageState") => {
                if f.reserved {
                    "Enabled"
                } else {
                    "Disabled"
                }
            }
            _ => panic!("незнайомий сценарій {code}"),
        };
        Ok(Output { code: 0, out: out.into() })
    }
    fn tool_step(&self, exe: &str, args: &[&str], _: &wt_core::Step) -> Result<Output> {
        self.tool(exe, args)
    }
    fn script_step(&self, code: &str, vars: &[(&str, &str)], _: &wt_core::Step) -> Result<Output> {
        self.script(code, vars)
    }
    fn wallpaper(&self, _: &str) {}
    fn link(&self, _: &std::path::Path) -> Option<(String, String)> {
        None
    }
    fn kill(&self, _: &str) {}
    fn notify(&self, _: &str) {}
    fn memory(&self) -> u64 {
        16 << 30
    }
    fn fw_on(&self, rule: &str) -> bool {
        self.0.lock().unwrap().fw.iter().any(|r| r == rule)
    }
    fn fw_block(&self, rule: &str, _: &str, _: &str) -> Result<()> {
        self.0.lock().unwrap().fw.push(rule.into());
        Ok(())
    }
    fn fw_remove(&self, rule: &str) -> Result<()> {
        self.0.lock().unwrap().fw.retain(|r| r != rule);
        Ok(())
    }
}

struct Box_ {
    ctx: Ctx,
    os: Arc<Mutex<Fake>>,
    dir: PathBuf,
    key: String,
}
impl Drop for Box_ {
    fn drop(&mut self) {
        // Гілка своя, з номером процесу: чужого тут немає
        let _ = Reg::new(None).delete_tree(&format!("HKCU\\{}", self.key));
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
fn sandbox() -> Box_ {
    static N: AtomicU32 = AtomicU32::new(0);
    let tag = format!("r{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst));
    let key = format!("Software\\WinTweaker-Test\\{tag}");
    let dir = std::env::temp_dir().join(format!("wt-test-{tag}"));
    std::fs::create_dir_all(&dir).unwrap();
    // Тимчасова тека буває записана коротким імʼям: C:\Users\RUNNER~1
    let dir = wt_core::clean::real_path(&dir).map_or(dir, Into::into);
    let reg = Reg::test(&key);
    let mut f = Fake { schemes: vec![(A.into(), "Збалансована".into()), (B.into(), "Висока".into())], active: A.into(), memcomp: true, reserved: true, ..Default::default() };
    for t in ALL.iter() {
        for s in &t.svc {
            let n = match s.default.as_str() {
                "demand" => 3,
                "disabled" => 4,
                _ => 2,
            };
            reg.set(&format!("{}\\{}", engine::SVC, s.name), "Start", &Data::Dword(n)).unwrap();
        }
        for k in &t.tasks {
            f.tasks.insert(k.replace('*', "проба"), true);
        }
    }
    let set = |k: &str, n: &str, d: Data| reg.set(k, n, &d).unwrap();
    use wt_core::special::{NBT, NIC, TCP};
    set(&format!("{NIC}\\0001"), "Characteristics", Data::Dword(0x84));
    set(&format!("{NIC}\\0001"), "*EEE", Data::Str("1".into()));
    set(&format!("{NIC}\\0002"), "Characteristics", Data::Dword(0x29));
    set(&format!("{TCP}\\{{a}}"), "DhcpIPAddress", Data::Str("192.0.2.5".into()));
    set(&format!("{NBT}\\Tcpip_{{a}}"), "NetbiosOptions", Data::Dword(1));
    for n in ["iphlpsvc", "LanmanServer", "TrkWks"] {
        set(&format!("{}\\{n}", engine::SVC), "Start", Data::Dword(2));
    }
    set(r"HKLM\SYSTEM\CurrentControlSet\Control", "SvcHostSplitThresholdInKB", Data::Dword(3670016));
    let os = Arc::new(Mutex::new(f));
    let win = Win { build: 26200, ubr: 1, version: "25H2".into(), home: false };
    let state = State { file: dir.join("state.json"), ..Default::default() };
    let ctx =
        Ctx::new(reg.clone(), Box::new(FakeOs(os.clone(), reg)), win, Default::default(), dir.clone(), r"C:\Program Files\WinTweakOptimizer\WinTweakOptimizer.exe".into(), dir.join("log.txt"), state);
    Box_ { ctx, os, dir, key }
}
/// Увесь підставний реєстр: шлях, назва, значення
fn dump(b: &Box_) -> BTreeMap<String, Option<Data>> {
    fn walk(r: &Reg, p: &str, out: &mut BTreeMap<String, Option<Data>>) {
        for n in r.values(p) {
            out.insert(format!("{p}|{n}"), r.get(p, &n));
        }
        for k in r.subkeys(p) {
            walk(r, &format!("{p}\\{k}"), out);
        }
    }
    let mut m = BTreeMap::new();
    walk(&Reg::new(None), &format!("HKCU\\{}", b.key), &mut m);
    m
}
fn tw(id: &str) -> &'static Tweak {
    ALL.iter().find(|t| t.id == id).unwrap()
}
/// Значення того самого типу, але не «увімкнене» й не звичайне
fn alien(d: &Data) -> Data {
    match d {
        Data::Dword(n) => Data::Dword(n.wrapping_add(91)),
        Data::Qword(n) => Data::Qword(n.wrapping_add(91)),
        Data::Str(s) => Data::Str(format!("{s}~моє")),
        Data::Expand(s) => Data::Expand(format!("{s}~моє")),
        Data::Multi(_) => Data::Multi(vec!["моє".into(), "друге".into()]),
        Data::Bin(b) => Data::Bin([b.as_slice(), &[9]].concat()),
    }
}

#[test]
fn data_is_sound() {
    let bad = lint();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert_eq!(ALL.len(), 242);
}

/// Було порожньо і були власні значення: після вимикання все точнісінько як до нас
#[test]
fn every_tweak_round_trips() {
    // Частинами й водночас: у кожної своя гілка
    std::thread::scope(|s| {
        for part in 0..8 {
            s.spawn(move || round_trip(part % 4, part >= 4));
        }
    });
}
fn round_trip(part: usize, own: bool) {
    let mut bad = vec![];
    let b = sandbox();
    {
        for t in ALL.iter().skip(part).step_by(4).filter(|t| t.keep.is_empty()) {
            for r in &t.reg {
                if own { b.ctx.reg.set(&r.path, &r.name, &alien(&r.on)).unwrap() } else { b.ctx.reg.delete(&r.path, &r.name).unwrap() }
            }
            let (was, os) = (dump(&b), b.os.lock().unwrap().clone());
            if let Err(e) = engine::set(&b.ctx, t, true) {
                bad.push(format!("{} увімкнути: {e}", t.id));
            }
            let st = engine::test(&b.ctx, t);
            if st != St::On && !(t.later || st == St::None) {
                bad.push(format!("{}: після вмикання {st:?}", t.id));
            }
            if let Err(e) = engine::set(&b.ctx, t, false) {
                bad.push(format!("{} вимкнути: {e}", t.id));
            }
            // Ці повертають не попереднє, а звичайне для Windows: окремі тести нижче
            if t.special {
                if !["ssd_trim", "u_dupdrives", "u_3d"].contains(&t.id.as_str()) && engine::test(&b.ctx, t) == St::On {
                    bad.push(format!("{}: лишився увімкненим", t.id));
                }
            } else {
                let now = dump(&b);
                for k in was.keys().chain(now.keys()) {
                    if was.get(k) != now.get(k) && !k.ends_with("|DelayedAutostart") {
                        bad.push(format!("{}: {k}: було {:?}, стало {:?}", t.id, was.get(k), now.get(k)));
                    }
                }
                if *b.os.lock().unwrap() != os {
                    bad.push(format!("{}: завдання чи живлення не повернулися", t.id));
                }
            }
            if b.ctx.state().tweaks.contains_key(&t.id) {
                bad.push(format!("{}: запис лишився", t.id));
            }
        }
    }
    assert!(b.ctx.state().saved.is_empty(), "лишилося: {:?}", b.ctx.state().saved);
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn special_values_come_back() {
    use wt_core::special::{NBT, NIC, TCP};
    let b = sandbox();
    let r = &b.ctx.reg;
    for id in ["n_netbios", "o_nagle", "n_nicsleep", "n_eee", "o_svchost", "r_delayed"] {
        engine::set(&b.ctx, tw(id), true).unwrap();
    }
    assert_eq!(r.dword(&format!("{NIC}\\0002"), "PnPCapabilities"), None, "не фізична карта");
    assert!(engine::revert_all(&b.ctx, &ALL).is_empty());
    assert_eq!(r.dword(&format!("{NBT}\\Tcpip_{{a}}"), "NetbiosOptions"), Some(1));
    assert_eq!(r.get(&format!("{TCP}\\{{a}}"), "TcpAckFrequency"), None);
    assert_eq!(r.get(&format!("{NIC}\\0001"), "PnPCapabilities"), None);
    assert_eq!(r.text(&format!("{NIC}\\0001"), "*EEE").as_deref(), Some("1"));
    assert_eq!(engine::svc_mode(&b.ctx, "iphlpsvc"), Some("auto"));
}

#[test]
fn grouped_services_are_not_delayed() {
    let b = sandbox();
    b.ctx.reg.set(&format!("{}\\Spooler", engine::SVC), "Group", &Data::Str("SpoolerGroup".into())).unwrap();
    b.ctx.reg.set(&format!("{}\\Spooler", engine::SVC), "Start", &Data::Dword(2)).unwrap();
    let t = tw("r_delayed");
    engine::set(&b.ctx, t, true).unwrap();
    assert_eq!(engine::test(&b.ctx, t), St::On);
    assert_eq!((engine::svc_mode(&b.ctx, "Spooler"), engine::svc_mode(&b.ctx, "iphlpsvc")), (Some("auto"), Some("delayed-auto")));
    engine::set(&b.ctx, t, false).unwrap();
    assert_eq!(engine::svc_mode(&b.ctx, "iphlpsvc"), Some("auto"));
}

/// Схему змінили між вмиканням і вимиканням: кожна дістає своє
#[test]
fn power_is_kept_per_scheme() {
    let b = sandbox();
    let t = tw("r_disk");
    engine::set(&b.ctx, t, true).unwrap();
    b.os.lock().unwrap().active = B.into();
    b.os.lock().unwrap().power.insert((B.into(), "DISKIDLE".into()), (5, 6));
    engine::set(&b.ctx, t, true).unwrap();
    engine::set(&b.ctx, t, false).unwrap();
    let f = b.os.lock().unwrap();
    assert_eq!(f.power[&(A.to_string(), "DISKIDLE".to_string())], (77, 55));
    assert_eq!(f.power[&(B.to_string(), "DISKIDLE".to_string())], (5, 6));
}

#[test]
fn second_enable_keeps_first_record() {
    let b = sandbox();
    let t = ALL.iter().find(|t| !t.special && t.reg.len() == 1 && t.svc.is_empty() && t.keep.is_empty()).unwrap();
    let r = &t.reg[0];
    b.ctx.reg.set(&r.path, &r.name, &alien(&r.on)).unwrap();
    engine::set(&b.ctx, t, true).unwrap();
    engine::set(&b.ctx, t, true).unwrap();
    engine::set(&b.ctx, t, false).unwrap();
    assert_eq!(b.ctx.reg.get(&r.path, &r.name), Some(alien(&r.on)));
}

/// Windows не дала вернути службу: запис має лишитися, щоб спробувати ще раз
#[test]
fn failed_revert_keeps_record() {
    let b = sandbox();
    let t = ALL.iter().find(|t| t.cat == "services" && t.svc.len() == 1 && t.svc[0].default == "demand" && t.keep.is_empty()).unwrap();
    engine::set(&b.ctx, t, true).unwrap();
    b.os.lock().unwrap().deny.push(t.svc[0].name.clone());
    assert!(engine::set(&b.ctx, t, false).is_err());
    assert!(b.ctx.state().tweaks.contains_key(&t.id));
    b.os.lock().unwrap().deny.clear();
    engine::set(&b.ctx, t, false).unwrap();
    assert_eq!(engine::svc_mode(&b.ctx, &t.svc[0].name), Some("demand"));
}

#[test]
fn dns_comes_back() {
    use wt_core::dns;
    let b = sandbox();
    let k = format!(r"{}\Tcpip\Parameters\Interfaces\{{A}}", engine::SVC);
    b.ctx.reg.set(&k, "NameServer", &Data::Str("192.0.2.1,192.0.2.2".into())).unwrap();
    let doh = r"HKLM\SYSTEM\CurrentControlSet\Services\Dnscache\InterfaceSpecificParameters\{A}\DohInterfaceSettings\Doh\192.0.2.1";
    b.ctx.reg.set(doh, "DohFlags", &Data::Qword(1)).unwrap();
    b.ctx.reg.set(doh, "DohTemplate", &Data::Str("https://мій/dns".into())).unwrap();
    let was = dump(&b);
    dns::set_kit(&b.ctx, "cf", true).unwrap();
    assert!(dns::encrypted(&b.ctx, "{A}"));
    assert_eq!(dns::kit_of(&dns::now(&b.ctx, false)[0]).unwrap().id, "cf");
    assert_eq!(b.ctx.reg.get(doh, "DohFlags"), None, "чужий запис прибрано");
    dns::set_kit(&b.ctx, "quad9", false).unwrap();
    assert!(!dns::encrypted(&b.ctx, "{A}"));
    dns::restore(&b.ctx).unwrap();
    let mut now = dump(&b);
    now.retain(|k, _| !k.contains("Tcpip6"));
    assert_eq!(was, now);
    assert!(b.ctx.state().saved.is_empty());
}
#[test]
fn startup_switches() {
    use wt_core::startup;
    let b = sandbox();
    b.ctx.reg.set(r"HKLM\Software\Microsoft\Windows\CurrentVersion\Run", "Програма", &Data::Str("a.exe".into())).unwrap();
    let all = startup::items(&b.ctx);
    assert_eq!(all.len(), 2, "{all:?}");
    for i in &all {
        assert!(i.on);
        startup::set_id(&b.ctx, &i.id, false).unwrap();
    }
    assert!(startup::items(&b.ctx).iter().all(|i| !i.on));
    startup::set_id(&b.ctx, &all[0].id, true).unwrap();
    assert!(startup::items(&b.ctx)[0].on);
    assert!(startup::set_id(&b.ctx, "вигадане", true).is_err());
}
#[test]
fn startup_store_and_gone() {
    use wt_core::startup;
    let b = sandbox();
    let k = r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData";
    let s = |p: &str, n: u32| b.ctx.reg.set(&format!(r"{k}\{p}\Start"), "State", &Data::Dword(n)).unwrap();
    s("Spot.Music_abc", 2);
    s("Office.Tool_abc", 3);
    b.ctx.reg.set(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "Зникла", &Data::Str(r#""C:\Немає\x.exe" -a"#.into())).unwrap();
    b.ctx.reg.set(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "Мережа", &Data::Str(r"\\сервер\x.exe".into())).unwrap();
    let all = startup::items(&b.ctx);
    let get = |n: &str| all.iter().find(|i| i.name == n).unwrap_or_else(|| panic!("{n}: {all:?}"));
    let m = get("Music");
    assert!(m.on && m.store);
    startup::set_id(&b.ctx, &m.id, false).unwrap();
    assert_eq!(b.ctx.reg.dword(&m.approved, "State"), Some(1));
    startup::set_id(&b.ctx, &m.id, true).unwrap();
    assert_eq!(b.ctx.reg.dword(&m.approved, "State"), Some(2));
    assert!(startup::set_id(&b.ctx, &get("Tool").id, true).is_err(), "політику не обходимо");
    assert!(startup::more(&b.ctx, get("Зникла")).gone);
    assert!(!startup::more(&b.ctx, get("Мережа")).gone, "до мережі не звертаємося");
}
/// Вибір, пауза, меню, сон: змінити, повернути, порівняти
#[test]
fn extras_come_back() {
    use wt_core::{extras, shellmenu};
    let mut b = sandbox();
    b.ctx.win.ubr = 9999;
    let r = &b.ctx.reg;
    let adv = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
    r.set(adv, "TaskbarLocation", &Data::Dword(1)).unwrap();
    r.set(r"HKLM\SOFTWARE\Microsoft\WindowsUpdate\UX\Settings", "FlightSettingsMaxPauseDays", &Data::Dword(20)).unwrap();
    r.set(r"HKCU\Software\Classes\*\shell\Моя дія\command", "", &Data::Str("notepad.exe %1".into())).unwrap();
    r.set(r"HKLM\SOFTWARE\Classes\Directory\shell\runas\command", "", &Data::Str(r#"cmd.exe /c takeown /f "%1" /r /d y"#.into())).unwrap();
    r.set(r"HKLM\SOFTWARE\Classes\exefile\shell\runas\command", "", &Data::Str("%1".into())).unwrap();
    r.set(r"HKLM\SOFTWARE\Classes\*\shellex\ContextMenuHandlers\Архів", "", &Data::Str("{23170F69-40C1-278A-1000-000100020000}".into())).unwrap();
    let was = dump(&b);
    let c = &b.ctx;
    let pos = |id: &str| extras::choices(c).into_iter().find(|x| x.0.id == id).unwrap().1;
    assert_eq!((pos("taskpos"), pos("startall")), (1, 0));
    extras::choose(c, "taskpos", 2).unwrap();
    extras::choose(c, "taskpos", 3).unwrap();
    assert_eq!(pos("taskpos"), 3);
    assert!(extras::choose(c, "taskpos", 9).is_err() && extras::choose(c, "вигадане", 0).is_err());
    assert_eq!(extras::paused(c), "");
    assert!(extras::pause(c, 1000).is_err());
    extras::pause(c, 90).unwrap();
    assert_eq!(extras::paused(c).len(), 10);

    let m = shellmenu::list(c);
    assert_eq!(m.len(), 3, "{m:?}");
    assert!(m.iter().any(|e| e.bad && e.place == "Теки"), "команду, що псує права, не позначено");
    for e in &m {
        shellmenu::set(c, &e.id, false).unwrap();
    }
    assert!(shellmenu::list(c).iter().all(|e| !e.on));
    shellmenu::set(c, &m[0].id, true).unwrap();
    assert!(shellmenu::set(c, r"HKLM\SOFTWARE\Classes\exefile\shell\runas", false).is_err(), "запуск від адміністратора не чіпаємо");

    extras::wake_set(c, "Миша", false).unwrap();
    assert!(extras::wake_set(c, "Чужий пристрій", false).is_err());
    let w = extras::wake(c).unwrap();
    assert_eq!((w.on, w.off), (vec!["Клавіатура".to_string()], vec!["Миша".to_string()]));

    assert_eq!(extras::undos(c).len(), 5, "{:?}", extras::undos(c));
    assert!(engine::revert_all(c, &ALL).is_empty());
    assert_eq!(was, dump(&b));
    assert!(b.os.lock().unwrap().nowake.is_empty() && b.ctx.state().saved.is_empty(), "{:?}", b.ctx.state().saved);
    // Зняти паузу, якої раніше не було, означає оновлюватися далі
    extras::pause(&b.ctx, 7).unwrap();
    extras::pause(&b.ctx, 0).unwrap();
    assert_eq!(was, dump(&b));
    assert!(extras::history(&b.ctx, 100).iter().any(|h| h.1.contains("Паузу оновлень знято")));
}
/// Нових Пуску й панелі на старішій збірці немає
#[test]
fn autumn_only() {
    let b = sandbox();
    assert!(wt_core::extras::choices(&b.ctx).iter().all(|c| c.0.id != "taskpos"));
    assert!(!wt_core::tweaks::for_this_pc(&b.ctx).iter().any(|t| t.autumn));
}
/// Хвости: своє знайти, чужого й спільного не торкнутися
#[test]
fn leftovers_only_own() {
    use wt_core::apps;
    use wt_core::leftovers::{self, Kind, Left};
    let mut b = sandbox();
    let top = b.dir.join("диск");
    b.ctx.data = top.join("ProgramData").join("WinTweakOptimizer");
    b.ctx.user.home = top.join("Я");
    b.ctx.user.local = b.ctx.user.home.join(r"AppData\Local");
    b.ctx.user.roam = b.ctx.user.home.join(r"AppData\Roaming");
    let (local, roam, data) = (b.ctx.user.local.clone(), b.ctx.user.roam.clone(), top.join("ProgramData"));
    let app = local.join(r"Programs\Проба Плюс");
    for d in [app.clone(), roam.join("Проба Плюс"), data.join(r"Фірма\Проба Плюс"), data.join(r"Фірма\Інша програма"), local.join("Проба"), local.join("Сусід"), local.join("Microsoft")]
    {
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.txt"), "12345").unwrap();
    }
    let r = &b.ctx.reg;
    let un = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall";
    let reg = |k: &str, name: &str, dir: &std::path::Path| {
        let k = format!(r"{un}\{k}");
        r.set(&k, "DisplayName", &Data::Str(name.into())).unwrap();
        r.set(&k, "Publisher", &Data::Str("Фірма, Inc.".into())).unwrap();
        r.set(&k, "InstallLocation", &Data::Str(dir.display().to_string())).unwrap();
        r.set(&k, "UninstallString", &Data::Str(format!("\"{}\\unins.exe\"", dir.display()))).unwrap();
    };
    reg("p", "Проба Плюс 2.1 (x64)", &app);
    reg("s", "Сусід", &local.join("Сусід"));
    for k in [r"HKCU\Software\Проба Плюс", r"HKCU\Software\Фірма\Проба Плюс", r"HKCU\Software\Фірма\Інша програма", r"HKCU\Software\Проба"] {
        r.set(k, "x", &Data::Dword(1)).unwrap();
    }
    let run = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    r.set(run, "Проба", &Data::Str(format!("\"{}\\p.exe\" -a", app.display()))).unwrap();
    r.set(run, "Сусід", &Data::Str(format!("\"{}\\s.exe\"", local.join("Сусід").display()))).unwrap();
    r.set(&format!("{}\\ProbaSvc", engine::SVC), "ImagePath", &Data::Str(format!("\"{}\\svc.exe\"", app.display()))).unwrap();

    let a = apps::programs(&b.ctx).into_iter().find(|a| a.name.starts_with("Проба")).unwrap();
    assert!(a.broken, "деінсталятора немає, а запис здається справним");
    let s = leftovers::snap(&b.ctx, &a);
    assert_eq!(s.dir.as_deref(), Some(app.as_path()));
    assert!(leftovers::still(&b.ctx, &s));
    let found = leftovers::scan(&b.ctx, &s, &wt_core::Step::silent()).unwrap();
    let of = |k: Kind| found.iter().filter(|l| l.kind == k).map(|l| l.path.clone()).collect::<Vec<_>>();
    let mut dirs = of(Kind::Folder);
    dirs.sort();
    let mut want: Vec<String> = [app.clone(), roam.join("Проба Плюс"), data.join(r"Фірма\Проба Плюс")].iter().map(|p| p.display().to_string()).collect();
    want.sort();
    assert_eq!(dirs, want);
    let mut keys = of(Kind::Key);
    keys.sort();
    let mut want = vec![format!(r"{un}\p"), r"HKCU\Software\Проба Плюс".to_string(), r"HKCU\Software\Фірма\Проба Плюс".to_string()];
    want.sort();
    assert_eq!(keys, want);
    assert_eq!((of(Kind::Value).len(), of(Kind::Service)), (1, vec!["ProbaSvc".to_string()]));

    // Підкладене в перелік теж не пройде
    let mut all = found.clone();
    let evil = |kind, path: String| Left { kind, path, value: String::new(), sure: true, data: false, bytes: 0 };
    all.push(evil(Kind::Folder, b.ctx.user.home.display().to_string()));
    all.push(evil(Kind::Folder, local.join("Microsoft").display().to_string()));
    all.push(evil(Kind::Key, r"HKCU\Software\Microsoft".into()));
    let copy = b.dir.join("копія");
    let (n, bad) = leftovers::remove(&b.ctx, &s, &all, &copy, &wt_core::Step::silent()).unwrap();
    assert_eq!((n, bad.len()), (found.len(), 3), "{bad:?}");
    assert!(!app.exists() && !roam.join("Проба Плюс").exists());
    for d in [data.join(r"Фірма\Інша програма"), local.join("Проба"), local.join("Сусід"), local.join("Microsoft")] {
        assert!(d.join("a.txt").is_file(), "зачеплено чуже: {}", d.display());
    }
    assert!(r.exists(r"HKCU\Software\Фірма\Інша програма") && r.exists(r"HKCU\Software\Проба") && r.text(run, "Сусід").is_some() && r.text(run, "Проба").is_none());
    assert_eq!(std::fs::read_dir(&copy).unwrap().count(), 5, "копія кожної гілки й служби");
    assert!(leftovers::scan(&b.ctx, &s, &wt_core::Step::silent()).unwrap().is_empty());

    // Деінсталятором служить чужа програма, як Chrome для вебзастосунків: її теки не чіпаємо
    let r = &b.ctx.reg;
    let put = |k: &str, name: &str, cmd: &str| {
        r.set(&format!(r"{un}\{k}"), "DisplayName", &Data::Str(name.into())).unwrap();
        r.set(&format!(r"{un}\{k}"), "UninstallString", &Data::Str(cmd.into())).unwrap();
    };
    let sus = local.join("Сусід");
    std::fs::write(sus.join("s.exe"), "").unwrap();
    put("web", "Вебзастосунок", &format!("\"{}\" --uninstall-app", sus.join("s.exe").display()));
    // Диска немає зовсім: програма не зникла, її просто не видно
    put("off", "На іншому диску", r#""Q:\Гра\unins.exe""#);
    let all = apps::programs(&b.ctx);
    let get = |n: &str| all.iter().find(|a| a.name == n).unwrap();
    assert!(!get("На іншому диску").broken);
    let web = leftovers::snap(&b.ctx, get("Вебзастосунок"));
    assert_eq!(web.dir, None, "за теку програми видано чужу");
    let l = leftovers::scan(&b.ctx, &web, &wt_core::Step::silent()).unwrap();
    assert!(l.len() == 1 && l[0].kind == Kind::Key, "{l:?}");
    // Однакові назви: лише власний запис, за назвою нічого
    put("t1", "Двійник 1.0", r"C:\немає\a.exe");
    put("t2", "Двійник 2.0", r"C:\немає\b.exe");
    std::fs::create_dir_all(local.join("Двійник")).unwrap();
    let all = apps::programs(&b.ctx);
    let t = leftovers::snap(&b.ctx, all.iter().find(|a| a.name == "Двійник 1.0").unwrap());
    let l = leftovers::scan(&b.ctx, &t, &wt_core::Step::silent()).unwrap();
    assert!(l.len() == 1 && l[0].path.ends_with("t1"), "{l:?}");
}
/// Після листопада 2026 одного старого ключа замало: такий перемикач показуємо вимкненим, щоб його ввімкнули знову
#[test]
fn classic_menu_needs_both_keys() {
    let b = sandbox();
    let t = ALL.iter().find(|t| t.id == "c_classic").unwrap();
    let old = r"HKCU\Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}";
    b.ctx.reg.set(&format!(r"{old}\InprocServer32"), "", &Data::Str(String::new())).unwrap();
    assert_ne!(engine::test(&b.ctx, t), St::On);
    engine::set(&b.ctx, t, true).unwrap();
    assert_eq!(engine::test(&b.ctx, t), St::On);
    engine::set(&b.ctx, t, false).unwrap();
    assert_ne!(engine::test(&b.ctx, t), St::On);
    assert!(!b.ctx.reg.exists(old));
}
/// Не вдалося записати попереднє: Windows не чіпаємо
#[test]
fn no_record_no_change() {
    let b = sandbox();
    let t = ALL.iter().find(|t| !t.special && !t.reg.is_empty() && t.keep.is_empty()).unwrap();
    b.ctx.state().file = b.dir.join("немає").join("state.json");
    let was = dump(&b);
    assert!(engine::set(&b.ctx, t, true).is_err());
    assert_eq!(was, dump(&b));
}

/// Записи 2.x у всіх їхніх виглядах
#[test]
fn reads_old_state() {
    let s = State::parse(
        "\u{feff}{\"tweaks\":{\"a\":{\"t\":\"2026-01-01 10:00\",\"reg\":{\"p\":\"HKCU\\\\X\",\"n\":\"Y\",\"k\":\"DWord\",\"v\":-2147483647},\"svc\":null,\"tsk\":\"\\\\T\"},\
         \"b\":{\"t\":\"\",\"reg\":{\"value\":[{\"p\":\"HKCU\\\\X\",\"n\":\"Z\",\"x\":1}],\"Count\":1},\"svc\":[{\"n\":\"S\",\"m\":\"demand\"}],\"tsk\":[],\"full\":0},\
         \"c\":{\"svc\":[{\"n\":\"S\",\"m\":\"& calc\"}]}},\"saved\":{\"plan\":\"x\",\"нове\":[1]},\"opts\":{\"dirty\":3}}",
    )
    .unwrap();
    assert_eq!(s.tweaks["a"].reg[0].data("DWord"), Some(Data::Dword(0x8000_0001)));
    assert_eq!(s.tweaks["a"].tsk, ["\\T"]);
    assert!(s.tweaks["b"].reg[0].x);
    assert_eq!(s.dropped, ["c"]);
    assert_eq!(s.saved["нове"][0], 1);
    let again = State::parse(&serde_json::to_string(&s).unwrap()).unwrap();
    assert_eq!(again.tweaks, s.tweaks);
}

#[test]
fn broken_state_falls_back() {
    let b = sandbox();
    let f = b.dir.join("state.json");
    let mut s = State { file: f.clone(), ..Default::default() };
    s.save_opt("a", 1).unwrap();
    s.save_opt("a", 2).unwrap();
    std::fs::write(&f, "{\"tweaks\":").unwrap();
    let s = State::load(&f);
    assert_eq!(s.opts["a"], 1);
    assert!(!s.note.is_empty());
    std::fs::write(b.dir.join("state.json.prev"), "x").unwrap();
    assert!(State::load(&f).note.contains("доброї копії немає"));
}

#[test]
fn registry_types_survive() {
    let b = sandbox();
    for d in [
        Data::Dword(u32::MAX),
        Data::Qword(u64::MAX),
        Data::Str("ї ʼ 🙂".into()),
        Data::Str(String::new()),
        Data::Expand("%TEMP%\\а".into()),
        Data::Multi(vec!["а".into(), "б".into()]),
        Data::Multi(vec![]),
        Data::Bin(vec![0, 255, 7]),
        Data::Bin(vec![1; 5000]),
    ] {
        b.ctx.reg.set(r"HKLM\SOFTWARE\Т", "з", &d).unwrap();
        let got = b.ctx.reg.get(r"HKLM\SOFTWARE\Т", "з").unwrap();
        assert_eq!(got, d);
        assert_eq!(Data::from_json(d.kind(), &d.to_json()), Some(d));
    }
    assert!(b.ctx.reg.delete_tree(r"HKLM\SOFTWARE\Т").is_err(), "надто коротка гілка");
}
/// Пункти меню від WinTweaker переходять на нову команду поодинці, а прибраний не зʼявляється
#[test]
fn old_name_menu() {
    let b = sandbox();
    let r = &b.ctx.reg;
    let key = |n: &str| format!(r"HKLM\SOFTWARE\Classes\exefile\shell\{n}\command");
    let old = r#""C:\ProgramData\WinTweaker\WinTweaker.exe" --menu block "%1""#;
    r.set(&key("WT_BlockNet"), "", &Data::Str(old.into())).unwrap();
    wt_core::special::refresh_menu(&b.ctx).unwrap();
    let now = r.text(&key("WT_BlockNet"), "").unwrap();
    assert!(now.contains("WinTweakOptimizer.exe\" --menu block") && !now.contains("WinTweaker"), "{now}");
    assert!(!r.exists(&key("WT_UnblockNet")));
}
/// Записи WinTweaker переходять цілими, а на старому місці не лишається теки, яку може зайняти хтось інший
#[test]
fn old_name_data() {
    use wt_core::datadir::{adopt, prepare, safe};
    let b = sandbox();
    let (old, new) = (b.dir.join("WinTweaker"), b.dir.join("WinTweakOptimizer"));
    // Без прав адміністратора такої теки не створити
    if prepare(&old).is_err() || !safe(&old) {
        return;
    }
    std::fs::write(old.join("state-1.json"), "{1}").unwrap();
    assert!(adopt(&old, &new, || false).is_err() && old.join("state-1.json").exists() && !new.exists(), "програму відкрито: нічого не чіпаємо");
    assert!(adopt(&old, &new, || true).unwrap());
    assert_eq!(std::fs::read_to_string(new.join("state-1.json")).unwrap(), "{1}");
    assert!(safe(&new) && safe(&old) && std::fs::read_dir(&old).unwrap().next().is_none());
    assert!(!adopt(&old, &new, || true).unwrap(), "удруге переносити нічого");
}
