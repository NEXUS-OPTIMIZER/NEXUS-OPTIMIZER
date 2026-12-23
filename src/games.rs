//! The user's games: a temporary quiet mode while one is running, and the per-game GPU choice.
//!
//! Quiet mode is an ordinary entry in `state.json` (id [`SESSION`]). If NEXUS or the PC goes down mid-game, the entry
//! is still there at the next start and is undone then.
use crate::{power::Plan, tweaks::{defs::{Hive, Location, RegValue}, engine::Engine, state::State}};
use std::{
    path::PathBuf,
    sync::{atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver}, Arc, Mutex},
    time::Duration,
};

pub const SESSION: &str = "session";
const POLL: Duration = Duration::from_secs(4);

/// One game and what to do while it runs.
#[derive(Clone, PartialEq, Debug)]
struct Watched { exe: String, quiet: bool, plan: Option<Plan>, eco: Vec<String> }
/// Only games that have something to do. Empty = the feature is off.
static WATCHED: Mutex<Vec<Watched>> = Mutex::new(Vec::new());

fn watched(s: &State) -> Vec<Watched> {
    s.games.iter().map(|g| Watched { exe: exe_name(&g.path), quiet: s.quiet_games, plan: g.plan, eco: if g.eco { s.eco_apps.clone() } else { vec![] } })
        .filter(|w| w.quiet || w.plan.is_some() || !w.eco.is_empty()).collect()
}
pub fn configure(s: &State) { *WATCHED.lock().unwrap_or_else(|e| e.into_inner()) = watched(s); }

/// Programs that are safe to hold back: nothing in a game waits for them.
pub const ECO_CHOICES: [(&str, &str); 14] = [("chrome.exe", "Chrome"), ("msedge.exe", "Edge"), ("firefox.exe", "Firefox"), ("opera.exe", "Opera"), ("brave.exe", "Brave"), ("steamwebhelper.exe", "Steam"), ("epicgameslauncher.exe", "Epic Games"), ("battle.net.exe", "Battle.net"),
    ("eadesktop.exe", "EA"), ("spotify.exe", "Spotify"), ("onedrive.exe", "OneDrive"), ("creative cloud.exe", "Creative Cloud"), ("wallpaper64.exe", "Wallpaper Engine"), ("teams.exe", "Teams")];
/// Asks Windows to run these programs at efficient clocks (Task Manager shows it as Efficiency mode), or lets go.
fn hold_back(names: &[String], on: bool) {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};
    if names.is_empty() { return; }
    for (pid, name) in process_list() {
        if !names.contains(&name) || !ECO_CHOICES.iter().any(|(n, _)| *n == name) { continue; }
        let mask = if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 };
        let state = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: mask, StateMask: mask };
        // SAFETY: the handle is checked and closed; the structure and its size match the request.
        unsafe {
            let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
            if h.is_null() { continue; }
            SetProcessInformation(h, ProcessPowerThrottling, (&state as *const PROCESS_POWER_THROTTLING_STATE).cast(), std::mem::size_of_val(&state) as u32);
            CloseHandle(h);
        }
    }
}

/// Does everything a game's profile asks for. The plan and the notifications are written down first, so both come
/// back after a crash; the programs held back are free again when they restart.
fn begin(w: &Watched, run: Runner) -> Result<String, String> {
    hold_back(&w.eco, true);
    let plan = w.plan.map_or(Ok(()), crate::power::start_game);
    let quiet = if w.quiet { run(start_session).map(|_| ()) } else { Ok(()) };
    plan.and(quiet).map(|_| w.exe.clone())
}
fn finish(w: &Watched, run: Runner) -> Result<String, String> {
    hold_back(&w.eco, false);
    let plan = crate::power::end_game();
    let quiet = if w.quiet { run(end_session).map(|_| ()) } else { Ok(()) };
    plan.and(quiet).map(|_| w.exe.clone())
}

pub fn exe_name(path: &str) -> String { path.rsplit(['\\', '/']).next().unwrap_or(path).to_lowercase() }

fn session_values() -> Vec<(Location, RegValue)> {
    let at = Location { hive: Hive::Hkcu, key: "Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications".into(), name: "ToastEnabled".into(), flag: None, via: None };
    vec![(at, RegValue::Dword { value: 0 })]
}
#[cfg(test)]
pub fn tests_session_location() -> Location { session_values().remove(0).0 }
pub fn start_session(e: &Engine) -> Result<String, String> { e.apply_values(SESSION, session_values()) }
pub fn end_session(e: &Engine) -> Result<String, String> { e.revert(&[SESSION.into()]) }

/// Windows' own per-app setting (Settings → Display → Graphics): use the high-performance GPU.
pub fn gpu_id(path: &str) -> String { format!("gpu:{path}") }
pub fn gpu_values(path: &str) -> Vec<(Location, RegValue)> {
    let at = Location { hive: Hive::Hkcu, key: "Software\\Microsoft\\DirectX\\UserGpuPreferences".into(), name: path.into(), flag: Some("GpuPreference".into()), via: None };
    vec![(at, RegValue::String { value: "2".into() })]
}

/// Decides when a session starts and ends. A game must be gone for two checks in a row, so a launcher handing over
/// to the real game doesn't end it.
#[derive(Default)]
struct Tracker { active: bool, missed: u8 }
#[derive(PartialEq, Debug)]
enum Step { Start, End, Nothing }
impl Tracker {
    fn step(&mut self, running: bool, enabled: bool) -> Step {
        match (self.active, running && enabled) {
            (false, true) => { self.active = true; self.missed = 0; Step::Start }
            (true, true) => { self.missed = 0; Step::Nothing }
            (true, false) => {
                self.missed += 1;
                if enabled && self.missed < 2 { return Step::Nothing; }
                self.active = false;
                Step::End
            }
            (false, false) => Step::Nothing,
        }
    }
}

