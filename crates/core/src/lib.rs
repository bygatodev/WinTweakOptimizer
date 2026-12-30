//! Ядро WinTweakOptimizer 3: уся логіка без вікна.
pub mod about;
pub mod apps;
pub mod autoclean;
pub mod clean;
pub mod datadir;
pub mod dns;
pub mod drive;
pub mod engine;
pub mod extras;
pub mod hw;
pub mod lang;
pub mod leftovers;
pub mod live;
pub mod menu;
pub mod net;
pub mod os;
pub mod own;
pub mod perdisk;
pub mod reg;
pub mod restore;
pub mod save;
pub mod setup;
pub mod shellmenu;
pub mod special;
pub mod startup;
pub mod state;
pub mod surface;
pub mod sys;
pub mod tools;
pub mod tweaks;
pub mod update;
pub mod user;
pub mod validate;
pub mod vault;
pub mod verbs;
pub mod volumes;
pub mod web;

use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

#[derive(Debug, Clone, PartialEq)]
pub struct Error(pub String);
pub type Result<T> = std::result::Result<T, Error>;
impl Error {
    pub fn new(s: impl Into<String>) -> Self {
        Error(s.into())
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error(e.to_string())
    }
}

/// Що це за Windows
#[derive(Clone, Debug)]
pub struct Win {
    pub build: u32,
    pub ubr: u32,
    pub version: String,
    /// Home: частину політик Microsoft обіцяє лише для Pro й вище
    pub home: bool,
}
impl Win {
    pub fn is11(&self) -> bool {
        self.build >= 22000
    }
    /// Нові Пуск і панель завдань: 24H2 і 25H2 дістали їх з оновленням осені 2026
    pub fn autumn(&self) -> bool {
        self.build >= 26300 || (matches!(self.build, 26100 | 26200) && self.ubr >= 9445)
    }
    pub fn read(reg: &reg::Reg) -> Win {
        const K: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        Win {
            build: reg.text(K, "CurrentBuildNumber").and_then(|s| s.parse().ok()).unwrap_or(0),
            ubr: reg.dword(K, "UBR").unwrap_or(0),
            version: reg.text(K, "DisplayVersion").or_else(|| reg.text(K, "ReleaseId")).unwrap_or_default(),
            home: reg.text(K, "EditionID").unwrap_or_default().starts_with("Core"),
        }
    }
}

