//! WinTweakOptimizer.exe: вікно, встановлення й ключі запуску. Уся робота з Windows у `wt-core`.
#![windows_subsystem = "windows"]
mod cmd;

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;
use wt_core::setup::{self, Place};
use wt_core::{Ctx, engine, menu, tweaks, user};

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    App,
    Install,
    Remove,
}
#[derive(Default)]
struct Args {
    autoclean: bool,
    autoclean_user: bool,
    revert_all: bool,
    install: bool,
    silent: bool,
    desktop: bool,
    uninstall: bool,
    quiet: bool,
    revert: bool,
    portable: Option<PathBuf>,
    open: Option<PathBuf>,
}
impl Args {
    fn read(v: &[String]) -> Args {
        let mut a = Args::default();
        let mut it = v.iter();
        while let Some(s) = it.next() {
            // Завдання й інсталятор версій 2.x кликали з однією рискою
            match s.to_lowercase().trim_start_matches('-') {
                _ if !s.starts_with('-') => a.open = std::path::absolute(s).ok().filter(|p| p.is_file()),
                "autoclean" => a.autoclean = true,
                "autoclean-user" => a.autoclean_user = true,
                "revertall" | "revert-all" => a.revert_all = true,
                "install" => a.install = true,
                "silent" => a.silent = true,
                "desktop" => a.desktop = true,
                "uninstall" => a.uninstall = true,
                "quiet" => a.quiet = true,
                "revert" => a.revert = true,
                "portable" => a.portable = it.next().map(PathBuf::from),
                _ => {}
            }
        }
        a
    }
}
fn oops(e: impl std::fmt::Display) -> i32 {
    menu::say(&format!("WinTweakOptimizer не запустився.\n\n{e}"), MB_ICONWARNING);
    1
}

fn main() {
    // Звичайна програма могла б через ці змінні ввімкнути налагодження у вікні з правами адміністратора чи підкласти свій код
    let bad: Vec<_> = std::env::vars_os()
        .map(|v| v.0)
        .filter(|k| {
            let k = k.to_string_lossy().to_uppercase();
            k.starts_with("WEBVIEW2_") || k.starts_with("COR_") || k.starts_with("CORECLR_") || k.starts_with("TAURI_")
        })
        .collect();
    for k in bad {
        unsafe { std::env::remove_var(k) }
    }
    unsafe {
        // Бібліотек із поточної теки не беремо
        let _ = windows::Win32::System::LibraryLoader::SetDllDirectoryW(w!(""));
    }
    std::process::exit(run());
}

