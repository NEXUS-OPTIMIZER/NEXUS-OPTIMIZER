//! Power limit, clock offsets and the clock ceiling of an NVIDIA card through NVML, the library of its driver.
//!
//! A higher offset with a ceiling makes the card reach the same clock at a lower voltage: that is undervolting.
//! Everything here is gone after a restart, so a bad value cannot stay. [`start`] looks for good values by itself:
//! it raises the offset in small steps and checks each one with the error-finding load from [`crate::stress`].
use crate::{agent::{self, Ask}, stress};
use serde::{Deserialize, Serialize};
use std::{ffi::{c_char, c_void, CStr}, path::PathBuf, sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex, MutexGuard}, time::Duration};

// ───────────────────────────── NVML ─────────────────────────────

type Device = *mut c_void;
#[repr(C)]
struct ClockOffset { version: u32, kind: i32, pstate: i32, offset: i32, min: i32, max: i32 }
const CORE: i32 = 0;
const MEMORY: i32 = 2;

pub(crate) struct Nvml { lib: *mut c_void, pub(crate) device: Device }
impl Nvml {
    pub(crate) fn open() -> Result<Nvml, String> {
        use windows_sys::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
        let name: Vec<u16> = "nvml.dll\0".encode_utf16().collect();
        // SAFETY: loaded only from System32, where the driver puts it.
        let lib = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
        if lib.is_null() { return Err("Nie znaleziono sterownika NVIDIA.".into()); }
        let mut n = Nvml { lib, device: std::ptr::null_mut() };
        // SAFETY: signatures from NVIDIA's nvml.h.
        unsafe {
            check("nvmlInit", n.get::<unsafe extern "C" fn() -> i32>(b"nvmlInit_v2\0")?())?;
            let f: unsafe extern "C" fn(u32, *mut Device) -> i32 = n.get(b"nvmlDeviceGetHandleByIndex_v2\0")?;
            check("nvmlDeviceGetHandleByIndex", f(0, &mut n.device))?;
        }
        Ok(n)
    }
    /// A function of the library. `T` must be its exact type.
    pub(crate) unsafe fn get<T: Copy>(&self, name: &[u8]) -> Result<T, String> {
        assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<usize>());
        // SAFETY: the name is NUL-terminated; the caller vouches for the type.
        match unsafe { windows_sys::Win32::System::LibraryLoader::GetProcAddress(self.lib, name.as_ptr()) } {
            Some(f) => Ok(unsafe { std::mem::transmute_copy(&f) }),
            None => Err("Ten sterownik NVIDIA jest za stary. Zaktualizuj go.".into()),
        }
    }
    pub(crate) fn number(&self, name: &[u8]) -> Option<u32> {
        let mut v = 0;
        // SAFETY: all functions used here take the device and one number to fill.
        unsafe { (self.get::<unsafe extern "C" fn(Device, *mut u32) -> i32>(name).ok()?(self.device, &mut v) == 0).then_some(v) }
    }
    fn offset(&self, kind: i32) -> Option<Range> {
        let mut o = ClockOffset { version: std::mem::size_of::<ClockOffset>() as u32 | 1 << 24, kind, pstate: 0, offset: 0, min: 0, max: 0 };
        // SAFETY: the structure carries its version and size.
        unsafe { (self.get::<unsafe extern "C" fn(Device, *mut ClockOffset) -> i32>(b"nvmlDeviceGetClockOffsets\0").ok()?(self.device, &mut o) == 0).then_some(Range { now: o.offset, min: o.min, max: o.max }) }
    }
    fn set_offset(&self, kind: i32, offset: i32) -> Result<(), String> {
        let mut o = ClockOffset { version: std::mem::size_of::<ClockOffset>() as u32 | 1 << 24, kind, pstate: 0, offset, min: 0, max: 0 };
        // SAFETY: as above.
        unsafe { check("nvmlDeviceSetClockOffsets", self.get::<unsafe extern "C" fn(Device, *mut ClockOffset) -> i32>(b"nvmlDeviceSetClockOffsets\0")?(self.device, &mut o)) }
    }
}
impl Drop for Nvml {
    fn drop(&mut self) {
        // SAFETY: matches the successful or failed init; the library stays loaded.
        unsafe { if let Ok(f) = self.get::<unsafe extern "C" fn() -> i32>(b"nvmlShutdown\0") { f(); } }
    }
}
pub(crate) fn check(what: &str, code: i32) -> Result<(), String> {
    match code {
        0 => Ok(()),
        3 => Err("Ta karta nie pozwala na tę zmianę.".into()),
        4 => Err("Zmiana wymaga uprawnień administratora.".into()),
        c => Err(format!("{what}: {c}")),
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Range { pub now: i32, pub min: i32, pub max: i32 }
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Card { pub name: String, /** Watts. */ pub power: Range, pub power_default: i32, pub core: Option<Range>, pub memory: Option<Range>, pub max_clock: Option<u32> }

/// The card and its present settings. Reading needs no special rights.
pub fn read() -> Result<Card, String> {
    let n = Nvml::open()?;
    let mut name = [0 as c_char; 96];
    let (mut min, mut max) = (0u32, 0u32);
    // SAFETY: the buffer length is passed; signatures from nvml.h.
    unsafe {
        check("nvmlDeviceGetName", n.get::<unsafe extern "C" fn(Device, *mut c_char, u32) -> i32>(b"nvmlDeviceGetName\0")?(n.device, name.as_mut_ptr(), 96))?;
        check("nvmlDeviceGetPowerManagementLimitConstraints", n.get::<unsafe extern "C" fn(Device, *mut u32, *mut u32) -> i32>(b"nvmlDeviceGetPowerManagementLimitConstraints\0")?(n.device, &mut min, &mut max))?;
    }
    let watts = |v: u32| (v / 1000) as i32;
    let mut clock = 0;
    // SAFETY: device, clock kind, number to fill.
    let max_clock = unsafe { n.get::<unsafe extern "C" fn(Device, i32, *mut u32) -> i32>(b"nvmlDeviceGetMaxClockInfo\0").is_ok_and(|f| f(n.device, CORE, &mut clock) == 0) }.then_some(clock);
    Ok(Card {
        // SAFETY: NVML terminates the name.
        name: unsafe { CStr::from_ptr(name.as_ptr()) }.to_string_lossy().into_owned(),
        power: Range { now: watts(n.number(b"nvmlDeviceGetPowerManagementLimit\0").ok_or("Karta nie podaje limitu mocy.")?), min: watts(min), max: watts(max) },
        power_default: watts(n.number(b"nvmlDeviceGetPowerManagementDefaultLimit\0").unwrap_or(0)),
        core: n.offset(CORE), memory: n.offset(MEMORY), max_clock,
    })
}

/// What to set; `None` leaves a value alone.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Change { /** Watts. */ pub power: Option<i32>, /** MHz. */ pub core: Option<i32>, pub memory: Option<i32>, /** Highest clock in MHz; 0 removes the ceiling. */ pub ceiling: Option<u32> }

/// Never further than this, whatever the driver would accept.
const MAX_CORE: i32 = 400;
const MAX_MEMORY: i32 = 2000;

/// Checks a change against the driver's limits and ours.
fn allowed(c: &Change, card: &Card) -> Result<(), String> {
    let inside = |v: Option<i32>, r: Option<Range>, max: i32| match (v, r) { (None | Some(0), _) => true, (Some(v), Some(r)) => v >= r.min.max(-max) && v <= r.max.min(max), _ => false };
    if c.power.is_some_and(|p| p < card.power.min || p > card.power.max) || !inside(c.core, card.core, MAX_CORE) || !inside(c.memory, card.memory, MAX_MEMORY)
        || c.ceiling.is_some_and(|v| v != 0 && (v < 500 || card.max_clock.is_some_and(|m| v > m + MAX_CORE as u32))) { return Err("Wartość poza zakresem tej karty.".into()); }
    Ok(())
}

/// Sets and verifies. Needs administrator rights, so it runs in the helper (see [`agent`]).
pub fn apply(c: &Change) -> Result<(), String> {
    allowed(c, &read()?)?;
    let n = Nvml::open()?;
    // SAFETY: signatures from nvml.h; values were checked above.
    unsafe {
        if let Some(p) = c.power { check("nvmlDeviceSetPowerManagementLimit", n.get::<unsafe extern "C" fn(Device, u32) -> i32>(b"nvmlDeviceSetPowerManagementLimit\0")?(n.device, p as u32 * 1000))?; }
        match c.ceiling {
            Some(0) => check("nvmlDeviceResetGpuLockedClocks", n.get::<unsafe extern "C" fn(Device) -> i32>(b"nvmlDeviceResetGpuLockedClocks\0")?(n.device))?,
            Some(v) => check("nvmlDeviceSetGpuLockedClocks", n.get::<unsafe extern "C" fn(Device, u32, u32) -> i32>(b"nvmlDeviceSetGpuLockedClocks\0")?(n.device, 210, v))?,
            None => {}
        }
    }
    if let Some(v) = c.core { n.set_offset(CORE, v)?; }
    if let Some(v) = c.memory { n.set_offset(MEMORY, v)?; }
    let now = read()?;
    let same = |want: Option<i32>, got: Option<i32>| want.is_none_or(|w| got == Some(w));
    if !same(c.power, Some(now.power.now)) || !same(c.core, now.core.map(|r| r.now)) || !same(c.memory, now.memory.map(|r| r.now)) { return Err("Karta nie potwierdziła zmiany.".into()); }
    Ok(())
}
/// The present state as a change that brings it back. A ceiling cannot be read, so it is simply removed.
pub fn current() -> Result<Change, String> {
    let c = read()?;
    Ok(Change { power: Some(c.power.now), core: c.core.map(|r| r.now), memory: c.memory.map(|r| r.now), ceiling: Some(0) })
}
/// Factory settings.
pub fn stock(card: &Card) -> Change { Change { power: Some(card.power_default), core: card.core.map(|_| 0), memory: card.memory.map(|_| 0), ceiling: Some(0) } }

// ───────────────────────────── what was found, and what froze the computer ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Goal { /** Same games, less heat and noise. */ Quiet, /** More frames, more heat. */ Faster }

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reading { pub watts: f32, pub temp: f32, pub mhz: f32, /** Work done per second, only for comparing. */ pub speed: f32 }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Found { pub at: String, pub card: String, pub goal: Goal, pub change: Change, pub before: Reading, pub after: Reading }

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub found: Option<Found>,
    /// Present while a step is tested. Still there at the next start means the computer froze on it.
    #[serde(default)]
    trying: Option<(i32, i32)>,
    /// Core offset that froze the computer once; later searches stay below it.
    #[serde(default)]
    pub froze_at: Option<i32>,
}
fn file() -> PathBuf { crate::install::app_data_dir().join("gpu-tuning.json") }
pub fn load() -> Memory { std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
pub fn save(m: &Memory) -> Result<(), String> {
    std::fs::create_dir_all(crate::install::app_data_dir()).map_err(|e| e.to_string())?;
    let mut f = std::fs::File::create(file()).map_err(|e| e.to_string())?;
    // on the disk before the step starts: a freeze would lose it otherwise
    std::io::Write::write_all(&mut f, serde_json::to_string(m).map_err(|e| e.to_string())?.as_bytes()).and_then(|_| f.sync_all()).map_err(|e| e.to_string())
}
impl Memory {
    /// Turns a step that never finished into a limit for next time.
    fn settle(&mut self) -> Option<i32> {
        let (core, _) = self.trying.take()?;
        if core > 0 { self.froze_at = Some(self.froze_at.map_or(core, |f| f.min(core))); }
        Some(core)
    }
}
/// At startup: the offset that froze the computer, if the last search ended that way.
pub fn take_freeze() -> Option<i32> {
    let mut m = load();
    let v = m.settle()?;
    let _ = save(&m);
    Some(v)
}

// ───────────────────────────── the search ─────────────────────────────

const CORE_STEP: i32 = 30;
const CORE_START: i32 = 60;
const CORE_END: i32 = 300;
/// Distance kept from the last step that passed.
const MARGIN: i32 = 45;
const MEMORY_STEP: i32 = 500;
const MEMORY_END: i32 = 1500;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Stage { #[default] Baseline, Core, Memory, Final }
#[derive(Clone, Default)]
pub struct Progress {
    pub stage: Stage,
    /// The change being tested and the ones already tested, with the outcome.
    pub now: Change,
    pub tried: Vec<(Change, bool)>,
    pub before: Option<Reading>,
    pub end: Option<Result<Found, String>>,
}
pub struct Search { stop: AtomicBool, progress: Mutex<Progress>, /** The load running now, for the charts. */ pub load: Mutex<Option<Arc<stress::Shared>>> }
impl Search {
    pub fn stop(&self) { self.stop.store(true, Ordering::Relaxed); if let Some(l) = lock(&self.load).as_ref() { l.stop(); } }
    pub fn get(&self) -> Progress { lock(&self.progress).clone() }
    fn stopped(&self) -> Result<(), String> { if self.stop.load(Ordering::Relaxed) { Err(STOPPED.into()) } else { Ok(()) } }
}
pub const STOPPED: &str = "Przerwano. Przywrócono poprzednie ustawienia karty.";
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

/// What the search needs from the outside, so that it can be tested without a card.
trait Bench { fn set(&self, c: &Change) -> Result<(), String>; /** Runs a load; `None` means errors were found. */ fn run(&self, light: bool, vram: bool, seconds: u64) -> Result<Option<Reading>, String>; fn note(&self, trying: Option<(i32, i32)>); }

/// Highest passing value from `steps`, testing one after another until the first failure.
fn climb(steps: impl Iterator<Item = i32>, mut passes: impl FnMut(i32) -> Result<bool, String>) -> Result<i32, String> {
    let mut best = 0;
    for v in steps { if !passes(v)? { break; } best = v; }
    Ok(best)
}

fn search(goal: Goal, card: &Card, froze_at: Option<i32>, b: &dyn Bench, s: &Search) -> Result<(Change, Reading, Reading), String> {
    let step = |stage: Stage, now: Change| { let mut p = lock(&s.progress); p.stage = stage; p.now = now; };
    let full = |seconds: u64| -> Result<Option<Reading>, String> {
        let Some(hot) = b.run(false, false, seconds * 6 / 10)? else { return Ok(None) };
        s.stopped()?;
        // a light scene lets the clock go to the top, where too little voltage shows first
        Ok(b.run(true, false, seconds * 4 / 10)?.map(|_| hot))
    };
    let base = stock(card);
    step(Stage::Baseline, base);
    b.set(&base)?;
    let before = b.run(false, false, 25)?.ok_or("Karta robi błędy już na fabrycznych ustawieniach. Zrób test stabilności.")?;
    lock(&s.progress).before = Some(before);
    s.stopped()?;
    let mut best = base;
    match goal {
        // the ceiling is a little below the usual clock: there the voltage falls the most
        Goal::Quiet if before.mhz > 600.0 => best.ceiling = Some((before.mhz * 0.96 / 15.0) as u32 * 15),
        Goal::Quiet => return Err("Karta nie podała taktowania pod obciążeniem.".into()),
        Goal::Faster => best.power = Some(card.power.max),
    }
    let test = |stage: Stage, c: Change, vram: bool| -> Result<bool, String> {
        s.stopped()?;
        step(stage, c);
        b.note(Some((c.core.unwrap_or(0), c.memory.unwrap_or(0))));
        b.set(&c)?;
        let ok = if vram { b.run(false, true, 12)?.is_some() && full(12)?.is_some() } else { full(20)?.is_some() };
        s.stopped()?;
        b.note(None);
        lock(&s.progress).tried.push((c, ok));
        Ok(ok)
    };
    let top = card.core.map_or(0, |r| r.max).min(CORE_END).min(froze_at.map_or(i32::MAX, |f| f - CORE_STEP));
    let core = climb((CORE_START..=top).step_by(CORE_STEP as usize), |v| test(Stage::Core, Change { core: Some(v), ..best }, false))?;
    best.core = card.core.map(|_| (core - MARGIN).max(0));
    if goal == Goal::Faster {
        let top = card.memory.map_or(0, |r| r.max).min(MEMORY_END);
        let memory = climb((MEMORY_STEP..=top).step_by(MEMORY_STEP as usize), |v| test(Stage::Memory, Change { memory: Some(v), ..best }, true))?;
        // memory corrects its own errors by working slower, so half a step back
        best.memory = card.memory.map(|_| (memory - MEMORY_STEP / 2).max(0));
    }
    for _ in 0..3 {
        s.stopped()?;
        step(Stage::Final, best);
        b.note(Some((best.core.unwrap_or(0), best.memory.unwrap_or(0))));
        b.set(&best)?;
        let r = full(180)?;
        s.stopped()?;
        b.note(None);
        lock(&s.progress).tried.push((best, r.is_some()));
        if let Some(after) = r { return Ok((best, before, after)); }
        best.core = best.core.map(|c| (c - MARGIN).max(0));
        best.memory = best.memory.map(|c| (c - MEMORY_STEP).max(0));
    }
    Err("Nie znaleziono stabilnego ustawienia.".into())
}

struct Real<'a> { s: &'a Search, gpu: stress::gpu::Adapter }
impl Bench for Real<'_> {
    fn set(&self, c: &Change) -> Result<(), String> { agent::ask(Ask::Gpu(*c)) }
    fn run(&self, light: bool, vram: bool, seconds: u64) -> Result<Option<Reading>, String> {
        let test = if vram { stress::Test::Vram } else { stress::Test::Gpu };
        let load = stress::start(stress::Config { test, limit: Some(Duration::from_secs(seconds)), mode: stress::cpu::Mode::Small, isa: stress::cpu::Isa::Sse, gpu: Some(self.gpu.clone()), gpu_limit: 87.0, light });
        *lock(&self.s.load) = Some(load.clone());
        while load.live().end.is_none() { std::thread::sleep(Duration::from_millis(50)); }
        let l = load.live();
        match &l.end {
            Some(stress::End::Hot(t)) => return Err(format!("Karta doszła do {t:.0}°C. Sprawdź chłodzenie i spróbuj ponownie.")),
            Some(stress::End::NotStarted(e)) => return Err(e.clone()),
            Some(stress::End::Done) if l.found.is_empty() && l.logged.is_none_or(|(w, d)| w + d == 0) => {}
            Some(stress::End::Stopped) => return Ok(Some(Reading::default())),
            _ => return Ok(None),
        }
        // the second half, when the clock has settled
        let tail = &l.samples[l.samples.len() / 2..];
        let avg = |get: fn(&stress::Sample) -> f32| tail.iter().map(get).sum::<f32>() / tail.len().max(1) as f32;
        Ok(Some(Reading { watts: avg(|s| s.r.gpu_watts.unwrap_or(0.0)), temp: avg(|s| s.r.gpu_temp.unwrap_or(0.0)), mhz: avg(|s| s.r.gpu_mhz.unwrap_or(0.0)), speed: avg(|s| s.gpu_speed) }))
    }
    fn note(&self, trying: Option<(i32, i32)>) { let mut m = load(); m.trying = trying; let _ = save(&m); }
}

/// Starts the search. The card keeps what was found; after an error or a stop it goes back to how it was.
pub fn start(goal: Goal, gpu: stress::gpu::Adapter) -> Arc<Search> {
    let s = Arc::new(Search { stop: AtomicBool::new(false), progress: Mutex::default(), load: Mutex::new(None) });
    let me = s.clone();
    std::thread::spawn(move || {
        let run = || -> Result<Found, String> {
            let (card, before) = (read()?, current()?);
            if !gpu.name.contains(&card.name) && !card.name.contains(&gpu.name) { return Err("Nie znaleziono sterownika NVIDIA.".into()); }
            agent::ask(Ask::Hold(true))?;
            let r = search(goal, &card, load().froze_at, &Real { s: &me, gpu: gpu.clone() }, &me);
            let mut m = load();
            m.trying = None;
            let r = match r {
                Ok((change, b, a)) => { let f = Found { at: crate::tweaks::state::now(), card: card.name, goal, change, before: b, after: a }; m.found = Some(f.clone()); Ok(f) }
                Err(e) => agent::ask(Ask::Gpu(before)).and(Err(e)),
            };
            save(&m)?;
            agent::ask(Ask::Hold(false))?;
            r
        };
        let r = run();
        *lock(&me.load) = None;
        lock(&me.progress).end = Some(r);
    });
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    fn card() -> Card { Card { name: "X".into(), power: Range { now: 180, min: 150, max: 220 }, power_default: 180, core: Some(Range { now: 0, min: -1000, max: 1000 }), memory: Some(Range { now: 0, min: -2000, max: 6000 }), max_clock: Some(3000) } }
    /// A card that fails above the given offsets.
    struct Fake { core: i32, memory: i32, now: Cell<Change>, notes: RefCell<Vec<Option<(i32, i32)>>> }
    impl Bench for Fake {
        fn set(&self, c: &Change) -> Result<(), String> { allowed(c, &card())?; self.now.set(*c); Ok(()) }
        fn run(&self, _: bool, _: bool, _: u64) -> Result<Option<Reading>, String> { let c = self.now.get(); Ok((c.core.unwrap_or(0) <= self.core && c.memory.unwrap_or(0) <= self.memory).then_some(Reading { mhz: 2790.0, ..Default::default() })) }
        fn note(&self, t: Option<(i32, i32)>) { self.notes.borrow_mut().push(t); }
    }
    fn run(goal: Goal, core: i32, memory: i32, froze: Option<i32>) -> Result<Change, String> {
        let f = Fake { core, memory, now: Cell::new(Change::default()), notes: RefCell::default() };
        let s = Search { stop: AtomicBool::new(false), progress: Mutex::default(), load: Mutex::new(None) };
        let r = search(goal, &card(), froze, &f, &s).map(|r| r.0);
        assert!(f.notes.borrow().last().is_none_or(|n| n.is_none()), "nothing is left marked as running");
        r
    }

    #[test]
    fn search_stops_below_the_limit() {
        // 180 passes, 210 fails
        assert_eq!(run(Goal::Quiet, 200, 0, None).unwrap(), Change { power: Some(180), core: Some(135), memory: Some(0), ceiling: Some(2670) });
        assert_eq!(run(Goal::Faster, 200, 1100, None).unwrap(), Change { power: Some(220), core: Some(135), memory: Some(750), ceiling: Some(0) });
        // a card without any reserve stays at factory clocks, a generous one ends at our own limit
        assert_eq!(run(Goal::Quiet, 0, 0, None).unwrap().core, Some(0));
        assert_eq!(run(Goal::Quiet, 900, 0, None).unwrap().core, Some(255));
        // never again near an offset that froze the computer
        assert_eq!(run(Goal::Quiet, 900, 0, Some(150)).unwrap().core, Some(75));
        assert!(run(Goal::Quiet, -1, 0, None).is_err());
    }

    #[test]
    fn limits_are_checked() {
        let ok = |c: Change| allowed(&c, &card()).is_ok();
        assert!(ok(stock(&card())) && ok(Change { power: Some(150), core: Some(300), memory: Some(1500), ceiling: Some(2670) }));
        for bad in [Change { power: Some(140), ..Default::default() }, Change { power: Some(230), ..Default::default() }, Change { core: Some(500), ..Default::default() }, Change { memory: Some(3000), ..Default::default() }, Change { ceiling: Some(100), ..Default::default() }] { assert!(!ok(bad), "{bad:?}"); }
        assert!(allowed(&Change { core: Some(30), ..Default::default() }, &Card { core: None, ..card() }).is_err());
    }

    #[test]
    fn a_freeze_becomes_a_limit() {
        let mut m = Memory { trying: Some((210, 0)), froze_at: Some(240), ..Default::default() };
        assert_eq!((m.settle(), m.froze_at, m.settle()), (Some(210), Some(210), None));
    }

    /// Reads the real card, then writes its present values back: `cargo test --release -- --ignored --nocapture card_`
    #[test]
    #[ignore]
    fn card_is_readable() { println!("{:?}\n{:?}", read(), current()); }
}
