//! Processor temperature and the fans of the motherboard, read by a small program around LibreHardwareMonitor
//! (`sensors/Sensors.cs`, published as `nexus-sensors.exe`). It needs the PawnIO driver, which the user installs.
//!
//! The installer puts the program next to NEXUS; the portable version downloads it from the same release. Only a file
//! with the checksum known to this build is used. The administrator helper keeps its copy in a folder only
//! administrators can change, starts it, and passes its readings on. Nothing here changes the speed of a fan.
use serde::{Deserialize, Serialize};
use std::{io::{BufRead, BufReader}, path::PathBuf, process::{Child, Stdio}, sync::Mutex, time::{Duration, Instant}};

/// SHA-256 of the reader built together with this NEXUS.
pub const HASH: &str = env!("NEXUS_SENSORS_SHA256");
const FILE: &str = "nexus-sensors.exe";

/// The reader's bytes, only if it is the right file.
fn genuine(path: &std::path::Path) -> Option<Vec<u8>> {
    if std::fs::metadata(path).ok()?.len() > 16 << 20 { return None; }
    std::fs::read(path).ok().filter(|b| crate::update::sha256(b) == HASH)
}
fn downloaded() -> PathBuf { crate::install::app_data_dir().join(FILE) }
/// Finds the reader or downloads it from this version's release. Blocks.
pub fn program() -> Result<PathBuf, String> {
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(FILE)));
    if let Some(p) = beside.into_iter().chain([downloaded()]).find(|p| genuine(p).is_some()) { return Ok(p); }
    let url = format!("https://github.com/NEXUS-OPTIMIZER/NEXUS-OPTIMIZER/releases/download/v{}/{FILE}", env!("CARGO_PKG_VERSION"));
    let client = reqwest::blocking::Client::builder().user_agent("NEXUS-OPTIMIZER").timeout(Duration::from_secs(60)).build().map_err(|e| e.to_string())?;
    let data = client.get(url).send().and_then(|r| r.error_for_status()).and_then(|r| r.bytes()).map_err(|e| format!("Nie udało się pobrać czytnika czujników: {e}"))?;
    if crate::update::sha256(&data) != HASH { return Err("Pobrany czytnik czujników ma złą sumę kontrolną.".into()); }
    std::fs::create_dir_all(crate::install::app_data_dir()).and_then(|_| std::fs::write(downloaded(), &data)).map_err(|e| e.to_string())?;
    Ok(downloaded())
}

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
pub struct Reader { child: Child, _job: Option<crate::stress::sensors::Job> }
impl Reader {
    pub fn start(source: &str, send: impl Fn(Readings) + Send + 'static) -> Result<Reader, String> {
        if pawnio().is_none() { return Err("Brak sterownika PawnIO.".into()); }
        let dir = folder().ok_or("ProgramFilesDir")?;
        let exe = dir.join(FILE);
        if genuine(&exe).is_none() {
            // what was checked is what gets written, whatever happens to the source in the meantime
            let data = genuine(std::path::Path::new(source)).ok_or("Pobrany czytnik czujników ma złą sumę kontrolną.")?;
            std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&exe, data)).map_err(|e| format!("{}: {e}", exe.display()))?;
        }
        let mut child = crate::hidden_command(&exe).current_dir(&dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
        let job = crate::stress::sensors::Job::holding(&child);
        let out = child.stdout.take().ok_or("stdout")?;
        std::thread::spawn(move || for line in BufReader::new(out).lines().map_while(Result::ok) { if let Ok(r) = serde_json::from_str(&line) { send(r); } });
        Ok(Reader { child, _job: job })
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        // closing its input asks it to end; it normally does so within a second
        drop(self.child.stdin.take());
        for _ in 0..40 { if matches!(self.child.try_wait(), Ok(Some(_))) { break; } std::thread::sleep(Duration::from_millis(100)); }
        let _ = self.child.kill();
        let _ = self.child.wait();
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
        assert!(HASH.len() == 64 && genuine(&std::env::current_exe().unwrap()).is_none());
    }

    #[test]
    fn old_drivers_are_recognised() { assert_eq!(["1.9.0", "2.0.1.0", "2.1", "2.2.0.0", "3.0"].map(too_old), [true, true, true, false, false]); }
}
