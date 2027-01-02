//! What loads the computer when nobody is looking. Hidden cryptocurrency miners go quiet as soon as Task Manager opens
//! or the user comes back, so NEXUS looks for exactly that:
//!
//! * the test: load before Task Manager opens, while it is open and after it is closed
//! * the watch (off until the user turns it on): programs that load the computer while nobody uses it, and programs
//!   that go quiet on sight of Task Manager and come back after it is closed
//!
//! NEXUS is no antivirus. It measures and shows, never stops or deletes a program and never calls one a virus. All of
//! it stays on this computer.
mod meter;
mod program;
pub use meter::Meter;
pub use program::{name_of, Odd, Program, Who};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{atomic::{AtomicBool, Ordering}, mpsc::{channel, Receiver}, Arc, Mutex, MutexGuard},
    time::Duration,
};

/// What people open to see the load. Only this one: a program with a list of such tools looks to an antivirus like
/// one that hides from them.
pub const TASK_MANAGER: &str = "Taskmgr.exe";

/// Percent of the whole processor and of the busiest part of the graphics card.
#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
pub struct Use { pub cpu: f32, pub gpu: f32 }
impl Use {
    pub fn most(&self) -> f32 { self.cpu.max(self.gpu) }
    fn each(&self) -> [f32; 2] { [self.cpu, self.gpu] }
}

/// One measurement. NEXUS itself and Task Manager are left out of it.
#[derive(Clone, Default, Debug)]
pub struct Sample {
    pub total: Use,
    /// By the program's file, several processes of one program together.
    pub by: HashMap<String, Use>,
    /// Load that no program on the list explains: hidden programs, or ones that started and ended in between.
    pub unseen: f32,
    /// Seconds since the keyboard or mouse was last used.
    pub away: u32,
    pub front: Option<String>,
    /// Task Manager is open.
    pub watching: bool,
}

fn middle(mut v: Vec<f32>) -> f32 {
    if v.is_empty() { return 0.0; }
    v.sort_by(f32::total_cmp);
    (v[(v.len() - 1) / 2] + v[v.len() / 2]) / 2.0
}
fn usual<'a>(of: impl Iterator<Item = &'a Use> + Clone) -> Use { Use { cpu: middle(of.clone().map(|u| u.cpu).collect()), gpu: middle(of.map(|u| u.gpu).collect()) } }
fn usual_of(path: &str, s: &[Sample]) -> Use { const NONE: Use = Use { cpu: 0.0, gpu: 0.0 }; usual(s.iter().map(|s| s.by.get(path).unwrap_or(&NONE))) }

// ───────────────────────────── the test ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    /// The load fell when Task Manager opened and came back after it was closed.
    Hides,
    /// It fell and stayed low: something may simply have ended.
    Gone,
    /// Something loads the computer and doesn't hide it.
    Busy,
    /// There was nothing to check.
    Quiet,
}
/// Before Task Manager, with it, after it.
pub type Three = [Use; 3];
#[derive(Clone, Debug)]
pub struct Outcome { pub verdict: Verdict, pub total: Three, pub programs: Vec<(Program, Three)> }

/// Fell to less than half and by at least `by`; and then, whether at least half of the loss came back.
fn fell(a: f32, b: f32, by: f32) -> bool { a - b >= by && b <= a * 0.5 }
fn back(a: f32, b: f32, c: f32) -> bool { c - b >= (a - b) * 0.5 }
fn hides(t: &Three, by: f32) -> bool { (0..2).any(|n| { let [a, b, c] = t.map(|u| u.each()[n]); fell(a, b, by) && back(a, b, c) }) }

