//! Читає стан цього ПК і нічого не міняє. Без параметрів: стан налаштувань JSON-ом для звірки з 2.2.
//! З параметром `all`: ще й кожне інше читання, з часом і коротким підсумком.
use std::time::Instant;
use wt_core::{Ctx, Step, Win, apps, autoclean, clean, dns, drive, engine, extras, hw, leftovers, live, net, os, save, shellmenu, startup, state, surface, sys, tweaks, update, user, volumes};

fn main() {
    let u = user::User::detect();
    let reg = u.reg();
    let win = Win::read(&reg);
    let tmp = std::env::temp_dir().join(format!("wt-look-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let st = state::State { file: tmp.join("state.json"), ..Default::default() };
    let mut ctx = Ctx::new(reg, Box::new(os::Windows), win, u, tmp.clone(), r"C:\ProgramData\WinTweakOptimizer\WinTweakOptimizer.exe".into(), tmp.join("log.txt"), st);
    ctx.plain_temp = true;
    let ctx = &ctx;
    if std::env::args().nth(1).as_deref() != Some("all") {
        let m: serde_json::Map<String, serde_json::Value> = tweaks::for_this_pc(ctx).iter().map(|t| (t.id.clone(), format!("{:?}", engine::test(ctx, t)).to_lowercase().into())).collect();
        println!("{}", serde_json::to_string(&m).unwrap());
    } else {
        fn show(name: &str, f: impl FnOnce() -> String) {
            let t = Instant::now();
            let r = f();
            println!("{:>6} мс  {name}: {r}", t.elapsed().as_millis());
        }
        let s = Step::silent();
        println!("права адміністратора: {}", user::is_admin());
        show("памʼять і диск", || serde_json::to_string(&live::now()).unwrap());
        show("залізо", || {
            let h = sys::hardware(ctx);
            format!("ноутбук {}, HDD {}, {}, код є: {}", h.laptop, h.hdd, h.cpu, !h.id.is_empty())
        });
        show("відомості", || sys::info(ctx, &s).map_or_else(|e| e.0, |v| format!("рядків {}", v.len())));
        show("диски", || {
            sys::disks(ctx, &s).map_or_else(
                |e| e.0,
                |v| {
                    v.iter()
                        .map(|d| format!("{} {} {}°C життя {}", d["name"], d["mark"], d["temp"], d["life"]) + &format!(" оцінка {} {:?} замок {}", d["score"], d["why"], d["locked"]))
                        .collect::<Vec<_>>()
                        .join("; ")
                },
            )
        });
        show("S.M.A.R.T.", || {
            let one = |d: &drive::Id| match drive::smart(d) {
                None => format!("\n  {} {} [{}] {}: мовчить", d.n, d.model, d.bus, clean::human(d.size)),
                Some(s) => format!(
                    "\n  {} {} [{}] {}: {:?}°C, {:?} год, ресурс {:?}%, пише {:?}, {:?}",
                    d.n,
                    d.model,
                    d.bus,
                    clean::human(d.size),
                    s.temp,
                    s.hours,
                    s.life,
                    s.written.map(clean::human),
                    drive::health(&s).score
                ),
            };
            drive::all().iter().map(one).collect::<String>()
        });
        show("диски, які не можна чіпати", || drive::all().iter().map(|d| format!("\n  {}: {:?}", d.model, surface::forbidden(ctx, d))).collect::<String>());
        show("томи без літер теж", || surface::vols().iter().map(|v| format!("{} на {:?}", if v.letter.is_empty() { "-" } else { &v.letter }, v.disks)).collect::<Vec<_>>().join("; "));
        let nv = hw::Nvml::load();
        show("повна інформація", || {
            // Серійні номери у звіт не йдуть
            hw::native(&ctx.reg, nv.as_ref())
                .iter()
                .map(|p| format!("\n  [{}] {}{}", p.id, p.name, p.rows.iter().map(|r| format!("\n      {}: {}", r.k, if r.own { "(сховано)" } else { &r.v })).collect::<String>()))
                .collect::<String>()
        });
        show("живі показники", || format!("{:?}", hw::live(nv.as_ref())));
        show("пристрої", || sys::devices(ctx, &s).map_or_else(|e| e.0, |v| serde_json::to_string(&v).unwrap().chars().take(1500).collect()));
        show("компоненти", || sys::features(ctx, &s).map_or_else(|e| e.0, |v| format!("{}, увімкнено {}", v.len(), v.iter().filter(|f| f.on).count())));
        show("старі драйвери", || sys::old_drivers(ctx, &s).map_or_else(|e| e.0, |v| format!("{}", v.len())));
        show("програми", || {
            apps::all(ctx, &s).map_or_else(|e| e.0, |v| format!("{}, зі Store {}, зайвих {}", v.len(), v.iter().filter(|a| a.kind == "store").count(), v.iter().filter(|a| a.junk).count()))
        });
        // Те саме, що зробить програма, тільки завантажене лишається в памʼяті
        show("випуск на GitHub", || match update::ask() {
            Err(e) => e.0,
            Ok(None) => "випуску ще немає".into(),
            Ok(Some((i, _))) => {
                format!("версія {}, підпис правильний; інсталятор: {}", i.version, update::fetch(&i, &s).map_or_else(|e| e.0, |b| format!("{}, відбиток збігся", clean::human(b.len() as u64))))
            }
        });
        show("значки й описи програм", || {
            apps::all(ctx, &s).map_or_else(
                |e| e.0,
                |v| {
                    let m = apps::more(ctx, &v);
                    v.iter().map(|a| format!("\n  {} {}: {}", if m[&a.id].pic.is_empty() { "-" } else { "+" }, a.name, m[&a.id].about)).collect()
                },
            )
        });
        show("winget", || apps::winget_ids(ctx, &s).map_or_else(|e| e.0, |v| format!("{}", v.len())));
        show("автозапуск", || startup::items(ctx).iter().map(|i| format!("{}{}", if i.on { "+" } else { "-" }, i.place)).collect::<Vec<_>>().join(", "));
        show("вибір", || extras::choices(ctx).iter().map(|c| format!("{} {}", c.0.id, c.1)).collect::<Vec<_>>().join("; "));
        show("томи", || volumes::list().iter().map(|v| format!("{} {} {} {}", v.id, v.fs, v.kind, v.dirty)).collect::<Vec<_>>().join("; "));
        show("меню правої кнопки", || {
            let v = shellmenu::list(ctx);
            format!(
                "{}, вимкнено {}, небезпечних {}, без назви {}\n{}",
                v.len(),
                v.iter().filter(|e| !e.on).count(),
                v.iter().filter(|e| e.bad).count(),
                v.iter().filter(|e| e.name.is_empty()).count(),
                v.iter().map(|e| format!("  {}: {} [{}]", e.place, e.name, e.who)).collect::<Vec<_>>().join("\n")
            )
        });
        show("сон", || extras::wake(ctx).map_or_else(|e| e.0, |w| format!("будять: {}; таймери: {}", w.on.join(", "), w.timers.replace('\n', " "))));
        show("час запуску", || {
            extras::boot(ctx, &s).map_or_else(|e| e.0, |b| format!("{:?}; гальмують {:?}", b.boots.iter().take(3).collect::<Vec<_>>(), b.slow.iter().take(5).collect::<Vec<_>>()))
        });
        show("значки", || {
            startup::items(ctx)
                .iter()
                .filter(|i| {
                    let m = startup::more(ctx, i);
                    !m.gone && os::icon(std::path::Path::new(&m.file)).is_some()
                })
                .count()
                .to_string()
        });
        show("пошук winget", || apps::search(ctx, "vlc", &s).map_or_else(|e| e.0, |v| v.iter().take(4).map(|f| format!("{} «{}» {}", f.id, f.name, f.version)).collect::<Vec<_>>().join("; ")));
        show("оновлення winget", || apps::upgrades(ctx, &s).map_or_else(|e| e.0, |v| v.iter().map(|f| format!("{} {} → {}", f.id, f.version, f.next)).collect::<Vec<_>>().join("; ")));
        // Лише пошук: так видно, чи не зачепив би він чужого
        show("хвости, якби видалити", || {
            let one = |a: &apps::App| {
                let p = leftovers::snap(ctx, a);
                let t = leftovers::scan(ctx, &p, &s).map_or_else(|e| e.0, |v| v.iter().map(|l| format!("\n      {:?}{} {}", l.kind, if l.sure { "" } else { "?" }, l.path)).collect::<String>());
                format!("  {}{}{t}", a.name, if a.broken { " (без деінсталятора)" } else { "" })
            };
            format!("\n{}", apps::programs(ctx).iter().map(one).collect::<Vec<_>>().join("\n"))
        });
        show("DNS", || {
            dns::now(ctx, false).iter().map(|n| format!("вручну «{}», шифровано {}, набір {:?}", n.v4, dns::encrypted(ctx, &n.a.guid), dns::kit_of(n).map(|k| k.id))).collect::<Vec<_>>().join("; ")
        });
        show("звʼязок", || net::check(ctx, &s).map_or_else(|e| e.0, |v| v.iter().map(|l| format!("{} [{}]", l.k, l.t)).collect::<Vec<_>>().join("; ")));
        show("найшвидший DNS", || net::race(ctx, &s).map_or_else(|e| e.0, |v| v.iter().map(|l| format!("{} {:?} -{}", l.id, l.ms, l.lost)).collect::<Vec<_>>().join("; ")));
        show("очищення", || clean::TARGETS.iter().map(|t| format!("{} {}", t.id, clean::human(clean::measure(ctx, t, &s)))).collect::<Vec<_>>().join("; "));
        show("автоочищення", || autoclean::status(ctx).into());
        show("мови", || sys::langs(ctx).iter().map(|l| format!("{} {}", l.t, l.i.join("+"))).collect::<Vec<_>>().join("; "));
        show("збереження", || {
            // Wi-Fi й драйвери не беремо: паролям не місце у звичайній тимчасовій теці
            let parts = ["tweaks", "person", "power", "apps", "junk", "start", "dns", "pins"].map(String::from).to_vec();
            let f = tmp.join("x.wtsave");
            let ask = save::Ask { parts, pass: String::new(), env: vec![], path: vec![], hw: String::new() };
            match save::write(ctx, &f, &ask, &s).and_then(|d| Ok((d, save::read(&f)?))) {
                Err(e) => e.0,
                Ok((d, p)) => {
                    let n = |k: &str| d.data.get(k).map_or(0, |v| state::list(v).len());
                    let size = std::fs::metadata(&f).map_or(0, |m| m.len());
                    format!(
                        "{} КБ; записано/прочитано: налаштування {}/{}, вигляд {}/{}, живлення {}/{}, автозапуск {}/{}, winget {}/{}, мови {}/{}, пояс «{}», шпалери «{}», DNS {:?}, закріплене {}; зауваження {:?}",
                        size / 1024,
                        n("tweaks"),
                        p.tweaks.len(),
                        n("person"),
                        p.person.len(),
                        n("power"),
                        p.power.len(),
                        n("start"),
                        p.start.len(),
                        n("winget"),
                        p.winget.len(),
                        n("langs"),
                        p.langs.len(),
                        p.zone,
                        p.wallpaper,
                        p.dns.as_ref().map(|d| &d.ips),
                        p.taskband.len(),
                        d.warn
                    )
                }
            }
        });
        show("змінні середовища", || {
            let e = save::env_now(ctx);
            format!("{} і {} тек Path", e.0.len(), e.1.len())
        });
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
