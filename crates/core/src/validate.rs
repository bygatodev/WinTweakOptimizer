//! Файл збереження міг скласти хто завгодно. Тут вирішується, що з нього взагалі можна взяти.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

/// Одне значення реєстру у файлі збереження. Двійкове лежить у base64
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Item {
    pub p: String,
    pub n: String,
    pub k: String,
    pub v: Value,
}

const EXP: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer";
/// Гілки з власними налаштуваннями людини. `*`: усі прості значення гілки
pub const PERSON: [(&str, &str); 30] = [
    (r"HKCU\Control Panel\Mouse", "*"),
    (r"HKCU\Control Panel\Keyboard", "*"),
    (r"HKCU\Control Panel\International", "*"),
    (r"HKCU\Control Panel\International\User Profile", "*"),
    (
        r"HKCU\Control Panel\Desktop",
        "CaretWidth,CursorBlinkRate,DragFullWindows,FontSmoothing,FontSmoothingType,FontSmoothingGamma,FontSmoothingOrientation,MenuShowDelay,ScreenSaveActive,ScreenSaveTimeOut,ScreenSaverIsSecure,SCRNSAVE.EXE,WallpaperStyle,TileWallpaper,WheelScrollLines,WheelScrollChars,UserPreferencesMask,JPEGImportQuality",
    ),
    (r"HKCU\Control Panel\Colors", "*"),
    (r"HKCU\Control Panel\Cursors", "*"),
    (r"HKCU\Control Panel\Accessibility\StickyKeys", "*"),
    (r"HKCU\Control Panel\Accessibility\ToggleKeys", "*"),
    (r"HKCU\Control Panel\Accessibility\Keyboard Response", "*"),
    (r"HKCU\Keyboard Layout\Preload", "*"),
    (r"HKCU\Keyboard Layout\Substitutes", "*"),
    (r"HKCU\Keyboard Layout\Toggle", "*"),
    (r"HKCU\Software\Microsoft\Input\Settings", "*"),
    (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced", "*"),
    (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\CabinetState", "*"),
    (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\OperationStatusManager", "EnthusiastMode"),
    (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\HideDesktopIcons\NewStartPanel", "*"),
    (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\AutoplayHandlers", "DisableAutoplay"),
    (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent", "*"),
    (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "*"),
    (r"HKCU\Software\Microsoft\Windows\DWM", "*"),
    (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Search", "SearchboxTaskbarMode"),
    (r"HKCU\Software\Microsoft\Windows\CurrentVersion\Start", "AllAppsViewMode,ShowRecentList,ShowFrequentList"),
    (r"HKCU\Software\Microsoft\Windows\CurrentVersion\PrecisionTouchPad", "*"),
    (r"HKCU\Software\Microsoft\GameBar", "*"),
    (r"HKCU\Software\Microsoft\Clipboard", "EnableClipboardHistory"),
    (r"HKCU\Software\Microsoft\TabletTip\1.7", "*"),
    (r"HKCU\Software\Microsoft\Notepad", "*"),
    (r"HKCU\Software\Microsoft\Windows\CurrentVersion\StorageSense\Parameters\StoragePolicy", "*"),
];
pub const TASKBAND: [&str; 4] = ["Favorites", "FavoritesResolve", "FavoritesChanges", "FavoritesVersion"];
pub fn taskband() -> String {
    format!(r"{EXP}\Taskband")
}

fn control(s: &str) -> bool {
    s.chars().any(|c| (c as u32) < 0x20)
}
fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}
/// Шляхи до програм не проходять: дозволено лише вказівники миші та заставку, і лише ті, що є в самій Windows
pub fn person(i: &Item, win: &Path) -> bool {
    let Some(b) = PERSON.iter().find(|b| b.0.eq_ignore_ascii_case(&i.p)) else {
        return false;
    };
    if i.n.chars().count() > 80 || !i.n.chars().all(|c| word(c) || " .-".contains(c)) {
        return false;
    }
    if b.1 != "*" && !b.1.split(',').any(|n| n.eq_ignore_ascii_case(&i.n)) {
        return false;
    }
    let text = match (i.k.as_str(), &i.v) {
        ("DWord", Value::Number(n)) => {
            return n.as_i64().is_some_and(|n| n >= i32::MIN as i64 && n <= u32::MAX as i64);
        }
        ("QWord", Value::Number(n)) => return n.is_i64() || n.is_u64(),
        ("Binary", Value::String(s)) => return s.len() <= 8192 && unbase64(s).is_some(),
        ("String" | "ExpandString", Value::String(s)) => s,
        ("String" | "ExpandString", Value::Null) => return true,
        _ => return false,
    };
    if text.chars().count() > 400 || control(text) {
        return false;
    }
    if text.is_empty() {
        return true;
    }
    if i.n.eq_ignore_ascii_case("SCRNSAVE.EXE") {
        return win_file(text, win, "System32", &["scr"]);
    }
    if i.p.to_lowercase().ends_with(r"\cursors") && text.contains(['\\', '/']) {
        return win_file(text, win, "Cursors", &["cur", "ani"]);
    }
    !text.contains('\\')
}
/// Файл лежить просто в указаній теці Windows і справді існує
fn win_file(value: &str, win: &Path, folder: &str, ext: &[&str]) -> bool {
    let low = value.to_lowercase();
    let win = win.to_string_lossy().trim_end_matches('\\').to_lowercase();
    let full = match ["%systemroot%", "%windir%"].iter().find_map(|p| low.strip_prefix(p)) {
        Some(rest) => format!("{win}{rest}"),
        None => low,
    };
    let Some(name) = full.strip_prefix(&format!(r"{win}\{}\", folder.to_lowercase())) else {
        return false;
    };
    let Some((stem, e)) = name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty() && stem.chars().all(|c| word(c) || c == ' ' || c == '-') && ext.contains(&e) && Path::new(&full).is_file()
}

/// Ці змінні підміняють програми або бібліотеки, які запускає Windows та інструменти розробника
const ENV_DENY: [&str; 48] = [
    "complus_",
    "cor_",
    "coreclr_",
    "dotnet_startup_hooks",
    "dotnet_additional_deps",
    "dotnet_shared_store",
    "dotnet_root",
    "userinitmprlogonscript",
    "windir",
    "systemroot",
    "systemdrive",
    "comspec",
    "pathext",
    "psmodulepath",
    "path",
    "temp",
    "tmp",
    "userprofile",
    "homedrive",
    "homepath",
    "appdata",
    "localappdata",
    "programdata",
    "allusersprofile",
    "programfiles",
    "commonprogram",
    "onedrive",
    "__compat_layer",
    "node_options",
    "pythonstartup",
    "pythonhome",
    "pythonpath",
    "perl5opt",
    "rubyopt",
    "java_tool_options",
    "_java_options",
    "jdk_java_options",
    "git_ssh",
    "git_exec_path",
    "git_external_diff",
    "openssl_conf",
    "openssl_engines",
    "qt_plugin_path",
    "vsjitdebugger",
    "bash_env",
    "prompt_command",
    "webview2_",
    "rustc",
];
const ENV_EXACT: [&str; 15] = ["windir", "path", "temp", "tmp", "systemroot", "systemdrive", "comspec", "appdata", "env", "editor", "visual", "pager", "browser", "cargo_home", "rustup_home"];
pub fn env(i: &Item) -> bool {
    let n = i.n.to_lowercase();
    let first = i.n.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
    let denied = ENV_EXACT.contains(&n.as_str()) || n.ends_with("_preload") || ENV_DENY.iter().any(|d| !ENV_EXACT.contains(d) && n.starts_with(d));
    let Value::String(v) = &i.v else { return false };
    first
        && i.n.len() <= 121
        && i.n.chars().all(|c| c.is_ascii_alphanumeric() || "_.()-".contains(c))
        && !denied
        && ["String", "ExpandString"].contains(&i.k.as_str())
        && v.chars().count() <= 4000
        && !control(v)
        && !v.trim_start().starts_with(r"\\")
        && !v.trim_start().starts_with("//")
}
/// Схоже на ключ чи пароль: не позначаємо й попереджаємо
pub fn env_secret(name: &str) -> bool {
    let n = name.to_lowercase();
    ["key", "token", "secret", "passw", "pwd", "credential", "auth", "cookie", "session", "private", "dsn", "connection"].iter().any(|w| n.contains(w))
}
pub fn path_dir(d: &str) -> bool {
    let b = d.as_bytes();
    let disk = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
    let var = d.strip_prefix('%').and_then(|r| r.split_once('%')).is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| word(c) || "()".contains(c)));
    let rest = if disk { &d[3..] } else { d };
    (disk || var) && d.chars().count() <= 400 && !control(d) && !rest.contains([';', '"', '<', '>', '|', '*', '?'])
}
/// Завдання Планувальника, які можна вимикати з файла: не з гілки Windows, хоч як би записали шлях
pub fn task_path(p: &str) -> Option<String> {
    let parts: Vec<&str> = p.split(['\\', '/']).map(str::trim).filter(|s| !s.is_empty()).collect();
    if parts.is_empty() || parts[0].eq_ignore_ascii_case("microsoft") || p.contains('*') || control(p) || parts.iter().any(|s| s.chars().all(|c| c == '.')) {
        return None;
    }
    Some(format!("\\{}", parts.join("\\")))
}
pub fn lang(tag: &str) -> bool {
    let mut p = tag.split('-');
    let first = p.next().unwrap_or("");
    let rest: Vec<&str> = p.collect();
    (2..=3).contains(&first.len())
        && first.chars().all(|c| c.is_ascii_alphabetic())
        && rest.len() <= 3
        && rest.iter().all(|s| (2..=8).contains(&s.len()) && s.chars().all(|c| c.is_ascii_alphanumeric()))
}
/// `0422:00020422` або `0804:{…}{…}`
pub fn input_tip(t: &str) -> bool {
    let hex = |s: &str, n: usize| s.len() == n && s.chars().all(|c| c.is_ascii_hexdigit());
    let Some((l, k)) = t.split_once(':') else {
        return false;
    };
    let guids = || {
        let v: Vec<&str> = k.strip_prefix('{')?.strip_suffix('}')?.split("}{").collect();
        Some(v.len() == 2 && v.iter().all(|g| g.len() == 36 && g.chars().all(|c| c.is_ascii_hexdigit() || c == '-')))
    };
    hex(l, 4) && (hex(k, 8) || guids() == Some(true))
}
pub fn package_id(s: &str) -> bool {
    s.len() <= 120 && s.starts_with(|c: char| c.is_ascii_alphanumeric()) && s.chars().all(|c| c.is_ascii_alphanumeric() || "_.+-".contains(c))
}
pub fn wallpaper(n: &str) -> bool {
    n.strip_prefix("wallpaper.").is_some_and(|e| ["jpg", "jpeg", "jfif", "png", "bmp", "gif", "tif", "tiff", "webp"].contains(&e.to_lowercase().as_str()))
}
/// Ярлик із чужого файла може вдавати браузер, а запускати команду
pub fn pin(target: &str, args: &str) -> bool {
    const NO: [&str; 24] = [
        "powershell",
        "pwsh",
        "cmd",
        "wscript",
        "cscript",
        "mshta",
        "rundll32",
        "regsvr32",
        "msiexec",
        "conhost",
        "forfiles",
        "wmic",
        "schtasks",
        "bash",
        "wsl",
        "node",
        "msbuild",
        "installutil",
        "explorer",
        "curl",
        "certutil",
        "bitsadmin",
        "wt",
        "hh",
    ];
    if target.is_empty() {
        return args.trim().is_empty(); // Провідник та застосунки зі Store: цілі-файла немає
    }
    let p = Path::new(target);
    let stem = p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    target.as_bytes().get(1) == Some(&b':')
        && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        && p.is_file()
        && (args.trim().is_empty() || !(NO.contains(&stem.as_str()) || stem.starts_with("python")))
}

pub fn unbase64(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let chunks = s.as_bytes().chunks(4);
    let last = chunks.len().saturating_sub(1);
    for (i, c) in chunks.enumerate() {
        let pad = c.iter().rev().take_while(|b| **b == b'=').count();
        if pad > 2 || (pad > 0 && i != last) {
            return None;
        }
        let mut n = 0u32;
        if c[..4 - pad].contains(&b'=') {
            return None;
        }
        for b in c {
            n = n << 6
                | match b {
                    b'A'..=b'Z' => b - b'A',
                    b'a'..=b'z' => b - b'a' + 26,
                    b'0'..=b'9' => b - b'0' + 52,
                    b'+' => 62,
                    b'/' => 63,
                    b'=' => 0,
                    _ => return None,
                } as u32;
        }
        out.extend(&n.to_be_bytes()[1..4 - pad]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn it(p: &str, n: &str, k: &str, v: Value) -> Item {
        Item { p: p.into(), n: n.into(), k: k.into(), v }
    }
    fn win() -> std::path::PathBuf {
        crate::os::system32("").parent().unwrap().to_path_buf()
    }
    #[test]
    fn person_lets_only_harmless() {
        let w = win();
        let m = r"HKCU\Control Panel\Mouse";
        let d = r"HKCU\Control Panel\Desktop";
        let c = r"HKCU\Control Panel\Cursors";
        for good in [
            it(m, "MouseSpeed", "String", json!("1")),
            it(d, "SCRNSAVE.EXE", "String", json!(r"%SystemRoot%\System32\scrnsave.scr")),
            it(c, "Arrow", "ExpandString", json!(r"%SystemRoot%\cursors\aero_arrow.cur")),
            it(d, "UserPreferencesMask", "Binary", json!("nh4HgBIAAAA=")),
        ] {
            assert!(person(&good, &w), "{good:?}");
        }
        for bad in [
            it(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run", "a", "String", json!("calc")),
            it(r"HKLM\Control Panel\Mouse", "MouseSpeed", "String", json!("1")),
            it(m, "a\\b", "String", json!("1")),
            it(m, "MouseSpeed", "MultiString", json!(["1"])),
            it(m, "MouseSpeed", "DWord", json!("1")),
            it(m, "MouseSpeed", "String", json!(r"C:\evil.exe")),
            it(m, "MouseSpeed", "String", json!("1\n2")),
            it(d, "SCRNSAVE.EXE", "String", json!(r"C:\Users\x\evil.scr")),
            it(d, "SCRNSAVE.EXE", "String", json!(r"%SystemRoot%\System32\..\Temp\e.scr")),
            it(d, "SCRNSAVE.EXE", "String", json!("evil.scr")),
            it(d, "Wallpaper", "String", json!("x")),
            it(c, "Arrow", "String", json!(r"\\server\share\a.cur")),
            it(m, "MouseSpeed", "Binary", json!("***")),
        ] {
            assert!(!person(&bad, &w), "{bad:?}");
        }
    }
    #[test]
    fn env_denies_code_loading() {
        let e = |n: &str, v: &str| env(&it(r"HKCU\Environment", n, "String", json!(v)));
        assert!(e("MY_APP", "1") && e("JAVA_HOME", r"C:\jdk") && e("GOPATH", r"D:\go"));
        assert!(e("TEMPERATURE", "1") && e("PATHFINDER", "x"), "лише точний збіг");
        for n in [
            "COR_PROFILER",
            "cor_enable_profiling",
            "Path",
            "PATHEXT",
            "PSModulePath",
            "NODE_OPTIONS",
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            "LD_PRELOAD",
            "windir",
            "1A",
            "a=b",
            "TEMP",
            "OneDriveCommercial",
        ] {
            assert!(!e(n, "1"), "{n}");
        }
        assert!(!e("A", r"\\server\x") && !e("A", " //server/x") && !e("A", "a\0b"));
        assert!(env_secret("OPENAI_API_KEY") && !env_secret("JAVA_HOME"));
    }
    #[test]
    fn paths_and_tasks() {
        assert!(path_dir(r"C:\Tools\bin") && path_dir(r"%USERPROFILE%\go\bin"));
        for p in [r"\\srv\x", "tools", r"C:\a;D:\b", r"%\x", "C:x", r"C:\a|b", ""] {
            assert!(!path_dir(p), "{p}");
        }
        assert_eq!(task_path(r"My\Task").as_deref(), Some(r"\My\Task"));
        for p in [r"\Microsoft\Windows\X", r"/microsoft//Windows/X", r"\\ Microsoft \X", r"\a\..\Microsoft\X", "", r"\*"] {
            assert_eq!(task_path(p), None, "{p}");
        }
    }
    #[test]
    fn small_checks() {
        assert!(lang("uk") && lang("zh-Hans-CN") && !lang("uk; calc") && !lang("u"));
        assert!(input_tip("0422:00020422") && input_tip("0804:{81D4E9C9-1D3B-41BC-9E6C-4B40BF79E35E}{FA550B04-5AD7-411F-A5AC-CA038EC515D7}") && !input_tip("0422:$(calc)"));
        assert!(package_id("Notepad++.Notepad++") && !package_id("--source") && !package_id("a b") && !package_id("a'b"));
        assert!(wallpaper("wallpaper.jpg") && !wallpaper(r"wallpaper.jpg\..\x") && !wallpaper("wallpaper.exe"));
        let ps = crate::os::system32(r"WindowsPowerShell\v1.0\powershell.exe").display().to_string();
        assert!(pin("", "") && !pin("", "x") && pin(&ps, "") && !pin(&ps, "-c calc") && !pin(r"C:\нема.exe", "") && !pin(r"\\s\a.exe", ""));
        for b in [&b""[..], b"a", b"ab", b"abc", &[0, 255, 7, 9]] {
            assert_eq!(unbase64(&crate::os::base64(b)).as_deref(), Some(b));
        }
        assert!(unbase64("=AAA").is_none() && unbase64("A===").is_none() && unbase64("AA==AAAA").is_none());
    }
}