fn judge(before: &[Sample], with: &[Sample], after: &[Sample]) -> (Verdict, Three, Vec<(String, Three)>) {
    let parts = [before, with, after];
    let total = parts.map(|p| usual(p.iter().map(|s| &s.total)));
    let mut names: Vec<&String> = before.iter().chain(after).flat_map(|s| s.by.keys()).collect();
    names.sort();
    names.dedup();
    let mut all: Vec<(String, Three)> = names.into_iter().map(|n| (n.clone(), parts.map(|p| usual_of(n, p)))).collect();
    all.sort_by(|a, b| b.1[0].most().total_cmp(&a.1[0].most()));
    let hiding: Vec<_> = all.iter().filter(|(_, t)| hides(t, 4.0)).cloned().collect();
    if hides(&total, 8.0) || hiding.iter().any(|(_, t)| hides(t, 8.0)) { return (Verdict::Hides, total, hiding); }
    all.retain(|(_, t)| t[0].most() >= 3.0);
    all.truncate(5);
    let verdict = if (0..2).any(|n| fell(total[0].each()[n], total[1].each()[n], 8.0)) { Verdict::Gone } else if total[0].most() >= 12.0 { Verdict::Busy } else { Verdict::Quiet };
    (verdict, total, all)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step { /** Task Manager is open already. */ CloseFirst, Before, Open, With, Close, After }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failed { NotOpened, ClosedTooSoon, NotClosed, NoData }

/// What the running test shows.
#[derive(Clone)]
pub struct Live { pub step: Step, /** Of the current step, 0..1. */ pub part: f32, pub now: Use, pub end: Option<Result<Outcome, Failed>> }
pub struct Test { live: Arc<Mutex<Live>>, stop: Arc<AtomicBool> }

const PACE: Duration = Duration::from_secs(2);
const BEFORE: usize = 30;
const WITH: usize = 15;
const AFTER: usize = 30;
/// Time to open or to close Task Manager, in samples.
const PATIENCE: usize = 90;

impl Test {
    /// Opens Task Manager in the middle; closing it is up to the user, because it runs with more rights than NEXUS.
    pub fn start(ctx: eframe::egui::Context) -> Test {
        let live = Arc::new(Mutex::new(Live { step: Step::Before, part: 0.0, now: Use::default(), end: None }));
        let stop = Arc::new(AtomicBool::new(false));
        let (l, s) = (live.clone(), stop.clone());
        std::thread::spawn(move || {
            let end = run(|| !s.load(Ordering::Relaxed), open_task_manager, &mut Meter::new(), |step, part, now| {
                let mut l = lock(&l);
                (l.step, l.part, l.now) = (step, part, now);
                drop(l);
                ctx.request_repaint();
            });
            if let Some(end) = end { lock(&l).end = Some(end); ctx.request_repaint(); }
        });
        Test { live, stop }
    }
    pub fn live(&self) -> Live { lock(&self.live).clone() }
}
impl Drop for Test { fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); } }

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

/// `None`: the user gave up.
fn run(go: impl Fn() -> bool, open: impl FnOnce(), meter: &mut Meter, show: impl Fn(Step, f32, Use)) -> Option<Result<Outcome, Failed>> {
    let mut read = |step: Step, n: usize, of: usize| -> Option<Option<Sample>> {
        std::thread::sleep(PACE);
        if !go() { return None; }
        let s = meter.read();
        show(step, (n + 1) as f32 / of as f32, s.as_ref().map_or_else(Use::default, |s| s.total));
        Some(s)
    };
    // waits until Task Manager is open, or until it is closed
    let wait = |read: &mut dyn FnMut(Step, usize, usize) -> Option<Option<Sample>>, step: Step, open: bool| -> Option<bool> {
        for n in 0..PATIENCE { if read(step, n, PATIENCE)?.is_some_and(|s| s.watching == open) { return Some(true); } }
        Some(false)
    };
    if !wait(&mut read, Step::CloseFirst, false)? { return Some(Err(Failed::NotClosed)); }
    let mut before = vec![];
    for n in 0..BEFORE { before.extend(read(Step::Before, n, BEFORE)?.filter(|s| !s.watching)); }
    if before.len() < BEFORE / 2 { return Some(Err(Failed::NoData)); }
    open();
    if !wait(&mut read, Step::Open, true)? { return Some(Err(Failed::NotOpened)); }
    // what was measured while it was opening says nothing yet
    read(Step::With, 0, WITH)?;
    let mut with = vec![];
    for n in 0..WITH {
        let Some(s) = read(Step::With, n, WITH)? else { continue };
        if !s.watching { break; }
        with.push(s);
    }
    if with.len() < 5 { return Some(Err(Failed::ClosedTooSoon)); }
    if !wait(&mut read, Step::Close, false)? { return Some(Err(Failed::NotClosed)); }
    let mut after = vec![];
    for n in 0..AFTER { after.extend(read(Step::After, n, AFTER)?.filter(|s| !s.watching)); }
    // a hidden program may wait a little before it starts again
    let last = after.split_off(after.len().saturating_sub(AFTER / 3));
    if last.len() < 5 { return Some(Err(Failed::NoData)); }
    let (verdict, total, programs) = judge(&before, &with, &last);
    Some(Ok(Outcome { verdict, total, programs: programs.into_iter().take(5).map(|(p, t)| (Program::look(&p), t)).collect() }))
}