pub struct Ctx {
    pub reg: reg::Reg,
    pub os: Box<dyn os::Os>,
    pub win: Win,
    pub user: user::User,
    /// Захищена тека: `C:\ProgramData\WinTweakOptimizer`
    pub data: PathBuf,
    /// Програма, яку кличуть пункти меню правої кнопки
    pub menu_exe: PathBuf,
    pub log: PathBuf,
    /// Лише для тестів: без прав адміністратора закритої теки не створити
    pub plain_temp: bool,
    state: Mutex<state::State>,
}
/// Відкрите ядро й те, про що варто сказати людині
pub struct Opened {
    pub ctx: Ctx,
    /// Куди відсунуто чужу теку даних
    pub moved: Option<PathBuf>,
}
impl Ctx {
    #[allow(clippy::too_many_arguments)]
    pub fn new(reg: reg::Reg, os: Box<dyn os::Os>, win: Win, user: user::User, data: PathBuf, menu_exe: PathBuf, log: PathBuf, state: state::State) -> Ctx {
        Ctx { reg, os, win, user, data, menu_exe, log, plain_temp: false, state: Mutex::new(state) }
    }
    /// `portable`: тека програми, якщо поруч лежить portable.txt
    pub fn open(portable: Option<&std::path::Path>) -> Result<Opened> {
        let user = user::User::detect();
        let reg = user.reg();
        let data = setup::known(&windows::Win32::UI::Shell::FOLDERID_ProgramData).join("WinTweakOptimizer");
        if !data.is_absolute() {
            return Err(Error::new("Windows не назвала теки ProgramData."));
        }
        let old = data.with_file_name("WinTweaker");
        let app = setup::program_files().join(r"WinTweaker\WinTweaker.exe");
        let renamed = datadir::adopt(&old, &data, || user::close(&app, std::time::Duration::from_secs(8)))?;
        let moved = datadir::prepare(&data)?;
        let store = portable.map_or(data.clone(), |p| p.join("data"));
        std::fs::create_dir_all(&store)?;
        let name = format!("state-{}.json", user.sid);
        // На цьому ПК програма вже щось міняла: портативна веде той самий запис, щоб повернення було точним
        let file = if data.join(&name).exists() { data.join(&name) } else { store.join(&name) };
        let log = store.join("WinTweakOptimizer.log");
        if std::fs::metadata(&log).is_ok_and(|m| m.len() > 1 << 20) {
            let _ = std::fs::rename(&log, state::with(&log, ".old"));
        }
        let win = Win::read(&reg);
        let state = state::State::load(&file);
        lang::init(state.opts.get("lang").and_then(|v| v.as_str()));
        let menu = data.join("WinTweakOptimizer.exe");
        let ctx = Ctx::new(reg, Box::new(os::Windows), win, user, data, menu, log, state);
        if renamed {
            ctx.write_log("Записи WinTweaker перейшли до WinTweakOptimizer");
            ctx.settle();
            // Лише порожню
            if autoclean::OLD.iter().all(|t| ctx.os.tasks(t).is_empty()) {
                let _ = std::fs::remove_dir(&old);
            }
        }
        Ok(Opened { ctx, moved })
    }
    pub fn temp(&self, name: &str) -> Result<datadir::TempDir> {
        if self.plain_temp { datadir::TempDir::plain(&self.data, name) } else { datadir::TempDir::new(&self.data, name) }
    }
    /// Меню й Планувальник кличуть програму за шляхом: після оновлення чи нової назви його треба поправити
    pub fn settle(&self) {
        for (what, r) in [("Автоочищення", autoclean::refresh(self)), ("Меню правої кнопки", special::refresh_menu(self))] {
            if let Err(e) = r {
                self.write_log(&format!("{what}: {e}"));
            }
        }
    }
    /// Інша копія могла щось змінити, доки ця чекала
    pub fn reload(&self) {
        let mut s = self.state();
        *s = state::State::load(&s.file);
    }
    /// Після вдалого повернення всього запис більше не потрібен
    pub fn forget(&self) {
        let f = self.state().file.clone();
        for t in ["", ".prev", ".new", ".bad"] {
            let _ = std::fs::remove_file(state::with(&f, t));
        }
    }
    pub fn program_data(&self) -> PathBuf {
        self.data.parent().map(PathBuf::from).unwrap_or_default()
    }
    /// Паніка в іншому потоці не повинна забрати в людини можливість повернути зміни
    pub fn state(&self) -> MutexGuard<'_, state::State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn write_log(&self, text: &str) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&self.log) {
            let _ = writeln!(f, "{}  {}", now(true), text.replace('\n', "; "));
        }
    }
}

type Say = dyn Fn(&str, f64) + Send + Sync;
/// Поступ довгої дії та прохання зупинитися
#[derive(Clone)]
pub struct Step {
    stop: Arc<AtomicBool>,
    say: Arc<Say>,
}
impl Step {
    pub fn new(say: impl Fn(&str, f64) + Send + Sync + 'static) -> Step {
        Step { stop: Default::default(), say: Arc::new(say) }
    }
    pub fn silent() -> Step {
        Step::new(|_, _| {})
    }
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst)
    }
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
    /// Показує, що робиться. Помилка, якщо людина натиснула «Скасувати»
    pub fn go(&self, text: &str, part: f64) -> Result<()> {
        if self.stopped() {
            return Err(Error::new(CANCELLED));
        }
        (self.say)(text, part);
        Ok(())
    }
}
pub const CANCELLED: &str = "Скасовано";

/// Місцевий час, як у журналі 2.x
pub fn now(seconds: bool) -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let s = format!("{:04}-{:02}-{:02} {:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute);
    if seconds { format!("{s}:{:02}", t.wSecond) } else { s }
}