fn run() -> i32 {
    let raw: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().to_string()).collect();
    if raw.first().is_some_and(|a| a == "--menu") {
        return menu::run(&raw[1..]);
    }
    wt_core::lang::init(None);
    #[cfg(feature = "look")]
    return look(&raw);
    #[cfg(not(feature = "look"))]
    work(raw)
}
/// Збірка для знімків: те саме вікно, але стан читається без прав, дані в тимчасовій теці, дії вимкнено
#[cfg(feature = "look")]
fn look(raw: &[String]) -> i32 {
    let data = std::env::temp_dir().join(format!("wt-look-{}", wt_core::datadir::random_name()));
    if std::fs::create_dir(&data).is_err() {
        return 1;
    }
    let u = user::User::detect();
    let reg = u.reg();
    let win = wt_core::Win::read(&reg);
    let state = wt_core::state::State::load(&data.join("state.json"));
    let mut ctx = Ctx::new(reg, Box::new(wt_core::os::Windows), win, u, data.clone(), data.join("WinTweakOptimizer.exe"), data.join("log.txt"), state);
    ctx.plain_temp = true;
    let mode = match raw.first().map(String::as_str) {
        Some("--install") => Mode::Install,
        Some("--uninstall") => Mode::Remove,
        _ => Mode::App,
    };
    let r = window(wt_core::Opened { ctx, moved: None }, mode, false, data.clone(), None);
    let _ = std::fs::remove_dir_all(&data);
    r
}
#[cfg_attr(feature = "look", allow(dead_code))]
fn work(raw: Vec<String>) -> i32 {
    let a = Args::read(&raw);
    if a.autoclean_user {
        wt_core::autoclean::run_person(&setup::known(&windows::Win32::UI::Shell::FOLDERID_LocalAppData));
        return 0;
    }
    if let Some(to) = &a.portable {
        return std::env::current_exe().and_then(std::fs::read).map_err(wt_core::Error::from).and_then(|b| setup::portable(to, &b)).is_err() as i32;
    }
    if !user::is_admin() {
        let args: Vec<String> = raw.iter().map(|s| if s.starts_with('-') { s.clone() } else { std::path::absolute(s).map(|p| p.display().to_string()).unwrap_or(s.clone()) }).collect();
        return !user::elevate(&args.iter().map(String::as_str).collect::<Vec<_>>()) as i32;
    }
    let me = std::env::current_exe().unwrap_or_default();
    let here = me.parent().unwrap_or(Path::new("")).to_path_buf();
    let portable = here.join("portable.txt").is_file();
    if a.autoclean {
        return match Ctx::open(None) {
            Ok(o) => {
                wt_core::autoclean::run_system(&o.ctx);
                0
            }
            Err(_) => 4,
        };
    }
    let quiet = a.revert_all || a.silent || (a.uninstall && a.quiet);
    // Дві копії затирали б записи одна одної. Назва та сама, що у 2.x: разом вони теж не працюватимуть
    let one = unsafe { CreateMutexW(None, true, w!("Local\\WinTweaker-window")) };
    let first = unsafe { GetLastError() } != ERROR_ALREADY_EXISTS;
    let mode = if a.uninstall {
        Mode::Remove
    } else if a.install || a.silent || me.file_stem().is_some_and(|n| n.to_string_lossy().to_lowercase().contains("setup")) {
        Mode::Install
    } else {
        Mode::App
    };
    if mode != Mode::App
        && let Ok(h) = one
    {
        // Інсталятор місця програми не займає: інакше відкрита ним програма вирішила б, що вона друга
        unsafe {
            let _ = CloseHandle(h);
        }
    }
    if !first && mode == Mode::App {
        if a.revert_all {
            return 3;
        }
        return second(a.open.as_deref());
    }
    let o = match Ctx::open(portable.then_some(here.as_path())) {
        Ok(o) => o,
        Err(e) => return if quiet { 4 } else { oops(e) },
    };
    if first {
        wt_core::datadir::sweep(&o.ctx.data);
    }
    if a.revert_all {
        return if revert(&o.ctx) { 0 } else { 2 };
    }
    let place = match Place::real() {
        Ok(p) => p,
        Err(e) => return if quiet { 1 } else { oops(e) },
    };
    if a.silent {
        let r = setup::close_app(&place).and_then(|_| Ok(std::fs::read(&me)?)).and_then(|b| setup::install(&o.ctx.reg, &place, &b, a.desktop || place.has_desk()));
        if let Err(e) = &r {
            o.ctx.write_log(&format!("Встановлення: {e}"));
        }
        return r.is_err() as i32;
    }
    if a.uninstall && a.quiet {
        return match setup::close_app(&place).and_then(|_| remove(&o.ctx, &place, a.revert)) {
            Ok(data) => {
                let _ = setup::remove_self(&place, data);
                0
            }
            Err(_) => 2,
        };
    }
    window(o, mode, portable, here, a.open)
}
/// Повертає все й лишає пояснення, якщо щось не вдалося
pub fn revert(ctx: &Ctx) -> bool {
    let bad = engine::revert_all(ctx, &tweaks::for_this_pc(ctx));
    let f = ctx.data.join("revert.txt");
    if bad.is_empty() {
        ctx.forget();
        let _ = std::fs::remove_file(f);
        return true;
    }
    let _ = std::fs::write(f, bad.join("\r\n"));
    false
}
/// Відповідь: чи можна стерти й теку даних
pub fn remove(ctx: &Ctx, p: &Place, with_revert: bool) -> wt_core::Result<bool> {
    ctx.reload();
    if with_revert && !revert(ctx) {
        // Без записів про попереднє решту вже не повернути, тож програма лишається
        let t = std::fs::read_to_string(ctx.data.join("revert.txt")).unwrap_or_default();
        return Err(wt_core::Error::new(format!("Повернулося не все, тож програму не видалено:\n{t}")));
    }
    wt_core::autoclean::remove(ctx)?;
    setup::uninstall(&ctx.reg, p, with_revert)
}
/// Програму вже відкрито: показуємо те вікно й передаємо йому файл
fn second(open: Option<&Path>) -> i32 {
    if let (Some(f), Ok(p)) = (open, Place::real())
        && wt_core::datadir::safe(&p.data)
    {
        let _ = std::fs::write(p.data.join("open.txt"), f.to_string_lossy().as_bytes());
    }
    unsafe {
        // Відкритою може бути й версія зі старою назвою. Так само може зватися й вікно Провідника з текою WinTweakOptimizer
        let mut last = None;
        while let Ok(h) = FindWindowExW(None, last, None, w!("WinTweakOptimizer")) {
            last = Some(h);
            let mut b = [0u16; 64];
            let n = GetClassNameW(h, &mut b) as usize;
            if IsWindowVisible(h).as_bool() && String::from_utf16_lossy(&b[..n]) != "CabinetWClass" {
                let _ = ShowWindow(h, SW_RESTORE);
                let _ = SetForegroundWindow(h);
                return 0;
            }
        }
    }
    menu::say("WinTweakOptimizer уже відкрито.", MB_ICONINFORMATION);
    0
}