fn open_task_manager() {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (verb, file) = (wide("open"), wide(&crate::tweaks::system::system32("Taskmgr.exe").to_string_lossy()));
    // SAFETY: NUL-terminated strings that outlive the call. Whether it opened shows in the list of processes.
    unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL); }
}

// ───────────────────────────── the watch ─────────────────────────────

/// Seconds without the keyboard and mouse after which the computer counts as left alone.
const ALONE: u32 = 180;
const PERIOD: Duration = Duration::from_secs(5);
const MINUTE: usize = 12;
/// How long a program that went quiet may take to come back after Task Manager is closed.
const COMES_BACK: usize = 10 * MINUTE;
/// The load that no program explains is kept under this name.
pub const UNSEEN: &str = "?";

#[derive(Clone, PartialEq, Debug)]
enum Found {
    /// A minute without the user, with the programs that loaded the computer in it.
    Alone(Vec<(String, Use)>),
    /// Went quiet on sight of Task Manager and came back later, with its load before that.
    Hid(String, Use),
    /// Went quiet when the user came back.
    Calmed(String),
}

struct Suspect { path: String, was: Use, closed: usize, high: u8 }
/// Turns measurements into findings. Knows nothing of files, threads and clocks.
#[derive(Default)]
struct Sensor {
    recent: VecDeque<Sample>,
    minute: Vec<Sample>,
    /// Loads of the last minute alone, to compare with after the user comes back.
    alone: Vec<(String, Use)>,
    returned: Vec<Sample>,
    /// Programs busy before Task Manager opened, and what was measured while it was open.
    busy: Vec<(String, Use)>,
    open: Vec<Sample>,
    suspects: Vec<Suspect>,
}

fn averages(s: &[Sample]) -> Vec<(String, Use)> {
    let mut sum: HashMap<&str, Use> = HashMap::new();
    for x in s {
        for (p, u) in &x.by { let e = sum.entry(p).or_default(); e.cpu += u.cpu; e.gpu += u.gpu; }
        sum.entry(UNSEEN).or_default().cpu += x.unseen;
    }
    let n = s.len().max(1) as f32;
    sum.into_iter().map(|(p, u)| (p.to_string(), Use { cpu: u.cpu / n, gpu: u.gpu / n })).collect()
}
/// Programs that loaded the computer. What is in front is the user's own doing: a film, a game played with a gamepad, a
/// browser that gets quieter when it gives up its place. Only the desktop is no such program.
fn heavy(s: &[Sample]) -> Vec<(String, Use)> {
    let front = |p: &str| s.iter().any(|s| s.front.as_deref() == Some(p)) && !name_of(p).eq_ignore_ascii_case("explorer.exe");
    let mut v: Vec<_> = averages(s).into_iter().filter(|(p, u)| (u.cpu >= 8.0 || u.gpu >= 10.0) && !front(p)).collect();
    v.sort_by(|a, b| b.1.most().total_cmp(&a.1.most()));
    v
}
fn quiet_now(was: &Use, path: &str, now: &[(String, Use)]) -> bool {
    let now = now.iter().find(|(p, _)| p == path).map_or_else(Use::default, |(_, u)| *u);
    if was.cpu >= 8.0 { now.cpu <= was.cpu * 0.3 } else { now.gpu <= was.gpu * 0.3 }
}

