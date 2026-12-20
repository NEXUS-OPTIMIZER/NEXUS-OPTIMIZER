//! `state.json`: everything NEXUS changed, with the original values, plus a history.
use super::defs::{Location, RegValue};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, net::{Ipv4Addr, Ipv6Addr}, path::{Path, PathBuf}, sync::{Mutex, MutexGuard}};

const HISTORY_LIMIT: usize = 1000;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Backup written, change not confirmed yet. Found at startup = NEXUS was interrupted.
    Pending,
    Applied,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Change {
    #[serde(flatten)]
    pub at: Location,
    pub before: RegValue,
    pub after: RegValue,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub status: Status,
    pub drift_detected: bool,
    pub applied_at: String,
    pub last_verified_at: String,
    pub source: String,
    pub nexus_version: String,
    pub os_build: u32,
    pub changes: Vec<Change>,
}

/// Static DNS servers of one adapter. An empty list means automatic (DHCP).
#[derive(Clone, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct DnsServers { pub ipv4: Vec<Ipv4Addr>, pub ipv6: Vec<Ipv6Addr> }
impl DnsServers {
    pub fn show(&self, en: bool) -> String {
        let all: Vec<String> = self.ipv4.iter().map(|a| a.to_string()).chain(self.ipv6.iter().map(|a| a.to_string())).collect();
        if all.is_empty() { if en { "Automatic (DHCP)".into() } else { "Automatyczne (DHCP)".into() } } else { all.join(", ") }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsEntry {
    pub status: Status,
    pub drift_detected: bool,
    pub applied_at: String,
    pub adapter_name: String,
    pub preset: String,
    pub before: DnsServers,
    pub after: DnsServers,
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct CustomDns { pub name: String, #[serde(flatten)] pub servers: DnsServers }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Game {
    pub name: String,
    pub path: String,
    /// Power plan for the time of the game; `None` leaves it alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan: Option<crate::power::Plan>,
    /// Hold back the programs from `State::eco_apps` while it runs.
    #[serde(default)]
    pub eco: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action { Applied, Reverted, Drift, Failed, Cleaned }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Event { pub at: String, pub action: Action, pub id: String, pub detail: String }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct State {
    pub schema_version: u32,
    #[serde(default)]
    pub tweaks: BTreeMap<String, Entry>,
    /// Keyed by the adapter GUID.
    #[serde(default)]
    pub dns: BTreeMap<String, DnsEntry>,
    #[serde(default)]
    pub custom_dns: Vec<CustomDns>,
    #[serde(default)]
    pub games: Vec<Game>,
    /// Silence notifications while one of `games` is running.
    #[serde(default)]
    pub quiet_games: bool,
    /// Programs that use less of the processor while a game with `eco` is running (EXE names, lower case).
    #[serde(default)]
    pub eco_apps: Vec<String>,
    #[serde(default)]
    pub history: Vec<Event>,
}
impl Default for State {
    fn default() -> Self { State { schema_version: 1, tweaks: BTreeMap::new(), dns: BTreeMap::new(), custom_dns: vec![], games: vec![], quiet_games: false, eco_apps: vec![], history: vec![] } }
}
impl State {
    pub fn record(&mut self, action: Action, id: &str, detail: impl Into<String>) {
        self.history.push(Event { at: now(), action, id: id.into(), detail: detail.into() });
        let extra = self.history.len().saturating_sub(HISTORY_LIMIT);
        self.history.drain(..extra);
    }
}

pub fn default_path() -> PathBuf { crate::install::app_data_dir().join("state.json") }

/// Serialises read-modify-write cycles between the UI and the background task.
pub fn lock() -> MutexGuard<'static, ()> {
    static L: Mutex<()> = Mutex::new(());
    L.lock().unwrap_or_else(|e| e.into_inner())
}

/// A missing file is an empty state. An unreadable one is an error: it holds the only copy of the original
/// values, so it must never be silently replaced.
pub fn load(path: &Path) -> Result<State, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(State::default()),
        Err(e) => return Err(format!("Nie można odczytać state.json: {e}")),
    };
    let s: State = serde_json::from_str(&text).map_err(|e| format!("Plik state.json jest uszkodzony ({e}). NEXUS nie wprowadzi zmian, żeby nie stracić kopii."))?;
    if s.schema_version != 1 { return Err(format!("Plik state.json pochodzi z innej wersji NEXUS (schemat {}).", s.schema_version)); }
    Ok(s)
}

/// Writes to a temporary file first, so a crash can't leave a half-written state.
pub fn save(path: &Path, s: &State) -> Result<(), String> { write_atomic(path, &serde_json::to_string_pretty(s).map_err(|e| e.to_string())?) }

pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let err = |e: std::io::Error| format!("Nie można zapisać {}: {e}", path.file_name().unwrap_or_default().to_string_lossy());
    if let Some(dir) = path.parent() { std::fs::create_dir_all(dir).map_err(err)?; }
    let tmp = path.with_extension("json.tmp");
    let mut f = std::fs::File::create(&tmp).map_err(err)?;
    std::io::Write::write_all(&mut f, text.as_bytes()).map_err(err)?;
    f.sync_all().map_err(err)?;
    drop(f);
    std::fs::rename(&tmp, path).map_err(err)
}

pub fn now() -> String { iso_utc(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)) }

/// `2026-12-20T09:30:00Z` from Unix seconds (civil-from-days algorithm).
pub fn iso_utc(ts: i64) -> String {
    let (days, sec) = (ts.div_euclid(86400), ts.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", sec / 3600, sec / 60 % 60, sec % 60)
}

/// The inverse of [`iso_utc`].
pub fn parse_utc(s: &str) -> Option<i64> {
    if s.len() != 20 || !s.is_ascii() { return None; }
    let n = |r: std::ops::Range<usize>| s[r].parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let yoe = y.rem_euclid(400);
    let days = y.div_euclid(400) * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m + 2) / 5 + d - 1 - 719468;
    Some(days * 86400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn iso_dates() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(1_709_210_096), "2024-02-29T12:34:56Z");
        for t in [0, 1_709_210_096, 1_798_761_599, 951_782_400] { assert_eq!(parse_utc(&iso_utc(t)), Some(t)); }
    }
    #[test]
    fn damaged_file_is_an_error_and_is_kept() {
        let p = std::env::temp_dir().join(format!("nexus-state-bad-{}.json", std::process::id()));
        std::fs::write(&p, "{ not json").unwrap();
        assert!(load(&p).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{ not json");
        std::fs::remove_file(&p).unwrap();
        assert_eq!(load(&p).unwrap(), State::default());
    }
}
