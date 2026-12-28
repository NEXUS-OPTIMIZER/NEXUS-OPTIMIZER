//! Frames per second of the running game, and measurements before and after a change.
use crate::agent;
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::{Duration, Instant}};

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    /// Average frames per second.
    pub avg: f32,
    /// Frames per second during the slowest 1 % of frames.
    pub low: f32,
    /// Longest frame in milliseconds.
    pub worst: f32,
    /// Frames that took over 2.5 times longer than the typical one.
    pub stutters: u32,
    pub frames: u32,
}

/// Frame lengths in milliseconds from presentation times in units of 100 ns.
pub fn lengths(times: impl IntoIterator<Item = i64>) -> Vec<f32> {
    let t: Vec<i64> = times.into_iter().collect();
    // a pause of over a second is a loading screen or a switched window, not a frame
    t.windows(2).map(|w| (w[1] - w[0]) as f32 / 10_000.0).filter(|v| *v > 0.0 && *v < 1000.0).collect()
}
pub fn stats(ms: &[f32]) -> Option<Stats> {
    if ms.len() < 30 { return None; }
    let mut s = ms.to_vec();
    s.sort_by(f32::total_cmp);
    let (n, sum) = (s.len(), s.iter().sum::<f32>());
    let slow = &s[n - (n / 100).max(1)..];
    let typical = s[n / 2];
    Some(Stats { avg: 1000.0 * n as f32 / sum, low: 1000.0 * slow.len() as f32 / slow.iter().sum::<f32>(), worst: s[n - 1], stutters: s.iter().filter(|v| **v > typical * 2.5).count() as u32, frames: n as u32 })
}

/// The program in front, unless it is NEXUS.
fn in_front() -> Option<u32> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0;
    // SAFETY: the window may be null, which gives pid 0.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid); }
    (pid != 0 && pid != std::process::id()).then_some(pid)
}
const NOT_GAMES: [&str; 13] = ["dwm.exe", "explorer.exe", "chrome.exe", "msedge.exe", "opera.exe", "firefox.exe", "discord.exe", "steamwebhelper.exe", "searchhost.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe", "textinputhost.exe", "claude.exe"];

#[derive(Clone, Debug, PartialEq)]
pub struct Game { pub pid: u32, pub exe: String, pub front: bool }
/// The game being played: the window in front if it draws pictures, otherwise the program that draws the most.
pub fn game() -> Option<Game> {
    let front = in_front();
    let mut all: Vec<(u32, usize)> = agent::frames().iter().filter(|(_, s)| s.seen.elapsed() < Duration::from_secs(3) && s.times.len() > 60).map(|(p, s)| (*p, s.times.len())).collect();
    all.sort_by_key(|(p, n)| (Some(*p) != front, std::cmp::Reverse(*n)));
    all.into_iter().find_map(|(pid, _)| {
        let exe = crate::games::exe_name(&agent::exe_of(pid)?);
        (!NOT_GAMES.contains(&exe.as_str()) && !exe.starts_with("nexus-optimizer")).then(|| Game { pid, front: Some(pid) == front, exe })
    })
}
/// Frames of the last `seconds`, in milliseconds, with the time before now in seconds.
pub fn recent(pid: u32, seconds: f32) -> Vec<f32> {
    let all = agent::frames();
    let Some(s) = all.get(&pid) else { return vec![] };
    let Some(last) = s.times.back() else { return vec![] };
    let from = last - (seconds * 1e7) as i64;
    lengths(s.times.iter().copied().skip_while(|t| *t < from))
}

// ───────────────────────────── before and after ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Kind { Before, After }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record { pub at: String, pub exe: String, pub kind: Kind, pub stats: Stats, pub seconds: f32 }

