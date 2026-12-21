//! Connection tests: a 60-second ping run (latency, jitter, loss) and a speed test with ping under load.
//!
//! Measuring runs on its own threads and publishes into a shared struct that the screen reads every frame. A
//! [`Cancel`] token stops either test within a fraction of a second.
use crate::gameping::GameResult;
use serde::{Deserialize, Serialize};
use std::{
    io::Read,
    net::{IpAddr, Ipv4Addr, ToSocketAddrs},
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering}, Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

/// Cooperative cancellation shared between the screen and the measuring threads.
#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);
impl Cancel {
    pub fn cancel(&self) { self.0.store(true, Ordering::Relaxed); }
    pub fn is_cancelled(&self) -> bool { self.0.load(Ordering::Relaxed) }
    /// Sleeps until `at`; returns false as soon as the token is cancelled.
    pub fn wait_until(&self, at: Instant) -> bool {
        loop {
            if self.is_cancelled() { return false; }
            let left = at.saturating_duration_since(Instant::now());
            if left.is_zero() { return true; }
            std::thread::sleep(left.min(Duration::from_millis(25)));
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

pub fn median(v: &[f32]) -> Option<f32> {
    let mut v = v.to_vec();
    v.sort_by(f32::total_cmp);
    (!v.is_empty()).then(|| if v.len() % 2 == 1 { v[v.len() / 2] } else { (v[v.len() / 2 - 1] + v[v.len() / 2]) / 2.0 })
}

// ───────────────────────────── ping ─────────────────────────────
pub const INTERVAL: Duration = Duration::from_millis(500);
pub const TIMEOUT: Duration = Duration::from_millis(1000);
pub const PROBES: usize = 120; // 60 seconds
/// A reply slower than this counts as a spike.
pub const SPIKE_MS: f32 = 100.0;

/// One ICMP echo through Windows (no administrator needed). `None` = no reply in time.
pub fn icmp(addr: Ipv4Addr, timeout: Duration) -> Option<f32> {
    use windows_sys::Win32::{Foundation::INVALID_HANDLE_VALUE, NetworkManagement::IpHelper::{IcmpCloseHandle, IcmpCreateFile, IcmpSendEcho, ICMP_ECHO_REPLY}};
    let data = [0x4eu8; 32];
    // room for the reply, the echoed data and an ICMP error, aligned for the struct
    let mut buf = [0u64; 32];
    // SAFETY: data and buffer are passed with their real sizes, the reply is read only when one was written, and the
    // handle is checked and closed once.
    unsafe {
        let h = IcmpCreateFile();
        if h == INVALID_HANDLE_VALUE { return None; }
        let t = Instant::now();
        let n = IcmpSendEcho(h, u32::from_ne_bytes(addr.octets()), data.as_ptr().cast(), data.len() as u16, std::ptr::null(), buf.as_mut_ptr().cast(), std::mem::size_of_val(&buf) as u32, timeout.as_millis() as u32);
        let ms = t.elapsed().as_secs_f32() * 1000.0;
        IcmpCloseHandle(h);
        (n > 0 && (*(buf.as_ptr() as *const ICMP_ECHO_REPLY)).Status == 0).then_some(ms)
    }
}

/// Turns what the user typed into an IPv4 address.
pub fn resolve(host: &str) -> Option<Ipv4Addr> {
    let host = host.trim();
    if host.is_empty() || host.len() > 253 { return None; }
    (host, 0u16).to_socket_addrs().ok()?.find_map(|a| match a.ip() { IpAddr::V4(v) if !v.is_unspecified() && !v.is_multicast() && !v.is_broadcast() => Some(v), _ => None })
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Probe { Waiting, Lost, Reply(f32) }

/// Live data of the 60-second run; the chart draws `samples` directly.
#[derive(Clone, Default, Debug)]
pub struct Stability {
    pub samples: Vec<Probe>,
    /// The same moments measured to the router, to see on which side of it packets go missing.
    pub router: Vec<Probe>,
    pub done: bool,
}

pub type Ping = Arc<dyn Fn(Duration) -> Option<f32> + Send + Sync>;

/// Sends a probe every `interval`, whether or not earlier ones came back, so lost packets don't slow the run down
/// and skew the percentage.
fn probe_loop(target: Ping, router: Option<Ping>, probes: usize, interval: Duration, timeout: Duration, cancel: &Cancel, out: &Arc<Mutex<Stability>>) {
    let start = Instant::now();
    for i in 0..probes {
        if !cancel.wait_until(start + interval * i as u32) { break; }
        let mut s = lock(out);
        s.samples.push(Probe::Waiting);
        if router.is_some() { s.router.push(Probe::Waiting); }
        drop(s);
        let launch = |ping: Ping, to_router: bool| {
            let out = out.clone();
            std::thread::spawn(move || {
                let r = ping(timeout).map_or(Probe::Lost, Probe::Reply);
                let mut s = lock(&out);
                let list = if to_router { &mut s.router } else { &mut s.samples };
                if let Some(p) = list.get_mut(i) { *p = r; }
            });
        };
        launch(target.clone(), false);
        if let Some(r) = &router { launch(r.clone(), true); }
    }
    // let the last probes finish; after a cancel, drop the ones still under way instead of calling them lost
    let end = Instant::now() + timeout + Duration::from_millis(300);
    while !cancel.is_cancelled() && Instant::now() < end && lock(out).samples.contains(&Probe::Waiting) { std::thread::sleep(Duration::from_millis(20)); }
    let mut s = lock(out);
    while s.samples.last() == Some(&Probe::Waiting) { s.samples.pop(); }
    s.done = true;
}

pub fn start_stability(target: Ipv4Addr, router: Option<Ipv4Addr>, cancel: Cancel) -> Arc<Mutex<Stability>> {
    start_stability_with(Arc::new(move |t| icmp(target, t)), router.filter(|r| *r != target), cancel)
}
/// The same run with another way of measuring, e.g. TCP for hosts that ignore echo.
pub fn start_stability_with(ping: Ping, router: Option<Ipv4Addr>, cancel: Cancel) -> Arc<Mutex<Stability>> {
    let out = Arc::new(Mutex::new(Stability::default()));
    let shared = out.clone();
    std::thread::spawn(move || {
        let router = router.map(|a| -> Ping { Arc::new(move |t| icmp(a, t)) });
        probe_loop(ping, router, PROBES, INTERVAL, TIMEOUT, &cancel, &shared);
    });
    out
}

#[derive(Clone, Copy, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub sent: u32,
    pub received: u32,
    pub loss_percent: f32,
    pub current_ms: Option<f32>,
    pub avg_ms: Option<f32>,
    pub min_ms: Option<f32>,
    pub max_ms: Option<f32>,
    /// Mean difference between neighbouring replies.
    pub jitter_ms: Option<f32>,
    pub spikes: u32,
    pub lost_in_row: u32,
    pub longest_lost_run: u32,
}

pub fn stats(samples: &[Probe]) -> Stats {
    let mut s = Stats::default();
    let (mut sum, mut diff, mut pairs, mut prev) = (0.0f32, 0.0f32, 0u32, None::<f32>);
    for p in samples {
        match *p {
            Probe::Waiting => continue, // not decided yet: neither sent-and-lost nor received
            Probe::Lost => {
                s.sent += 1;
                s.lost_in_row += 1;
                s.longest_lost_run = s.longest_lost_run.max(s.lost_in_row);
                prev = None;
            }
            Probe::Reply(ms) => {
                s.sent += 1;
                s.received += 1;
                s.lost_in_row = 0;
                s.current_ms = Some(ms);
                s.min_ms = Some(s.min_ms.map_or(ms, |m| m.min(ms)));
                s.max_ms = Some(s.max_ms.map_or(ms, |m| m.max(ms)));
                if ms > SPIKE_MS { s.spikes += 1; }
                if let Some(p) = prev { diff += (ms - p).abs(); pairs += 1; }
                prev = Some(ms);
                sum += ms;
            }
        }
    }
    if s.sent > 0 { s.loss_percent = 100.0 * (s.sent - s.received) as f32 / s.sent as f32; }
    if s.received > 0 { s.avg_ms = Some(sum / s.received as f32); }
    if pairs > 0 { s.jitter_ms = Some(diff / pairs as f32); }
    s
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Verdict { Stable, HighPing, Unsteady, Loss, NoReply, TooShort }

/// Judges only what was measured; it never guesses about a game's own servers.
pub fn verdict(s: &Stats) -> Verdict {
    if s.sent >= 10 && s.received == 0 { return Verdict::NoReply; }
    if s.sent < 20 { return Verdict::TooShort; }
    if s.loss_percent >= 1.0 { return Verdict::Loss; }
    if s.jitter_ms.is_some_and(|j| j >= 15.0) || s.spikes >= 3 && s.avg_ms.is_some_and(|a| a < SPIKE_MS) { return Verdict::Unsteady; }
    if s.avg_ms.is_some_and(|a| a >= 80.0) { return Verdict::HighPing; }
    Verdict::Stable
}
impl Verdict {
    pub fn title(self, en: bool) -> &'static str {
        match (self, en) {
            (Verdict::Stable, false) => "Stabilne do gier", (Verdict::Stable, true) => "Stable for gaming",
            (Verdict::HighPing, false) => "Stabilne, ale ping jest wysoki", (Verdict::HighPing, true) => "Stable, but the ping is high",
            (Verdict::Unsteady, false) => "Ping mocno skacze", (Verdict::Unsteady, true) => "The ping jumps around",
            (Verdict::Loss, false) => "Wykryto straty pakietów", (Verdict::Loss, true) => "Packet loss detected",
            (Verdict::NoReply, false) => "Ten adres nie odpowiada na ping", (Verdict::NoReply, true) => "This address doesn't answer pings",
            (Verdict::TooShort, false) => "Za krótki pomiar na ocenę", (Verdict::TooShort, true) => "Too short to judge",
        }
    }
    pub fn advice(self, router: Option<&Stats>, en: bool) -> &'static str {
        // the router says something only if it answers pings at all
        let near = router.filter(|r| r.sent >= 20 && r.received > 0).map(|r| r.loss_percent >= 1.0 || r.jitter_ms.is_some_and(|j| j >= 15.0));
        match (self, near, en) {
            (Verdict::Stable, _, false) => "Brak istotnych strat i wahań.", (Verdict::Stable, _, true) => "No significant loss or jitter.",
            (Verdict::HighPing, _, false) => "Dalszy serwer daje wyższy ping. Porównaj z innym adresem.", (Verdict::HighPing, _, true) => "A distant server has a higher ping. Compare with another address.",
            (Verdict::NoReply, _, false) => "Część serwerów celowo pomija ping. To nie dowód na brak połączenia. Wybierz inny adres.", (Verdict::NoReply, _, true) => "Some servers ignore pings on purpose. It doesn't prove the connection is down. Pick another address.",
            (Verdict::TooShort, _, false) => "Pozwól testowi działać co najmniej 10 sekund.", (Verdict::TooShort, _, true) => "Let the test run for at least 10 seconds.",
            (_, Some(true), false) => "Problem widać już na drodze do routera. Sprawdź kabel lub Wi-Fi.", (_, Some(true), true) => "It already shows on the way to your router. Check the cable or Wi-Fi.",
            (_, Some(false), false) => "Do routera połączenie jest czyste. Problem powstaje dalej.", (_, Some(false), true) => "The path to your router is clean. The problem starts further away.",
            (_, None, false) => "Router nie odpowiada na ping, więc nie wiadomo, po której stronie powstaje problem.", (_, None, true) => "The router doesn't answer pings, so it's unclear on which side the problem starts.",
        }
    }
}

// ───────────────────────────── speed ─────────────────────────────
pub struct Server { name: [&'static str; 2], down: &'static str, up: &'static str }
impl Server { pub fn name(&self, en: bool) -> &'static str { self.name[en as usize] } }

/// Cloudflare routes to its nearest site by itself. The others are public LibreSpeed servers in a fixed place.
pub const SERVERS: [Server; 7] = [
    Server { name: ["Auto (najbliższy)", "Auto (nearest)"], down: "https://speed.cloudflare.com/__down?bytes=25000000", up: "https://speed.cloudflare.com/__up" },
    Server { name: ["Poznań", "Poznań"], down: "https://speedtest.kamilszczepanski.com/garbage.php?ckSize=25", up: "https://speedtest.kamilszczepanski.com/empty.php" },
    Server { name: ["Praga", "Prague"], down: "https://speedtest.cesnet.cz/backend/garbage.php?ckSize=25", up: "https://speedtest.cesnet.cz/backend/empty.php" },
    Server { name: ["Frankfurt", "Frankfurt"], down: "https://fra.speedtest.clouvider.net/backend/garbage.php?ckSize=25", up: "https://fra.speedtest.clouvider.net/backend/empty.php" },
    Server { name: ["Amsterdam", "Amsterdam"], down: "https://ams.speedtest.clouvider.net/backend/garbage.php?ckSize=25", up: "https://ams.speedtest.clouvider.net/backend/empty.php" },
    Server { name: ["Londyn", "London"], down: "https://lon.speedtest.clouvider.net/backend/garbage.php?ckSize=25", up: "https://lon.speedtest.clouvider.net/backend/empty.php" },
    Server { name: ["Nowy Jork", "New York"], down: "https://nyc.speedtest.clouvider.net/backend/garbage.php?ckSize=25", up: "https://nyc.speedtest.clouvider.net/backend/empty.php" },
];

const STREAMS: usize = 6;
const PHASE: Duration = Duration::from_secs(10);
/// Per direction in the data-saving mode.
pub const SAVING_BYTES: u64 = 25_000_000;
/// Any reliable host works for ping under load: the queue builds up on the user's own line.
const LOAD_PING: Ipv4Addr = Ipv4Addr::new(1, 1, 1, 1);

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Phase { #[default] Latency, Download, Upload, Finished }

#[derive(Clone, Default, Debug)]
pub struct Speed {
    pub phase: Phase,
    /// Progress of the current phase.
    pub frac: f32,
    pub live_mbps: f32,
    pub down_mbps: Option<f32>,
    pub up_mbps: Option<f32>,
    pub idle_ms: Option<f32>,
    pub down_ms: Option<f32>,
    pub up_ms: Option<f32>,
    pub bytes: u64,
    pub error: Option<String>,
}

/// How much the ping rises while the line is busy.
pub fn bufferbloat(idle: Option<f32>, down: Option<f32>, up: Option<f32>) -> Option<f32> {
    let worst = match (down, up) { (Some(a), Some(b)) => a.max(b), (a, b) => a.or(b)? };
    Some((worst - idle?).max(0.0))
}

struct Transfer { bytes: AtomicU64, stop: AtomicBool, failed: AtomicUsize, error: Mutex<Option<String>> }

/// Endless upload data: counts what the connection takes and ends when the phase does.
struct Source { left: u64, seed: u32, t: Arc<Transfer> }
impl Read for Source {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.t.stop.load(Ordering::Relaxed) { return Err(std::io::Error::other("stopped")); }
        let n = (self.left.min(buf.len() as u64)) as usize;
        for b in &mut buf[..n] { self.seed ^= self.seed << 13; self.seed ^= self.seed >> 17; self.seed ^= self.seed << 5; *b = self.seed as u8; } // not compressible
        self.left -= n as u64;
        self.t.bytes.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

fn stream(url: &'static str, upload: bool, seed: u32, t: &Arc<Transfer>) -> Result<(), String> {
    // a client per stream and HTTP/1.1, so each stream is a separate connection
    let client = reqwest::blocking::Client::builder().user_agent("NEXUS-OPTIMIZER").http1_only().connect_timeout(Duration::from_secs(5)).timeout(Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; 64 * 1024];
    while !t.stop.load(Ordering::Relaxed) {
        let describe = |e: reqwest::Error| if e.is_connect() || e.is_timeout() { "connect".to_string() } else { e.to_string() };
        let send = if upload {
            let size = 8_000_000u64;
            client.post(url).header("Content-Type", "application/octet-stream").body(reqwest::blocking::Body::sized(Source { left: size, seed, t: t.clone() }, size)).send()
        } else { client.get(url).send() };
        let mut r = match send.and_then(|r| r.error_for_status()) { Ok(r) => r, Err(_) if t.stop.load(Ordering::Relaxed) => return Ok(()), Err(e) => return Err(describe(e)) };
        loop {
            if t.stop.load(Ordering::Relaxed) { return Ok(()); }
            match r.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => { if !upload { t.bytes.fetch_add(n as u64, Ordering::Relaxed); } }
                Err(e) => return Err(e.to_string()),
            }
        }
    }
    Ok(())
}

fn mbit(a: (f32, u64), b: (f32, u64)) -> f32 { b.1.saturating_sub(a.1) as f32 * 8.0 / (b.0 - a.0) / 1e6 }
/// Length of one reading in the result.
const WINDOW: f32 = 0.5;
/// Mbit/s from (seconds, bytes) snapshots, leaving out the first part while the connections speed up.
///
/// Like the common speed tests, it splits the run into short readings and leaves out the slowest 30% and the fastest
/// 10%: on Wi-Fi or a phone the line stalls for a moment now and then, and a plain average would show those stalls,
/// not the speed of the line.
fn rate(points: &[(f32, u64)]) -> Option<f32> {
    let (last, earlier) = points.split_last()?;
    let skip = (last.0 * 0.25).min(2.0);
    // a very fast line can finish within one step: then count from the start
    let first = *earlier.iter().find(|p| p.0 >= skip).or(earlier.first())?;
    if last.0 <= first.0 || last.1 <= first.1 { return None; }
    let mut parts = vec![];
    let mut from = first;
    for p in points.iter().filter(|p| p.0 > first.0) {
        if p.0 - from.0 >= WINDOW - 0.01 { parts.push(mbit(from, *p)); from = *p; }
    }
    if parts.len() < 5 { return Some(mbit(first, *last)); }
    parts.sort_by(f32::total_cmp);
    let n = parts.len();
    let kept = &parts[n * 3 / 10..n - n / 10];
    Some(kept.iter().sum::<f32>() / kept.len() as f32)
}

/// One direction. Streams run detached: a stalled connection can't hold up cancelling.
fn transfer(url: &'static str, upload: bool, limit: Option<u64>, cancel: &Cancel, out: &Mutex<Speed>) -> Result<(f32, Option<f32>), String> {
    let t = Arc::new(Transfer { bytes: AtomicU64::new(0), stop: AtomicBool::new(false), failed: AtomicUsize::new(0), error: Mutex::new(None) });
    for i in 0..STREAMS {
        let t = t.clone();
        std::thread::spawn(move || if let Err(e) = stream(url, upload, 0x9E37_79B9 ^ (i as u32 + 1), &t) { *lock(&t.error) = Some(e); t.failed.fetch_add(1, Ordering::Relaxed); });
    }
    let pings = Arc::new(Mutex::new(vec![]));
    {
        let (t, pings) = (t.clone(), pings.clone());
        std::thread::spawn(move || while !t.stop.load(Ordering::Relaxed) {
            if let Some(ms) = icmp(LOAD_PING, TIMEOUT) { lock(&pings).push(ms); }
            std::thread::sleep(Duration::from_millis(200));
        });
    }
    let start = Instant::now();
    let base = lock(out).bytes;
    let mut points = vec![(0.0, 0)];
    let done = loop {
        if !cancel.wait_until(Instant::now() + Duration::from_millis(100)) { break false; }
        let (now, bytes) = (start.elapsed().as_secs_f32(), t.bytes.load(Ordering::Relaxed));
        points.push((now, bytes));
        let mut o = lock(out);
        o.bytes = base + bytes;
        // the figure counted the same way as the result, so the end doesn't jump away from what was shown
        o.live_mbps = rate(&points).unwrap_or(0.0);
        o.frac = (now / PHASE.as_secs_f32()).max(limit.map_or(0.0, |l| bytes as f32 / l as f32)).min(1.0);
        if o.frac >= 1.0 || t.failed.load(Ordering::Relaxed) == STREAMS { break true; }
    };
    t.stop.store(true, Ordering::Relaxed);
    if !done { return Err("cancelled".into()); }
    let loaded = { let p = lock(&pings); median(&p) };
    match rate(&points) {
        Some(r) if t.failed.load(Ordering::Relaxed) < STREAMS => Ok((r, loaded)),
        _ => Err(lock(&t.error).clone().unwrap_or_else(|| "connect".into())),
    }
}

pub fn start_speed(server: &'static Server, saving: bool, cancel: Cancel) -> Arc<Mutex<Speed>> {
    let out = Arc::new(Mutex::new(Speed::default()));
    let shared = out.clone();
    std::thread::spawn(move || {
        let out = &shared;
        let mut idle = vec![];
        for i in 0..10 {
            if !cancel.wait_until(Instant::now() + Duration::from_millis(150)) { break; }
            idle.extend(icmp(LOAD_PING, TIMEOUT));
            lock(out).frac = (i + 1) as f32 / 10.0;
        }
        lock(out).idle_ms = median(&idle);
        // test hook: NEXUS_TEST_SPEED_BYTES lowers the amount of data per direction
        let small = std::env::var("NEXUS_TEST_SPEED_BYTES").ok().and_then(|v| v.parse().ok());
        let limit = small.or(saving.then_some(SAVING_BYTES));
        let run = |phase: Phase, url, upload| -> Result<(), String> {
            { let mut o = lock(out); o.phase = phase; o.frac = 0.0; o.live_mbps = 0.0; }
            let (mbps, ms) = transfer(url, upload, limit, &cancel, out)?;
            let mut o = lock(out);
            if upload { o.up_mbps = Some(mbps); o.up_ms = ms; } else { o.down_mbps = Some(mbps); o.down_ms = ms; }
            Ok(())
        };
        let r = run(Phase::Download, server.down, false).and_then(|_| run(Phase::Upload, server.up, true));
        let mut o = lock(out);
        o.error = r.err();
        o.phase = Phase::Finished;
    });
    out
}

// ───────────────────────────── history and export ─────────────────────────────
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StabilityResult {
    pub target: String,
    pub interval_ms: u32,
    pub stats: Stats,
    pub router: Option<Stats>,
    /// Milliseconds per probe; `null` = no reply.
    pub samples: Vec<Option<f32>>,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeedResult {
    pub server: String,
    pub saving_mode: bool,
    pub down_mbps: Option<f32>,
    pub up_mbps: Option<f32>,
    pub idle_ms: Option<f32>,
    pub down_ms: Option<f32>,
    pub up_ms: Option<f32>,
}
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub at: String,
    pub adapter: String,
    pub dns: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stability: Option<StabilityResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<SpeedResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<GameResult>,
    /// Results of the test build that only knew FACEIT; `load_history` turns them into `game`.
    #[serde(default, skip_serializing, rename = "faceit")]
    pub old_faceit: Option<Vec<crate::gameping::RegionResult>>,
}

// "test everything" adds one entry per game
const KEEP: usize = 100;
pub fn history_path() -> PathBuf { crate::install::app_data_dir().join("nettests.json") }

/// Newest first. A damaged file is set aside, not overwritten.
pub fn load_history(path: &Path) -> Vec<Record> {
    let Ok(text) = std::fs::read_to_string(path) else { return vec![] };
    let mut list: Vec<Record> = serde_json::from_str(&text).unwrap_or_else(|_| { let _ = std::fs::rename(path, path.with_extension("bad.json")); vec![] });
    for r in &mut list { if let Some(regions) = r.old_faceit.take() { r.game = Some(GameResult { game_id: "faceit".into(), game: "FACEIT".into(), regions }); } }
    list
}
pub fn save_history(path: &Path, list: &mut Vec<Record>) -> Result<(), String> {
    list.truncate(KEEP);
    crate::tweaks::state::write_atomic(path, &serde_json::to_string(list).map_err(|e| e.to_string())?)
}

fn ms(v: Option<f32>) -> String { v.map_or("—".into(), |v| format!("{v:.1}")) }

/// Short plain-text summary for the clipboard.
pub fn summary(r: &Record, en: bool) -> String {
    let t = |pl: &'static str, e: &'static str| if en { e } else { pl };
    let mut o = format!("NEXUS Optimizer, {}\n{}: {}\nDNS: {}\n", r.at, t("Karta sieciowa", "Network adapter"), r.adapter, r.dns);
    if let Some(s) = &r.stability {
        let x = &s.stats;
        o += &format!("{}: {}\nPing: {} {} / min {} / max {} ms\nJitter: {} ms\n{}: {:.1}% ({}/{})\n{} {SPIKE_MS:.0} ms: {}\n{}\n", t("Cel", "Target"), s.target, t("średni", "avg"), ms(x.avg_ms), ms(x.min_ms), ms(x.max_ms), ms(x.jitter_ms), t("Straty", "Loss"), x.loss_percent, x.sent - x.received, x.sent, t("Skoki powyżej", "Spikes over"), x.spikes, verdict(x).title(en));
    }
    if let Some(s) = &r.speed {
        o += &format!("{}: {}\n{}: {} Mb/s\n{}: {} Mb/s\nPing: {} ms, {}: {} / {} ms\n", t("Serwer", "Server"), s.server, t("Pobieranie", "Download"), ms(s.down_mbps), t("Wysyłanie", "Upload"), ms(s.up_mbps), ms(s.idle_ms), t("pod obciążeniem", "under load"), ms(s.down_ms), ms(s.up_ms));
    }
    if let Some(g) = &r.game {
        o += &format!("{} ({})\n", g.game, t("ping orientacyjny", "approximate ping"));
        for x in &g.regions { o += &format!("{}: {} ms, jitter {} ms, {} {:.0}%\n", x.name, ms(x.median_ms), ms(x.jitter_ms), t("straty", "loss"), x.loss_percent); }
    }
    o
}

/// Every probe on its own line; speed results as name/value pairs. UTF-8 with BOM for Excel.
pub fn csv(r: &Record) -> String {
    let cell = |v: &str| format!("\"{}\"", v.replace('"', "\"\""));
    let num = |v: Option<f32>| v.map_or(String::new(), |v| format!("{v:.2}"));
    let mut o = format!("\u{feff}time_utc;{}\r\nadapter;{}\r\ndns;{}\r\n", r.at, cell(&r.adapter), cell(&r.dns));
    if let Some(s) = &r.speed {
        o += &format!("server;{}\r\ndownload_mbps;{}\r\nupload_mbps;{}\r\nping_idle_ms;{}\r\nping_download_ms;{}\r\nping_upload_ms;{}\r\n", cell(&s.server), num(s.down_mbps), num(s.up_mbps), num(s.idle_ms), num(s.down_ms), num(s.up_ms));
    }
    if let Some(g) = &r.game {
        o += &format!("game;{}\r\n", cell(&g.game));
        o += "\r\nregion;median_ms;min_ms;max_ms;jitter_ms;loss_percent;connection_score;method\r\n";
        for x in &g.regions { o += &format!("{};{};{};{};{};{:.0};{};{}\r\n", cell(&x.name), num(x.median_ms), num(x.min_ms), num(x.max_ms), num(x.jitter_ms), x.loss_percent, x.connection_score.map_or(String::new(), |s| s.to_string()), x.method.map_or(String::new(), |m| format!("{m:?}").to_lowercase())); }
    }
    if let Some(s) = &r.stability {
        let x = &s.stats;
        o += &format!("target;{}\r\nloss_percent;{:.2}\r\navg_ms;{}\r\nmin_ms;{}\r\nmax_ms;{}\r\njitter_ms;{}\r\nspikes;{}\r\n\r\nsecond;ping_ms;lost\r\n", cell(&s.target), x.loss_percent, num(x.avg_ms), num(x.min_ms), num(x.max_ms), num(x.jitter_ms), x.spikes);
        for (i, v) in s.samples.iter().enumerate() { o += &format!("{:.1};{};{}\r\n", i as f32 * s.interval_ms as f32 / 1000.0, num(*v), u8::from(v.is_none())); }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use Probe::{Lost, Reply, Waiting};

    #[test]
    fn game_results_in_history() {
        let p = std::env::temp_dir().join(format!("nexus-hist-{}.json", std::process::id()));
        let region = r#"{"id":"warsaw","name":"Polska (Warszawa)","medianMs":35.0,"minMs":30.0,"maxMs":40.0,"jitterMs":2.0,"lossPercent":0.0,"connectionScore":88,"method":"tcp"}"#;
        std::fs::write(&p, format!(r#"[{{"at":"2026-12-20T01:42:23Z","adapter":"E","dns":"D","faceit":[{region}]}}]"#)).unwrap();
        let mut list = load_history(&p);
        assert_eq!(list[0].game.as_ref().map(|g| (g.game.as_str(), g.regions.len())), Some(("FACEIT", 1)));
        save_history(&p, &mut list).unwrap();
        assert!(!std::fs::read_to_string(&p).unwrap().contains("\"faceit\":["));
        assert_eq!(load_history(&p), list);
        assert!(csv(&list[0]).contains("game;\"FACEIT\"") && csv(&list[0]).contains("\"Polska (Warszawa)\";35.00") && summary(&list[0], false).contains("FACEIT (ping"));
        std::fs::remove_file(&p).unwrap();
    }

    #[test]
    fn statistics() {
        let s = stats(&[Reply(20.0), Reply(30.0), Lost, Lost, Reply(150.0), Reply(140.0), Waiting]);
        assert_eq!((s.sent, s.received, s.spikes, s.longest_lost_run, s.lost_in_row), (6, 4, 2, 2, 0));
        assert!((s.loss_percent - 33.333).abs() < 0.01);
        assert_eq!((s.avg_ms, s.min_ms, s.max_ms, s.current_ms), (Some(85.0), Some(20.0), Some(150.0), Some(140.0)));
        assert_eq!(s.jitter_ms, Some(10.0)); // 20→30 and 150→140; nothing is compared across the gap
        assert_eq!(stats(&[]), Stats::default());
    }

    #[test]
    fn verdicts() {
        let run = |f: &dyn Fn(usize) -> Probe| verdict(&stats(&(0..120).map(f).collect::<Vec<_>>()));
        assert_eq!(run(&|_| Reply(20.0)), Verdict::Stable);
        assert_eq!(run(&|i| if i == 5 { Lost } else { Reply(20.0) }), Verdict::Stable); // 1 of 120
        assert_eq!(run(&|i| if i % 40 == 0 { Lost } else { Reply(20.0) }), Verdict::Loss);
        assert_eq!(run(&|i| Reply(if i % 2 == 0 { 20.0 } else { 60.0 })), Verdict::Unsteady);
        assert_eq!(run(&|_| Reply(140.0)), Verdict::HighPing); // steady but far away, not "unsteady"
        assert_eq!(run(&|_| Lost), Verdict::NoReply);
        assert_eq!(verdict(&stats(&[Reply(1.0); 5])), Verdict::TooShort);
    }

    fn run(ping: Ping, probes: usize, interval: u64, timeout: u64, stop_after: Option<u64>) -> (Stability, Duration) {
        let (cancel, out) = (Cancel::default(), Arc::new(Mutex::new(Stability::default())));
        if let Some(ms) = stop_after { let c = cancel.clone(); std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(ms)); c.cancel(); }); }
        let t = Instant::now();
        probe_loop(ping, None, probes, Duration::from_millis(interval), Duration::from_millis(timeout), &cancel, &out);
        let r = lock(&out).clone();
        (r, t.elapsed())
    }

    #[test]
    fn lost_packets_do_not_slow_the_run_down() {
        // every probe takes the full 200 ms timeout, yet 20 probes at 10 ms finish on schedule
        let (r, took) = run(Arc::new(|t| { std::thread::sleep(t); None }), 20, 10, 200, None);
        assert_eq!(r.samples, vec![Lost; 20]);
        assert!(r.done && took < Duration::from_millis(1500), "{took:?}");
    }

    #[test]
    fn cancelling_stops_quickly_and_does_not_invent_losses() {
        let (r, took) = run(Arc::new(|_| { std::thread::sleep(Duration::from_millis(400)); Some(5.0) }), 1000, 20, 5000, Some(150));
        assert!(r.done && took < Duration::from_millis(600), "{took:?}");
        assert_eq!(stats(&r.samples).loss_percent, 0.0);
    }

    /// Minimal HTTP server: endless download for GET, reads and confirms POST bodies.
    fn http() -> &'static str {
        use std::io::{BufRead, BufReader, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", l.local_addr().unwrap());
        std::thread::spawn(move || for c in l.incoming().flatten() {
            std::thread::spawn(move || {
                let mut w = c.try_clone().unwrap();
                let mut r = BufReader::new(c);
                loop {
                    let (mut first, mut len) = (String::new(), 0u64);
                    if r.read_line(&mut first).unwrap_or(0) == 0 { return; }
                    loop { let mut h = String::new(); if r.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" { break; }
                        if let Some(v) = h.to_lowercase().strip_prefix("content-length:") { len = v.trim().parse().unwrap(); } }
                    if first.starts_with("GET") {
                        let _ = write!(w, "HTTP/1.1 200 OK\r\nContent-Length: 25000000\r\n\r\n");
                        for _ in 0..1000 { std::thread::sleep(Duration::from_millis(5)); if w.write_all(&[7u8; 25000]).is_err() { return; } }
                    } else {
                        if std::io::copy(&mut (&mut r).take(len), &mut std::io::sink()).unwrap_or(0) < len { return; }
                        let _ = write!(w, "HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n");
                    }
                }
            });
        });
        Box::leak(url.into_boxed_str())
    }

    #[test]
    fn transfers_both_ways_and_reports_failures() {
        let (url, out, c) = (http(), Mutex::new(Speed::default()), Cancel::default());
        let (down, _) = transfer(url, false, Some(20_000_000), &c, &out).unwrap();
        // the server paces each of 6 streams at 25 kB per 5 ms or slower: at most 240 Mbit/s
        assert!(down > 20.0 && down < 260.0, "{down}");
        let (up, _) = transfer(url, true, Some(60_000_000), &c, &out).unwrap();
        assert!(up > 50.0, "{up}");
        assert!(lock(&out).bytes >= 80_000_000);
        // nobody listens here: a quick, clear error instead of a zero
        let t = Instant::now();
        assert_eq!(transfer("http://127.0.0.1:9/", false, None, &c, &out).unwrap_err(), "connect");
        assert!(t.elapsed() < Duration::from_secs(8));
        // cancelling returns at once
        let (c2, t) = (Cancel::default(), Instant::now());
        let later = c2.clone();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(300)); later.cancel(); });
        assert_eq!(transfer(url, false, None, &c2, &out).unwrap_err(), "cancelled");
        assert!(t.elapsed() < Duration::from_millis(900));
    }

    #[test]
    fn rate_skips_the_ramp_up() {
        // 1 MB/s in the first two seconds, then 10 MB/s
        let p: Vec<(f32, u64)> = (0..=100).map(|i| { let t = i as f32 / 10.0; (t, if t <= 2.0 { (t * 1e6) as u64 } else { (2e6 + (t - 2.0) * 10e6) as u64 }) }).collect();
        assert!((rate(&p).unwrap() - 80.0).abs() < 1.0);
        assert_eq!(rate(&[(0.0, 0), (1.0, 0)]), None);
        assert_eq!(rate(&[(0.0, 0), (0.1, 12_500_000)]).map(|r| r.round()), Some(1000.0));
    }

    #[test]
    fn short_stalls_do_not_sink_the_result() {
        // 25 MB/s (200 Mbit/s), but every fifth half-second the line stalls; a plain average says 160
        let mut p = vec![(0.0f32, 0u64)];
        for i in 1..=100 { let t = i as f32 / 10.0; let stalled = (i - 1) / 5 % 5 == 4; p.push((t, p[i - 1].1 + if stalled { 0 } else { 2_500_000 })); }
        let r = rate(&p).unwrap();
        assert!((r - 200.0).abs() < 1.0, "{r}");
        // a line that really is slow stays slow
        let slow: Vec<(f32, u64)> = (0..=100).map(|i| (i as f32 / 10.0, i as u64 * 75_000)).collect();
        assert!((rate(&slow).unwrap() - 6.0).abs() < 0.1);
    }

    #[test]
    fn load_ping_comparison() {
        assert_eq!(bufferbloat(Some(20.0), Some(50.0), Some(120.0)), Some(100.0));
        assert_eq!(bufferbloat(Some(20.0), Some(15.0), None), Some(0.0));
        assert_eq!(bufferbloat(None, Some(50.0), None), None);
    }

    #[test]
    fn history_and_export() {
        let samples = [Reply(10.0), Lost, Reply(12.5)];
        let r = Record { at: "2026-12-20T10:00:00Z".into(), adapter: "Ethernet; \"2\"".into(), dns: "Quad9".into(), speed: None, game: None, old_faceit: None, stability: Some(StabilityResult { target: "1.1.1.1".into(), interval_ms: 500, stats: stats(&samples), router: None, samples: vec![Some(10.0), None, Some(12.5)] }) };
        let c = csv(&r);
        assert!(c.contains("adapter;\"Ethernet; \"\"2\"\"\"") && c.ends_with("second;ping_ms;lost\r\n0.0;10.00;0\r\n0.5;;1\r\n1.0;12.50;0\r\n"));
        assert!(summary(&r, false).contains("Straty: 33.3% (1/3)"));
        let p = std::env::temp_dir().join(format!("nexus-net-{}.json", std::process::id()));
        let mut l = vec![r.clone(); KEEP + 10];
        save_history(&p, &mut l).unwrap();
        assert_eq!(load_history(&p), vec![r; KEEP]);
        std::fs::write(&p, "broken").unwrap();
        assert!(load_history(&p).is_empty() && p.with_extension("bad.json").exists());
        std::fs::remove_file(p.with_extension("bad.json")).unwrap();
    }

    #[test]
    fn loopback_answers_and_hosts_resolve() {
        assert!(icmp(Ipv4Addr::LOCALHOST, TIMEOUT).is_some_and(|ms| ms < 500.0));
        assert_eq!(resolve(" 8.8.8.8 "), Some(Ipv4Addr::new(8, 8, 8, 8)));
        assert!(resolve("").is_none() && resolve("0.0.0.0").is_none());
    }
}