impl Sensor {
    fn step(&mut self, s: Sample) -> Vec<Found> {
        let mut found = vec![];
        // Task Manager
        if s.watching {
            if self.recent.back().is_some_and(|b| !b.watching) {
                let before: Vec<Sample> = self.recent.iter().rev().take(4).cloned().collect();
                self.busy = heavy(&before).into_iter().filter(|(p, _)| p != UNSEEN).collect();
                self.open.clear();
            } else if self.open.len() < MINUTE { self.open.push(s.clone()); }
        } else if !self.busy.is_empty() {
            let now = averages(&self.open);
            for (path, was) in std::mem::take(&mut self.busy) {
                if !self.open.is_empty() && quiet_now(&was, &path, &now) && !self.suspects.iter().any(|x| x.path == path) { self.suspects.push(Suspect { path, was, closed: 0, high: 0 }); }
            }
        } else {
            self.suspects.retain_mut(|x| {
                x.closed += 1;
                let now = s.by.get(&x.path).copied().unwrap_or_default();
                let high = if x.was.cpu >= 8.0 { now.cpu >= x.was.cpu * 0.5 } else { now.gpu >= x.was.gpu * 0.5 };
                x.high = if high { x.high + 1 } else { 0 };
                if x.high == 3 { found.push(Found::Hid(x.path.clone(), x.was)); }
                x.high < 3 && x.closed < COMES_BACK
            });
        }
        // nobody at the computer
        if s.away >= ALONE && !s.watching {
            self.returned.clear();
            self.minute.push(s.clone());
            if self.minute.len() == MINUTE {
                self.alone = heavy(&self.minute);
                self.minute.clear();
                found.push(Found::Alone(self.alone.clone()));
            }
        } else {
            self.minute.clear();
            if !self.alone.is_empty() {
                // the first measurement still holds a part of the time alone
                self.returned.push(s.clone());
                if self.returned.len() == 5 {
                    let now = averages(&self.returned[1..]);
                    found.extend(std::mem::take(&mut self.alone).into_iter().filter(|(p, was)| p != UNSEEN && quiet_now(was, p, &now)).map(|(p, _)| Found::Calmed(p)));
                    self.returned.clear();
                }
            }
        }
        self.recent.push_back(s);
        if self.recent.len() > 4 { self.recent.pop_front(); }
        found
    }
}

/// How much attention a program from the watch deserves.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Rating { Known, Unknown, Check }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Seen {
    pub program: Program,
    /// Minutes of loading the computer while nobody used it, and the average load in them. Without such minutes it is
    /// the load before the program went quiet.
    pub minutes: u32,
    pub load: Use,
    #[serde(default)]
    pub hid: u32,
    #[serde(default)]
    pub calmed: u32,
    pub last: String,
    /// The user was told about it.
    #[serde(default)]
    pub told: bool,
}
impl Seen {
    pub fn rating(&self) -> Rating {
        let odd = self.program.odd();
        // the usual work of Windows may end at such a moment by chance
        if self.hid > u32::from(self.program.job().is_some()) || odd == Some(Odd::Name) || odd.is_some() && self.minutes >= 10 { return Rating::Check; }
        match self.program.who { Who::Windows | Who::Signed(_) if self.program.path != UNSEEN => Rating::Known, _ => Rating::Unknown }
    }
}

