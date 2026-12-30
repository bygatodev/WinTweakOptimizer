//! Налаштування, яким мало записати кілька значень у реєстр. Кожне має перевірку, дію й повернення.
use crate::engine::{clear_saved, has_saved, save_vals, set_svc, svc_mode, undo_vals};
use crate::os::good;
use crate::reg::Data;
use crate::state::list;
use crate::{Ctx, Error, Result};
use serde_json::{Value, json};

const IDS: [&str; 31] = [
    "p_fwtel",
    "o_windowed",
    "o_ultimate",
    "o_usb",
    "r_monitor",
    "r_disk",
    "o_svchost",
    "s_hiber",
    "r_delayed",
    "ssd_trim",
    "o_memcomp",
    "r_reserved",
    "n_netbios",
    "o_nagle",
    "r_wifi",
    "n_nicsleep",
    "n_eee",
    "u_dupdrives",
    "u_3d",
    "u_photoviewer",
    "c_classic",
    "c_takeown",
    "c_psadmin",
    "r_cmdhere",
    "c_firewall",
    "c_notepad",
    "r_msi",
    "c_copypath",
    "c_killhung",
    "c_restartexp",
    "r_f8",
];
pub fn known(id: &str) -> bool {
    IDS.contains(&id)
}

const CONTROL: &str = r"HKLM\SYSTEM\CurrentControlSet\Control";
pub const NIC: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e972-e325-11ce-bfc1-08002be10318}";
pub const TCP: &str = r"HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces";
pub const NBT: &str = r"HKLM\SYSTEM\CurrentControlSet\Services\NetBT\Parameters\Interfaces";
const CLS: &str = r"HKLM\SOFTWARE\Classes";
const DX: &str = r"HKCU\Software\Microsoft\DirectX\UserGpuPreferences";
const PHOTO: &str = r"HKLM\SOFTWARE\Microsoft\Windows Photo Viewer\Capabilities\FileAssociations";
/// Друге меню має власний номер з листопада 2026 (KB5132061): без нього повне меню на нових збірках не повертається
const CLASSIC: [&str; 2] = [r"HKCU\Software\Classes\CLSID\{86ca1aa0-34aa-4e8b-a509-50c905bae2a2}", r"HKCU\Software\Classes\CLSID\{51668040-5e31-4023-bbe3-149163bd80f1}"];
/// Назви схеми й правил лишилися від WinTweaker: за ними впізнаємо те, що вже ввімкнено
const ULTIMATE: &str = "WinTweaker Ultimate";
const BALANCED: &str = "381b4222-f694-41f0-9685-ff5bb260df2e";
const DELAY: [&str; 5] = ["Spooler", "iphlpsvc", "LanmanServer", "TrkWks", "SysMain"];
/// Служби з групи раннього завантаження відкладеними бути не можуть: Windows відмовляє («Друк» на звичайній Windows саме такий)
fn delayable(ctx: &Ctx) -> Vec<String> {
    DELAY.iter().map(|n| n.to_string()).filter(|n| ctx.reg.text(&format!("{}\\{n}", crate::engine::SVC), "Group").is_none_or(|g| g.trim().is_empty())).collect()
}
pub const FW: [(&str, &str, &str); 3] =
    [("WinTweaker: DiagTrack", "svchost.exe", "DiagTrack"), ("WinTweaker: CompatTelRunner", "CompatTelRunner.exe", ""), ("WinTweaker: DeviceCensus", "DeviceCensus.exe", "")];