pub const WARM_UP: Duration = Duration::from_secs(10);
pub const LENGTH: Duration = Duration::from_secs(60);
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Phase { #[default] /** The game isn't in front yet. */ Waiting, WarmUp(f32), Running(f32) }
pub struct Measure { pub kind: Kind, game: Option<(Game, Instant)>, from: Option<i64> }
pub enum Step { Going(Phase), /** The result and the length of every frame in milliseconds. */ Done(Record, Vec<f32>), /** The game was left or closed too early. */ Broken }
impl Measure {
    pub fn new(kind: Kind) -> Measure { Measure { kind, game: None, from: None } }
    pub fn poll(&mut self) -> Step { let g = game(); self.step(g, Instant::now()) }
    fn step(&mut self, now_playing: Option<Game>, now: Instant) -> Step {
        let Some((g, since)) = self.game.clone() else {
            if let Some(g) = now_playing.filter(|g| g.front) { self.game = Some((g, now)); }
            return Step::Going(Phase::Waiting);
        };
        if !now_playing.is_some_and(|n| n.pid == g.pid && n.front) {
            // leaving during the warm-up just starts it again
            if self.from.is_none() { self.game = None; return Step::Going(Phase::Waiting); }
            return Step::Broken;
        }
        let t = now.saturating_duration_since(since);
        if t < WARM_UP { return Step::Going(Phase::WarmUp((WARM_UP - t).as_secs_f32())); }
        let last = || agent::frames().get(&g.pid).and_then(|s| s.times.back().copied());
        if self.from.is_none() { self.from = last(); }
        let t = t - WARM_UP;
        if t < LENGTH { return Step::Going(Phase::Running(t.as_secs_f32() / LENGTH.as_secs_f32())); }
        let from = self.from.unwrap_or(i64::MAX);
        let ms = agent::frames().get(&g.pid).map(|s| lengths(s.times.iter().copied().filter(|t| *t >= from))).unwrap_or_default();
        match stats(&ms) { Some(stats) => Step::Done(Record { at: crate::tweaks::state::now(), exe: g.exe, kind: self.kind, stats, seconds: ms.iter().sum::<f32>() / 1000.0 }, ms), None => Step::Broken }
    }
}

fn path() -> PathBuf { crate::install::app_data_dir().join("fps-tests.json") }
pub fn load() -> Vec<Record> { std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
pub fn save(list: &mut Vec<Record>) -> Result<(), String> {
    list.truncate(100);
    std::fs::create_dir_all(crate::install::app_data_dir()).map_err(|e| e.to_string())?;
    std::fs::write(path(), serde_json::to_string(list).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}
/// The newest measurement before a change and the newest one made after it, for the newest measured game.
pub fn pair(list: &[Record]) -> Option<(&Record, Option<&Record>)> {
    let exe = &list.first()?.exe;
    let mine = || list.iter().enumerate().filter(|(_, r)| r.exe == *exe);
    let (b, before) = mine().find(|(_, r)| r.kind == Kind::Before)?;
    Some((before, mine().find(|(i, r)| r.kind == Kind::After && *i < b).map(|(_, r)| r)))
}
/// Differences up to this many percent are usual between two runs of the same game.
pub const NOISE: f32 = 4.0;
pub fn percent(before: f32, after: f32) -> f32 { if before > 0.0 { (after / before - 1.0) * 100.0 } else { 0.0 } }

// ───────────────────────────── every frame, for other programs ─────────────────────────────

/// Measurements whose frames are kept. A minute at 200 FPS takes 48 KB.
const KEPT: usize = 20;
fn frames_dir() -> PathBuf { crate::install::app_data_dir().join("fps-frames") }
fn frames_file(at: &str) -> String { at.chars().filter(char::is_ascii_digit).collect::<String>() + ".f32" }
/// Saves the frames of the newest measurement and deletes those that are no longer on the list.
pub fn keep_frames(list: &[Record], ms: &[f32]) -> Result<(), String> { keep_in(&frames_dir(), list, ms) }
fn keep_in(dir: &std::path::Path, list: &[Record], ms: &[f32]) -> Result<(), String> {
    if let Some(r) = list.first().filter(|_| !ms.is_empty()) {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(frames_file(&r.at)), ms.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).map_err(|e| e.to_string())?;
    }
    let keep: Vec<String> = list.iter().take(KEPT).map(|r| frames_file(&r.at)).collect();
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = f.file_name().to_string_lossy().into_owned();
        if name.ends_with(".f32") && !keep.contains(&name) { let _ = std::fs::remove_file(f.path()); }
    }
    Ok(())
}
fn frames_in(dir: &std::path::Path, r: &Record) -> Option<Vec<f32>> {
    let b = std::fs::read(dir.join(frames_file(&r.at))).ok()?;
    let ms: Vec<f32> = b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    (ms.len() as u32 == r.stats.frames && ms.iter().all(|v| v.is_finite() && *v > 0.0)).then_some(ms)
}
/// Which measurements still have their frames.
pub fn framed(list: &[Record]) -> Vec<String> { list.iter().take(KEPT).filter(|r| frames_dir().join(frames_file(&r.at)).is_file()).map(|r| r.at.clone()).collect() }
/// A table with every frame in the layout of PresentMon and OCAT, which CapFrameX reads. NEXUS measures only when
/// the game hands a picture over, so the column about the screen stays empty instead of being guessed.
fn csv(r: &Record, ms: &[f32], computer: &str) -> String {
    let clean = |s: &str| s.chars().filter(|c| !matches!(c, ',' | '"') && !c.is_control()).collect::<String>().trim().to_string();
    let pick = |key: &str| computer.lines().find_map(|l| l.strip_prefix(key)).map(clean).unwrap_or_default();
    let about = [computer.lines().nth(1).map(clean).unwrap_or_default(), pick("CPU: "), pick("GPU: "), format!("NEXUS OPTIMIZER {} {}", crate::VERSION, if r.kind == Kind::Before { "before" } else { "after" })];
    let (exe, mut t) = (clean(&r.exe), 0f64);
    let mut out = String::from("Application,ProcessID,SwapChainAddress,Runtime,Dropped,TimeInSeconds,MsBetweenPresents,MsBetweenDisplayChange,OS,Processor,GPU,Comment\r\n");
    for (i, v) in ms.iter().enumerate() {
        t += *v as f64 / 1000.0;
        // the description belongs only to the first line, like in OCAT
        out += &format!("{exe},0,0x0,Other,0,{t:.6},{v:.4},,{}\r\n", if i == 0 { about.join(",") } else { ",,,".into() });
    }
    out
}
/// Writes the frames of a measurement to a file the user picked.
pub fn export(r: &Record, to: &std::path::Path) -> Result<(), String> {
    let ms = frames_in(&frames_dir(), r).ok_or("Ten pomiar nie ma już zapisanych klatek.")?;
    std::fs::write(to, csv(r, &ms, &crate::feedback::computer())).map_err(|e| e.to_string())
}
/// Suggested name, in the captures of CapFrameX when that program is here: it shows new files by itself.
pub fn export_name(r: &Record) -> String {
    let game: String = r.exe.trim_end_matches(".exe").chars().filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')).collect();
    let at: String = r.at.chars().filter(char::is_ascii_digit).take(12).collect();
    let name = format!("NEXUS {game} {at} {}.csv", if r.kind == Kind::Before { "before" } else { "after" });
    let documents = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Shell Folders").and_then(|k| k.get_value::<String, _>("Personal"));
    let captures = documents.map(|d| PathBuf::from(d).join("CapFrameX").join("Captures")).ok().filter(|d| d.is_dir());
    captures.map_or(name.clone(), |d| d.join(&name).to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same conditions as in CapFrameX (FileRecordInfo.StandardIsValid and RecordManager), so a change here can't
    /// quietly make a file that it skips.
    #[test]
    fn the_table_is_what_capframex_accepts() {
        let ms: Vec<f32> = (0..600).map(|i| if i % 50 == 0 { 20.5 } else { 5.25 }).collect();
        let r = Record { at: "2026-12-28T14:05:09Z".into(), exe: "my, \"game\".exe".into(), kind: Kind::After, stats: stats(&ms).unwrap(), seconds: 3.3 };
        let t = csv(&r, &ms, "NEXUS 1.0\nWindows 11 25H2 (26200)\nCPU: AMD Ryzen 9, 12-Core\nGPU: NVIDIA GeForce (1.2)\nRAM: 32 GB\n");
        let lines: Vec<&str> = t.lines().collect();
        assert!(lines.len() == 601 && lines[0].starts_with("Application") && !lines[0].contains("//"));
        let head: Vec<&str> = lines[0].split(',').collect();
        for c in ["Application", "Dropped", "TimeInSeconds", "MsBetweenPresents", "MsBetweenDisplayChange", "SwapChainAddress"] { assert!(head.contains(&c), "{c}"); }
        let at = |l: &str, c: &str| l.split(',').nth(head.iter().position(|h| *h == c).unwrap()).unwrap().to_string();
        assert!(lines[1..].iter().all(|l| l.split(',').count() == head.len() && at(l, "Dropped") == "0" && at(l, "Application") == "my game.exe"));
        assert_eq!((at(lines[1], "Processor"), at(lines[1], "GPU"), at(lines[1], "OS")), ("AMD Ryzen 9 12-Core".into(), "NVIDIA GeForce (1.2)".into(), "Windows 11 25H2 (26200)".into()));
        // the times add up to the last line, and give the same average as NEXUS shows
        let last: f64 = at(lines[600], "TimeInSeconds").parse().unwrap();
        let sum: f64 = lines[1..].iter().map(|l| at(l, "MsBetweenPresents").parse::<f64>().unwrap()).sum();
        assert!((last * 1000.0 - sum).abs() < 0.1 && (600_000.0 / sum - r.stats.avg as f64).abs() < 0.05);
    }
    #[test]
    fn frames_stay_with_their_measurement() {
        let dir = std::env::temp_dir().join(format!("nexus-frames-{}", std::process::id()));
        let r = |n: usize| Record { at: format!("2026-12-28T14:00:{n:02}Z"), exe: "cs2.exe".into(), kind: Kind::Before, stats: Stats { frames: 40, ..Default::default() }, seconds: 1.0 };
        let mut list = vec![];
        for n in 0..25 { list.insert(0, r(n)); keep_in(&dir, &list, &[n as f32 + 1.0; 40]).unwrap(); }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), KEPT);
        assert_eq!(frames_in(&dir, &r(24)), Some(vec![25.0; 40]));
        assert!(frames_in(&dir, &r(4)).is_none());
        keep_in(&dir, &[], &[]).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn statistics() {
        // 990 frames of 5 ms and 10 of 20 ms
        let ms: Vec<f32> = (0..1000).map(|i| if i % 100 == 7 { 20.0 } else { 5.0 }).collect();
        let s = stats(&ms).unwrap();
        assert!((s.avg - 1000.0 / 5.15).abs() < 0.1 && (s.low - 50.0).abs() < 0.1);
        assert_eq!((s.worst, s.stutters, s.frames), (20.0, 10, 1000));
        assert!(stats(&ms[..10]).is_none());
        // the two-second gap is left out
        assert_eq!(lengths([0, 50_000, 100_000, 20_100_000, 20_150_000]), [5.0, 5.0, 5.0]);
    }

    #[test]
    fn measuring_needs_the_game_in_front() {
        let t = Instant::now();
        let g = |front| Some(Game { pid: 4_000_000, exe: "cs2.exe".into(), front });
        let mut m = Measure::new(Kind::Before);
        assert!(matches!(m.step(g(false), t), Step::Going(Phase::Waiting)));
        m.step(g(true), t);
        assert!(matches!(m.step(g(true), t + Duration::from_secs(3)), Step::Going(Phase::WarmUp(s)) if (s - 7.0).abs() < 0.1));
        assert!(matches!(m.step(g(false), t + Duration::from_secs(4)), Step::Going(Phase::Waiting)));
        m.step(g(true), t);
        agent::frames().insert(4_000_000, agent::Stream { times: (0..8000i64).map(|i| i * 100_000).collect(), seen: Instant::now() });
        assert!(matches!(m.step(g(true), t + Duration::from_secs(11)), Step::Going(Phase::Running(_))));
        agent::frames().get_mut(&4_000_000).unwrap().times.extend((8000..14000i64).map(|i| i * 100_000));
        match m.step(g(true), t + Duration::from_secs(71)) { Step::Done(r, ms) => assert!((r.stats.avg - 100.0).abs() < 0.5 && (r.seconds - 60.0).abs() < 0.2 && ms.len() as u32 == r.stats.frames), _ => panic!() }
        assert!(matches!(m.step(None, t + Duration::from_secs(30)), Step::Broken));
        agent::frames().remove(&4_000_000);
    }

    #[test]
    fn after_is_compared_with_the_newest_before() {
        let r = |exe: &str, kind, avg| Record { at: String::new(), exe: exe.into(), kind, stats: Stats { avg, ..Default::default() }, seconds: 60.0 };
        use Kind::*;
        let l = [r("a", After, 120.0), r("b", Before, 1.0), r("a", Before, 100.0), r("a", After, 50.0), r("a", Before, 40.0)];
        let (b, a) = pair(&l).unwrap();
        assert_eq!((b.stats.avg, a.unwrap().stats.avg), (100.0, 120.0));
        assert!(pair(&l[2..]).unwrap().1.is_none() && pair(&[]).is_none());
        assert!((percent(100.0, 120.0) - 20.0).abs() < 1e-3);
    }
}
