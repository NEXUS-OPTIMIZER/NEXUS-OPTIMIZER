//! Which power plan suits this computer, and switching it for the time of a game.
//!
//! "High performance" is not better everywhere. Ryzen chips with extra cache on one of two chiplets need Balanced,
//! because it lets Windows park the other chiplet during a game. Newer processors raise their clocks by themselves.
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::OnceLock};
use windows_sys::{core::GUID, Win32::{Foundation::LocalFree, System::Power::*}};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Plan { Balanced, High }
impl Plan {
    pub fn guid(self) -> GUID { match self { Plan::Balanced => GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e), Plan::High => GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c) } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Why { /** Two chiplets, the big cache on one of them. */ SplitCache, Laptop, /** Reaches full clocks on Balanced too. */ Modern, /** Older desktop: High performance may help. */ Older }
impl Why {
    pub fn best(self) -> Plan { if self == Why::Older { Plan::High } else { Plan::Balanced } }
    pub fn text(self, en: bool) -> &'static str {
        match (self, en) {
            (Why::SplitCache, false) => "Twój procesor ma dodatkową pamięć tylko przy części rdzeni. AMD zaleca plan Zrównoważony, żeby gry trafiały właśnie na nie.",
            (Why::SplitCache, true) => "Your processor has the extra cache on only some cores. AMD recommends the Balanced plan, so that games run on those.",
            (Why::Laptop, false) => "Na laptopie plan Wysoka wydajność głównie grzeje i rozładowuje baterię. Zostaw Zrównoważony.",
            (Why::Laptop, true) => "On a laptop the High performance plan mostly adds heat and drains the battery. Stay on Balanced.",
            (Why::Modern, false) => "Twój procesor sam podnosi zegary, także na planie Zrównoważonym. Wysoka wydajność da głównie więcej ciepła.",
            (Why::Modern, true) => "Your processor raises its clocks by itself, on Balanced too. High performance would mostly add heat.",
            (Why::Older, false) => "Starszy procesor szybciej wchodzi na pełne obroty na planie Wysoka wydajność. Zużywa więcej prądu.",
            (Why::Older, true) => "An older processor reaches full speed sooner on High performance. It uses more power.",
        }
    }
}

/// Decides from the processor's name.
pub fn judge(cpu: &str, laptop: bool) -> Why {
    let cpu = cpu.to_uppercase();
    // both chiplets of the "X3D2" parts have the big cache, so there is nothing to choose between
    if !cpu.contains("X3D2") && ["7900X3D", "7945HX3D", "7950X3D", "9900X3D", "9950X3D", "9955HX3D"].iter().any(|m| cpu.contains(m)) { return Why::SplitCache; }
    if laptop { return Why::Laptop; }
    let model = |brand: &str| cpu.split(brand).nth(1).map(|r| r.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect::<String>()).and_then(|d| d.parse::<u32>().ok());
    // "RYZEN 7 5800X": the first number is the class, the model follows
    let ryzen = cpu.split("RYZEN").nth(1).and_then(|r| r.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse::<u32>().ok()).find(|n| *n >= 100));
    let intel = ["I3-", "I5-", "I7-", "I9-"].iter().find_map(|b| model(b));
    if cpu.contains("CORE(TM) ULTRA") || cpu.contains("CORE ULTRA") || ryzen.is_some_and(|n| !(1000..5000).contains(&n)) || intel.is_some_and(|n| n >= 12_000) { Why::Modern } else { Why::Older }
}
/// The answer for this computer.
pub fn here() -> Why {
    static W: OnceLock<Why> = OnceLock::new();
    *W.get_or_init(|| {
        let cpu: String = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0").and_then(|k| k.get_value("ProcessorNameString")).unwrap_or_default();
        // SAFETY: the structure is written by the call. Flag 128 means that there is no battery, 255 that it is unknown.
        let battery = unsafe { let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed(); GetSystemPowerStatus(&mut s) != 0 && s.BatteryFlag & 128 == 0 };
        judge(&cpu, battery)
    })
}