/// Параметр живлення: ключ запису, група, параметр, що ставимо (мережа, батарея), звичайні значення
type Power = (&'static str, &'static str, &'static str, Option<u32>, Option<u32>, Option<u32>, Option<u32>);
fn power(id: &str) -> Option<Power> {
    Some(match id {
        "o_usb" => ("usb", "2a737441-1930-4402-8d77-b2bebba308a3", "48e6b7a6-50f5-4782-a5d4-53bb8f07e226", Some(0), None, Some(1), Some(1)),
        "r_monitor" => ("screen", "SUB_VIDEO", "VIDEOIDLE", Some(0), None, Some(600), None),
        "r_disk" => ("disk", "SUB_DISK", "DISKIDLE", Some(0), Some(0), Some(1200), Some(600)),
        "r_wifi" => ("wifi", "19cbb8fa-5279-450e-9fac-8a3d5fedd0c1", "12bbebe6-58d6-4636-95bb-3217ef867c1a", Some(0), Some(0), Some(0), Some(2)),
        _ => return None,
    })
}
/// Пункти меню: гілка, назва, значок, команда, щит
type Menu = (String, &'static str, &'static str, String, bool);
fn menu(ctx: &Ctx, id: &str) -> Option<Vec<Menu>> {
    let me = |mode: &str, arg: &str| format!("\"{}\" --menu {mode} {}\"{arg}\"", ctx.menu_exe.display(), if crate::lang::en() { "--en " } else { "" });
    let m = |k: &str, t, i, c: String, s| (format!("{CLS}\\{k}"), t, i, c, s);
    Some(match id {
        "c_takeown" => vec![
            m(r"*\shell\WT_TakeOwnership", "Стати власником", "imageres.dll,-78", me("own", "%1"), true),
            m(r"Directory\shell\WT_TakeOwnership", "Стати власником", "imageres.dll,-78", me("own", "%1"), true),
        ],
        // «C:\.» замість «C:\»: зворотна риска перед лапкою зіпсувала б команду
        "c_psadmin" => vec![
            m(r"Directory\Background\shell\WT_PSAdmin", "PowerShell тут (адміністратор)", "powershell.exe", me("console", r"%V\."), true),
            m(r"Directory\shell\WT_PSAdmin", "PowerShell тут (адміністратор)", "powershell.exe", me("console", r"%V\."), true),
        ],
        "r_cmdhere" => vec![
            m(r"Directory\Background\shell\WT_Cmd", "Командний рядок тут", "cmd.exe", r#"cmd.exe /s /k pushd "%V""#.into(), false),
            m(r"Directory\shell\WT_Cmd", "Командний рядок тут", "cmd.exe", r#"cmd.exe /s /k pushd "%V""#.into(), false),
        ],
        "c_firewall" => vec![
            m(r"exefile\shell\WT_BlockNet", "Заблокувати інтернет", "FirewallControlPanel.dll,-1", me("block", "%1"), true),
            m(r"exefile\shell\WT_UnblockNet", "Дозволити інтернет", "FirewallControlPanel.dll,-1", me("unblock", "%1"), true),
        ],
        "c_notepad" => vec![m(r"*\shell\WT_Notepad", "Відкрити в Блокноті", "notepad.exe", r#"notepad.exe "%1""#.into(), false)],
        "r_msi" => vec![m(r"Msi.Package\shell\WT_Extract", "Витягти", "msiexec.exe", r#"msiexec.exe /a "%1" /qb TARGETDIR="%1_files""#.into(), false)],
        "c_killhung" => vec![m(r"DesktopBackground\Shell\WT_KillHung", "Завершити завислі програми", "taskmgr.exe", r#"cmd.exe /c taskkill /F /FI "STATUS eq NOT RESPONDING""#.into(), false)],
        "c_restartexp" => {
            vec![m(r"DesktopBackground\Shell\WT_RestartExplorer", "Перезапустити Провідник", "explorer.exe", "cmd.exe /c taskkill /f /im explorer.exe & start explorer.exe".into(), false)]
        }
        _ => return None,
    })
}
fn set_menu(ctx: &Ctx, list: &[Menu]) -> Result<()> {
    let s = |t: &str| Data::Str(t.into());
    if list.iter().any(|m| m.3.contains("--menu")) && ctx.menu_exe.starts_with(&ctx.data) {
        crate::autoclean::keep_copy(ctx)?;
    }
    for (k, title, icon, cmd, shield) in list {
        ctx.reg.set(k, "", &s(&crate::lang::tr(title)))?;
        ctx.reg.set(k, "Icon", &s(icon))?;
        if *shield {
            ctx.reg.set(k, "HasLUAShield", &s(""))?;
        }
        ctx.reg.set(&format!("{k}\\command"), "", &s(cmd))?;
    }
    Ok(())
}
/// Наша команда, від 3.0 або від 2.x. Пункт із 1.5 вразливий до лапок в імені, тож увімкненим не вважаємо
fn menu_on(ctx: &Ctx, (k, _, _, cmd, _): &Menu) -> bool {
    let now = ctx.reg.text(&format!("{k}\\command"), "").unwrap_or_default();
    if cmd.contains("--menu") { now.contains("--menu") || now.contains("Helper.ps1") } else { !now.is_empty() }
}
/// Пункти, які лишила версія 1.5: назва файла в них стає частиною команди. Самі не міняємо, а просимо людину
pub fn unsafe_menu(ctx: &Ctx) -> Vec<&'static str> {
    ["c_takeown", "c_firewall"]
        .into_iter()
        .filter(|id| menu(ctx, id).unwrap().iter().any(|m| ctx.reg.text(&format!("{}\\command", m.0), "").is_some_and(|c| !c.is_empty()) && !menu_on(ctx, m)))
        .collect()
}
/// Нова мова програми: наші пункти меню дістають нові назви
pub fn retitle(ctx: &Ctx) -> Result<()> {
    for m in IDS.iter().filter_map(|id| menu(ctx, id)).flatten().filter(|m| menu_on(ctx, m)) {
        ctx.reg.set(&m.0, "", &Data::Str(crate::lang::tr(m.1)))?;
    }
    refresh_menu(ctx)
}
/// Пункти від 2.x і від іншого місця програми переводимо на нинішню команду
pub fn refresh_menu(ctx: &Ctx) -> Result<()> {
    for id in ["c_takeown", "c_psadmin", "c_firewall"] {
        let list: Vec<Menu> = menu(ctx, id).unwrap().into_iter().filter(|m| menu_on(ctx, m) && ctx.reg.text(&format!("{}\\command", m.0), "").is_some_and(|c| c != m.3)).collect();
        if !list.is_empty() {
            set_menu(ctx, &list)?;
        }
    }
    Ok(())
}

pub fn nic_keys(ctx: &Ctx) -> Vec<String> {
    ctx.reg
        .subkeys(NIC)
        .into_iter()
        .filter(|k| k.len() == 4 && k.bytes().all(|b| b.is_ascii_digit()))
        .map(|k| format!("{NIC}\\{k}"))
        .filter(|k| ctx.reg.dword(k, "Characteristics").unwrap_or(0) & 4 != 0)
        .collect()
}
fn under(ctx: &Ctx, root: &str) -> Vec<String> {
    ctx.reg.subkeys(root).into_iter().map(|k| format!("{root}\\{k}")).collect()
}
fn tcp_keys(ctx: &Ctx) -> Vec<String> {
    let some = |k: &str, n: &str| ctx.reg.text(k, n).is_some_and(|t| !t.is_empty());
    under(ctx, TCP).into_iter().filter(|k| some(k, "DhcpIPAddress") || some(k, "IPAddress")).collect()
}
fn active_scheme(ctx: &Ctx) -> Result<String> {
    ctx.os.schemes().into_iter().find(|s| s.active).map(|s| s.guid).ok_or_else(|| Error::new("не вдалося дізнатися діючу схему живлення"))
}
fn is_guid(s: &str) -> bool {
    s.len() == 36 && s.bytes().enumerate().all(|(i, b)| if [8, 13, 18, 23].contains(&i) { b == b'-' } else { b.is_ascii_hexdigit() })
}
fn all_are(keys: &[String], f: impl Fn(&str) -> bool) -> bool {
    !keys.is_empty() && keys.iter().all(|k| f(k))
}
fn drives(id: &str) -> [String; 2] {
    let tail = if id == "u_3d" {
        r"Microsoft\Windows\CurrentVersion\Explorer\MyComputer\NameSpace\{0DB7E03F-FC29-4DC6-9020-FF41B59E513A}"
    } else {
        r"Microsoft\Windows\CurrentVersion\Explorer\Desktop\NameSpace\DelegateFolders\{F5FB2C77-0E2F-4A16-A381-3E560C68BC83}"
    };
    [format!(r"HKLM\SOFTWARE\{tail}"), format!(r"HKLM\SOFTWARE\WOW6432Node\{tail}")]
}
/// Налаштування ігор у вікні лежить поряд з іншими в одному рядку
fn dx_rest(ctx: &Ctx) -> String {
    let t = ctx.reg.text(DX, "DirectXUserGlobalSettings").unwrap_or_default();
    t.split(';').filter(|p| !p.is_empty() && !p.starts_with("SwapEffectUpgradeEnable=")).map(|p| format!("{p};")).collect()
}

/// None: на цьому ПК такого немає
pub fn check(ctx: &Ctx, id: &str) -> Option<bool> {
    let reg = &ctx.reg;
    if let Some((_, sub, item, ac, dc, ..)) = power(id) {
        let (a, d) = ctx.os.power_get(&active_scheme(ctx).ok()?, sub, item)?;
        return Some(ac.is_none_or(|v| v == a) && dc.is_none_or(|v| v == d));
    }
    if let Some(m) = menu(ctx, id) {
        return Some(m.iter().all(|m| menu_on(ctx, m)));
    }
    Some(match id {
        "p_fwtel" => FW.iter().all(|f| ctx.os.fw_on(f.0)),
        "o_windowed" => reg.text(DX, "DirectXUserGlobalSettings").is_some_and(|t| t.contains("SwapEffectUpgradeEnable=1")),
        "o_ultimate" => ctx.os.schemes().iter().any(|s| s.active && s.name == ULTIMATE),
        "o_svchost" => reg.dword(CONTROL, "SvcHostSplitThresholdInKB")? as u64 >= ctx.os.memory() / 1024,
        "s_hiber" => reg.dword(&format!(r"{CONTROL}\Power"), "HibernateEnabled") == Some(0),
        "r_delayed" => all_are(&delayable(ctx), |n| svc_mode(ctx, n) != Some("auto")),
        "ssd_trim" => reg.dword(&format!(r"{CONTROL}\FileSystem"), "DisableDeleteNotification").unwrap_or(0) == 0,
        "o_memcomp" => ctx.os.script("[string](Get-MMAgent).MemoryCompression", &[]).ok().filter(|o| o.code == 0)?.out.trim() == "False",
        "r_reserved" => ctx.os.script("[string](Get-WindowsReservedStorageState).ReservedStorageState", &[]).ok().filter(|o| o.code == 0)?.out.trim() == "Disabled",
        "n_netbios" => all_are(&under(ctx, NBT), |k| reg.dword(k, "NetbiosOptions") == Some(2)),
        "o_nagle" => all_are(&tcp_keys(ctx), |k| reg.dword(k, "TcpAckFrequency") == Some(1)),
        "n_nicsleep" => all_are(&nic_keys(ctx), |k| reg.dword(k, "PnPCapabilities") == Some(24)),
        "n_eee" => {
            let v: Vec<String> = nic_keys(ctx).iter().filter_map(|k| reg.text(k, "*EEE")).collect();
            if v.is_empty() {
                return None;
            }
            v.iter().all(|x| x == "0")
        }
        "u_dupdrives" | "u_3d" => !reg.exists(&drives(id)[0]),
        "u_photoviewer" => reg.text(PHOTO, ".jpg").as_deref() == Some("PhotoViewer.FileAssoc.Tiff"),
        "c_classic" => CLASSIC.iter().all(|k| reg.exists(&format!(r"{k}\InprocServer32"))),
        "c_copypath" => reg.exists(&format!(r"{CLS}\AllFilesystemObjects\shell\windows.copyaspath")),
        "r_f8" => {
            let o = ctx.os.tool("bcdedit.exe", &["/enum", "{current}"]).ok().filter(|o| o.code == 0)?;
            o.out.lines().any(|l| l.to_lowercase().starts_with("bootmenupolicy") && l.trim_end().ends_with("Legacy"))
        }
        _ => return None,
    })
}

fn tool(ctx: &Ctx, exe: &str, args: &[&str]) -> Result<()> {
    good(exe, ctx.os.tool(exe, args)?, &[0]).map(drop)
}
fn script(ctx: &Ctx, code: &str) -> Result<()> {
    good("powershell", ctx.os.script(code, &[])?, &[0]).map(drop)
}
fn nic_set(ctx: &Ctx, key: &str, name: &str, v: Data, only_existing: bool) -> Result<()> {
    let keys: Vec<String> = nic_keys(ctx).into_iter().filter(|k| !only_existing || ctx.reg.get(k, name).is_some()).collect();
    save_vals(ctx, key, &keys.iter().map(|k| (k.clone(), name)).collect::<Vec<_>>())?;
    keys.iter().try_for_each(|k| ctx.reg.set(k, name, &v))
}

pub fn apply(ctx: &Ctx, id: &str) -> Result<()> {
    let reg = &ctx.reg;
    if let Some((key, sub, item, ac, dc, ..)) = power(id) {
        // Для кожної схеми живлення свій запис: у «Збалансованій» і «Високій» числа різні
        let g = active_scheme(ctx)?;
        let mut have = list(ctx.state().saved.get(key).unwrap_or(&Value::Null));
        if !have.iter().any(|o| o["g"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(&g))) {
            let (a, d) = ctx.os.power_get(&g, sub, item).ok_or_else(|| Error::new("цей ПК не має такого параметра живлення"))?;
            have.push(json!({ "g": g, "ac": a, "dc": d }));
            let mut s = ctx.state();
            s.saved.insert(key.into(), Value::Array(have));
            s.save()?;
        }
        return ctx.os.power_set(&g, sub, item, ac, dc);
    }
    if let Some(m) = menu(ctx, id) {
        return set_menu(ctx, &m);
    }
    match id {
        "p_fwtel" => FW.iter().try_for_each(|(n, exe, svc)| ctx.os.fw_block(n, &crate::os::system32(exe).display().to_string(), svc)),
        "o_windowed" => reg.set(DX, "DirectXUserGlobalSettings", &Data::Str(dx_rest(ctx) + "SwapEffectUpgradeEnable=1;")),
        "o_ultimate" => {
            let all = ctx.os.schemes();
            if let Some(now) = all.iter().find(|s| s.active && s.name != ULTIMATE) {
                let mut s = ctx.state();
                if !s.saved.contains_key("plan") {
                    s.saved.insert("plan".into(), now.guid.clone().into());
                    s.save()?;
                }
            }
            let g = match all.iter().find(|s| s.name == ULTIMATE) {
                Some(s) => s.guid.clone(),
                None => ["e9a42b02-d5df-448d-aa00-03f14749eb61", "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"]
                    .iter()
                    .find_map(|src| ctx.os.power_clone(src, ULTIMATE).ok())
                    .ok_or_else(|| Error::new("ця Windows не дозволяє створити схему живлення"))?,
            };
            ctx.os.power_activate(&g)
        }
        "o_svchost" => {
            save_vals(ctx, "svchost", &[(CONTROL.into(), "SvcHostSplitThresholdInKB")])?;
            reg.set(CONTROL, "SvcHostSplitThresholdInKB", &Data::Dword((ctx.os.memory() / 1024 + 1048576).min(i32::MAX as u64) as u32))
        }
        "s_hiber" => tool(ctx, "powercfg.exe", &["/hibernate", "off"]),
        "r_delayed" => {
            let was: Vec<String> = delayable(ctx).into_iter().filter(|n| svc_mode(ctx, n) == Some("auto")).collect();
            {
                let mut s = ctx.state();
                if !s.saved.contains_key("delayed") {
                    s.saved.insert("delayed".into(), json!(was));
                    s.save()?;
                }
            }
            each(was.iter().map(|n| set_svc(ctx, n, "delayed-auto", false)))
        }
        "ssd_trim" => tool(ctx, "fsutil.exe", &["behavior", "set", "DisableDeleteNotify", "NTFS", "0"]),
        "o_memcomp" => script(ctx, "Disable-MMAgent -MemoryCompression"),
        "r_reserved" => script(ctx, "[void](Set-WindowsReservedStorageState -State Disabled)"),
        "n_netbios" => {
            let all = under(ctx, NBT);
            save_vals(ctx, "netbios", &all.iter().map(|k| (k.clone(), "NetbiosOptions")).collect::<Vec<_>>())?;
            all.iter().try_for_each(|k| reg.set(k, "NetbiosOptions", &Data::Dword(2)))
        }
        "o_nagle" => {
            let all = tcp_keys(ctx);
            if all.is_empty() {
                return Err(Error::new("немає мережі з адресою"));
            }
            let pairs: Vec<(String, &str)> = all.iter().flat_map(|k| ["TcpAckFrequency", "TCPNoDelay"].map(|n| (k.clone(), n))).collect();
            save_vals(ctx, "nagle", &pairs)?;
            pairs.iter().try_for_each(|(k, n)| reg.set(k, n, &Data::Dword(1)))
        }
        "n_nicsleep" => nic_set(ctx, "nicsleep", "PnPCapabilities", Data::Dword(24), false),
        "n_eee" => nic_set(ctx, "eee", "*EEE", Data::Str("0".into()), true),
        "u_dupdrives" | "u_3d" => drives(id).iter().try_for_each(|k| reg.delete_tree(k)),
        "u_photoviewer" => PHOTO_EXT.iter().try_for_each(|e| reg.set(PHOTO, e, &Data::Str("PhotoViewer.FileAssoc.Tiff".into()))),
        "c_classic" => CLASSIC.iter().try_for_each(|k| reg.set(&format!(r"{k}\InprocServer32"), "", &Data::Str(String::new()))),
        "c_copypath" => {
            let k = format!(r"{CLS}\AllFilesystemObjects\shell\windows.copyaspath");
            for (n, v) in [
                ("CanonicalName", "{707C7BC6-685A-4A4D-A275-3966A5A3EFAA}"),
                ("CommandStateHandler", "{3B1599F9-E00A-4BBF-AD3E-B3F99FA87779}"),
                ("CommandStateSync", ""),
                ("Description", "@shell32.dll,-30336"),
                ("Icon", "imageres.dll,-5302"),
                ("MUIVerb", "@shell32.dll,-30329"),
                ("VerbHandler", "{f3d06e7c-1e45-4a26-847e-f9fcdee59be0}"),
                ("VerbName", "copyaspath"),
            ] {
                reg.set(&k, n, &Data::Str(v.into()))?;
            }
            reg.set(&k, "InvokeCommandOnSelection", &Data::Dword(1))?;
            reg.delete_tree(&format!(r"{CLS}\AllFilesystemObjects\shell\WT_CopyPath"))
        }
        "r_f8" => tool(ctx, "bcdedit.exe", &["/set", "{current}", "bootmenupolicy", "Legacy"]),
        _ => Err(Error::new(format!("невідома дія: {id}"))),
    }
}
const PHOTO_EXT: [&str; 6] = [".jpg", ".jpeg", ".png", ".bmp", ".gif", ".jfif"];

fn each(all: impl Iterator<Item = Result<()>>) -> Result<()> {
    let bad: Vec<String> = all.filter_map(|r| r.err()).map(|e| e.0).collect();
    if bad.is_empty() { Ok(()) } else { Err(Error::new(bad.join("; "))) }
}

pub fn revert(ctx: &Ctx, id: &str) -> Result<()> {
    let reg = &ctx.reg;
    if let Some((key, sub, item, _, _, ac, dc)) = power(id) {
        let all: Vec<String> = ctx.os.schemes().into_iter().map(|s| s.guid.to_lowercase()).collect();
        let mut was = list(ctx.state().saved.get(key).unwrap_or(&Value::Null));
        if was.is_empty() {
            was.push(json!({ "ac": ac, "dc": dc }));
        }
        let num = |v: &Value| v.as_u64().and_then(|n| u32::try_from(n).ok());
        for o in &was {
            let g = match o["g"].as_str() {
                None => active_scheme(ctx)?, // запис версій до 2.2
                Some(g) if all.contains(&g.to_lowercase()) => g.to_string(),
                Some(_) => continue, // такої схеми вже немає
            };
            ctx.os.power_set(&g, sub, item, num(&o["ac"]), num(&o["dc"]))?;
        }
        return clear_saved(ctx, key);
    }
    if let Some(m) = menu(ctx, id) {
        return m.iter().try_for_each(|m| reg.delete_tree(&m.0));
    }
    match id {
        "p_fwtel" => FW.iter().try_for_each(|f| ctx.os.fw_remove(f.0)),
        "o_windowed" => match dx_rest(ctx) {
            t if t.is_empty() => reg.delete(DX, "DirectXUserGlobalSettings"),
            t => reg.set(DX, "DirectXUserGlobalSettings", &Data::Str(t)),
        },
        "o_ultimate" => {
            let all = ctx.os.schemes();
            let was = ctx.state().saved.get("plan").and_then(Value::as_str).unwrap_or(BALANCED).to_string();
            let to = if is_guid(&was) && all.iter().any(|s| s.guid.eq_ignore_ascii_case(&was)) { was } else { BALANCED.into() };
            if all.iter().any(|s| s.active && s.name == ULTIMATE) {
                ctx.os.power_activate(&to)?;
            }
            for s in all.iter().filter(|s| s.name == ULTIMATE) {
                let _ = ctx.os.power_delete(&s.guid);
            }
            clear_saved(ctx, "plan")
        }
        "o_svchost" if has_saved(ctx, "svchost") => undo_vals(ctx, "svchost", CONTROL, "SvcHostSplitThresholdInKB", "DWord"),
        "o_svchost" => reg.set(CONTROL, "SvcHostSplitThresholdInKB", &Data::Dword(3670016)),
        "s_hiber" => tool(ctx, "powercfg.exe", &["/hibernate", "on"]),
        "r_delayed" => {
            let was: Vec<String> = match ctx.state().saved.get("delayed") {
                Some(v) => list(v).iter().filter_map(|x| x.as_str().map(str::to_string)).filter(|n| DELAY.contains(&n.as_str())).collect(),
                None => DELAY.iter().map(|s| s.to_string()).collect(),
            };
            each(was.iter().filter(|n| svc_mode(ctx, n) == Some("delayed-auto")).map(|n| set_svc(ctx, n, "auto", false)))?;
            // Котрусь із них могли потім вимкнути окремим перемикачем: він памʼятає відкладений запуск, якого вже не треба
            {
                let mut s = ctx.state();
                for n in &was {
                    if let Some(e) = s.tweaks.get_mut(&format!("svc_{n}")) {
                        e.svc.iter_mut().filter(|q| q.m == "delayed-auto").for_each(|q| q.m = "auto".into());
                    }
                }
            }
            clear_saved(ctx, "delayed")
        }
        "o_memcomp" => script(ctx, "Enable-MMAgent -MemoryCompression"),
        "r_reserved" => script(ctx, "[void](Set-WindowsReservedStorageState -State Enabled)"),
        "n_netbios" if has_saved(ctx, "netbios") => undo_vals(ctx, "netbios", NBT, "NetbiosOptions", "DWord"),
        "n_netbios" => under(ctx, NBT).iter().try_for_each(|k| reg.set(k, "NetbiosOptions", &Data::Dword(0))),
        "o_nagle" if has_saved(ctx, "nagle") => undo_vals(ctx, "nagle", TCP, "", "DWord"),
        "o_nagle" => under(ctx, TCP).iter().try_for_each(|k| reg.delete(k, "TcpAckFrequency").and_then(|_| reg.delete(k, "TCPNoDelay"))),
        "n_nicsleep" => undo_vals(ctx, "nicsleep", NIC, "PnPCapabilities", "DWord"),
        "n_eee" => undo_vals(ctx, "eee", NIC, "*EEE", "String"),
        "u_dupdrives" => drives(id).iter().try_for_each(|k| reg.set(k, "", &Data::Str("Removable Drives".into()))),
        "u_3d" => drives(id).iter().try_for_each(|k| reg.create(k)),
        "u_photoviewer" => PHOTO_EXT.iter().try_for_each(|e| reg.delete(PHOTO, e)),
        "c_classic" => CLASSIC.iter().try_for_each(|k| reg.delete_tree(k)),
        "c_copypath" => ["windows.copyaspath", "WT_CopyPath"].iter().try_for_each(|n| reg.delete_tree(&format!(r"{CLS}\AllFilesystemObjects\shell\{n}"))),
        "r_f8" => tool(ctx, "bcdedit.exe", &["/set", "{current}", "bootmenupolicy", "Standard"]),
        "ssd_trim" => Ok(()),
        _ => Err(Error::new(format!("невідома дія: {id}"))),
    }
}
/// Щось уже змінено, хоч увімкнутися до кінця не вийшло: запис викидати не можна
pub fn keeps(ctx: &Ctx, id: &str) -> bool {
    match id {
        "n_nicsleep" => has_saved(ctx, "nicsleep"),
        "n_eee" => has_saved(ctx, "eee"),
        "n_netbios" => has_saved(ctx, "netbios"),
        "o_nagle" => has_saved(ctx, "nagle"),
        "r_delayed" => has_saved(ctx, "delayed"),
        _ => false,
    }
}
