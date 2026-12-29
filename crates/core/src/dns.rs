//! DNS: вибір готового, шифрування (Windows 11), повернення саме того, що було.
use crate::engine::clear_saved;
use crate::os::Adapter;
use crate::reg::Data;
use crate::state::list;
use crate::{Ctx, Error, Result};
use serde_json::{Value, json};
use std::net::IpAddr;

pub struct Kit {
    pub id: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub v4: &'static [&'static str],
    pub v6: &'static [&'static str],
    pub doh: &'static str,
}
pub static KITS: [Kit; 5] = [
    Kit { id: "auto", name: "Як дає мережа", desc: "Адреси від роутера чи провайдера", v4: &[], v6: &[], doh: "" },
    Kit {
        id: "cf", name: "Cloudflare", desc: "Швидкий, 1.1.1.1", v4: &["1.1.1.1", "1.0.0.1"], v6: &["2606:4700:4700::1111", "2606:4700:4700::1001"], doh: "https://cloudflare-dns.com/dns-query"
    },
    Kit {
        id: "quad9", name: "Quad9", desc: "Не відкриває шкідливих сайтів, 9.9.9.9", v4: &["9.9.9.9", "149.112.112.112"], v6: &["2620:fe::fe", "2620:fe::9"], doh: "https://dns.quad9.net/dns-query"
    },
    Kit {
        id: "adguard",
        name: "AdGuard",
        desc: "Прибирає рекламу й стеження, 94.140.14.14",
        v4: &["94.140.14.14", "94.140.15.15"],
        v6: &["2a10:50c0::ad1:ff", "2a10:50c0::ad2:ff"],
        doh: "https://dns.adguard-dns.com/dns-query",
    },
    Kit {
        id: "google",
        name: "Google",
        desc: "Надійний, але веде журнали, 8.8.8.8",
        v4: &["8.8.8.8", "8.8.4.4"],
        v6: &["2001:4860:4860::8888", "2001:4860:4860::8844"],
        doh: "https://dns.google/dns-query",
    },
];
const TCP4: &str = r"HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces";
const TCP6: &str = r"HKLM\SYSTEM\CurrentControlSet\Services\Tcpip6\Parameters\Interfaces";
const DOH: &str = r"HKLM\SYSTEM\CurrentControlSet\Services\Dnscache\InterfaceSpecificParameters";

