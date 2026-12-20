//! Processor temperature and the fans of the motherboard, read by a small program around LibreHardwareMonitor
//! (`sensors/Sensors.cs`, embedded in the EXE). It needs the PawnIO driver, which the user installs.
//!
//! The administrator helper writes the program to a folder only administrators can change, starts it, and passes its
//! readings on. The file is removed when the readings end. Nothing here changes the speed of a fan.
use serde::{Deserialize, Serialize};
use std::{io::{BufRead, BufReader}, path::PathBuf, process::{Child, Stdio}, sync::Mutex, time::{Duration, Instant}};

static PROGRAM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/nexus-sensors.exe"));

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item { pub id: String, pub name: String, pub value: Option<f32> }
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Readings { #[serde(default)] pub board: String, #[serde(default)] pub chip: String, #[serde(default)] pub cpu: Option<f32>, #[serde(default)] pub fans: Vec<Item>, #[serde(default)] pub temps: Vec<Item>, #[serde(default)] pub error: String }

/// The last readings, filled by the window's side of the pipe.
static LAST: Mutex<Option<(Instant, Readings)>> = Mutex::new(None);
fn last() -> std::sync::MutexGuard<'static, Option<(Instant, Readings)>> { LAST.lock().unwrap_or_else(|e| e.into_inner()) }
pub fn store(r: Readings) { *last() = Some((Instant::now(), r)); }
/// Readings not older than a few seconds.
pub fn now() -> Option<Readings> { last().as_ref().filter(|(t, _)| t.elapsed() < Duration::from_secs(5)).map(|(_, r)| r.clone()) }
pub fn cpu_temp() -> Option<f32> { last().as_ref().filter(|(t, _)| t.elapsed() < Duration::from_secs(5)).and_then(|(_, r)| r.cpu) }

/// Version of the installed PawnIO driver.
pub fn pawnio() -> Option<String> {
    let hklm = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
    hklm.open_subkey_with_flags("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\PawnIO", winreg::enums::KEY_READ | winreg::enums::KEY_WOW64_64KEY).and_then(|k| k.get_value("DisplayVersion")).ok()
}
/// Versions before 2.2 carry a certificate that FACEIT blocks.
pub fn too_old(version: &str) -> bool {
    let mut v = version.split('.').map(|p| p.parse::<u32>().unwrap_or(0));
    (v.next().unwrap_or(0), v.next().unwrap_or(0)) < (2, 2)
}

fn folder() -> Option<PathBuf> {
    // asked from the registry: an environment variable could point a helper with full rights anywhere
    let hklm = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
    let dir: String = hklm.open_subkey("SOFTWARE\\Microsoft\\Windows\\CurrentVersion").ok()?.get_value("ProgramFilesDir").ok()?;
    Some(PathBuf::from(dir).join("NEXUS Sensors"))
}

/// The running program, in the helper.
pub struct Reader { child: Child, _job: Option<crate::stress::sensors::Job>, dir: PathBuf }
impl Reader {
    pub fn start(send: impl Fn(Readings) + Send + 'static) -> Result<Reader, String> {
        if pawnio().is_none() { return Err("Brak sterownika PawnIO.".into()); }
        let dir = folder().ok_or("ProgramFilesDir")?;
        let exe = dir.join("nexus-sensors.exe");
        std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&exe, PROGRAM)).map_err(|e| format!("{}: {e}", exe.display()))?;
        let mut child = crate::hidden_command(&exe).current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
        let job = crate::stress::sensors::Job::holding(&child);
        let out = child.stdout.take().ok_or("stdout")?;
        std::thread::spawn(move || for line in BufReader::new(out).lines().map_while(Result::ok) { if let Ok(r) = serde_json::from_str(&line) { send(r); } });
        Ok(Reader { child, _job: job, dir })
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        // closing its input asks it to end; it normally does so within a second
        drop(self.child.stdin.take());
        for _ in 0..40 { if matches!(self.child.try_wait(), Ok(Some(_))) { break; } std::thread::sleep(Duration::from_millis(100)); }
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(self.dir.join("nexus-sensors.exe"));
        let _ = std::fs::remove_dir(&self.dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_are_understood() {
        let r: Readings = serde_json::from_str(r#"{"board":"B850","chip":"IT8696E","cpu":null,"fans":[{"id":"/a/fan/0","name":"Fan #1","value":2743.9}],"temps":[]}"#).unwrap();
        assert_eq!((r.cpu, r.fans[0].value, r.error.as_str()), (None, Some(2743.9), ""));
        assert_eq!(serde_json::from_str::<Readings>(r#"{"error":"x"}"#).unwrap().error, "x");
        assert_eq!(&PROGRAM[..2], b"MZ");
    }

    #[test]
    fn old_drivers_are_recognised() { assert_eq!(["1.9.0", "2.0.1.0", "2.1", "2.2.0.0", "3.0"].map(too_old), [true, true, true, false, false]); }
}
