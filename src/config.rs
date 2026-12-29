//! The configuration file: what is switched on in NEXUS, in a small text file for another computer or a friend.
//!
//! The file only names things that NEXUS knows: ids of built-in tweaks and scripts, a DNS server from the built-in list.
//! It never holds registry values, commands, paths or addresses, so a file from a stranger can't make NEXUS do anything
//! that isn't already in its menus. For the same reason it says nothing about the computer it comes from.
use crate::{dns::{self, Preset}, fans::Curve, games::ECO_CHOICES, gputune::{Change, Found, Goal, Reading}, scripts::{self, Script}, theme::Look, tweaks::{defs, state::{DnsServers, State, Status}}};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FORMAT: u32 = 1;
pub const EXTENSION: &str = "nexus";
/// A real file has a few kilobytes.
const MAX_SIZE: u64 = 256 * 1024;

/// Library changes that make sense on another computer: they can be undone and ask nothing. Repairs stay out, because
/// they answer a problem of one computer.
const PORTABLE: [&str; 15] = ["cs2_fullscreen", "cs2_fps_set", "cs2_vsync_off", "cs2_reflex_on", "pcie_power", "nic_power_off", "usb_suspend_off", "pua_on", "power_high", "screen_native", "screen_hz", "mic_level", "ducking_off", "smartscreen_on", "smb1_off"];

/// Settings of the program itself. Those about connecting to the internet (updates) are not here: everyone decides that
/// on their own computer.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Program { pub close_to_tray: bool, pub auto_checkup: bool, pub overlay_tint: f32, pub overlay_refract: bool, pub quiet_games: bool, pub eco_apps: Vec<String> }
impl Default for Program {
    fn default() -> Self { let s = crate::install::Settings::default(); Program { close_to_tray: s.close_to_tray, auto_checkup: s.auto_checkup, overlay_tint: s.overlay_tint, overlay_refract: s.overlay_refract, quiet_games: false, eco_apps: vec![] } }
}

/// A result of the automatic search, for the same model of card.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Gpu { pub card: String, pub goal: Goal, pub change: Change, pub before: Reading, pub after: Reading }
impl Gpu {
    /// Never more than the search itself could find.
    fn sane(&self) -> bool {
        let c = &self.change;
        !self.card.is_empty() && self.card.len() <= 80 && self.card.chars().all(|c| !c.is_control())
            && c.power.is_none_or(|p| (1..=1000).contains(&p)) && c.core.is_none_or(|v| (0..=300).contains(&v)) && c.memory.is_none_or(|v| (0..=1500).contains(&v)) && c.ceiling.is_none_or(|v| v == 0 || (500..=4000).contains(&v))
            && [self.before, self.after].iter().all(|r| [r.watts, r.temp, r.mhz, r.speed].iter().all(|v| v.is_finite() && (0.0..1e9).contains(v)))
    }
    pub fn found(&self) -> Found { Found { at: crate::tweaks::state::now(), card: self.card.clone(), goal: self.goal, change: self.change, before: self.before, after: self.after, imported: true, crowded: false } }
}

#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Version of the format; also says that this is our file.
    pub nexus_config: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program: Option<Program>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tweaks: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub library: Vec<String>,
    /// Name from the built-in list of DNS servers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dns: Option<String>,
    /// NVIDIA shader cache without a limit.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shader_cache: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fans: Option<Curve>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gpu: Option<Gpu>,
}

pub fn preset(name: &str) -> Option<&'static Preset> { dns::presets().iter().find(|p| p.name == name) }
fn portable(id: &str) -> Option<&'static Script> { PORTABLE.contains(&id).then(|| scripts::find(id)).flatten() }

