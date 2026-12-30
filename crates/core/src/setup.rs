//! Встановлення, оновлення, портативна версія, видалення. Інсталятор і програма це один файл.
use crate::reg::{Data, Reg};
use crate::{Error, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use windows::Win32::UI::Shell::*;
use windows::core::GUID;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const UN: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\WinTweakOptimizer";
/// До 30.12.2026 програма звалася WinTweaker
const OLD_UN: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\WinTweaker";
const OLD_KIND: &str = r"HKLM\SOFTWARE\Classes\WinTweaker.Save";
const EXT: &str = r"HKLM\SOFTWARE\Classes\.wtsave";
const KIND: &str = r"HKLM\SOFTWARE\Classes\WinTweakOptimizer.Save";
const NOTE: &str = "\u{feff}Доки цей файл лежить поруч із WinTweakOptimizer.exe, програма портативна:\r\nстан і журнал зберігаються в теці data поруч.\r\n\r\nПокладіть сюди файл .wtsave, і на новій Windows програма сама запропонує відновити налаштування.\r\n";

/// Теки питаємо в самої Windows: змінні середовища могла підмінити звичайна програма
pub fn known(id: &GUID) -> PathBuf {
    unsafe {
        let Ok(p) = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None) else { return PathBuf::new() };
        let s = p.to_string().unwrap_or_default();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
        PathBuf::from(s)
    }
}
pub fn program_files() -> PathBuf {
    known(&FOLDERID_ProgramFilesX64)
}
#[derive(Clone)]
pub struct Place {
    pub dir: PathBuf,
    pub start: PathBuf,
    pub desk: PathBuf,
    pub data: PathBuf,
}
impl Place {
    pub fn real() -> Result<Place> {
        let [pf, start, desk, data] = [FOLDERID_ProgramFilesX64, FOLDERID_CommonPrograms, FOLDERID_PublicDesktop, FOLDERID_ProgramData].map(|g| known(&g));
        if [&pf, &start, &desk, &data].iter().any(|p| !p.is_absolute()) {
            return Err(Error::new("Windows не назвала своїх тек."));
        }
        Ok(Place { dir: pf.join("WinTweakOptimizer"), start: start.join("WinTweakOptimizer.lnk"), desk: desk.join("WinTweakOptimizer.lnk"), data: data.join("WinTweakOptimizer") })
    }
    pub fn app(&self) -> PathBuf {
        self.dir.join("WinTweakOptimizer.exe")
    }
    pub fn has_desk(&self) -> bool {
        self.desk.exists() || self.old()[2].exists()
    }
    /// Те саме від WinTweaker: тека програми, ярлик у Пуску, ярлик на столі
    fn old(&self) -> [PathBuf; 3] {
        [self.dir.with_file_name("WinTweaker"), self.start.with_file_name("WinTweaker.lnk"), self.desk.with_file_name("WinTweaker.lnk")]
    }
}
/// Яку версію встановлено. Порожньо: жодної
pub fn installed(reg: &Reg) -> String {
    reg.text(UN, "DisplayVersion").or_else(|| reg.text(OLD_UN, "DisplayVersion")).unwrap_or_default()
}
/// Спершу поруч, потім заміна: обрив не лишить половини програми. Запущений файл відсуваємо, бо замінити його не можна
pub fn replace(file: &Path, bytes: &[u8]) -> Result<()> {
    let (new, old) = (crate::state::with(file, ".new"), crate::state::with(file, ".old"));
    let _ = fs::remove_file(&old);
    fs::write(&new, bytes)?;
    if fs::rename(&new, file).is_ok() {
        return Ok(());
    }
    for _ in 0..10 {
        let moved = !file.exists() || fs::rename(file, &old).is_ok();
        if moved && fs::rename(&new, file).is_ok() {
            let _ = fs::remove_file(&old);
            return Ok(());
        }
        if moved {
            let _ = fs::rename(&old, file);
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let _ = fs::remove_file(&new);
    Err(Error::new(format!("Не вдалося замінити {}. Закрийте WinTweakOptimizer і спробуйте ще раз.", file.display())))
}
fn changed() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}
pub fn install(reg: &Reg, p: &Place, exe: &[u8], desk: bool) -> Result<()> {
    if fs::symlink_metadata(&p.dir).is_ok_and(|m| m.is_symlink()) {
        return Err(Error::new(format!("{} веде деінде. Приберіть це посилання й спробуйте ще раз.", p.dir.display())));
    }
    fs::create_dir_all(&p.dir)?;
    let app = p.app();
    replace(&app, exe)?;
    // Окремий інсталятор 2.x більше не потрібен
    let _ = fs::remove_file(p.dir.join("setup.exe"));
    crate::os::make_link(&p.start, &app)?;
    if desk {
        crate::os::make_link(&p.desk, &app)?;
    } else if p.desk.exists() {
        fs::remove_file(&p.desk)?;
    }
    let a = app.display().to_string();
    let s = |t: &str| Data::Str(t.into());
    for (n, d) in [
        ("DisplayName", s("WinTweakOptimizer")),
        ("DisplayVersion", s(VERSION)),
        ("Publisher", s("gato")),
        ("DisplayIcon", s(&a)),
        ("InstallLocation", s(&p.dir.display().to_string())),
        ("UninstallString", s(&format!("\"{a}\" --uninstall"))),
        ("QuietUninstallString", s(&format!("\"{a}\" --uninstall --quiet"))),
        ("EstimatedSize", Data::Dword(exe.len() as u32 / 1024)),
        ("NoModify", Data::Dword(1)),
        ("NoRepair", Data::Dword(1)),
    ] {
        reg.set(UN, n, &d)?;
    }
    reg.set(EXT, "", &s("WinTweakOptimizer.Save"))?;
    reg.set(KIND, "", &s(&crate::lang::tr("Збереження WinTweakOptimizer")))?;
    reg.set(&format!(r"{KIND}\DefaultIcon"), "", &s(&format!("{a},0")))?;
    reg.set(&format!(r"{KIND}\shell\open\command"), "", &s(&format!("\"{a}\" \"%1\"")))?;
    drop_old(reg, p)?;
    changed();
    Ok(())
}
/// Прибирає WinTweaker, місце якого щойно зайняла ця програма. Записи про зміни вже перейшли (`datadir::adopt`)
fn drop_old(reg: &Reg, p: &Place) -> Result<()> {
    let [dir, start, desk] = p.old();
    for n in ["setup.exe", "WinTweaker.exe", "WinTweaker.exe.old", "WinTweaker.exe.new"] {
        let _ = fs::remove_file(dir.join(n));
    }
    // Лише порожню: у теку могли покласти щось своє
    let _ = fs::remove_dir(&dir);
    for f in [start, desk] {
        let _ = fs::remove_file(f);
    }
    for k in [OLD_UN, OLD_KIND] {
        if reg.exists(k) {
            reg.delete_tree(k)?;
        }
    }
    Ok(())
}
pub fn portable(to: &Path, exe: &[u8]) -> Result<PathBuf> {
    let d = to.join("WinTweakOptimizer");
    fs::create_dir_all(&d)?;
    replace(&d.join("WinTweakOptimizer.exe"), exe)?;
    fs::write(d.join("portable.txt"), crate::lang::tr(NOTE))?;
    Ok(d)
}
/// Прибирає саму програму. Теку даних стирає, лише якщо все повернуто й записів інших людей там немає
/// Відповідь: чи можна стерти теку даних цілком
pub fn uninstall(reg: &Reg, p: &Place, reverted: bool) -> Result<bool> {
    for f in [&p.start, &p.desk] {
        let _ = fs::remove_file(f);
    }
    for k in [UN, EXT, KIND] {
        if reg.exists(k) {
            reg.delete_tree(k)?;
        }
    }
    changed();
    let _ = fs::remove_file(p.data.join("install.ps1"));
    let states = fs::read_dir(&p.data).into_iter().flatten().flatten().any(|f| {
        let n = f.file_name().to_string_lossy().to_lowercase();
        n.starts_with("state-") && n.ends_with(".json")
    });
    let data = reverted && !states && crate::datadir::safe(&p.data);
    if data {
        // Дані вікна ще тримає цей самий процес, тож їх прибере cmd, коли він завершиться
        let _ = fs::remove_dir_all(&p.data);
    }
    // Лише власні файли: у теку могли покласти щось своє
    for n in ["setup.exe", "WinTweakOptimizer.exe.old", "WinTweakOptimizer.exe.new"] {
        let _ = fs::remove_file(p.dir.join(n));
    }
    let _ = fs::remove_file(p.app());
    let _ = fs::remove_dir(&p.dir);
    Ok(data)
}
/// Сам себе файл видалити не може: за кілька секунд це зробить cmd. Тека програми зникне, лише якщо порожня
pub fn remove_self(p: &Place, data: bool) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let me = std::env::current_exe()?;
    let mine = me.to_string_lossy().eq_ignore_ascii_case(&p.app().to_string_lossy());
    let data = data && crate::datadir::safe(&p.data);
    if !mine && !data {
        return Ok(());
    }
    let mut c = std::process::Command::new(crate::os::system32("cmd.exe"));
    crate::os::clean_env(&mut c);
    c.env("WT_APP", p.app()).env("WT_DIR", &p.dir).env("WT_DATA", &p.data);
    let more = if data { " & rd /s /q \"%WT_DATA%\"" } else { "" };
    c.raw_arg(format!("/d /c \"ping.exe 127.0.0.1 -n 5 >nul & del /q \"%WT_APP%\" & rd \"%WT_DIR%\"{more}\""));
    c.current_dir(crate::os::system32("")).creation_flags(0x0800_0000).spawn()?;
    Ok(())
}
/// Програмі, що працює, даємо час закритися самій
pub fn close_app(p: &Place) -> Result<()> {
    if [p.app(), p.old()[0].join("WinTweaker.exe")].iter().all(|a| crate::user::close(a, Duration::from_secs(8))) {
        Ok(())
    } else {
        Err(Error::new("WinTweakOptimizer відкрито, і він зараз щось робить. Дочекайтеся кінця, закрийте його й спробуйте ще раз."))
    }
}