const PROGRAMS: usize = 50;
/// What the watch has seen, kept in `load.json`.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
pub struct Log {
    /// Minutes watched while nobody used the computer.
    pub minutes: u32,
    #[serde(default)]
    pub programs: Vec<Seen>,
}
impl Log {
    fn entry(&mut self, path: &str, now: &str) -> &mut Seen {
        let at = self.programs.iter().position(|s| s.program.path.eq_ignore_ascii_case(path)).unwrap_or_else(|| {
            if self.programs.len() >= PROGRAMS { if let Some(n) = (0..self.programs.len()).min_by_key(|n| { let s = &self.programs[*n]; (s.rating(), s.minutes) }) { self.programs.remove(n); } }
            self.programs.push(Seen { program: Program::look(path), minutes: 0, load: Use::default(), hid: 0, calmed: 0, last: String::new(), told: false });
            self.programs.len() - 1
        });
        let s = &mut self.programs[at];
        s.last = now.into();
        s
    }
    fn add(&mut self, f: Found, now: &str) {
        match f {
            Found::Alone(list) => {
                self.minutes += 1;
                for (path, u) in list {
                    let s = self.entry(&path, now);
                    let n = s.minutes as f32;
                    s.load = Use { cpu: (s.load.cpu * n + u.cpu) / (n + 1.0), gpu: (s.load.gpu * n + u.gpu) / (n + 1.0) };
                    s.minutes += 1;
                }
            }
            Found::Hid(path, was) => {
                let s = self.entry(&path, now);
                s.hid += 1;
                if s.minutes == 0 { s.load = was; }
            }
            Found::Calmed(path) => self.entry(&path, now).calmed += 1,
        }
    }
    /// The most suspicious first.
    pub fn sorted(&self) -> Vec<Seen> { let mut v = self.programs.clone(); v.sort_by_key(|s| std::cmp::Reverse((s.rating(), s.hid, s.minutes))); v }
}

fn file() -> PathBuf { crate::install::app_data_dir().join("load.json") }
pub fn load() -> Log { std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
fn save(log: &Log) -> std::io::Result<()> {
    let p = file();
    if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
    std::fs::write(p, serde_json::to_string_pretty(log)?)
}

/// The watch itself: a thread that measures every few seconds for as long as this exists.
pub struct Watch { stop: Arc<AtomicBool>, log: Arc<Mutex<Log>>, news: Receiver<Seen> }
impl Watch {
    pub fn start() -> Watch {
        let (stop, log) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(load())));
        let (tx, news) = channel();
        let (s, l) = (stop.clone(), log.clone());
        std::thread::spawn(move || {
            let (mut meter, mut sensor) = (Meter::new(), Sensor::default());
            loop {
                for _ in 0..10 { std::thread::sleep(PERIOD / 10); if s.load(Ordering::Relaxed) { return; } }
                let Some(sample) = meter.read() else { continue };
                let found = sensor.step(sample);
                if found.is_empty() { continue; }
                let now = crate::tweaks::state::now();
                // the signatures of new programs are read on a copy, so the window never waits for them
                let mut log = lock(&l).clone();
                for f in found { log.add(f, &now); }
                if s.load(Ordering::Relaxed) { return; }
                for p in log.programs.iter_mut().filter(|p| !p.told && p.rating() == Rating::Check) { p.told = true; let _ = tx.send(p.clone()); }
                let _ = save(&log);
                *lock(&l) = log;
            }
        });
        Watch { stop, log, news }
    }
    pub fn log(&self) -> Log { lock(&self.log).clone() }
    pub fn news(&self) -> Option<Seen> { self.news.try_recv().ok() }
}
impl Drop for Watch { fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); } }

/// Deletes everything the watch has written down.
pub fn forget() -> std::io::Result<()> { match std::fs::remove_file(file()) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e), _ => Ok(()) } }

#[cfg(test)]
mod tests {
    use super::*;