impl Config {
    /// What is switched on here. `tweaks` are the active ones, whoever turned them on; `on` tells whether a library change is active.
    pub fn collect(state: &State, tweaks: Vec<String>, on: impl Fn(&Script) -> bool, look: Look, settings: &crate::install::Settings, fans: &Curve, found: Option<&Found>, shader_cache: bool) -> Config {
        // a server typed in by hand stays here: the address could be of somebody's home, and a planted one could lead to false pages
        let dns = state.dns.values().filter(|e| e.status == Status::Applied && !e.drift_detected && preset(&e.preset).is_some_and(|p| p.servers.ipv4 == e.after.ipv4)).max_by(|a, b| a.applied_at.cmp(&b.applied_at));
        Config {
            nexus_config: FORMAT,
            look: Some(look),
            program: Some(Program { close_to_tray: settings.close_to_tray, auto_checkup: settings.auto_checkup, overlay_tint: settings.overlay_tint, overlay_refract: settings.overlay_refract, quiet_games: state.quiet_games, eco_apps: state.eco_apps.clone() }),
            tweaks,
            library: PORTABLE.iter().filter(|id| scripts::find(id).is_some_and(&on)).map(|id| id.to_string()).collect(),
            dns: dns.map(|e| e.preset.clone()),
            shader_cache,
            fans: Some(fans.clone()).filter(|c| *c != crate::fans::Settings::default().curve),
            gpu: found.map(|f| Gpu { card: f.card.clone(), goal: f.goal, change: f.change, before: f.before, after: f.after }).filter(Gpu::sane),
        }
    }

    pub fn text(&self) -> String { serde_json::to_string_pretty(self).unwrap_or_default() }

    /// Reads a file that may come from anyone. Returns it with everything unknown or out of range left out, and how many
    /// things that were.
    pub fn parse(text: &str) -> Result<(Config, usize), String> {
        const FOREIGN: &str = "To nie jest plik konfiguracji NEXUS albo jest uszkodzony.";
        let mut c: Config = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| FOREIGN)?;
        if c.nexus_config == 0 { return Err(FOREIGN.into()); }
        if c.nexus_config > FORMAT { return Err("Ten plik zapisała nowsza wersja NEXUS. Zaktualizuj program i spróbuj ponownie.".into()); }
        let mut dropped = 0;
        let mut only = |list: &mut Vec<String>, known: &dyn Fn(&str) -> bool| {
            let mut seen = std::collections::HashSet::new();
            list.retain(|id| { let ok = known(id); dropped += !ok as usize; ok && seen.insert(id.clone()) });
        };
        only(&mut c.tweaks, &|id| defs::find(id).is_some());
        only(&mut c.library, &|id| portable(id).is_some());
        if let Some(p) = &mut c.program {
            only(&mut p.eco_apps, &|a| ECO_CHOICES.iter().any(|(n, _)| *n == a));
            p.overlay_tint = if p.overlay_tint.is_finite() { p.overlay_tint.clamp(0.0, 1.0) } else { Program::default().overlay_tint };
        }
        if c.dns.as_ref().is_some_and(|n| preset(n).is_none()) { c.dns = None; dropped += 1; }
        if c.fans.as_ref().is_some_and(|f| !f.valid()) { c.fans = None; dropped += 1; }
        if c.gpu.as_ref().is_some_and(|g| !g.sane()) { c.gpu = None; dropped += 1; }
        Ok((c, dropped))
    }

    pub fn open(path: &Path) -> Result<(Config, usize), String> {
        let failed = |e: std::io::Error| format!("Nie można odczytać pliku: {e}");
        if std::fs::metadata(path).map_err(failed)?.len() > MAX_SIZE { return Err("Ten plik jest za duży na plik konfiguracji NEXUS.".into()); }
        Config::parse(&String::from_utf8_lossy(&std::fs::read(path).map_err(failed)?))
    }
    pub fn save(&self, path: &Path) -> Result<(), String> { crate::tweaks::state::write_atomic(path, &self.text()) }

    /// The library changes of this file, ready to run.
    pub fn scripts(&self) -> Vec<&'static Script> { self.library.iter().filter_map(|id| portable(id)).collect() }
}

