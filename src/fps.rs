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
pub enum Step { Going(Phase), Done(Record), /** The game was left or closed too early. */ Broken }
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
        match stats(&ms) { Some(stats) => Step::Done(Record { at: crate::tweaks::state::now(), exe: g.exe, kind: self.kind, stats, seconds: ms.iter().sum::<f32>() / 1000.0 }), None => Step::Broken }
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

#[cfg(test)]
mod tests {
    use super::*;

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
        match m.step(g(true), t + Duration::from_secs(71)) { Step::Done(r) => assert!((r.stats.avg - 100.0).abs() < 0.5 && (r.seconds - 60.0).abs() < 0.2), _ => panic!() }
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