/// Сам WebView2 це браузер зі своїм оновлювачем. Вікну мережа не потрібна зовсім: сторінка вбудована, `*.localhost` віддає програма.
/// Перший рядок ставить і сама Tauri
const OFFLINE: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection \
     --disable-background-networking --disable-component-update --disable-domain-reliability --disable-sync --no-pings \
     --host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE *.localhost\"";

fn window(o: wt_core::Opened, mode: Mode, portable: bool, here: PathBuf, open: Option<PathBuf>) -> i32 {
    if tauri::webview_version().is_err() {
        return oops(
            "Для вікна потрібен Microsoft Edge WebView2 Runtime. У Windows 11 він є завжди, у Windows 10 його приносять оновлення.\n\nВстановіть його зі сторінки Microsoft і запустіть WinTweakOptimizer знову:\nhttps://developer.microsoft.com/microsoft-edge/webview2",
        );
    }
    if mode == Mode::App {
        o.ctx.write_log(&format!("Запуск WinTweakOptimizer {}, Windows {} ({}.{})", setup::VERSION, o.ctx.win.version, o.ctx.win.build, o.ctx.win.ubr));
    }
    let web = o.ctx.data.join("web");
    let title = wt_core::lang::tr("Встановлення WinTweakOptimizer");
    let state = cmd::App::new(o, mode, portable, here, open);
    let built = tauri::Builder::default()
        .manage(state)
        .invoke_handler(cmd::all())
        .setup(move |app| {
            let mut b = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title(if mode == Mode::App { "WinTweakOptimizer" } else { &title })
                .decorations(false)
                .shadow(true)
                .center()
                .background_color(tauri::window::Color(23, 24, 26, 255))
                .data_directory(web)
                .additional_browser_args(OFFLINE)
                .on_navigation(|u| u.host_str() == Some("tauri.localhost") || u.scheme() == "tauri")
                .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);
            // За масштабу 150-200% на звичайному екрані місця менше, ніж треба вікну: не даємо йому вилізти за край
            let (w, h) = app.primary_monitor().ok().flatten().map_or((1120.0, 820.0), |m| {
                let (a, s) = (m.work_area().size, m.scale_factor());
                ((a.width as f64 / s - 16.0).clamp(480.0, 1120.0), (a.height as f64 / s - 16.0).clamp(400.0, 820.0))
            });
            b = if mode == Mode::App { b.inner_size(w, h).min_inner_size(w.min(640.0), h.min(480.0)) } else { b.inner_size(480.0, h.min(430.0)).resizable(false).maximizable(false) };
            let _w = b.build()?;
            #[cfg(feature = "look")]
            if let Some(n) = std::env::args().find_map(|a| a.strip_prefix("--page=").and_then(|n| n.parse::<usize>().ok())) {
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(5));
                    let _ = _w.eval(format!("document.querySelectorAll('#nav button')[{n}].click()"));
                });
            }
            Ok(())
        })
        .on_window_event(|w, e| {
            // Посеред зміни Windows вікно не закриваємо
            if let tauri::WindowEvent::CloseRequested { api, .. } = e
                && w.state::<cmd::App>().busy()
            {
                api.prevent_close();
            }
        })
        .build(tauri::generate_context!());
    let app = match built {
        Ok(a) => a,
        Err(e) => return oops(e),
    };
    static GONE: AtomicBool = AtomicBool::new(false);
    static DATA: Mutex<Option<bool>> = Mutex::new(None);
    app.run(|h, e| {
        if let tauri::RunEvent::Exit = e
            && !GONE.swap(true, Ordering::SeqCst)
        {
            *DATA.lock().unwrap() = h.state::<cmd::App>().removed();
            if let (Some(data), Ok(p)) = (*DATA.lock().unwrap(), Place::real()) {
                let _ = setup::remove_self(&p, data);
            }
        }
    });
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys() {
        let r = |v: &[&str]| Args::read(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(r(&["-AutoClean"]).autoclean && r(&["-RevertAll"]).revert_all);
        let a = r(&["--uninstall", "--quiet", "--revert"]);
        assert!(a.uninstall && a.quiet && a.revert && !a.silent);
        assert_eq!(r(&["--portable", "D:\\"]).portable, Some("D:\\".into()));
        assert!(r(&["немає.wtsave"]).open.is_none());
        assert!(!r(&["autoclean"]).autoclean, "назва файла не є ключем");
    }
}