/// A DNS preset by name, with its servers.
type Named = (String, DnsServers);
/// How to take back the last loaded file. Written before the first change, and again after every step.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Undo {
    pub look: Option<Look>,
    pub program: Option<Program>,
    pub fans: Option<Curve>,
    pub tweaks: Vec<String>,
    pub library: Vec<String>,
    /// Id and name of the adapter, and the servers NEXUS had set there before, if any.
    pub dns: Option<(String, String, Option<Named>)>,
    pub shader_cache: bool,
    /// The card's settings and the search result from before.
    pub gpu: Option<(Change, Option<Found>)>,
}
fn undo_file() -> PathBuf { crate::install::app_data_dir().join("last-import.json") }
impl Undo {
    pub fn load() -> Option<Undo> { serde_json::from_str(&std::fs::read_to_string(undo_file()).ok()?).ok() }
    pub fn save(&self) -> Result<(), String> { crate::tweaks::state::write_atomic(&undo_file(), &serde_json::to_string(self).map_err(|e| e.to_string())?) }
    pub fn forget() { let _ = std::fs::remove_file(undo_file()); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tweaks::{state::{DnsEntry, Entry, Game}};

    fn entry(status: Status, drift: bool) -> Entry { Entry { status, drift_detected: drift, applied_at: "2026-12-23T10:00:00Z".into(), last_verified_at: String::new(), source: "NEXUS".into(), nexus_version: "0".into(), os_build: 26200, changes: vec![] } }
    fn dns_entry(name: &str, at: &str, servers: DnsServers) -> DnsEntry { DnsEntry { status: Status::Applied, drift_detected: false, applied_at: at.into(), adapter_name: "Ethernet Jana".into(), preset: name.into(), before: DnsServers::default(), after: servers } }
    fn found() -> Found { Found { at: "2026-12-23T19:55:18Z".into(), card: "NVIDIA GeForce RTX 5060 Ti".into(), goal: Goal::Faster, change: Change { power: Some(220), core: Some(255), memory: Some(1250), ceiling: Some(0) }, before: Reading::default(), after: Reading { watts: 161.0, temp: 66.0, mhz: 3038.0, speed: 22632.0 }, imported: false, crowded: false } }
    fn state() -> State {
        let p = &dns::presets()[2];
        let mut s = State { quiet_games: true, eco_apps: vec!["chrome.exe".into()], ..Default::default() };
        s.tweaks.insert("game_mode_on".into(), entry(Status::Applied, false));
        s.tweaks.insert("menu_delay_short".into(), entry(Status::Applied, true));
        s.tweaks.insert("mouse_accel_off".into(), entry(Status::Pending, false));
        s.tweaks.insert(crate::games::gpu_id("C:\\Users\\Jan Kowalski\\gra.exe"), entry(Status::Applied, false));
        s.games.push(Game { name: "Gra Jana".into(), path: "C:\\Users\\Jan Kowalski\\gra.exe".into(), plan: None, eco: true });
        s.dns.insert("{6E1F4C2A-9B37-4D58-A0C4-3E2B7F91D5A8}".into(), dns_entry(&p.name, "2026-12-20", p.servers.clone()));
        s.dns.insert("{7E1F4C2A-9B37-4D58-A0C4-3E2B7F91D5A8}".into(), dns_entry("Mój serwer Jana", "2026-12-23", DnsServers { ipv4: vec!["192.168.1.7".parse().unwrap()], ipv6: vec![] }));
        s
    }
    fn full() -> Config { Config::collect(&state(), vec!["game_mode_on".into()], |s| ["nic_power_off", "smb1_off"].contains(&s.id), Look { theme: 3, accent: Some(4), glow: false, motion: true }, &Default::default(), &Curve::preset(2), Some(&found()), true) }

    #[test]
    fn everything_comes_back_from_the_file() {
        let c = full();
        assert_eq!((c.tweaks.as_slice(), c.library.as_slice()), (&["game_mode_on".to_string()][..], &["nic_power_off".to_string(), "smb1_off".to_string()][..]));
        assert_eq!(c.dns.as_deref(), Some(dns::presets()[2].name.as_str()));
        assert_eq!(Config::parse(&c.text()).unwrap(), (c.clone(), 0));
        // small enough to send anywhere, even with everything on
        let all = Config { tweaks: defs::all().iter().map(|t| t.id.clone()).collect(), library: PORTABLE.map(String::from).to_vec(), ..c };
        assert!(all.text().len() < 16 * 1024, "{}", all.text().len());
        assert_eq!(Config::parse(&all.text()).unwrap(), (all, 0));
    }

    #[test]
    fn the_file_says_nothing_about_its_owner() {
        let text = full().text().to_lowercase();
        for x in ["jan", "kowalski", "users", "\\\\", "192.168", "ethernet", "6e1f4c2a", "2026", "gra.exe", ":\\"] { assert!(!text.contains(x), "{x}: {text}"); }
        for var in ["USERNAME", "COMPUTERNAME"] { if let Ok(v) = std::env::var(var) { assert!(!text.contains(&v.to_lowercase()), "{var}"); } }
    }

    #[test]
    fn a_strangers_file_brings_only_known_things() {
        let (c, dropped) = Config::parse(r#"{"nexus_config":1,"tweaks":["game_mode_on","game_mode_on","rm_rf","gpu:C:\\x.exe"],"library":["restart_pc","chkdsk_fix","smb1_off","../x"],
            "dns":"Moj DNS 6.6.6.6","servers":["6.6.6.6"],"run":"calc.exe","program":{"eco_apps":["lsass.exe","chrome.exe"],"overlay_tint":99},
            "fans":{"points":[[40,0],[50,0]],"rest":null},"gpu":{"card":"X","goal":"Faster","change":{"power":220,"core":400,"memory":1250,"ceiling":0},"before":{"watts":1,"temp":1,"mhz":1,"speed":1},"after":{"watts":1,"temp":1,"mhz":1,"speed":1}}}"#).unwrap();
        assert_eq!((c.tweaks.as_slice(), c.library.as_slice()), (&["game_mode_on".to_string()][..], &["smb1_off".to_string()][..]));
        assert_eq!((c.dns.clone(), c.fans.clone(), c.gpu.clone(), dropped), (None, None, None, 9));
        let p = c.program.clone().unwrap();
        assert_eq!((p.eco_apps, p.overlay_tint), (vec!["chrome.exe".to_string()], 1.0));
        assert!(!c.text().contains("6.6.6.6") && !c.text().contains("calc"));
        for bad in ["", "{}", "[]", "PNG", r#"{"tweaks":["game_mode_on"]}"#, r#"{"nexus_config":2}"#, r#"{"nexus_config":1,"tweaks":"x"}"#] { assert!(Config::parse(bad).is_err(), "{bad}"); }
    }

    #[test]
    fn portable_changes_can_be_undone_and_ask_nothing() {
        for id in PORTABLE { let s = scripts::find(id).unwrap_or_else(|| panic!("{id}")); assert!(s.kind == scripts::Kind::Change && s.has_undo() && s.batch(), "{id}"); }
    }

    #[test]
    fn older_undo_files_load() {
        let u = Undo { look: Some(Look::default()), tweaks: vec!["a".into()], dns: Some(("{x}".into(), "Wi-Fi".into(), Some(("A".into(), DnsServers::default())))), gpu: Some((Change::default(), Some(found()))), ..Default::default() };
        assert_eq!(serde_json::from_str::<Undo>(&serde_json::to_string(&u).unwrap()).unwrap(), u);
        assert_eq!(serde_json::from_str::<Undo>("{}").unwrap(), Undo::default());
    }
}
