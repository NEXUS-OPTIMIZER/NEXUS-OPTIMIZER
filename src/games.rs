//! The user's games: a temporary quiet mode while one is running, and the per-game GPU choice.
//!
//! Quiet mode is an ordinary entry in `state.json` (id [`SESSION`]). If NEXUS or the PC goes down mid-game, the entry
//! is still there at the next start and is undone then.
use crate::tweaks::{defs::{Hive, Location, RegValue}, engine::Engine, state::State};
use std::{
    path::PathBuf,
    sync::{atomic::{AtomicBool, Ordering}, mpsc::{self, Receiver}, Arc, Mutex},
    time::Duration,
};

pub const SESSION: &str = "session";
const POLL: Duration = Duration::from_secs(4);

/// File names to watch for, lower case. Empty = quiet mode is off.
static WATCHED: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn configure(s: &State) {
    let names = if s.quiet_games { s.games.iter().map(|g| exe_name(&g.path)).collect() } else { vec![] };
    *WATCHED.lock().unwrap_or_else(|e| e.into_inner()) = names;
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
            let mut t = Tracker::default();
            while !stopped.load(Ordering::Relaxed) {
                let names = WATCHED.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let running = !names.is_empty() && processes().iter().any(|p| names.contains(p));
                let sent = match t.step(running, !names.is_empty()) {
                    Step::Start => tx.send(Event::Started(run(start_session))),
                    Step::End => tx.send(Event::Ended(run(end_session))),
                    Step::Nothing => Ok(()),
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
pub fn processes() -> Vec<String> {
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
            out.push(String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase());
            more = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

/// Standard "open file" window for picking a game's EXE. Blocks; call it off the UI thread.
pub fn pick_exe(title: &str) -> Option<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW};
    let filter: Vec<u16> = "EXE\0*.exe\0\0".encode_utf16().collect();
    let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let mut buf = vec![0u16; 2048];
    // SAFETY: all strings outlive the call and are NUL-terminated (the filter doubly); the buffer size is passed.
    let ok = unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        o.lpstrFilter = filter.as_ptr();
        o.lpstrTitle = title.as_ptr();
        o.lpstrFile = buf.as_mut_ptr();
        o.nMaxFile = buf.len() as u32;
        o.Flags = OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        GetOpenFileNameW(&mut o) != 0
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
    fn own_process_is_listed() {
        let me = exe_name(&std::env::current_exe().unwrap().to_string_lossy());
        assert!(processes().contains(&me));
        assert_eq!(exe_name("D:\\Gry\\Cyberpunk2077.EXE"), "cyberpunk2077.exe");
    }
}