    const MINER: &str = "C:\\Users\\a\\AppData\\Roaming\\helper\\helper.exe";
    const GAME: &str = "D:\\Games\\game.exe";
    fn u(cpu: f32, gpu: f32) -> Use { Use { cpu, gpu } }
    fn sample(by: &[(&str, Use)]) -> Sample {
        let by: HashMap<String, Use> = by.iter().map(|(p, u)| (p.to_string(), *u)).collect();
        Sample { total: u(by.values().map(|u| u.cpu).sum::<f32>() + 2.0, by.values().map(|u| u.gpu).fold(0.0, f32::max)), by, ..Default::default() }
    }
    fn watched(mut s: Sample) -> Sample { s.watching = true; s }
    fn away(mut s: Sample, secs: u32) -> Sample { s.away = secs; s }

    #[test]
    fn a_program_that_hides_is_found() {
        let (busy, calm) = (vec![sample(&[(MINER, u(60.0, 0.0))]); 10], vec![sample(&[]); 10]);
        let (v, total, p) = judge(&busy, &calm, &busy);
        assert_eq!((v, total[0].cpu, total[1].cpu, p.len(), p[0].0.as_str()), (Verdict::Hides, 62.0, 2.0, 1, MINER));
        // the same on the graphics card only
        let gpu = vec![sample(&[(MINER, u(1.0, 95.0))]); 10];
        assert_eq!(judge(&gpu, &calm, &gpu).0, Verdict::Hides);
        // and when only the sum shows it, because the program isn't on the list at all
        let mut hidden = vec![sample(&[]); 10];
        for s in &mut hidden { s.total.cpu = 50.0; s.unseen = 48.0; }
        let (v, _, p) = judge(&hidden, &calm, &hidden);
        assert_eq!((v, p.len()), (Verdict::Hides, 0));
    }
    #[test]
    fn other_loads_are_not_called_hiding() {
        let (busy, calm) = (vec![sample(&[(GAME, u(40.0, 90.0))]); 10], vec![sample(&[]); 10]);
        assert_eq!(judge(&busy, &busy, &busy).0, Verdict::Busy);
        assert_eq!(judge(&busy, &calm, &calm).0, Verdict::Gone);
        assert_eq!(judge(&calm, &calm, &calm).0, Verdict::Quiet);
        assert_eq!(judge(&calm, &busy, &calm).0, Verdict::Quiet);
        // a short burst changes nothing
        let mut bursts = calm.clone();
        bursts[3] = busy[0].clone();
        bursts[7] = busy[0].clone();
        assert_eq!(judge(&bursts, &calm, &bursts).0, Verdict::Quiet);
    }

