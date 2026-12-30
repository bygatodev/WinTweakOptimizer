//! Зміна мови: наші пункти меню дістають нові назви й лишаються ввімкненими. Окремий файл, бо мова одна на процес.
//! Пише лише в HKCU\Software\WinTweaker-Test.
use wt_core::reg::Reg;
use wt_core::state::State;
use wt_core::{Ctx, Win, engine, lang, os, special, tweaks};

#[test]
fn menu_follows_language() {
    let key = format!("Software\\WinTweaker-Test\\l{}", std::process::id());
    let dir = std::env::temp_dir().join(format!("wt-test-l{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let win = Win { build: 26200, ubr: 1, version: "25H2".into(), home: false };
    let user = wt_core::user::User { sid: "S-1-5-21-1".into(), other: false, home: dir.clone(), local: dir.clone(), roam: dir.clone() };
    let state = State { file: dir.join("state.json"), ..Default::default() };
    let ctx = Ctx::new(Reg::test(&key), Box::new(os::Windows), win, user, dir.clone(), r"C:\x.exe".into(), dir.join("log.txt"), state);
    let list = tweaks::for_this_pc(&ctx);
    let get = |k: &str| ctx.reg.text(&format!(r"HKLM\SOFTWARE\Classes\{k}"), "").unwrap_or_default();
    lang::init(Some("uk"));
    for id in ["c_takeown", "c_notepad"] {
        engine::set(&ctx, list.iter().find(|t| t.id == id).unwrap(), true).unwrap();
    }
    assert_eq!(get(r"*\shell\WT_TakeOwnership"), "Стати власником");
    lang::init(Some("en"));
    special::retitle(&ctx).unwrap();
    assert_eq!((get(r"*\shell\WT_TakeOwnership"), get(r"*\shell\WT_Notepad")), ("Take ownership".into(), "Open in Notepad".into()));
    assert!(get(r"*\shell\WT_TakeOwnership\command").contains("--menu own --en \"%1\""));
    assert!(get(r"Directory\shell\WT_Cmd").is_empty(), "вимкненого не вмикає");
    for id in ["c_takeown", "c_notepad"] {
        let t = list.iter().find(|t| t.id == id).unwrap();
        assert_eq!(engine::test(&ctx, t), engine::St::On);
        engine::set(&ctx, t, false).unwrap();
        assert_eq!(engine::test(&ctx, t), engine::St::Off, "вимикається й після зміни мови");
    }
    lang::init(Some("uk"));
    special::retitle(&ctx).unwrap();
    assert_eq!(lang::tr("Стати власником"), "Стати власником");
    let _ = Reg::new(None).delete_tree(&format!("HKCU\\{key}"));
    let _ = std::fs::remove_dir_all(&dir);
}
