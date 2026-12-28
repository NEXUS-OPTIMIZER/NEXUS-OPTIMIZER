//! Hardware tests: long loads that find errors, and a short benchmark.
//!
//! [`start`] runs one test on its own threads and fills a [`Live`] with a reading every second. A file marks a running
//! test, so a computer that restarts in the middle is reported at the next start (see [`take_crash`]).
pub mod cpu;
pub mod gpu;
mod gpu12;
pub mod ram;
pub mod sensors;

use cpu::{Isa, Mode};
use gpu::Adapter;
use sensors::{Reading, Sensors};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::{atomic::{AtomicBool, AtomicU64, Ordering}, Arc, Mutex, MutexGuard}, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Test { Cpu, Ram, Gpu, Vram, /** Processor and graphics card at once. */ Power, /** The graphics card the way Direct3D 12 games use it. */ Dx12 }
impl Test {
    pub const ALL: [Test; 6] = [Test::Cpu, Test::Ram, Test::Gpu, Test::Dx12, Test::Vram, Test::Power];
    pub fn uses_gpu(self) -> bool { matches!(self, Test::Gpu | Test::Dx12 | Test::Vram | Test::Power) }
    pub fn uses_cpu(self) -> bool { matches!(self, Test::Cpu | Test::Power) }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub test: Test,
    /// `None` runs until it is stopped.
    pub limit: Option<Duration>,
    pub mode: Mode,
    pub isa: Isa,
    pub gpu: Option<Adapter>,
    /// The test ends when the graphics card gets this hot.
    pub gpu_limit: f32,
    /// Only the 3D scene, without the long calculations: the card runs at its highest clock.
    pub light: bool,
    /// Calculation per picture, so that runs can be compared; `None` measures what suits the card.
    pub burn: Option<u32>,
    /// Times single pieces on the card, for [`Shared::quickest`].
    pub timed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Fault { Cpu { core: u32 }, Ram { bits: u64 }, Gpu { bits: u64 }, Vram { bits: u64 } }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Found { /** Seconds from the start to the first one. */ pub at: f32, pub fault: Fault, pub count: u64 }

/// Why a test ended.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum End {
    Done,
    Stopped,
    Hot(f32),
    NoMemory,
    /// The card refused the test before the first result.
    NotStarted(String),
    /// The driver stopped answering during the test.
    GpuLost(String),
    /// Found at the next start: the computer restarted, or only NEXUS disappeared.
    Crash { restarted: bool },
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Sample {
    pub t: f32,
    pub r: Reading,
    /// Billions of operations per second.
    pub cpu_speed: f32,
    pub gpu_speed: f32,
    /// Gigabytes per second.
    pub memory_speed: f32,
    /// Pictures of the test scene per second.
    pub fps: f32,
}

pub struct Preview { pub size: [usize; 2], pub rgba: Vec<u8> }

#[derive(Default)]
pub struct Live {
    pub samples: Vec<Sample>,
    pub found: Vec<Found>,
    pub preview: Option<Preview>,
    pub end: Option<End>,
    /// Errors that Windows itself logged meanwhile: hardware (WHEA) and graphics driver resets.
    pub logged: Option<(u32, u32)>,
    pub seconds: f32,
}

/// Everything the workers and the window share.
pub struct Shared {
    pub cfg: Config,
    pub started: Instant,
    pub cores: usize,
    stop: AtomicBool,
    halt: AtomicBool,
    pub cpu_ops: AtomicU64,
    pub gpu_ops: AtomicU64,
    pub frames: AtomicU64,
    /// Calculation per picture in this run.
    pub burn: AtomicU64,
    pub ram_bytes: AtomicU64,
    pub vram_bytes: AtomicU64,
    /// How much memory is under test.
    pub tested_bytes: AtomicU64,
    /// Results compared with the known answer so far.
    pub checks: AtomicU64,
    live: Mutex<Live>,
    /// When a piece ended, its kind, and how long a unit of its work took.
    times: Mutex<Vec<(f32, usize, f64)>>,
    /// When each picture was ready, in units of 100 ns; only in a timed run.
    pictures: Mutex<Vec<i64>>,
}
impl Shared {
    fn new(cfg: Config) -> Shared {
        let n = || AtomicU64::new(0);
        Shared { cfg, started: Instant::now(), cores: cpu::cores().len(), stop: AtomicBool::new(false), halt: AtomicBool::new(false), cpu_ops: n(), gpu_ops: n(), frames: n(), burn: n(), ram_bytes: n(), vram_bytes: n(), tested_bytes: n(), checks: n(), live: Mutex::default(), times: Mutex::default(), pictures: Mutex::default() }
    }
    pub fn stop(&self) { self.stop.store(true, Ordering::Relaxed); }
    pub fn stopping(&self) -> bool { self.stop.load(Ordering::Relaxed) }
    fn halted(&self) -> bool { self.halt.load(Ordering::Relaxed) || self.stopping() }
    pub fn live(&self) -> MutexGuard<'_, Live> { self.live.lock().unwrap_or_else(|e| e.into_inner()) }
    fn time(&self, kind: usize, unit: f64) { self.times.lock().unwrap_or_else(|e| e.into_inner()).push((self.started.elapsed().as_secs_f32(), kind, unit)); }
    /// Work per second of the card alone, from the second half of a timed run.
    pub fn quickest(&self) -> Option<f32> { self.speed(QUICK) }
    /// The same from the middle piece instead of the quick ones. A card that slows down only now and then shows here first,
    /// but so do other programs.
    pub fn typical(&self) -> Option<f32> { self.speed(0.5) }
    fn speed(&self, share: f32) -> Option<f32> {
        let half = self.live().seconds / 2.0;
        speed(self.times.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|t| t.0 >= half).map(|t| (t.1, t.2)), share)
    }
    fn picture(&self) { self.pictures.lock().unwrap_or_else(|e| e.into_inner()).push((self.started.elapsed().as_nanos() / 100) as i64); }
    /// Frames per second during the slowest 1 % of pictures, without the first seconds.
    pub fn low(&self) -> Option<f32> {
        let from = (STEADY * 1e7) as i64;
        crate::fps::stats(&crate::fps::lengths(self.pictures.lock().unwrap_or_else(|e| e.into_inner()).iter().copied().filter(|t| *t >= from))).map(|s| s.low)
    }
    /// Notes wrong results; the same kind of fault stays one entry.
    fn fault(&self, fault: Fault, count: u64) {
        let at = self.started.elapsed().as_secs_f32();
        add_fault(&mut self.live().found, at, fault, count);
    }
}

