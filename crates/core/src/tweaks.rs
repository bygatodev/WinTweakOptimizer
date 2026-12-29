//! Перелік налаштувань із `data\tweaks.json` і те, що з нього видно на цьому ПК.
use crate::reg::Data;
use crate::{Ctx, special};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Default, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    #[default]
    Safe,
    Care,
    Risk,
}
#[derive(Clone, Debug)]
pub struct RegT {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub on: Data,
    pub off: Option<Data>,
}
#[derive(Clone, Debug, Deserialize)]
struct RawReg {
    p: String,
    n: String,
    k: String,
    on: Value,
    #[serde(default)]
    off: Option<Value>,
}
impl TryFrom<RawReg> for RegT {
    type Error = String;
    fn try_from(r: RawReg) -> Result<Self, String> {
        let data = |v: &Value| Data::from_json(&r.k, v).ok_or_else(|| format!("{}\\{}: значення не того типу", r.p, r.n));
        Ok(RegT { on: data(&r.on)?, off: r.off.as_ref().map(data).transpose()?, path: r.p, name: r.n, kind: r.k })
    }
}
#[derive(Clone, Debug, Deserialize)]
pub struct SvcT {
    #[serde(rename = "n")]
    pub name: String,
    #[serde(rename = "m")]
    pub default: String,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tweak {
    pub id: String,
    pub cat: String,
    pub grp: String,
    pub name: String,
    pub desc: String,
    /// "10", "11" або порожньо
    #[serde(default)]
    pub os: String,
    #[serde(default)]
    pub level: Level,
    #[serde(default)]
    pub rec: bool,
    #[serde(default)]
    pub skip: String,
    #[serde(default)]
    pub restart: String,
    #[serde(default)]
    pub notify: String,
    #[serde(default)]
    pub hint: String,
    #[serde(default)]
    pub keep: String,
    #[serde(default)]
    pub later: bool,
    #[serde(default)]
    pub pro: bool,
    #[serde(default)]
    pub old: bool,
    #[serde(default)]
    pub old_from: Option<u32>,
    #[serde(default)]
    pub min_build: u32,
    /// Лише нові Пуск і панель завдань осені 2026
    #[serde(default)]
    pub autumn: bool,
    #[serde(default)]
    pub only_present: bool,
    #[serde(default)]
    pub special: bool,
    #[serde(default, deserialize_with = "regs")]
    pub reg: Vec<RegT>,
    #[serde(default)]
    pub svc: Vec<SvcT>,
    #[serde(default)]
    pub tasks: Vec<String>,
}
fn regs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<RegT>, D::Error> {
    Vec::<RawReg>::deserialize(d)?.into_iter().map(|r| r.try_into().map_err(serde::de::Error::custom)).collect()
}

pub static ALL: LazyLock<Vec<Tweak>> = LazyLock::new(|| serde_json::from_str(include_str!("../data/tweaks.json")).expect("data/tweaks.json"));

pub const CATS: [(&str, &str, &str); 7] = [
    ("privacy", "Приватність", "Що Windows і програми знають про вас і кому це надсилають."),
    ("perf", "Швидкодія", "Щоб компʼютер витрачав сили на ваші справи, а не на власні."),
    ("net", "Інтернет", "Приватність, швидкість і стабільність мережі."),
    ("look", "Вигляд", "Провідник, панель завдань, меню правої кнопки й вікна."),
    ("system", "Система", "Оновлення, введення, звук і завантаження."),
    ("guard", "Захист", "Угорі посилення захисту, внизу послаблення: туди лише свідомо."),
    ("services", "Служби", "Перемикач вимикає службу зовсім. Показано лише ті, що є на цьому ПК."),
];

/// Назви з профілів 1.5
pub fn old_id(id: &str) -> &str {
    match id {
        "o_prefetch" => "ssd_prefetcher",
        "o_lastaccess" => "ssd_lastaccess",
        "ssd_superfetch" => "svc_SysMain",
        "ssd_indexing" => "svc_WSearch",
        "svc_DiagTrack" | "svc_dmwappushservice" => "p_telemetry",
        "svc_WerSvc" => "p_wer",
        "s_suggest" => "p_ads",
        "r_gamenotify" => "o_gamenotify",
        "p_appdiag" => "p_apps",
        "u_recomm" => "p_startads",
        x => x,
    }
}

/// Усі налаштування з поправкою на цю Windows. Чого тут бути не може, того немає,
/// крім уже зміненого: інакше його ніяк не повернути.
pub fn for_this_pc(ctx: &Ctx) -> Vec<Tweak> {
    let used: Vec<String> = ctx.state().tweaks.keys().cloned().collect();
    let w = &ctx.win;
    ALL.iter()
        .filter_map(|t| {
            let mut t = t.clone();
            let mine = used.contains(&t.id);
            if t.id == "g_lsa" && w.build < 22621 {
                t.reg[0].on = Data::Dword(1);
                if !mine {
                    t.reg.truncate(1);
                }
                t.desc.push_str(" На цій версії Windows із Secure Boot захист лишиться й після вимкнення перемикача: зняти його може лише окремий засіб Microsoft (LSA Protected Process Opt-out).");
            }
            if t.pro && w.home {
                t.rec = false;
                t.desc.push_str(" У вас Windows Home: Microsoft обіцяє це лише для Pro й вище, тож може не подіяти.");
            }
            if t.old_from.is_some_and(|b| w.build >= b) {
                t.old = true;
                t.rec = false;
            }
            if mine {
                return Some(t);
            }
            let alien = (t.os == "11" && !w.is11()) || (t.os == "10" && w.is11()) || w.build < t.min_build || (t.autumn && !w.autumn());
            (!alien).then_some(t)
        })
        .collect()
}
/// Те, що показуємо: старе й «спадок 1.5» лише там, де його ввімкнено
pub fn shown(t: &Tweak, st: crate::engine::St, used: bool) -> bool {
    use crate::engine::St;
    if used {
        return true;
    }
    match st {
        St::None => false,
        St::On => t.id != "svc_RemoteRegistry",
        _ => !t.old && !t.only_present,
    }
}

/// Для чого ПК не підходить: у набори й «радимо» таке не бере
#[derive(Clone, Debug, Default)]
pub struct Pc {
    pub laptop: bool,
    pub sys_hdd: bool,
    pub ram_gb: u64,
}
pub fn skip(ctx: &Ctx, pc: &Pc, t: &Tweak) -> bool {
    let by = match t.skip.as_str() {
        "laptop" => pc.laptop,
        "desktop" => !pc.laptop,
        "hdd" => pc.sys_hdd,
        "ram8" => pc.ram_gb < 12,
        "ram16" => pc.ram_gb < 30,
        _ => false,
    };
    let no_app = |exe: &str| !ctx.reg.exists(&format!(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\{exe}"));
    by || (t.os == "11" && !ctx.win.is11())
        || (t.os == "10" && ctx.win.is11())
        || match t.id.as_str() {
            "svc_SysMain" => pc.sys_hdd,
            "p_brave" => no_app("brave.exe"),
            "p_chrome" | "p_chromeai" => no_app("chrome.exe"),
            "p_firefox" => no_app("firefox.exe"),
            _ => false,
        }
}

pub const KITS: [(&str, &str, &str, &str); 4] = [
    ("calm", "Спокійний", "check", "Без стеження, реклами й дрібних гальм. Нічого корисного не зникає."),
    ("quiet", "Без стеження", "eye", "Уся приватність, зокрема місце, хмара й дозволи застосунків."),
    ("game", "Для ігор", "game", "Процесор, відеокарта й мережа працюють на гру. Служби Xbox лишаються."),
    ("max", "Максимум", "bolt", "Усе для швидкості й приватності, навіть якщо це має ціну. Перегляньте список."),
];
/// Ризиковане не входить у жоден набір
pub fn in_kit(kit: &str, t: &Tweak) -> bool {
    let id = t.id.as_str();
    let cat = t.cat.as_str();
    t.level != Level::Risk
        && match kit {
            "calm" => t.rec,
            "quiet" => {
                (cat == "privacy" && !["p_onedrive", "p_wpbt"].contains(&id)) || ["s_doptim", "s_wifisense", "g_llmnr", "n_wpad", "u_widgets", "u_news", "svc_InventorySvc", "svc_lfsvc"].contains(&id)
            }
            "game" => {
                (t.rec && ["perf", "net", "services"].contains(&cat))
                    || ["p_telemetry", "p_tasks", "p_ads", "s_sticky", "s_mouse", "s_wuhours", "o_hags", "o_windowed", "o_ultimate", "o_throttle", "o_usb"].contains(&id)
            }
            "max" => {
                const NO: [&str; 13] = [
                    "p_onedrive",
                    "p_wpbt",
                    "o_mpo",
                    "r_monitor",
                    "o_automaint",
                    "o_shutdown",
                    "svc_Spooler",
                    "svc_WSearch",
                    "svc_WbioSrvc",
                    "svc_XblAuthManager",
                    "svc_XblGameSave",
                    "svc_XboxNetApiSvc",
                    "svc_XboxGipSvc",
                ];
                t.rec || (["privacy", "perf", "services"].contains(&cat) && !NO.contains(&id))
            }
            _ => false,
        }
}

/// Перевірка самих даних: кожен запуск тестів і кожна збірка
pub fn lint() -> Vec<String> {
    let mut bad = vec![];
    let mut ids = HashMap::new();
    let mut vals: HashMap<String, &str> = HashMap::new();
    for t in ALL.iter() {
        if ids.insert(&t.id, ()).is_some() {
            bad.push(format!("{}: двічі", t.id));
        }
        if !CATS.iter().any(|c| c.0 == t.cat) {
            bad.push(format!("{}: невідомий розділ {}", t.id, t.cat));
        }
        if t.level == Level::Care && !t.desc.contains("Ціна") && t.cat != "services" && !t.only_present {
            bad.push(format!("{}: «має ціну», а ціни не названо", t.id));
        }
        if t.rec && t.level != Level::Safe {
            bad.push(format!("{}: радимо те, що має ціну", t.id));
        }
        if t.special != special::known(&t.id) {
            bad.push(format!("{}: власна дія не збігається з даними", t.id));
        }
        if !t.special && t.reg.is_empty() && t.svc.is_empty() && t.tasks.is_empty() {
            bad.push(format!("{}: нічого не робить", t.id));
        }
        for r in &t.reg {
            let full = format!("{}\\{}", r.path, r.name).to_lowercase();
            // 10 і 11 мають різні налаштування з тим самим параметром
            if let Some(o) = vals.insert(full, &t.id)
                && ALL.iter().find(|x| x.id == o).is_some_and(|x| x.os.is_empty() || t.os.is_empty() || x.os == t.os)
            {
                bad.push(format!("{} і {o}: спільний параметр {}", t.id, r.name));
            }
        }
    }
    bad
}