    fn feed(s: &mut Sensor, n: usize, x: Sample) -> Vec<Found> { (0..n).flat_map(|_| s.step(x.clone())).collect() }
    #[test]
    fn the_watch_sees_who_goes_quiet_on_sight_of_task_manager() {
        let (busy, calm) = (sample(&[(MINER, u(50.0, 0.0))]), sample(&[]));
        let mut s = Sensor::default();
        feed(&mut s, 6, busy.clone());
        assert!(feed(&mut s, 4, watched(calm.clone())).is_empty());
        assert!(feed(&mut s, 20, calm.clone()).is_empty());
        assert_eq!(feed(&mut s, 6, busy.clone()), [Found::Hid(MINER.into(), u(50.0, 0.0))]);
        // a program that only ended isn't one of them
        feed(&mut s, 4, watched(calm.clone()));
        assert!(feed(&mut s, 2 * COMES_BACK, calm.clone()).is_empty());
        // neither is one that goes on working
        feed(&mut s, 6, busy.clone());
        feed(&mut s, 4, watched(busy.clone()));
        assert!(feed(&mut s, 20, busy.clone()).is_empty());
        // nor the game that was in front
        let mut game = sample(&[(GAME, u(40.0, 95.0))]);
        game.front = Some(GAME.into());
        let mut s = Sensor::default();
        feed(&mut s, 6, game.clone());
        feed(&mut s, 4, watched(calm));
        assert!(feed(&mut s, 20, game).is_empty());
    }
    #[test]
    fn the_watch_counts_minutes_alone_and_the_return() {
        let (busy, calm) = (sample(&[(MINER, u(50.0, 20.0)), (GAME, u(3.0, 1.0))]), sample(&[]));
        let mut s = Sensor::default();
        assert!(feed(&mut s, 50, away(busy.clone(), 60)).is_empty());
        assert_eq!(feed(&mut s, 2 * MINUTE, away(busy.clone(), 200)), vec![Found::Alone(vec![(MINER.into(), u(50.0, 20.0))]); 2]);
        assert_eq!(feed(&mut s, 10, away(calm.clone(), 0)), [Found::Calmed(MINER.into())]);
        // it goes on after the return
        feed(&mut s, MINUTE, away(busy.clone(), 200));
        assert!(feed(&mut s, 10, busy).is_empty());
        // a film or a game with a gamepad in front isn't a finding; something hidden in the desktop's own program is
        let desktop = "C:\\Windows\\explorer.exe";
        for (path, seen) in [(GAME, 0), (desktop, 1)] {
            let mut x = away(sample(&[(path, u(40.0, 90.0))]), 400);
            x.front = Some(path.into());
            assert!(matches!(&feed(&mut Sensor::default(), MINUTE, x)[..], [Found::Alone(l)] if l.len() == seen));
        }
        // quiet minutes count too, so the user knows that something was checked
        assert_eq!(feed(&mut s, MINUTE, away(calm, 900)), [Found::Alone(vec![])]);
    }
    #[test]
    fn the_log_adds_up_and_stays_small() {
        let mut l = Log::default();
        l.add(Found::Alone(vec![(MINER.into(), u(40.0, 0.0))]), "a");
        l.add(Found::Alone(vec![(MINER.to_uppercase(), u(60.0, 10.0))]), "b");
        l.add(Found::Alone(vec![]), "c");
        assert_eq!((l.minutes, l.programs.len(), l.programs[0].minutes, l.programs[0].load, l.programs[0].last.as_str()), (3, 1, 2, u(50.0, 5.0), "b"));
        assert_eq!(l.programs[0].rating(), Rating::Unknown);
        l.add(Found::Hid(MINER.into(), u(90.0, 0.0)), "d");
        assert_eq!(l.programs[0].load, u(50.0, 5.0));
        l.add(Found::Hid(GAME.into(), u(90.0, 0.0)), "d");
        assert_eq!(l.programs.pop().unwrap().load, u(90.0, 0.0));
        assert_eq!(l.programs[0].rating(), Rating::Check);
        for n in 0..2 * PROGRAMS { l.add(Found::Alone(vec![(format!("C:\\x\\{n}.exe"), u(20.0, 0.0))]), "e"); }
        assert_eq!((l.programs.len(), l.sorted()[0].program.path.as_str()), (PROGRAMS, MINER));
        let again: Log = serde_json::from_str(&serde_json::to_string(&l).unwrap()).unwrap();
        assert_eq!(again, l);
    }
    /// Programs that load the processor until something called Taskmgr.exe runs, and a harmless program with that name.
    struct Pretend { children: std::cell::RefCell<Vec<std::process::Child>>, dir: PathBuf }
    impl Pretend {
        fn start() -> Pretend {
            let dir = std::env::temp_dir().join(format!("nexus-load-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::copy(crate::tweaks::system::system32("ping.exe"), dir.join("Taskmgr.exe")).unwrap();
            let script = "while($true){ if(Get-Process Taskmgr -ErrorAction SilentlyContinue){ Start-Sleep -Milliseconds 300 } else { $t=[DateTime]::Now.AddMilliseconds(700); while([DateTime]::Now -lt $t){} } }";
            let n = std::thread::available_parallelism().unwrap().get() / 5;
            let miners = (0..n.max(1)).map(|_| std::process::Command::new(crate::tweaks::system::system32("WindowsPowerShell\\v1.0\\powershell.exe")).args(["-NoProfile", "-Command", script]).spawn().unwrap()).collect();
            std::thread::sleep(Duration::from_secs(4));
            Pretend { children: std::cell::RefCell::new(miners), dir }
        }
        /// Runs for that many seconds and ends by itself, as if the user closed it.
        fn task_manager(&self, secs: u32) { self.children.borrow_mut().push(std::process::Command::new(self.dir.join("Taskmgr.exe")).args(["-n", &(secs + 1).to_string(), "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap()); }
    }
    impl Drop for Pretend { fn drop(&mut self) { for m in self.children.get_mut() { let _ = m.kill(); let _ = m.wait(); } std::thread::sleep(Duration::from_millis(500)); let _ = std::fs::remove_dir_all(&self.dir); } }

    /// The whole test with a pretended miner, about three minutes: `cargo test a_pretended_miner -- --ignored --nocapture --test-threads=1`
    #[test]
    #[ignore]
    fn a_pretended_miner_is_found_by_the_test() {
        let p = Pretend::start();
        let last = std::cell::Cell::new(None);
        let o = run(|| true, || p.task_manager(45), &mut Meter::new(), |s, _, u| if last.replace(Some(s)) != Some(s) { println!("{s:?} {u:?}"); }).unwrap().unwrap();
        println!("{o:#?}");
        assert_eq!(o.verdict, Verdict::Hides);
        assert!(o.programs.iter().any(|(p, _)| p.name().eq_ignore_ascii_case("powershell.exe") && p.who == Who::Windows));
    }
    /// The same with the real Task Manager. It runs as administrator, so a person has to close it when the test says so.
    #[test]
    #[ignore]
    fn the_real_task_manager_is_opened_and_noticed() {
        let _p = Pretend::start();
        let last = std::cell::Cell::new(None);
        let o = run(|| true, open_task_manager, &mut Meter::new(), |s, _, u| if last.replace(Some(s)) != Some(s) {
            println!("{s:?} {u:?}");
        }).unwrap().unwrap();
        println!("{o:#?}");
        assert_eq!(o.verdict, Verdict::Hides);
    }
    /// The same for the watch, about a minute and a half.
    #[test]
    #[ignore]
    fn a_pretended_miner_is_found_by_the_watch() {
        let p = Pretend::start();
        let (mut m, mut s, mut found) = (Meter::new(), Sensor::default(), vec![]);
        for n in 0..18 {
            if n == 6 { p.task_manager(22); }
            std::thread::sleep(PERIOD);
            let x = m.read().unwrap();
            println!("{n}: {:?} {:?} away {}", x.total, x.watching, x.away);
            found.extend(s.step(x));
        }
        println!("{found:?}");
        assert!(found.iter().any(|f| matches!(f, Found::Hid(p, _) if p.to_lowercase().ends_with("powershell.exe"))));
    }
    #[test]
    fn known_programs_stay_known() {
        let seen = |path: &str, who: Who, minutes, hid| Seen { program: Program { path: path.into(), who }, minutes, load: u(30.0, 0.0), hid, calmed: 5, last: String::new(), told: false }.rating();
        assert_eq!(seen("C:\\Program Files\\Steam\\steam.exe", Who::Signed("Valve Corp.".into()), 500, 0), Rating::Known);
        assert_eq!(seen("C:\\Windows\\System32\\svchost.exe", Who::Windows, 500, 1), Rating::Known);
        assert_eq!(seen("C:\\Windows\\System32\\svchost.exe", Who::Windows, 500, 2), Rating::Check);
        assert_eq!(seen("C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe", Who::Windows, 0, 1), Rating::Check);
        assert_eq!(seen("C:\\Windows\\explorer.exe", Who::Windows, 20, 0), Rating::Check);
        assert_eq!(seen("C:\\Windows\\explorer.exe", Who::Windows, 2, 0), Rating::Known);
        assert_eq!(seen("D:\\Games\\game.exe", Who::Unsigned, 500, 0), Rating::Unknown);
        assert_eq!(seen("D:\\x\\svchost.exe", Who::Unsigned, 1, 0), Rating::Check);
        assert_eq!(seen(UNSEEN, Who::Windows, 500, 0), Rating::Unknown);
    }
}