pub struct Now {
    pub a: Adapter,
    /// Вписане вручну
    pub v4: String,
    pub v6: String,
    /// Те, що дала мережа
    pub auto: String,
}
pub fn split(t: &str) -> Vec<IpAddr> {
    t.split([' ', ',', ';']).filter_map(|s| s.parse().ok()).collect()
}
pub fn now(ctx: &Ctx, all: bool) -> Vec<Now> {
    let get = |root: &str, g: &str, n: &str| ctx.reg.text(&format!("{root}\\{g}"), n).unwrap_or_default();
    ctx.os
        .adapters()
        .into_iter()
        .filter(|a| a.physical && (all || a.up))
        .map(|a| Now { v4: get(TCP4, &a.guid, "NameServer"), v6: get(TCP6, &a.guid, "NameServer"), auto: get(TCP4, &a.guid, "DhcpNameServer"), a })
        .collect()
}
pub fn encrypted(ctx: &Ctx, guid: &str) -> bool {
    ctx.reg.exists(&format!(r"{DOH}\{guid}\DohInterfaceSettings\Doh"))
}
impl Kit {
    /// Чи всі ці адреси з набору. Суміш 1.1.1.1 із 8.8.8.8 це вже не Cloudflare
    pub fn has(&self, ips: &[IpAddr]) -> bool {
        ips.iter().all(|i| self.v4.iter().chain(self.v6).any(|a| a.parse() == Ok(*i)))
    }
}
/// Який набір стоїть зараз
pub fn kit_of(n: &Now) -> Option<&'static Kit> {
    let ip = split(&n.v4);
    KITS.iter().find(|k| k.v4.first().and_then(|s| s.parse().ok()) == ip.first().copied() && k.has(&ip))
}
fn doh_now(ctx: &Ctx, guid: &str) -> Vec<Value> {
    let mut v = vec![];
    for f in ["Doh", "Doh6"] {
        let root = format!(r"{DOH}\{guid}\DohInterfaceSettings\{f}");
        for ip in ctx.reg.subkeys(&root) {
            let k = format!("{root}\\{ip}");
            let fl = ctx.reg.get(&k, "DohFlags").map(|d| d.to_json()).unwrap_or(Value::Null);
            v.push(json!({ "f": f, "ip": ip, "fl": fl, "t": ctx.reg.text(&k, "DohTemplate").unwrap_or_default() }));
        }
    }
    v
}
fn set_doh(ctx: &Ctx, guid: &str, ips: &[IpAddr], template: &str) -> Result<()> {
    if !ctx.win.is11() {
        return Ok(());
    }
    ctx.reg.delete_tree(&format!(r"{DOH}\{guid}\DohInterfaceSettings"))?;
    if template.is_empty() {
        return Ok(());
    }
    for ip in ips {
        let k = format!(r"{DOH}\{guid}\DohInterfaceSettings\{}\{ip}", if ip.is_ipv6() { "Doh6" } else { "Doh" });
        ctx.reg.set(&k, "DohFlags", &Data::Qword(2))?;
        ctx.reg.set(&k, "DohTemplate", &Data::Str(template.into()))?;
    }
    Ok(())
}
/// Кожна карта, якої ще немає в записі
fn save(ctx: &Ctx, all: &[Now]) -> Result<()> {
    let mut have = list(ctx.state().saved.get("dns").unwrap_or(&Value::Null));
    let n = have.len();
    for a in all {
        if !have.iter().any(|h| h["g"].as_str().is_some_and(|g| g.eq_ignore_ascii_case(&a.a.guid))) {
            have.push(json!({ "g": a.a.guid, "a": a.v4, "b": a.v6, "d": doh_now(ctx, &a.a.guid) }));
        }
    }
    if have.len() > n {
        let mut s = ctx.state();
        s.saved.insert("dns".into(), Value::Array(have));
        s.save()?;
    }
    Ok(())
}
fn servers(ctx: &Ctx, a: &Adapter, ips: &[IpAddr]) -> Result<()> {
    let text = |six: bool| ips.iter().filter(|i| i.is_ipv6() == six).map(IpAddr::to_string).collect::<Vec<_>>().join(",");
    let (v4, v6) = (text(false), text(true));
    match ctx.os.dns_set(a, &v4, &v6) {
        // Карта зараз відʼєднана: пишемо туди, звідки Windows візьме адреси під час підʼєднання
        Err(_) if !a.up => {
            ctx.reg.set(&format!("{TCP4}\\{}", a.guid), "NameServer", &Data::Str(v4))?;
            ctx.reg.set(&format!("{TCP6}\\{}", a.guid), "NameServer", &Data::Str(v6))
        }
        r => r,
    }
}
fn refresh(ctx: &Ctx) {
    let _ = ctx.os.tool("ipconfig.exe", &["/flushdns"]);
}
/// Вписує адреси на всіх підʼєднаних картах
pub fn set(ctx: &Ctx, ips: &[IpAddr], template: &str) -> Result<()> {
    let all = now(ctx, false);
    if all.is_empty() {
        return Err(Error::new("Немає підʼєднаної мережі."));
    }
    save(ctx, &all)?;
    let mut bad = vec![];
    for n in &all {
        if let Err(e) = servers(ctx, &n.a, ips).and_then(|_| set_doh(ctx, &n.a.guid, ips, template)) {
            bad.push(format!("{}: {e}", n.a.name));
        }
    }
    refresh(ctx);
    if bad.is_empty() { Ok(()) } else { Err(Error::new(bad.join("\n"))) }
}
pub fn set_kit(ctx: &Ctx, id: &str, doh: bool) -> Result<()> {
    let k = KITS.iter().find(|k| k.id == id).ok_or_else(|| Error::new("Невідомий DNS."))?;
    let ips: Vec<IpAddr> = k.v4.iter().chain(k.v6).filter_map(|s| s.parse().ok()).collect();
    set(ctx, &ips, if doh { k.doh } else { "" })?;
    ctx.write_log(&format!("DNS: {}{}", k.name, if doh && !k.doh.is_empty() && ctx.win.is11() { ", шифровано" } else { "" }));
    Ok(())
}
pub fn restore(ctx: &Ctx) -> Result<()> {
    let all = now(ctx, true);
    let (mut left, mut bad) = (vec![], vec![]);
    for o in list(ctx.state().saved.get("dns").unwrap_or(&Value::Null)) {
        let g = o["g"].as_str().unwrap_or("");
        let Some(n) = all.iter().find(|n| n.a.guid.eq_ignore_ascii_case(g)) else {
            continue;
        }; // карту вийняли назавжди
        let text = |k: &str| o[k].as_str().unwrap_or("").to_string();
        let ips = split(&format!("{} {}", text("a"), text("b")));
        let go = || -> Result<()> {
            servers(ctx, &n.a, &ips)?;
            set_doh(ctx, &n.a.guid, &[], "")?;
            for q in list(&o["d"]).iter().filter(|_| ctx.win.is11()) {
                let (Some(f @ ("Doh" | "Doh6")), Some(ip)) = (q["f"].as_str(), q["ip"].as_str().and_then(|s| s.parse::<IpAddr>().ok())) else {
                    continue;
                };
                let k = format!(r"{DOH}\{}\DohInterfaceSettings\{f}\{ip}", n.a.guid);
                if let Some(fl) = Data::from_json("QWord", &q["fl"]) {
                    ctx.reg.set(&k, "DohFlags", &fl)?;
                }
                if let Some(t) = q["t"].as_str().filter(|t| !t.is_empty()) {
                    ctx.reg.set(&k, "DohTemplate", &Data::Str(t.into()))?;
                }
            }
            Ok(())
        };
        if let Err(e) = go() {
            bad.push(format!("{}: {e}", n.a.name));
            left.push(o);
        }
    }
    refresh(ctx);
    if !left.is_empty() {
        let mut s = ctx.state();
        s.saved.insert("dns".into(), Value::Array(left));
        s.save()?;
        return Err(Error::new(bad.join("\n")));
    }
    clear_saved(ctx, "dns")?;
    ctx.write_log("DNS: як було");
    Ok(())
}