/// Clock and power need this many seconds after the start of a load.
pub const STEADY: f32 = 3.0;
const QUICK: f32 = 0.25;
/// Other programs only ever make a piece longer, so the quicker quarter shows what the card can do by itself.
/// Each kind of piece counts the same.
fn speed(times: impl Iterator<Item = (usize, f64)>, share: f32) -> Option<f32> {
    let mut kinds: std::collections::BTreeMap<usize, Vec<f64>> = Default::default();
    for (k, t) in times { kinds.entry(k).or_default().push(t); }
    if kinds.is_empty() || kinds.values().any(|v| v.len() < 20) { return None; }
    let sum: f64 = kinds.values_mut().map(|v| { v.sort_by(f64::total_cmp); v[(v.len() as f32 * share) as usize] }).sum();
    Some((kinds.len() as f64 / sum) as f32)
}

fn add_fault(list: &mut Vec<Found>, at: f32, fault: Fault, count: u64) {
    for f in list.iter_mut() {
        match (&mut f.fault, fault) {
            (Fault::Cpu { core: a }, Fault::Cpu { core: b }) if *a == b => {}
            (Fault::Ram { bits: a }, Fault::Ram { bits: b }) | (Fault::Gpu { bits: a }, Fault::Gpu { bits: b }) | (Fault::Vram { bits: a }, Fault::Vram { bits: b }) => *a |= b,
            _ => continue,
        }
        f.count += count;
        return;
    }
    list.push(Found { at, fault, count });
}

/// Test hook: `NEXUS_TEST_FAULT=cpu|ram|gpu|vram|gpu12|vram12` spoils one result.
fn spoiled(part: &str) -> bool { std::env::var("NEXUS_TEST_FAULT").is_ok_and(|v| v == part) }

