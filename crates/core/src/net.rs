//! Перевірка звʼязку: де саме обривається. У мережу йде лише тоді, коли людина натиснула кнопку.
use crate::{Ctx, Result, Step, dns};
use serde::Serialize;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Networking::WinSock::AF_INET;

#[derive(Serialize, Clone, Debug)]
pub struct Line {
    pub k: String,
    pub v: String,
    /// good, care, risk або порожньо
    pub t: &'static str,
}
struct Icmp(HANDLE);
impl Drop for Icmp {
    fn drop(&mut self) {
        unsafe {
            let _ = IcmpCloseHandle(self.0);
        }
    }
}
/// Час відповіді, мс. None: не відповів
fn ping(h: &Icmp, ip: Ipv4Addr, ms: u32, len: usize, whole: bool) -> Option<u32> {
    let data = vec![0x57u8; len];
    // Вирівняно під покажчик усередині відповіді
    let mut out = vec![0u64; (size_of::<ICMP_ECHO_REPLY>() + len + 16) / 8 + 1];
    let opt = IP_OPTION_INFORMATION { Ttl: 128, Flags: if whole { 2 } else { 0 }, ..Default::default() };
    unsafe {
        let n = IcmpSendEcho(h.0, u32::from_ne_bytes(ip.octets()), data.as_ptr() as _, len as u16, Some(&opt), out.as_mut_ptr() as _, (out.len() * 8) as u32, ms);
        let r = &*(out.as_ptr() as *const ICMP_ECHO_REPLY);
        (n > 0 && r.Status == 0).then_some(r.RoundTripTime)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sum {
    pub lost: usize,
    pub avg: u32,
    pub jit: u32,
}
pub fn sum(a: &[Option<u32>]) -> Sum {
    let ok: Vec<u32> = a.iter().flatten().copied().collect();
    if ok.is_empty() {
        return Sum { lost: 100, avg: 0, jit: 0 };
    }
    Sum { lost: 100 * (a.len() - ok.len()) / a.len(), avg: ok.iter().sum::<u32>() / ok.len() as u32, jit: ok.iter().max().unwrap() - ok.iter().min().unwrap() }
}
fn series(h: &Icmp, ip: Ipv4Addr, ms: u32, step: &Step) -> Sum {
    let mut v = vec![];
    for _ in 0..25 {
        if step.stopped() {
            break;
        }
        v.push(ping(h, ip, ms, 32, false));
        std::thread::sleep(Duration::from_millis(60));
    }
    if v.is_empty() { Sum { lost: 100, avg: 0, jit: 0 } } else { sum(&v) }
}
/// Найбільший пакет, що проходить не розрізаним (разом із заголовками)
fn mtu(h: &Icmp, ip: Ipv4Addr) -> Option<usize> {
    let (mut lo, mut hi) = (1200, 1472);
    ping(h, ip, 1000, lo, true)?;
    while lo < hi {
        let m = (lo + hi).div_ceil(2);
        if ping(h, ip, 1000, m, true).is_some() { lo = m } else { hi = m - 1 }
    }
    Some(lo + 28)
}
/// Шлюз і номер карти, через яку йде інтернет
fn gateway() -> Option<(Ipv4Addr, u32)> {
    unsafe {
        let mut p = std::ptr::null_mut();
        if GetIpForwardTable2(AF_INET, &mut p).0 != 0 {
            return None;
        }
        let rows = std::slice::from_raw_parts((*p).Table.as_ptr(), (*p).NumEntries as usize);
        let best = rows
            .iter()
            .filter(|r| r.DestinationPrefix.PrefixLength == 0)
            .min_by_key(|r| {
                let mut i = MIB_IPINTERFACE_ROW { Family: AF_INET, InterfaceIndex: r.InterfaceIndex, ..Default::default() };
                r.Metric + if GetIpInterfaceEntry(&mut i).0 == 0 { i.Metric } else { 0 }
            })
            .map(|r| (Ipv4Addr::from(r.NextHop.Ipv4.sin_addr.S_un.S_addr.to_ne_bytes()), r.InterfaceIndex));
        FreeMibTable(p as _);
        best
    }
}
/// Справжній запит, без кешу Windows. Час відповіді, мс
pub fn ask(server: IpAddr, name: &str, wait: Duration) -> Option<u32> {
    let id = [0x57, 0x54];
    let mut q = vec![id[0], id[1], 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for p in name.split('.') {
        q.push(p.len() as u8);
        q.extend(p.as_bytes());
    }
    q.extend([0, 0, 1, 0, 1]);
    let s = UdpSocket::bind(if server.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" }).ok()?;
    s.connect(SocketAddr::new(server, 53)).ok()?;
    s.set_read_timeout(Some(wait)).ok()?;
    let t = Instant::now();
    s.send(&q).ok()?;
    let mut b = [0u8; 1500];
    let n = s.recv(&mut b).ok()?;
    (n > 12 && b[..2] == id).then(|| t.elapsed().as_millis() as u32)
}

pub fn check(ctx: &Ctx, step: &Step) -> Result<Vec<Line>> {
    let mut o: Vec<Line> = vec![];
    let mut say = |k: &str, v: String, t: &'static str| o.push(Line { k: k.into(), v, t });
    step.go("Шукаю роутер", 0.05)?;
    let Some((gw, index)) = gateway() else {
        say("Мережа", "немає підʼєднання".into(), "risk");
        return Ok(o);
    };
    let all = ctx.os.adapters();
    if let Some(a) = all.iter().find(|a| a.index == index) {
        say("Підʼєднання", format!("{}, {}", a.name, speed(a.speed)), "");
    }
    let h = Icmp(unsafe { IcmpCreateFile() }.map_err(|e| crate::Error::new(e.message()))?);
    step.go("Міряю шлях до роутера", 0.1)?;
    let r1 = (!gw.is_unspecified()).then(|| series(&h, gw, 800, step));
    step.go("Міряю шлях до інтернету", 0.35)?;
    let mut r2 = series(&h, Ipv4Addr::new(1, 1, 1, 1), 1000, step);
    if r2.lost == 100 {
        r2 = series(&h, Ipv4Addr::new(8, 8, 8, 8), 1000, step);
    }
    if let Some(r) = r1 {
        let (v, t) = router(r, r2);
        say("До роутера", v, t);
    }
    say(
        "До інтернету",
        if r2.lost == 100 { "немає відповіді".into() } else { numbers(r2) },
        if r2.lost > 4 {
            "risk"
        } else if r2.lost > 0 || r2.avg > 80 || r2.jit > 40 {
            "care"
        } else {
            "good"
        },
    );
    step.go("Питаю DNS", 0.7)?;
    let t = Instant::now();
    // Щоразу нове імʼя: інакше відповів би кеш
    let _ = (format!("wt{}.example.com", &crate::datadir::random_name()[..10]), 80).to_socket_addrs();
    let ms = t.elapsed().as_millis();
    say("Відповідь DNS", format!("{ms} мс"), if ms > 300 { "care" } else { "good" });
    step.go("Міряю найбільший пакет", 0.85)?;
    if let Some(m) = mtu(&h, Ipv4Addr::new(1, 1, 1, 1)) {
        let less = if m < 1500 { ", менше за звичайні 1500: так буває через VPN, PPPoE або мобільний інтернет" } else { "" };
        say("Найбільший цілий пакет", format!("{m} байтів{less}"), "");
    }
    const INET: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";
    if ctx.reg.dword(INET, "ProxyEnable") == Some(1) {
        let p = ctx.reg.text(INET, "ProxyServer").unwrap_or_default();
        say("Проксі", format!("увімкнено: {p}. Якщо ви його не ставили, перевірте ПК на віруси"), "care");
    } else {
        say("Проксі", "немає".into(), "good");
    }
    let vpn: Vec<&str> = all.iter().filter(|a| a.up && is_vpn(&a.desc)).map(|a| a.name.as_str()).collect();
    say("VPN", if vpn.is_empty() { "не бачу".into() } else { vpn.join(", ") }, "");
    Ok(o)
}
fn is_vpn(d: &str) -> bool {
    ["WireGuard", "Wintun", "TAP-", "OpenVPN", "Tailscale", "VPN", "WARP"].iter().any(|w| d.contains(w))
}
pub fn speed(bits: u64) -> String {
    match bits {
        0 | u64::MAX => "швидкість невідома".into(),
        b if b >= 1_000_000_000 => format!("{} Гбіт/с", format!("{:.1}", b as f64 / 1e9).trim_end_matches(".0").replace('.', ",")),
        b => format!("{} Мбіт/с", b / 1_000_000),
    }
}
fn numbers(r: Sum) -> String {
    format!("{} мс, стрибки до {} мс, втрати {}%", r.avg, r.jit, r.lost)
}
/// Роутер може пропускати перевірку, хоч дані передає. Якщо далі нічого не губиться
/// і не швидше, ніж до нього, вірити треба тому, що далі
fn router(r1: Sum, r2: Sum) -> (String, &'static str) {
    if r1.lost == 100 && r2.lost == 100 {
        return ("не відповідає".into(), "risk");
    }
    if r1.lost == 100 || (r2.lost <= 4 && (r1.lost > 4 || r1.avg > r2.avg)) {
        return ("роутер відповідає на перевірку неохоче, але дані передає добре".into(), "");
    }
    let t = if r1.lost > 4 || r1.avg > 30 {
        "risk"
    } else if r1.lost > 0 || r1.jit > 30 {
        "care"
    } else {
        "good"
    };
    (numbers(r1), t)
}

#[derive(Serialize, Clone, Debug)]
pub struct Race {
    pub id: &'static str,
    pub name: &'static str,
    pub ms: Option<u32>,
    pub lost: usize,
}
/// Усі сервери міряються водночас, кожен середнім (медіаною) з 15 запитів
pub fn race(ctx: &Ctx, step: &Step) -> Result<Vec<Race>> {
    const NAMES: [&str; 5] = ["google.com", "youtube.com", "wikipedia.org", "github.com", "microsoft.com"];
    // Адреси від мережі відомі й тоді, коли вписано власні: спершу беремо карту, яка ними справді користується
    let mut cards = dns::now(ctx, false);
    cards.sort_by_key(|n| !n.v4.is_empty());
    let auto = cards.iter().find_map(|n| dns::split(&n.auto).first().copied());
    let mut out = vec![];
    for (i, k) in dns::KITS.iter().enumerate() {
        step.go(k.name, i as f64 / dns::KITS.len() as f64)?;
        let Some(ip) = k.v4.first().and_then(|s| s.parse().ok()).or(auto) else {
            continue;
        };
        let mut t: Vec<u32> = vec![];
        let mut lost = 0;
        for n in NAMES.iter().cycle().take(15) {
            if step.stopped() {
                break;
            }
            match ask(ip, n, Duration::from_millis(1000)) {
                Some(ms) => t.push(ms),
                None => lost += 1,
            }
        }
        t.sort();
        out.push(Race { id: k.id, name: k.name, ms: t.get(t.len() / 2).copied(), lost });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sums() {
        assert_eq!(sum(&[None, None]), Sum { lost: 100, avg: 0, jit: 0 });
        assert_eq!(sum(&[Some(10), None, Some(30), Some(20)]), Sum { lost: 25, avg: 20, jit: 20 });
    }
    #[test]
    fn shy_router_is_not_blamed() {
        let good = Sum { lost: 0, avg: 12, jit: 3 };
        assert_eq!(router(Sum { lost: 60, avg: 5, jit: 1 }, good).1, "");
        assert_eq!(router(Sum { lost: 0, avg: 2, jit: 1 }, good).1, "good");
        assert_eq!(router(Sum { lost: 20, avg: 50, jit: 90 }, Sum { lost: 20, avg: 70, jit: 90 }).1, "risk");
        let dead = Sum { lost: 100, avg: 0, jit: 0 };
        assert_eq!(router(dead, dead).1, "risk");
    }
    #[test]
    fn speeds() {
        assert_eq!(speed(2_500_000_000), "2,5 Гбіт/с");
        assert_eq!(speed(1_000_000_000), "1 Гбіт/с");
        assert_eq!(speed(866_000_000), "866 Мбіт/с");
    }
}