/// Runs an engine step right away (see `with_engine` in `main.rs`).
pub type Runner = fn(fn(&Engine) -> Result<String, String>) -> Result<String, String>;
pub enum Event { Started(Result<String, String>), Ended(Result<String, String>) }

pub struct Watcher { pub events: Receiver<Event>, stop: Arc<AtomicBool> }
impl Watcher {
    /// `run` carries out a job with a ready engine; it is a parameter so this module doesn't need to build one.
    pub fn start(run: Runner) -> Watcher {
        let (tx, events) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::spawn(move || {
            // left over from a crash in the middle of a game
            let _ = crate::power::end_game();
            let mut t = Tracker::default();
            let mut playing: Option<Watched> = None;
            while !stopped.load(Ordering::Relaxed) {
                let list = WATCHED.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let running = if list.is_empty() { vec![] } else { processes() };
                let game = list.iter().find(|w| running.contains(&w.exe));
                // a changed profile of the running game ends the session, and the next check starts the new one
                let enabled = playing.as_ref().is_none_or(|p| list.contains(p)) && !list.is_empty();
                let sent = match (t.step(game.is_some(), enabled), game) {
                    (Step::Start, Some(g)) => { playing = Some(g.clone()); tx.send(Event::Started(begin(g, run))) }
                    (Step::End, _) => playing.take().map_or(Ok(()), |p| tx.send(Event::Ended(finish(&p, run)))),
                    _ => {
                        // programs opened during the game
                        if let Some(p) = &playing { hold_back(&p.eco, true); }
                        Ok(())
                    }
                };
                if sent.is_err() { break; }
                std::thread::sleep(POLL);
            }
        });
        Watcher { events, stop }
    }
    pub fn stop(&self) { self.stop.store(true, Ordering::Relaxed); }
}

/// File names of all running processes, lower case.
pub fn processes() -> Vec<String> { process_list().into_iter().map(|(_, n)| n).collect() }
pub fn process_list() -> Vec<(u32, String)> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS},
    };
    let mut out = vec![];
    // SAFETY: the entry has its size set as required, names are NUL-terminated within the fixed array, and the
    // snapshot handle is checked and closed once.
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE { return out; }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut e) != 0;
        while more {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            out.push((e.th32ProcessID, String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase()));
            more = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

/// Window for picking a game's EXE. Blocks; call it off the UI thread.
pub fn pick_exe(title: &str) -> Option<PathBuf> { pick_file(title, "exe", None) }
/// Standard "open file" window, or "save as" when a file name is suggested. Blocks; call it off the UI thread.
pub fn pick_file(title: &str, extension: &str, save_as: Option<&str>) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    let filter: Vec<u16> = format!("{}\0*.{extension}\0\0", extension.to_uppercase()).encode_utf16().collect();
    let extension: Vec<u16> = extension.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let mut buf = vec![0u16; 2048];
    for (at, c) in buf[..2047].iter_mut().zip(save_as.unwrap_or_default().encode_utf16()) { *at = c; }
    // SAFETY: all strings outlive the call and are NUL-terminated (the filter doubly); the buffer size is passed.
    let ok = unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        o.lpstrFilter = filter.as_ptr();
        o.lpstrTitle = title.as_ptr();
        o.lpstrFile = buf.as_mut_ptr();
        o.nMaxFile = buf.len() as u32;
        o.lpstrDefExt = extension.as_ptr();
        o.Flags = OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY | if save_as.is_some() { OFN_OVERWRITEPROMPT } else { OFN_FILEMUSTEXIST };
        if save_as.is_some() { GetSaveFileNameW(&mut o) != 0 } else { GetOpenFileNameW(&mut o) != 0 }
    };
    let n = buf.iter().position(|c| *c == 0)?;
    (ok && n > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n])))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn session_survives_a_launcher_handover_and_ends_once() {
        let mut t = Tracker::default();
        assert_eq!(t.step(false, true), Step::Nothing);
        assert_eq!(t.step(true, true), Step::Start);
        assert_eq!(t.step(false, true), Step::Nothing);
        assert_eq!(t.step(true, true), Step::Nothing);
        assert_eq!(t.step(false, true), Step::Nothing);
        assert_eq!(t.step(false, true), Step::End);
        assert_eq!(t.step(false, true), Step::Nothing);
        // switching the feature off ends a running session right away
        t.step(true, true);
        assert_eq!(t.step(true, false), Step::End);
    }
    #[test]
    fn only_games_with_something_to_do_are_watched() {
        use crate::tweaks::state::Game;
        let game = |n: &str, plan, eco| Game { name: n.into(), path: format!("C:\\{n}.exe"), plan, eco };
        let mut s = State { games: vec![game("A", None, false), game("B", Some(Plan::Balanced), false), game("C", None, true)], ..Default::default() };
        assert_eq!(watched(&s).iter().map(|w| w.exe.as_str()).collect::<Vec<_>>(), ["b.exe"]);
        s.eco_apps = vec!["chrome.exe".into()];
        assert_eq!(watched(&s).len(), 2);
        s.quiet_games = true;
        assert_eq!(watched(&s).len(), 3);
        // profiles saved by older versions still load
        assert_eq!(serde_json::from_str::<Game>(r#"{"name":"A","path":"C:\\A.exe"}"#).unwrap(), game("A", None, false));
    }
    #[test]
    fn own_process_is_listed() {
        let me = exe_name(&std::env::current_exe().unwrap().to_string_lossy());
        assert!(processes().contains(&me));
        assert_eq!(exe_name("D:\\Gry\\Cyberpunk2077.EXE"), "cyberpunk2077.exe");
    }
}