/// Starts the test. Its threads end by themselves after [`Shared::stop`], the time limit, or a problem.
pub fn start(cfg: Config) -> Arc<Shared> {
    let sh = Arc::new(Shared::new(cfg));
    let s = sh.clone();
    std::thread::spawn(move || run(&s));
    sh
}

/// Without a result this long, the card has stopped answering.
const SILENT: Duration = Duration::from_secs(30);
/// How long a stopped card gets to let go of the test.
const LET_GO: Duration = Duration::from_secs(10);
/// What the card has done so far: checked pictures and checked memory.
fn gpu_progress(sh: &Shared) -> u64 { sh.checks.load(Ordering::Relaxed) + sh.vram_bytes.load(Ordering::Relaxed) }
fn silent(progress: u64, quiet: Duration) -> bool { progress > 0 && quiet > SILENT }
fn hung_card() -> End { End::GpuLost(format!("> {} s", SILENT.as_secs())) }
/// The card's own end, waiting at most `let_go`. A card stuck inside the driver is left behind, so the test can end.
fn gpu_end(rx: &std::sync::mpsc::Receiver<Result<(), End>>, let_go: Duration) -> Option<End> {
    match rx.recv_timeout(let_go) {
        Ok(r) => r.err(),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => Some(hung_card()),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => None,
    }
}

fn run(sh: &Arc<Shared>) {
    let cfg = &sh.cfg;
    let gpu = cfg.gpu.as_ref().filter(|_| cfg.test.uses_gpu());
    let watched = cfg.gpu.as_ref();
    let sensors = Sensors::new(watched.map(|g| g.luid), watched.filter(|g| g.nvidia).map(|g| g.name.as_str()));
    let awake = Awake::new();
    mark(sh, 0.0);
    let failure: Mutex<Option<End>> = Mutex::new(None);
    let fail = |r: Result<(), End>| if let Err(e) = r { *failure.lock().unwrap_or_else(|e| e.into_inner()) = Some(e); sh.halt.store(true, Ordering::Relaxed); };
    // the card's worker is not joined: a card at a clock it can't take may hang inside the driver for good
    let card = gpu.map(|g| {
        let (tx, rx) = std::sync::mpsc::channel();
        let (sh, g) = (sh.clone(), g.clone());
        std::thread::spawn(move || {
            let r = match sh.cfg.test { Test::Vram => gpu::vram(&sh, &g), Test::Dx12 => gpu12::stress(&sh, &g), _ => gpu::stress(&sh, &g) };
            if r.is_err() { sh.halt.store(true, Ordering::Relaxed); }
            let _ = tx.send(r);
        });
        rx
    });
    let sh: &Shared = sh;
    let end = std::thread::scope(|s| {
        if cfg.test.uses_cpu() {
            for (core, cpus) in cpu::cores().into_iter().enumerate() {
                for (i, cpu) in cpus.into_iter().enumerate() { s.spawn(move || cpu::load(sh, cfg.mode, cfg.isa, core, cpu, i == 0)); }
            }
        }
        if cfg.test == Test::Ram {
            s.spawn(|| {
                let mut m = sysinfo::System::new();
                m.refresh_memory();
                fail(ram::run(sh, ram::room(m.available_memory(), m.total_memory())));
            });
        }
        let end = watch(sh, &sensors);
        sh.halt.store(true, Ordering::Relaxed);
        end
    });
    let card = card.and_then(|rx| gpu_end(&rx, LET_GO));
    let end = failure.into_inner().unwrap_or_else(|e| e.into_inner()).or(card).unwrap_or(end);
    drop(awake);
    drop(sensors);
    let seconds = sh.started.elapsed().as_secs_f32();
    let logged = logged_errors(seconds);
    let mut live = sh.live();
    live.seconds = seconds;
    live.logged = logged;
    live.end = Some(end);
    drop(live);
    let _ = std::fs::remove_file(marker_path());
}

