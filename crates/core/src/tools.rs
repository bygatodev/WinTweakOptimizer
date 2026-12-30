//! Разові дії. Вікно називає лише ідентифікатор, усі команди сталі й лежать тут.
use crate::clean::{self, human};
use crate::os::{good, system32};
use crate::{Ctx, Error, Result, Step, apps, sys};
use serde::Serialize;
use std::path::PathBuf;

/// Що показати людині, коли дію виконано
#[derive(Serialize, Default, Debug)]
pub struct Out {
    pub bar: String,
    pub title: String,
    pub text: String,
    pub reboot: bool,
}
fn bar(s: impl Into<String>) -> Result<Out> {
    Ok(Out { bar: s.into(), ..Default::default() })
}
enum Act {
    /// Стала команда в окремому вікні консолі
    Console(&'static str),
    /// Сторінка чи вікно самої Windows
    Open(&'static str),
    Do(fn(&Ctx, &Step) -> Result<Out>),
    /// Кілька кроків із запитаннями: їх веде вікно окремими командами
    Window,
}
#[derive(Serialize)]
pub struct Tool {
    pub id: &'static str,
    pub grp: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub btn: &'static str,
    /// Запитання перед дією: заголовок, пояснення, чи небезпечно
    pub ask: Option<(&'static str, &'static str, bool)>,
    /// Довга: показувати поступ
    pub long: bool,
    #[serde(skip)]
    act: Act,
}
const FIX: &str = "Полагодити Windows";
const DISK: &str = "Диск і драйвери";
const SAFE: &str = "Антивірус і програми";
const MISC: &str = "Дрібниці";
const NET: &str = "net";

const fn t(id: &'static str, grp: &'static str, name: &'static str, desc: &'static str, btn: &'static str, act: Act) -> Tool {
    Tool { id, grp, name, desc, btn, ask: None, long: false, act }
}
const fn q(mut t: Tool, title: &'static str, text: &'static str, danger: bool) -> Tool {
    t.ask = Some((title, text, danger));
    t
}
const fn long(mut t: Tool) -> Tool {
    t.long = true;
    t
}
pub static TOOLS: [Tool; 28] = [
    long(t("sfc", FIX, "Перевірити системні файли", "SFC знаходить і замінює пошкоджені файли Windows. До 15 хвилин.", "Перевірити", Act::Do(|c, s| fix_windows(c, s, "sfc.exe", &["/scannow"])))),
    long(t(
        "dism",
        FIX,
        "Відновити образ Windows",
        "DISM. Запускайте, якщо попередня перевірка не допомогла, потім повторіть її. До 20 хвилин, потрібен інтернет.",
        "Відновити",
        Act::Do(|c, s| fix_windows(c, s, "dism.exe", &["/Online", "/Cleanup-Image", "/RestoreHealth"])),
    )),
    t("wake", FIX, "Що будить компʼютер", "Коли ПК прокидається сам: остання причина, таймери й пристрої, яким це можна заборонити.", "Подивитися", Act::Window),
    t("chkdsk", DISK, "Перевірити й оптимізувати диски", "Помилки файлової системи, TRIM для SSD, дефрагментація для HDD.", "Відкрити", Act::Window),
    q(
        t(
            "wufix",
            FIX,
            "Полагодити оновлення Windows",
            "Очищає кеш оновлень і запускає служби знову. Допомагає, коли оновлення застрягло. Журнал оновлень у Параметрах стане порожнім.",
            "Полагодити",
            Act::Console(
                "net stop wuauserv & net stop bits & net stop cryptsvc & rd /s /q \"%windir%\\SoftwareDistribution.old\" 2>nul & rd /s /q \"%windir%\\System32\\catroot2.old\" 2>nul & ren \"%windir%\\SoftwareDistribution\" SoftwareDistribution.old & ren \"%windir%\\System32\\catroot2\" catroot2.old & net start cryptsvc & net start bits & net start wuauserv",
            ),
        ),
        "Полагодити оновлення Windows?",
        "Завантажені, але не встановлені оновлення доведеться завантажити знову.",
        false,
    ),
    long(t("icons", FIX, "Перебудувати значки", "Виправляє неправильні або порожні значки. Провідник перезапуститься.", "Перебудувати", Act::Do(icons))),
    long(t(
        "sound",
        FIX,
        "Перезапустити звук",
        "Якщо звук раптом зник.",
        "Перезапустити",
        Act::Do(|c, _| {
            let all = c.os.svc_halt("Audiosrv")?;
            restart(c, "Audiosrv", all)?;
            bar("Службу звуку перезапущено.")
        }),
    )),
    long(t(
        "print",
        FIX,
        "Перезапустити друк і очистити чергу",
        "Якщо документ застряг і принтер мовчить.",
        "Перезапустити",
        Act::Do(|c, s| {
            let all = c.os.svc_halt("Spooler")?;
            clean::clear(&system32(r"spool\PRINTERS"), 0, s);
            restart(c, "Spooler", all)?;
            bar("Чергу друку очищено.")
        }),
    )),
    t(
        "winsxs",
        DISK,
        "Стиснути сховище оновлень (WinSxS)",
        "Прибирає старі версії системних файлів. 5-20 хвилин. Останні оновлення й далі можна видалити.",
        "Стиснути",
        Act::Console("dism /Online /Cleanup-Image /StartComponentCleanup"),
    ),
    long(t("space", DISK, "Що займає місце", "Найбільші теки на системному диску.", "Порахувати", Act::Do(space))),
    q(
        t("compact", DISK, "Стиснути Windows (CompactOS)", "Звільняє 2-4 ГБ. Для малих SSD. Повернути: та сама команда з never.", "Стиснути", Act::Console("compact /compactos:always")),
        "Стиснути системні файли?",
        "Триває 10-20 хвилин в окремому вікні. Скасувати згодом: compact /compactos:never.",
        false,
    ),
    long(t("drvsave", DISK, "Зберегти драйвери", "Копія всіх сторонніх драйверів на робочий стіл, перед перевстановленням Windows.", "Зберегти", Act::Do(save_drivers))),
    long(t("battery", DISK, "Стан батареї", "Звіт про знос: скільки ємності лишилося від заводської.", "Показати", Act::Do(battery))),
    t("olddrv", DISK, "Прибрати старі драйвери", "Знаходить драйвери, для яких уже є новіші. Ті, що працюють, Windows видалити не дасть.", "Знайти", Act::Window),
    long(t("scan", SAFE, "Швидка перевірка на віруси", "Найвразливіші місця, кілька хвилин.", "Перевірити", Act::Do(|c, _| defender(c, 1)))),
    long(t("scanfull", SAFE, "Повна перевірка на віруси", "Усі файли на всіх дисках, година й більше.", "Перевірити", Act::Do(|c, _| defender(c, 2)))),
    t("tamper", SAFE, "Захист від підробки", "Вікно Windows, де його вмикають і вимикають. Програма сама цього не робить.", "Відкрити", Act::Open("windowsdefender://threatsettings")),
    long(q(
        t("upgrade", SAFE, "Оновити всі програми", "Через winget, вбудований установник Windows. Вікно покаже кожен крок.", "Оновити всі", Act::Do(upgrade)),
        "Оновити всі програми?",
        "winget знайде новіші версії встановленого й поставить їх. Закрийте програми, з якими працюєте.",
        false,
    )),
    long(q(
        t("onedrive", SAFE, "Видалити OneDrive", "Файли в теці OneDrive на диску лишаться, але більше не синхронізуватимуться.", "Видалити", Act::Do(onedrive)),
        "Видалити OneDrive?",
        "Спершу переконайтеся, що потрібні файли є на диску, а не лише в хмарі.",
        true,
    )),
    long(t(
        "trim",
        MISC,
        "Звільнити оперативну памʼять",
        "Витісняє неактивне на диск. Число вільної памʼяті зросте, але швидше від цього не стає: Windows згодом поверне все назад.",
        "Звільнити",
        Act::Do(|_, _| {
            let was = crate::live::memory().1;
            crate::live::trim();
            std::thread::sleep(std::time::Duration::from_millis(500));
            bar(format!("Звільнено {}.", human(crate::live::memory().1.saturating_sub(was))))
        }),
    )),
    t("god", MISC, "Усі параметри одним списком", "Повний перелік налаштувань Windows («Режим Бога»).", "Відкрити", Act::Open("shell:::{ED7BA470-8E54-465E-825C-99712043E01C}")),
    t("netcheck", NET, "Перевірити звʼязок", "Показує, де саме гальмує: Wi-Fi, провайдер чи DNS. Заодно помітить чужий проксі.", "Перевірити", Act::Window),
    t("dnsrace", NET, "Знайти найшвидший DNS", "Міряє відповідь кожного з вашої мережі.", "Поміряти", Act::Window),
    q(
        t("myip", NET, "Яку адресу бачать сайти", "Ваша зовнішня IP-адреса й країна. Зручно перевірити, чи працює VPN.", "Дізнатися", Act::Do(my_ip)),
        "Яку адресу бачать сайти?",
        "Для цього WinTweakOptimizer один раз звернеться до Cloudflare (1.1.1.1/cdn-cgi/trace).",
        false,
    ),
    t("mac", NET, "Випадкова адреса Wi-Fi (MAC)", "Чужі мережі не впізнають ваш ноутбук. Вмикається у вікні Windows: «Випадкові апаратні адреси».", "Відкрити", Act::Open("ms-settings:network-wifi")),
    t(
        "flush",
        NET,
        "Очистити кеш DNS",
        "Якщо сайт переїхав, а у вас не відкривається.",
        "Очистити",
        Act::Do(|c, _| {
            good("ipconfig", c.os.tool("ipconfig.exe", &["/flushdns"])?, &[0])?;
            bar("Кеш DNS очищено.")
        }),
    ),
    long(q(
        t("netreset", NET, "Скинути мережу", "Winsock і TCP/IP стають як після встановлення. Вручну вписані адреси зникнуть, потрібне перезавантаження.", "Скинути", Act::Do(net_reset)),
        "Скинути мережу?",
        "Якщо ви вписували IP-адресу чи DNS вручну, їх доведеться вписати знову. VPN, можливо, теж треба буде налаштувати.",
        true,
    )),
    long(t("tcp", NET, "Повернути TCP до норми", "Багато «прискорювачів інтернету» псують ці параметри, і швидкість падає. Ставить те, що радить Microsoft.", "Повернути", Act::Do(tcp))),
];

pub fn run(ctx: &Ctx, id: &str, step: &Step) -> Result<Out> {
    let t = TOOLS.iter().find(|t| t.id == id).ok_or_else(|| Error::new("Невідома дія."))?;
    let r = match &t.act {
        Act::Console(line) => ctx.os.console(line).map(|_| Out { bar: "Відкрито окреме вікно.".into(), ..Default::default() }),
        Act::Open(what) => ctx.os.open(what).map(|_| Out::default()),
        Act::Do(f) => f(ctx, step),
        Act::Window => return Err(Error::new("Ця дія має власну команду.")),
    };
    ctx.write_log(&match &r {
        Ok(_) => format!("Інструмент: {}", t.name),
        Err(e) => format!("Інструмент: {}: {e}", t.name),
    });
    r
}
/// Перелік порожній, якщо служба стояла: тоді запускаємо її саму
fn restart(ctx: &Ctx, name: &str, halted: Vec<String>) -> Result<()> {
    let all = if halted.is_empty() { vec![name.to_string()] } else { halted };
    all.iter().try_for_each(|s| ctx.os.svc_start(s))
}
pub fn restart_explorer(ctx: &Ctx) -> Result<()> {
    ctx.os.kill("explorer.exe");
    // Зазвичай Windows піднімає його сама
    for _ in 0..30 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        if crate::user::mine("explorer.exe") {
            return Ok(());
        }
    }
    // Сам Провідник прав адміністратора мати не повинен: він дав би їх усьому, що з нього запускають
    ctx.os.run_as_user(&ctx.user.sid, &crate::os::windir().join("explorer.exe").display().to_string(), "")
}
pub fn restart_pc(ctx: &Ctx) -> Result<()> {
    good("shutdown", ctx.os.tool("shutdown.exe", &["/r", "/t", "3"])?, &[0]).map(drop)
}
/// Підсумок показуємо словами самої Windows: коди sfc ніде не описано, тож свого висновку не вигадуємо
fn fix_windows(ctx: &Ctx, step: &Step, exe: &str, args: &[&str]) -> Result<Out> {
    step.go("Починаю. Компʼютером можна користуватися, але його не вимикайте.", 0.0)?;
    let o = ctx.os.tool_live(exe, args, step, &|p| {
        let _ = step.go(&format!("Виконано {p}%. Компʼютером можна користуватися, але його не вимикайте."), p as f64 / 100.0);
    })?;
    let words = crate::os::final_words(&o.out);
    if words.is_empty() {
        return Err(Error::new(format!("Windows нічого не відповіла, код {}.", o.code)));
    }
    // 3010: зроблено, решта після перезавантаження
    Ok(Out { title: "Перевірку закінчено".into(), text: format!("Відповідь Windows:\n\n{words}"), reboot: o.code == 3010, ..Default::default() })
}
fn icons(ctx: &Ctx, _: &Step) -> Result<Out> {
    let d = ctx.user.local.join(r"Microsoft\Windows\Explorer");
    if !d.is_absolute() {
        return Err(Error::new("Не знайдено теки людини."));
    }
    ctx.os.kill("explorer.exe");
    std::thread::sleep(std::time::Duration::from_millis(300));
    for f in std::fs::read_dir(&d).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().to_lowercase();
        if (n.starts_with("iconcache") || n.starts_with("thumbcache")) && f.file_type().is_ok_and(|t| t.is_file()) {
            let _ = std::fs::remove_file(f.path());
        }
    }
    let _ = std::fs::remove_file(ctx.user.local.join("IconCache.db"));
    restart_explorer(ctx)?;
    bar("Значки перебудовано.")
}
fn space(_: &Ctx, step: &Step) -> Result<Out> {
    let root = crate::os::windir().parent().map(PathBuf::from).unwrap_or_default();
    let dirs: Vec<PathBuf> = std::fs::read_dir(&root)?.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.path()).collect();
    let mut v = vec![];
    for (i, d) in dirs.iter().enumerate() {
        step.go(&d.display().to_string(), i as f64 / dirs.len() as f64)?;
        v.push((clean::size(d, step), d));
    }
    if step.stopped() {
        return Err(Error::new(crate::CANCELLED));
    }
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    let text = v.iter().take(12).map(|(n, d)| format!("{}   {}", human(*n), d.display())).collect::<Vec<_>>().join("\n");
    Ok(Out { title: "Найбільші теки".into(), text, ..Default::default() })
}
fn save_drivers(ctx: &Ctx, step: &Step) -> Result<Out> {
    let to = ctx.user.folder(&ctx.reg, "Desktop").join(crate::lang::tr(&format!("Драйвери {}", &crate::now(false)[..10])));
    std::fs::create_dir_all(&to)?;
    step.go("Кілька хвилин", 0.3)?;
    sys::ask(ctx, "[void](Export-WindowsDriver -Online -Destination $env:WT_DIR)", &[("WT_DIR", &to.display().to_string())], step)?;
    let n = std::fs::read_dir(&to)?.count();
    if n == 0 {
        let _ = std::fs::remove_dir(&to);
        return bar("Сторонніх драйверів немає.");
    }
    bar(format!("Збережено драйверів: {n}, у теку «{}» на столі.", to.file_name().unwrap_or_default().to_string_lossy()))
}
fn battery(ctx: &Ctx, _: &Step) -> Result<Out> {
    let f = ctx.data.join("battery.html");
    let _ = std::fs::remove_file(&f);
    let t = f.display().to_string();
    if !ctx.os.tool("powercfg.exe", &["/batteryreport", "/output", &t]).is_ok_and(|o| o.code == 0) || !f.is_file() {
        return Ok(Out { title: "Батареї немає".into(), text: "Звіт роблять лише для ноутбуків.".into(), ..Default::default() });
    }
    ctx.os.open(&t)?;
    Ok(Out::default())
}
fn defender(ctx: &Ctx, kind: u8) -> Result<Out> {
    let pf = crate::setup::program_files();
    if !pf.join(r"Windows Defender\MpCmdRun.exe").is_file() {
        return Err(Error::new("Microsoft Defender не знайдено. Можливо, у вас інший антивірус."));
    }
    ctx.os.console(&format!("\"%ProgramFiles%\\Windows Defender\\MpCmdRun.exe\" -Scan -ScanType {kind}"))?;
    bar("Перевірка йде в окремому вікні.")
}
fn upgrade(ctx: &Ctx, _: &Step) -> Result<Out> {
    let w = apps::winget(ctx)?;
    ctx.os.console(&format!("\"{}\" upgrade --all --include-unknown --accept-source-agreements", w.display()))?;
    bar("Оновлення йде в окремому вікні.")
}
fn onedrive(ctx: &Ctx, step: &Step) -> Result<Out> {
    ctx.os.kill("OneDrive.exe");
    let win = crate::os::windir();
    let find = |d: PathBuf| -> Option<PathBuf> {
        let f = d.join("OneDriveSetup.exe");
        if f.is_file() {
            return Some(f);
        }
        std::fs::read_dir(d).ok()?.flatten().map(|e| e.path().join("OneDriveSetup.exe")).find(|p| p.is_file())
    };
    step.go("Видаляю OneDrive", 0.4)?;
    let all = find(crate::setup::program_files().join("Microsoft OneDrive"));
    let code = if let Some(f) = [win.join(r"System32\OneDriveSetup.exe"), win.join(r"SysWOW64\OneDriveSetup.exe")].into_iter().find(|p| p.is_file()) {
        ctx.os.start(&f, "/uninstall", true)?
    } else if let Some(f) = all {
        ctx.os.start(&f, "/uninstall /allusers", true)?
    } else if let Some(f) = ctx.user.local.is_absolute().then(|| find(ctx.user.local.join(r"Microsoft\OneDrive"))).flatten() {
        // Цей файл людина може підмінити, тож прав адміністратора він не дістане
        ctx.os.run_as_user(&ctx.user.sid, &f.display().to_string(), "/uninstall")?;
        0
    } else {
        return Err(Error::new("Інсталятор OneDrive не знайдено. Видаліть його на сторінці «Програми»."));
    };
    if code != 0 {
        return Err(Error::new(format!("Інсталятор OneDrive повернув помилку {code}. Спробуйте видалити його на сторінці «Програми».")));
    }
    bar("OneDrive видалено.")
}
fn my_ip(ctx: &Ctx, step: &Step) -> Result<Out> {
    step.go("Питаю", 0.4)?;
    const CODE: &str = "[Net.ServicePointManager]::SecurityProtocol='Tls12';$r=[Net.WebRequest]::Create('https://1.1.1.1/cdn-cgi/trace');$r.Timeout=10000
$s=New-Object IO.StreamReader $r.GetResponse().GetResponseStream();ConvertTo-Json -Compress -InputObject @($s.ReadToEnd())";
    let v = sys::ask(ctx, CODE, &[], step).map_err(|e| if e.0 == crate::CANCELLED { e } else { Error::new("Cloudflare не відповів.") })?;
    let t = v.first().and_then(|x| x.as_str()).unwrap_or("");
    let get = |k: &str| t.lines().find_map(|l| l.strip_prefix(k)).unwrap_or("").trim().to_string();
    let ip = get("ip=");
    if ip.parse::<std::net::IpAddr>().is_err() {
        return Err(Error::new("Cloudflare не відповів."));
    }
    let warp = if ["on", "plus"].contains(&get("warp=").as_str()) { "так" } else { "ні" };
    Ok(Out {
        title: ip, text: format!("Країна: {}\nЧерез WARP: {warp}\n\nЯкщо ви ввімкнули VPN, а країна ваша, VPN не працює.", get("loc=")), ..Default::default()
    })
}
fn net_reset(ctx: &Ctx, step: &Step) -> Result<Out> {
    step.go("Скидаю мережу", 0.4)?;
    good("netsh", ctx.os.tool("netsh.exe", &["winsock", "reset"])?, &[0])?;
    // Часто повертає 1 через один захищений параметр, хоч решту скинуто
    good("netsh", ctx.os.tool("netsh.exe", &["int", "ip", "reset"])?, &[0, 1])?;
    let _ = ctx.os.tool("ipconfig.exe", &["/flushdns"]);
    Ok(Out { bar: "Мережу скинуто. Подіє після перезавантаження.".into(), reboot: true, ..Default::default() })
}
fn tcp(ctx: &Ctx, _: &Step) -> Result<Out> {
    let mut no = vec![];
    for c in ["autotuninglevel=normal", "rss=enabled", "ecncapability=default", "timestamps=default"] {
        if !ctx.os.tool("netsh.exe", &["int", "tcp", "set", "global", c]).is_ok_and(|o| o.code == 0) {
            no.push(c);
        }
    }
    let _ = ctx.os.tool("netsh.exe", &["int", "tcp", "set", "heuristics", "default"]);
    if !no.is_empty() {
        return Err(Error::new(format!("Windows не прийняла: {}.", no.join(", "))));
    }
    bar("Параметри TCP повернуто до звичайних.")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids_are_unique() {
        let mut v: Vec<_> = TOOLS.iter().map(|t| t.id).collect();
        v.sort();
        v.dedup();
        assert_eq!(v.len(), TOOLS.len());
    }
}