fn same(a: &GUID, b: &GUID) -> bool { (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4) }
pub fn active() -> Option<GUID> {
    // SAFETY: Windows allocates the result, which is freed once.
    unsafe {
        let mut p: *mut GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(std::ptr::null_mut(), &mut p) != 0 || p.is_null() { return None; }
        let g = *p;
        LocalFree(p.cast());
        Some(g)
    }
}
fn set(g: &GUID) -> Result<(), String> {
    // SAFETY: a plain pointer to a GUID.
    let r = unsafe { PowerSetActiveScheme(std::ptr::null_mut(), g) };
    if r == 0 && active().is_some_and(|a| same(&a, g)) { Ok(()) } else { Err("Windows nie zmienił planu zasilania.".into()) }
}

// ───────────────────────────── for the time of a game ─────────────────────────────

fn note() -> PathBuf { crate::install::app_data_dir().join("plan-before-game.txt") }
fn show(g: &GUID) -> String { format!("{:032x}", (g.data1 as u128) << 96 | (g.data2 as u128) << 80 | (g.data3 as u128) << 64 | u64::from_be_bytes(g.data4) as u128) }
fn parse(s: &str) -> Option<GUID> { u128::from_str_radix(s.trim(), 16).ok().map(GUID::from_u128) }

/// Switches the plan; the previous one is written down first, so it also comes back after a crash.
pub fn start_game(p: Plan) -> Result<(), String> {
    let now = active().ok_or("Windows nie podał planu zasilania.")?;
    if same(&now, &p.guid()) { return Ok(()); }
    std::fs::create_dir_all(crate::install::app_data_dir()).and_then(|_| std::fs::write(note(), show(&now))).map_err(|e| e.to_string())?;
    set(&p.guid())
}
pub fn end_game() -> Result<(), String> {
    let Ok(text) = std::fs::read_to_string(note()) else { return Ok(()) };
    if let Some(g) = parse(&text) { set(&g)?; }
    std::fs::remove_file(note()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plans_fit_the_processor() {
        for (cpu, laptop, want) in [
            ("AMD Ryzen 9 9900X3D 12-Core Processor", false, Why::SplitCache), ("AMD Ryzen 9 7950X3D 16-Core Processor", false, Why::SplitCache), ("AMD Ryzen 9 9950X3D2 16-Core Processor", false, Why::Modern),
            ("AMD Ryzen 7 9800X3D 8-Core Processor", false, Why::Modern), ("AMD Ryzen 5 5600X 6-Core Processor", false, Why::Modern), ("AMD Ryzen 5 3600 6-Core Processor", false, Why::Older), ("AMD Ryzen AI 9 HX 370 w/ Radeon 890M", false, Why::Modern),
            ("13th Gen Intel(R) Core(TM) i7-13700K", false, Why::Modern), ("Intel(R) Core(TM) i5-9600K CPU @ 3.70GHz", false, Why::Older), ("Intel(R) Core(TM) Ultra 7 265K", false, Why::Modern),
            ("Intel(R) Core(TM) i7-8750H CPU @ 2.20GHz", true, Why::Laptop), ("", false, Why::Older),
        ] { assert_eq!(judge(cpu, laptop), want, "{cpu}"); }
        assert_eq!((Why::Older.best(), Why::SplitCache.best()), (Plan::High, Plan::Balanced));
    }

    #[test]
    fn plan_is_written_down_exactly() {
        for p in [Plan::Balanced, Plan::High] { assert!(same(&parse(&show(&p.guid())).unwrap(), &p.guid())); }
        assert_eq!(show(&Plan::Balanced.guid()), "381b4222f69441f09685ff5bb260df2e");
        assert!(parse("x").is_none() && active().is_some());
    }
}