/// Takes a reading every second until something ends the test.
fn watch(sh: &Shared, sensors: &Sensors) -> End {
    let (mut last, mut before) = (Instant::now(), [0u64; 4]);
    let card = sh.cfg.gpu.is_some() && sh.cfg.test.uses_gpu();
    let (mut done, mut heard) = (0, Instant::now());
    loop {
        std::thread::sleep(Duration::from_millis(100));
        if sh.stopping() { return End::Stopped; }
        if sh.halted() { return End::Done; } // a worker failed; its reason wins
        let t = sh.started.elapsed();
        if sh.cfg.limit.is_some_and(|l| t >= l) { return End::Done; }
        if card {
            let now = gpu_progress(sh);
            if now != done { (done, heard) = (now, Instant::now()); }
            if silent(done, heard.elapsed()) { return hung_card(); }
        }
        let dt = last.elapsed().as_secs_f32();
        if dt < 1.0 { continue; }
        last = Instant::now();
        let now = [sh.cpu_ops.load(Ordering::Relaxed), sh.gpu_ops.load(Ordering::Relaxed), sh.ram_bytes.load(Ordering::Relaxed) + sh.vram_bytes.load(Ordering::Relaxed), sh.frames.load(Ordering::Relaxed)];
        let rate = |i: usize| (now[i] - before[i]) as f32 / dt / 1e9;
        let s = Sample { t: t.as_secs_f32(), r: sensors.read(), cpu_speed: rate(0), gpu_speed: rate(1), memory_speed: rate(2), fps: rate(3) * 1e9 };
        before = now;
        let count = { let mut l = sh.live(); l.samples.push(s); l.samples.len() };
        if count % 5 == 0 { mark(sh, s.t); }
        if let Some(hot) = s.r.gpu_temp.filter(|g| sh.cfg.test.uses_gpu() && *g >= sh.cfg.gpu_limit) { return End::Hot(hot); }
    }
}

/// Keeps the computer and the screen awake while it lives. Windows ties this to the thread that asked.
struct Awake;
impl Awake {
    fn new() -> Awake {
        use windows_sys::Win32::System::Power::*;
        // SAFETY: only sets flags of the current thread.
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED); }
        Awake
    }
}
impl Drop for Awake {
    fn drop(&mut self) {
        // SAFETY: clears the flags set in `new`.
        unsafe { windows_sys::Win32::System::Power::SetThreadExecutionState(windows_sys::Win32::System::Power::ES_CONTINUOUS); }
    }
}

pub fn on_battery() -> bool {
    use windows_sys::Win32::System::Power::*;
    // SAFETY: the structure is written by the call.
    unsafe { let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed(); GetSystemPowerStatus(&mut s) != 0 && s.ACLineStatus == 0 }
}

/// Hardware errors and driver resets that Windows logged in the last `seconds`.
fn logged_errors(seconds: f32) -> Option<(u32, u32)> {
    let code = format!("$s=(Get-Date).AddSeconds(-{}); $n={{ param($f) @(Get-WinEvent -FilterHashtable $f -ErrorAction SilentlyContinue).Count }}; \"$(& $n @{{LogName='System';ProviderName='Microsoft-Windows-WHEA-Logger';StartTime=$s}}) $(& $n @{{LogName='System';ProviderName='Display';Id=4101;StartTime=$s}})\"", seconds.ceil() as u32 + 1);
    let out = crate::powershell_command().args(["-NoProfile", "-NonInteractive", "-Command", &code]).output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let mut n = text.split_whitespace().map(|v| v.parse::<u32>().ok());
    Some((n.next()??, n.next()??))
}

// ───────────────────────────── a test cut off by a restart ─────────────────────────────

#[derive(Serialize, Deserialize)]
struct Marker { test: Test, started: u64, seconds: f32 }
fn marker_path() -> PathBuf { crate::install::app_data_dir().join("stress-running.json") }
fn unix_now() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
fn mark(sh: &Shared, seconds: f32) {
    let m = Marker { test: sh.cfg.test, started: unix_now().saturating_sub(seconds as u64), seconds };
    let path = marker_path();
    if let Some(d) = path.parent() { let _ = std::fs::create_dir_all(d); }
    if let Ok(text) = serde_json::to_string(&m) { let _ = std::fs::write(path, text); }
}
fn crash_of(m: &Marker, boot: u64) -> (Test, f32, End) { (m.test, m.seconds, End::Crash { restarted: boot > m.started + m.seconds as u64 }) }
/// A test that never ended properly. The note is removed, so it is reported once.
pub fn take_crash() -> Option<Record> {
    let path = marker_path();
    let m: Marker = serde_json::from_str(&std::fs::read_to_string(&path).ok()?).ok()?;
    let _ = std::fs::remove_file(path);
    let (test, seconds, end) = crash_of(&m, sysinfo::System::boot_time());
    Some(Record { at: crate::tweaks::state::now(), test: Some(test), seconds, end: Some(end), ..Default::default() })
}
/// Called when NEXUS is closed on purpose during a test.
pub fn forget_marker() { let _ = std::fs::remove_file(marker_path()); }

