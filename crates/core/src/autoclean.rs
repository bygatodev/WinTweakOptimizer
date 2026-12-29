//! Самостійне очищення. Два завдання: системне чистить Windows, а теку людини чистить друге, з її ж звичайними правами.
use crate::os::good;
use crate::{Ctx, Error, Result, Step, clean};
use std::path::{Path, PathBuf};

pub const SYSTEM: &str = r"\WinTweakOptimizer AutoClean";
pub const PERSON: &str = r"\WinTweakOptimizer AutoClean User";
/// Так вони звалися, коли програма була WinTweaker
pub const OLD: [&str; 2] = [r"\WinTweaker AutoClean", r"\WinTweaker AutoClean User"];

/// off, week або day
pub fn status(ctx: &Ctx) -> &'static str {
    let on = |t: &str| ctx.os.tasks(t).first().is_some_and(|t| t.enabled);
    let Some(name) = [SYSTEM, OLD[0]].into_iter().find(|t| on(t)) else { return "off" };
    let known = ctx.state().opts.get("autoclean").and_then(|v| v.as_str()).map(str::to_string);
    let day = match known {
        Some(k) => k == "day",
        // Завдання створила версія 2.x: питаємо саме завдання
        None => ctx
            .os
            .script("[string](Get-ScheduledTask -TaskPath '\\' -TaskName $env:WT_NAME).Triggers[0].DaysInterval", &[("WT_NAME", name.trim_start_matches('\\'))])
            .is_ok_and(|o| o.code == 0 && o.out.trim() == "1"),
    };
    if day { "day" } else { "week" }
}
pub fn set(ctx: &Ctx, when: &str) -> Result<()> {
    match when {
        "off" => remove(ctx)?,
        "day" | "week" => {
            // Завдання має права системи, тож запускає копію з захищеної теки
            let exe = keep_copy(ctx)?;
            const CODE: &str = r"$tr=if($env:WT_WHEN -eq 'day'){New-ScheduledTaskTrigger -Daily -At '12:00'}else{New-ScheduledTaskTrigger -Weekly -DaysOfWeek Sunday -At '12:00'}
$st=New-ScheduledTaskSettingsSet -StartWhenAvailable -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit (New-TimeSpan -Hours 1)
[void](Register-ScheduledTask -TaskName 'WinTweakOptimizer AutoClean' -Action (New-ScheduledTaskAction -Execute $env:WT_EXE -Argument '--autoclean') -Trigger $tr -Settings $st -Principal (New-ScheduledTaskPrincipal -UserId 'S-1-5-18' -RunLevel Highest -LogonType ServiceAccount) -Description 'Тихе очищення тимчасових файлів Windows (WinTweakOptimizer)' -Force)
[void](Register-ScheduledTask -TaskName 'WinTweakOptimizer AutoClean User' -Action (New-ScheduledTaskAction -Execute $env:WT_EXE -Argument '--autoclean-user') -Trigger $tr -Settings $st -Principal (New-ScheduledTaskPrincipal -UserId $env:WT_SID -RunLevel Limited -LogonType Interactive) -Description 'Тихе очищення ваших тимчасових файлів (WinTweakOptimizer)' -Force)";
            good("Планувальник", ctx.os.script(CODE, &[("WT_WHEN", when), ("WT_EXE", &exe.display().to_string()), ("WT_SID", &ctx.user.sid)])?, &[0])?;
            drop_tasks(ctx, &OLD)?;
        }
        _ => return Err(Error::new("Невідомий розклад.")),
    }
    ctx.state().save_opt("autoclean", when)?;
    ctx.write_log(&format!("Автоочищення: {when}"));
    Ok(())
}
pub fn remove(ctx: &Ctx) -> Result<()> {
    drop_tasks(ctx, &[SYSTEM, PERSON, OLD[0], OLD[1]])
}
fn drop_tasks(ctx: &Ctx, list: &[&str]) -> Result<()> {
    for t in list {
        if !ctx.os.tasks(t).is_empty() {
            good("schtasks", ctx.os.tool("schtasks.exe", &["/delete", "/tn", t, "/f"])?, &[0])?;
        }
    }
    Ok(())
}
/// Після оновлення програми завдання має запускати нову версію; завдання від 2.x стають завданнями 3.0
pub fn refresh(ctx: &Ctx) -> Result<()> {
    let when = status(ctx);
    if when == "off" {
        // Вимкнене старе завдання все одно вказує на теку, якої вже немає
        return drop_tasks(ctx, &OLD);
    }
    if OLD.iter().any(|t| !ctx.os.tasks(t).is_empty()) {
        return set(ctx, when);
    }
    if ctx.state().opts.contains_key("autoclean") { keep_copy(ctx).map(drop) } else { set(ctx, when) }
}
/// Копія програми в захищеній теці: її кличуть Планувальник і меню правої кнопки, хоч би де лежала сама програма
pub fn keep_copy(ctx: &Ctx) -> Result<PathBuf> {
    let to = ctx.data.join("WinTweakOptimizer.exe");
    let me = std::env::current_exe()?;
    let same = |a: &Path, b: &Path| a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy());
    if !same(&me, &to) {
        let new = std::fs::read(&me)?;
        if std::fs::read(&to).ok().as_ref() != Some(&new) {
            crate::setup::replace(&to, &new)?;
            crate::datadir::protect(&ctx.data)?;
        }
    }
    Ok(to)
}

/// Від імені системи: лише теки Windows
pub fn run_system(ctx: &Ctx) {
    for t in clean::TARGETS.iter().filter(|t| t.auto && t.id != "usertemp") {
        let _ = clean::run(ctx, t, &Step::silent());
    }
}
/// Від імені людини, без прав адміністратора: лише її файли, старіші за добу
pub fn run_person(local: &Path) {
    if local.is_absolute() {
        for d in ["Temp", "CrashDumps", r"Microsoft\Windows\WER"] {
            clean::clear(&local.join(d), 24, &Step::silent());
        }
    }
}