// ───────────────────────────── results ─────────────────────────────

/// One finished test or benchmark in the history.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub at: String,
    /// `None` for a benchmark.
    pub test: Option<Test>,
    #[serde(default)]
    pub detail: String,
    #[serde(default)]
    pub seconds: f32,
    #[serde(default)]
    pub end: Option<End>,
    #[serde(default)]
    pub found: Vec<Found>,
    #[serde(default)]
    pub logged: Option<(u32, u32)>,
    #[serde(default)]
    pub max_gpu_temp: Option<f32>,
    #[serde(default)]
    pub max_cpu_temp: Option<f32>,
    /// How much slower the end was than the beginning, in percent.
    #[serde(default)]
    pub slower: Option<f32>,
    #[serde(default)]
    pub hardware: String,
    #[serde(default)]
    pub results: Vec<(Metric, f64)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict { /** Errors, a restart or a lost driver. */ Unstable, /** Ended early without errors. */ Incomplete, Hot, Slower, Clean }

/// Below this the end counts as slower.
pub const SLOWER: f32 = 10.0;
pub fn verdict(r: &Record) -> Verdict {
    if !r.found.is_empty() || r.logged.is_some_and(|(w, d)| w + d > 0) || matches!(r.end, Some(End::GpuLost(_) | End::Crash { restarted: true })) { return Verdict::Unstable; }
    match r.end {
        Some(End::Hot(_)) => Verdict::Hot,
        Some(End::Done) if r.slower.is_some_and(|s| s >= SLOWER) => Verdict::Slower,
        Some(End::Done) => Verdict::Clean,
        _ => Verdict::Incomplete,
    }
}

/// Compares the best ten seconds of the first minute with the last ten. Steady loads only, at least a minute and a half.
pub fn slowdown(samples: &[Sample], cfg: &Config) -> Option<f32> {
    // the load of this one changes all the time on purpose
    if cfg.test == Test::Dx12 { return None; }
    if samples.len() < 90 || (cfg.test.uses_cpu() && matches!(cfg.mode, Mode::Variable | Mode::Cores)) { return None; }
    let part = |get: fn(&Sample) -> f32| {
        let avg = |s: &[Sample]| s.iter().map(get).sum::<f32>() / s.len() as f32;
        let best = samples[..60].windows(10).map(avg).fold(0.0, f32::max);
        (best > 0.0).then(|| (1.0 - avg(&samples[samples.len() - 10..]) / best) * 100.0)
    };
    // the clock where it is known: speed also drops when another program takes its share
    let cpu = part(|s| s.r.cpu_mhz.unwrap_or(s.cpu_speed)).filter(|_| cfg.test.uses_cpu());
    let gpu = part(|s| s.r.gpu_mhz.unwrap_or(s.gpu_speed)).filter(|_| cfg.test.uses_gpu());
    [cpu, gpu].into_iter().flatten().reduce(f32::max).map(|v| v.max(0.0))
}

/// What a finished run leaves in the history.
pub fn record(sh: &Shared, detail: String) -> Option<Record> {
    let l = sh.live();
    let end = l.end.clone()?;
    let max = |get: fn(&Reading) -> Option<f32>| l.samples.iter().filter_map(|s| get(&s.r)).reduce(f32::max);
    Some(Record {
        at: crate::tweaks::state::now(), test: Some(sh.cfg.test), detail, seconds: l.seconds, end: Some(end), found: l.found.clone(), logged: l.logged,
        max_gpu_temp: max(|r| r.gpu_temp), max_cpu_temp: max(|r| r.cpu_temp), slower: slowdown(&l.samples, &sh.cfg), ..Default::default()
    })
}

const KEEP: usize = 100;
pub fn history_path() -> PathBuf { crate::install::app_data_dir().join("hardware-tests.json") }
pub fn load_history(path: &std::path::Path) -> Vec<Record> { std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
pub fn save_history(path: &std::path::Path, list: &mut Vec<Record>) -> Result<(), String> {
    list.truncate(KEEP);
    if let Some(d) = path.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
    std::fs::write(path, serde_json::to_string(list).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

// ───────────────────────────── benchmark ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Metric { SortOne, SortAll, FlopsOne, FlopsAll, RamRead, RamWrite, RamCopy, RamLatency, GpuFlops, GpuScene, GpuCopy }
impl Metric {
    pub const ALL: [Metric; 11] = [Metric::SortOne, Metric::SortAll, Metric::FlopsOne, Metric::FlopsAll, Metric::RamRead, Metric::RamWrite, Metric::RamCopy, Metric::RamLatency, Metric::GpuFlops, Metric::GpuScene, Metric::GpuCopy];
    pub fn unit(self) -> &'static str {
        match self { Metric::SortOne | Metric::SortAll => "M/s", Metric::FlopsOne | Metric::FlopsAll | Metric::GpuFlops => "GFLOPS", Metric::RamLatency => "ns", Metric::GpuScene => "FPS", _ => "GB/s" }
    }
    pub fn lower_is_better(self) -> bool { self == Metric::RamLatency }
}

#[derive(Clone, Default)]
pub struct Progress { pub now: Option<Metric>, pub results: Vec<(Metric, f64)>, pub error: Option<String>, pub done: bool }
pub struct BenchRun { stop: AtomicBool, progress: Mutex<Progress> }
impl BenchRun {
    pub fn stop(&self) { self.stop.store(true, Ordering::Relaxed); }
    pub fn stopped(&self) -> bool { self.stop.load(Ordering::Relaxed) }
    pub fn get(&self) -> Progress { self.lock().clone() }
    fn lock(&self) -> MutexGuard<'_, Progress> { self.progress.lock().unwrap_or_else(|e| e.into_inner()) }
}

/// Best of three short runs, which leaves out moments when something else was busy.
fn best(m: Metric, f: impl Fn() -> f64) -> f64 { (0..3).map(|_| f()).reduce(|a, b| if m.lower_is_better() { a.min(b) } else { a.max(b) }).unwrap_or(0.0) }

fn measure(m: Metric, gpu: Option<&Adapter>, stop: &dyn Fn() -> bool) -> Option<Result<f64, String>> {
    let cores = cpu::cores();
    let (all, firsts): (Vec<usize>, Vec<usize>) = (cores.iter().flatten().copied().collect(), cores.iter().map(|c| c[0]).collect());
    let isa = *Isa::available().last()?;
    // not the first core: Windows handles most interrupts there
    let one = [firsts[firsts.len() / 2]];
    let on_gpu = |what| gpu.map(|g| gpu::bench(g, what, 2.5, stop));
    Some(Ok(match m {
        Metric::SortOne => best(m, || cpu::sorting(&one, 0.7)),
        Metric::SortAll => best(m, || cpu::sorting(&all, 0.7)),
        Metric::FlopsOne => best(m, || cpu::gflops(isa, &one, 0.7)),
        Metric::FlopsAll => best(m, || cpu::gflops(isa, &all, 0.7)),
        Metric::RamRead => best(m, || cpu::memory(&firsts, cpu::Memory::Read, 0.6)),
        Metric::RamWrite => best(m, || cpu::memory(&firsts, cpu::Memory::Write, 0.6)),
        Metric::RamCopy => best(m, || cpu::memory(&firsts, cpu::Memory::Copy, 0.6)),
        Metric::RamLatency => best(m, cpu::latency),
        Metric::GpuFlops => return on_gpu(gpu::Bench::Flops),
        Metric::GpuScene => return on_gpu(gpu::Bench::Scene),
        Metric::GpuCopy => return on_gpu(gpu::Bench::Copy),
    }))
}

pub fn start_bench(gpu: Option<Adapter>) -> Arc<BenchRun> {
    let run = Arc::new(BenchRun { stop: AtomicBool::new(false), progress: Mutex::default() });
    let r = run.clone();
    std::thread::spawn(move || {
        for m in Metric::ALL {
            if r.stopped() { break; }
            r.lock().now = Some(m);
            let got = measure(m, gpu.as_ref(), &|| r.stopped());
            if r.stopped() { break; }
            let mut p = r.lock();
            match got { Some(Ok(v)) => p.results.push((m, v)), Some(Err(e)) => p.error = Some(e), None => {} }
        }
        let mut p = r.lock();
        p.now = None;
        p.done = true;
    });
    run
}

/// Change against the last benchmark of the same hardware, in percent; more is better.
pub fn change(list: &[Record], hardware: &str, m: Metric, now: f64) -> Option<f64> {
    let old = list.iter().filter(|r| r.test.is_none() && r.hardware == hardware).find_map(|r| r.results.iter().find(|(k, _)| *k == m)).map(|(_, v)| *v).filter(|v| *v > 0.0)?;
    Some(if m.lower_is_better() { old / now - 1.0 } else { now / old - 1.0 } * 100.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(test: Test, mode: Mode) -> Config { Config { test, limit: None, mode, isa: Isa::Sse, gpu: None, gpu_limit: 90.0, light: false, burn: None, timed: false } }

    #[test]
    fn a_card_that_stops_answering_ends_the_test() {
        assert!(!silent(0, Duration::from_secs(300)), "still starting");
        assert!(!silent(5, Duration::from_secs(29)));
        assert!(silent(5, Duration::from_secs(31)));
        let (tx, rx) = std::sync::mpsc::channel::<Result<(), End>>();
        assert_eq!(gpu_end(&rx, Duration::from_millis(20)), Some(hung_card()), "a worker stuck in the driver is left behind");
        tx.send(Err(End::NoMemory)).unwrap();
        assert_eq!(gpu_end(&rx, Duration::from_millis(20)), Some(End::NoMemory));
        tx.send(Ok(())).unwrap();
        assert_eq!(gpu_end(&rx, Duration::from_millis(20)), None);
        drop(tx);
        assert_eq!(gpu_end(&rx, Duration::from_millis(20)), None);
    }

    #[test]
    fn faults_are_merged() {
        let mut l = vec![];
        for (f, n) in [(Fault::Cpu { core: 3 }, 1), (Fault::Cpu { core: 3 }, 1), (Fault::Cpu { core: 4 }, 1), (Fault::Ram { bits: 1 }, 5), (Fault::Ram { bits: 8 }, 2)] { add_fault(&mut l, 1.0, f, n); }
        assert_eq!(l.iter().map(|f| (f.fault, f.count)).collect::<Vec<_>>(), [(Fault::Cpu { core: 3 }, 2), (Fault::Cpu { core: 4 }, 1), (Fault::Ram { bits: 9 }, 7)]);
    }

    #[test]
    fn verdicts() {
        let r = |end: End| Record { end: Some(end), ..Default::default() };
        assert_eq!(verdict(&r(End::Done)), Verdict::Clean);
        assert_eq!(verdict(&r(End::Stopped)), Verdict::Incomplete);
        assert_eq!(verdict(&r(End::Hot(91.0))), Verdict::Hot);
        assert_eq!(verdict(&r(End::GpuLost("x".into()))), Verdict::Unstable);
        assert_eq!((verdict(&r(End::Crash { restarted: true })), verdict(&r(End::Crash { restarted: false }))), (Verdict::Unstable, Verdict::Incomplete));
        assert_eq!(verdict(&Record { slower: Some(20.0), ..r(End::Done) }), Verdict::Slower);
        assert_eq!(verdict(&Record { logged: Some((1, 0)), ..r(End::Done) }), Verdict::Unstable);
        assert_eq!(verdict(&Record { found: vec![Found { at: 1.0, fault: Fault::Cpu { core: 0 }, count: 1 }], ..r(End::Stopped) }), Verdict::Unstable);
    }

    #[test]
    fn slowing_down_is_noticed() {
        let run = |end: f32| (0..120).map(|i| Sample { cpu_speed: if i < 70 { 100.0 } else { end }, ..Default::default() }).collect::<Vec<_>>();
        assert!((slowdown(&run(80.0), &cfg(Test::Cpu, Mode::Small)).unwrap() - 20.0).abs() < 0.1);
        assert_eq!(slowdown(&run(105.0), &cfg(Test::Cpu, Mode::Small)), Some(0.0));
        assert_eq!(slowdown(&run(80.0), &cfg(Test::Cpu, Mode::Cores)), None);
        assert_eq!(slowdown(&run(80.0)[..50], &cfg(Test::Cpu, Mode::Small)), None);
    }

    #[test]
    fn restart_during_a_test_is_recognised() {
        let m = Marker { test: Test::Cpu, started: 1000, seconds: 60.0 };
        assert_eq!(crash_of(&m, 1090).2, End::Crash { restarted: true });
        assert_eq!(crash_of(&m, 500).2, End::Crash { restarted: false });
    }

    #[test]
    fn change_against_the_last_run() {
        let r = Record { hardware: "A".into(), results: vec![(Metric::RamLatency, 100.0), (Metric::SortOne, 50.0)], ..Default::default() };
        let l = [Record { test: Some(Test::Cpu), ..Default::default() }, r];
        assert!((change(&l, "A", Metric::SortOne, 55.0).unwrap() - 10.0).abs() < 1e-9);
        assert!((change(&l, "A", Metric::RamLatency, 80.0).unwrap() - 25.0).abs() < 1e-9);
        assert_eq!(change(&l, "B", Metric::SortOne, 55.0), None);
        let text = serde_json::to_string(&l.to_vec()).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Record>>(&text).unwrap(), l);
    }

    #[test]
    fn other_programs_do_not_slow_the_measured_card() {
        // two kinds of work, 2 and 4 seconds a unit; most pieces were held up by something else
        let held = |n: usize| if n % 3 == 0 { 0.0 } else { n as f64 % 7.0 + 1.0 };
        let v: Vec<_> = (0..300).flat_map(|n| [(0, 2.0 + held(n)), (1, 4.0 + held(n + 1))]).collect();
        assert_eq!(speed(v.into_iter(), QUICK), Some(2.0 / 6.0));
        assert_eq!((speed([].into_iter(), QUICK), speed([(0, 1.0); 5].into_iter(), QUICK)), (None, None));
    }

    /// Real hardware for a few seconds: `cargo test --release -- --ignored --nocapture short_real_run`
    #[test]
    #[ignore]
    fn short_real_run() {
        let secs = std::env::var("NEXUS_SECONDS").ok().and_then(|s| s.parse().ok()).unwrap_or(6);
        let only = std::env::var("NEXUS_ONLY").unwrap_or_default();
        for (i, g) in gpu::adapters().into_iter().enumerate() {
            println!("{g:?}");
            for test in Test::ALL {
                if (i > 0 && !matches!(test, Test::Gpu | Test::Vram)) || (!only.is_empty() && !format!("{i}{test:?}").contains(&only)) { continue; }
                let sh = start(Config { limit: Some(Duration::from_secs(secs)), isa: *Isa::available().last().unwrap(), gpu: Some(g.clone()), ..cfg(test, Mode::Small) });
                while sh.live().end.is_none() { std::thread::sleep(Duration::from_millis(50)); }
                let l = sh.live();
                println!("{test:?}: {:?} found {:?} logged {:?} checks {:?} tested {:.1} GB frames {:?}\n   {:?}", l.end, l.found, l.logged, sh.checks, sh.tested_bytes.load(Ordering::Relaxed) as f64 / 1e9, sh.frames, l.samples.last());
                if std::env::var_os("NEXUS_ALL").is_some() { for s in &l.samples { println!("{:5.1} s {:4.0} MHz {:5.1} W {:.3} V {:3.0}% {:6.0} GFLOPS {:5.0} GB/s {:5.0} fps", s.t, s.r.gpu_mhz.unwrap_or(0.0), s.r.gpu_watts.unwrap_or(0.0), s.r.gpu_volts.unwrap_or(0.0), s.r.gpu_load.unwrap_or(0.0), s.gpu_speed, s.memory_speed, s.fps); } }
            }
        }
        if only.is_empty() || only == "bench" {
            for m in Metric::ALL { let t = Instant::now(); println!("{m:?}: {:?} {} ({:.1} s)", measure(m, gpu::adapters().first(), &|| false), m.unit(), t.elapsed().as_secs_f32()); }
        }
    }
}
