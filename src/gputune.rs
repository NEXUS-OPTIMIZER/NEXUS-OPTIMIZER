//! Power limit, clock offsets and the clock ceiling of an NVIDIA card through NVML, the library of its driver.
//!
//! A higher offset with a ceiling makes the card reach the same clock at a lower voltage: that is undervolting.
//! Everything here is gone after a restart, so a bad value cannot stay. [`start`] looks for good values by itself:
//! it raises the offset in small steps and checks each one with the error-finding load from [`crate::stress`].
//! No errors isn't enough: a card short of voltage may show a high clock and quietly do less work ("clock stretching"),
//! and memory pushed too far repeats its transfers. So each step must also do the work its clock promises.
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
        let new = unsafe { self.get::<unsafe extern "C" fn(Device, *mut ClockOffset) -> i32>(b"nvmlDeviceGetClockOffsets\0").is_ok_and(|f| f(self.device, &mut o) == 0) };
        if new { return Some(Range { now: o.offset, min: o.min, max: o.max }); }
        let names: [&[u8]; 2] = if kind == CORE { [b"nvmlDeviceGetGpcClkVfOffset\0", b"nvmlDeviceGetGpcClkMinMaxVfOffset\0"] } else { [b"nvmlDeviceGetMemClkVfOffset\0", b"nvmlDeviceGetMemClkMinMaxVfOffset\0"] };
        let (mut now, mut min, mut max) = (0, 0, 0);
        // SAFETY: signatures from nvml.h: one number, then two numbers to fill.
        unsafe {
            if self.get::<unsafe extern "C" fn(Device, *mut i32) -> i32>(names[0]).ok()?(self.device, &mut now) != 0 { return None; }
            if !self.get::<unsafe extern "C" fn(Device, *mut i32, *mut i32) -> i32>(names[1]).is_ok_and(|f| f(self.device, &mut min, &mut max) == 0) { (min, max) = (-300, if kind == CORE { 300 } else { 1500 }); }
        }
        Some(Range { now, min, max })
    }
    /// Sets an offset in one of the [`WAYS`] and returns the code.
    fn set_offset(&self, way: usize, kind: i32, offset: i32) -> i32 {
        match way {
            0 => {
                let mut o = ClockOffset { version: std::mem::size_of::<ClockOffset>() as u32 | 1 << 24, kind, pstate: 0, offset, min: 0, max: 0 };
                // SAFETY: the structure carries its version and size.
                unsafe { self.get::<unsafe extern "C" fn(Device, *mut ClockOffset) -> i32>(b"nvmlDeviceSetClockOffsets\0").map_or(MISSING, |f| f(self.device, &mut o)) }
            }
            1 => {
                let name: &[u8] = if kind == CORE { b"nvmlDeviceSetGpcClkVfOffset\0" } else { b"nvmlDeviceSetMemClkVfOffset\0" };
                // SAFETY: signature from nvml.h.
                unsafe { self.get::<unsafe extern "C" fn(Device, i32) -> i32>(name).map_or(MISSING, |f| f(self.device, offset)) }
            }
            _ => States::open().map_or(MISSING, |s| s.set(kind, offset)),
        }
    }
    fn set_power(&self, watts: i32) -> i32 {
        // SAFETY: signature from nvml.h; milliwatts.
        unsafe { self.get::<unsafe extern "C" fn(Device, u32) -> i32>(b"nvmlDeviceSetPowerManagementLimit\0").map_or(MISSING, |f| f(self.device, watts as u32 * 1000)) }
    }
    fn set_ceiling(&self, mhz: u32) -> i32 {
        // SAFETY: signatures from nvml.h.
        unsafe {
            if mhz == 0 { self.get::<unsafe extern "C" fn(Device) -> i32>(b"nvmlDeviceResetGpuLockedClocks\0").map_or(MISSING, |f| f(self.device)) }
            else { self.get::<unsafe extern "C" fn(Device, u32, u32) -> i32>(b"nvmlDeviceSetGpuLockedClocks\0").map_or(MISSING, |f| f(self.device, 210, mhz)) }
        }
    }
}
impl Drop for Nvml {
    fn drop(&mut self) {
        // SAFETY: matches the successful or failed init; the library stays loaded.
        unsafe { if let Ok(f) = self.get::<unsafe extern "C" fn() -> i32>(b"nvmlShutdown\0") { f(); } }
    }
}
/// NVML's current function, its older one, and NVAPI.
const WAYS: usize = 3;

/// The clock table of the card's performance states in NVAPI, the driver's other library. Some cards only follow this one.
struct States { query: unsafe extern "C" fn(u32) -> *const c_void, gpu: *mut c_void }
/// The table as 32-bit words: five of header, then 16 states of 114 words, then voltages.
type Table = [u32; 1854];
const TABLE_VERSION: u32 = std::mem::size_of::<Table>() as u32 | 2 << 16;
impl States {
    fn open() -> Option<States> {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
        let name: Vec<u16> = "nvapi64.dll\0".encode_utf16().collect();
        // SAFETY: loaded only from System32; signatures from NVIDIA's nvapi.h, the list has room for its 64 cards.
        unsafe {
            let lib = LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if lib.is_null() { return None; }
            let q = GetProcAddress(lib, c"nvapi_QueryInterface".as_ptr().cast())?;
            let mut s = States { query: std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "C" fn(u32) -> *const c_void>(q), gpu: std::ptr::null_mut() };
            if s.get::<unsafe extern "C" fn() -> i32>(0x0150_E828)?() != 0 { return None; }
            let (mut list, mut count) = ([std::ptr::null_mut::<c_void>(); 64], 0u32);
            if s.get::<unsafe extern "C" fn(*mut *mut c_void, *mut u32) -> i32>(0xE5AC_921F)?(list.as_mut_ptr(), &mut count) != 0 { return None; }
            // with more cards it isn't known which of them NVML means
            if count != 1 { return None; }
            s.gpu = list[0];
            Some(s)
        }
    }
    /// A function by its number. `T` must be its exact type.
    unsafe fn get<T: Copy>(&self, id: u32) -> Option<T> {
        assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<usize>());
        // SAFETY: the caller vouches for the number and the type.
        unsafe { let f = (self.query)(id); (!f.is_null()).then(|| std::mem::transmute_copy(&f)) }
    }
    fn offset(&self, kind: i32) -> Option<Range> {
        let mut t: Table = [0; 1854];
        t[0] = TABLE_VERSION;
        // SAFETY: the table carries its version and size.
        let code = unsafe { self.get::<unsafe extern "C" fn(*mut c_void, *mut Table) -> i32>(0x6FF8_1213)?(self.gpu, &mut t) };
        if code == 0 { table_offset(&t, kind) } else { None }
    }
    fn set(&self, kind: i32, offset: i32) -> i32 {
        let mut t = table_with(kind, offset);
        // SAFETY: as above; only the one clock of the one state named in the table is changed.
        unsafe { self.get::<unsafe extern "C" fn(*mut c_void, *mut Table) -> i32>(0x0F4D_AE6B).map_or(MISSING, |f| f(self.gpu, &mut t)) }
    }
}
/// NVAPI's number of the clock, and its kHz in one of NVML's MHz: NVML counts memory transfers, twice the clock.
fn domain(kind: i32) -> (u32, i32) { if kind == CORE { (0, 1000) } else { (4, 500) } }
fn table_offset(t: &Table, kind: i32) -> Option<Range> {
    let (id, unit) = domain(kind);
    let state = (0..(t[2] as usize).min(16)).map(|i| 5 + i * 114).find(|s| t[*s] == 0)?;
    let c = (0..(t[3] as usize).min(8)).map(|i| state + 2 + i * 11).find(|c| t[*c] == id && t[c + 2] & 1 == 1)?;
    let mhz = |w: usize| t[c + w] as i32 / unit;
    Some(Range { now: mhz(3), min: mhz(4), max: mhz(5) })
}
fn table_with(kind: i32, offset: i32) -> Table {
    let (id, unit) = domain(kind);
    let mut t: Table = [0; 1854];
    // one state (P0, the fastest) with one clock
    (t[0], t[2], t[3], t[7], t[10]) = (TABLE_VERSION, 1, 1, id, (offset * unit) as u32);
    t
}
/// Two libraries describe the same clock. One of them may not know what the other has set, so a raised offset wins.
fn both(nvml: Option<Range>, nvapi: Option<Range>) -> Option<Range> {
    match (nvml, nvapi) { (Some(a), Some(b)) if a.now == 0 && b.now != 0 => Some(Range { now: b.now, ..a }), (a, b) => a.or(b) }
}

/// NVML's own code for a function the driver doesn't have.
const MISSING: i32 = 13;
const NOT_SUPPORTED: i32 = 3;
pub(crate) fn check(what: &str, code: i32) -> Result<(), String> {
    match code {
        0 => Ok(()),
        NOT_SUPPORTED => Err("Ta karta nie pozwala na tę zmianę.".into()),
        4 => Err("Zmiana wymaga uprawnień administratora.".into()),
        c => Err(format!("{what}: {c}")),
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Range { pub now: i32, pub min: i32, pub max: i32 }
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Card { pub name: String, /** Watts; `None` when the card has a fixed limit, like many laptops. */ pub power: Option<Range>, pub power_default: i32, pub core: Option<Range>, pub memory: Option<Range>, pub max_clock: Option<u32>, /** Size of the window through which the processor sees video memory, in MiB. */ pub bar1_mib: Option<u64> }
impl Card {
    /// Resizable BAR: without it the window is only 256 MiB.
    pub fn rebar(&self) -> Option<bool> { self.bar1_mib.map(|m| m > 256) }
}

/// The card and its present settings. Reading needs no special rights.
pub fn read() -> Result<Card, String> {
    let n = Nvml::open()?;
    let mut name = [0 as c_char; 96];
    let (mut min, mut max) = (0u32, 0u32);
    // SAFETY: the buffer length is passed; signatures from nvml.h.
    unsafe {
        check("nvmlDeviceGetName", n.get::<unsafe extern "C" fn(Device, *mut c_char, u32) -> i32>(b"nvmlDeviceGetName\0")?(n.device, name.as_mut_ptr(), 96))?;
        if n.get::<unsafe extern "C" fn(Device, *mut u32, *mut u32) -> i32>(b"nvmlDeviceGetPowerManagementLimitConstraints\0")?(n.device, &mut min, &mut max) != 0 { (min, max) = (0, 0); }
    }
    let states = States::open();
    let watts = |v: u32| (v / 1000) as i32;
    // rounded inwards, so that both ends are really accepted
    let power = n.number(b"nvmlDeviceGetPowerManagementLimit\0").map(|now| Range { now: watts(now), min: watts(min + 999), max: watts(max) }).filter(|r| r.min > 0 && r.min < r.max);
    let mut clock = 0;
    // SAFETY: device, clock kind, number to fill.
    let max_clock = unsafe { n.get::<unsafe extern "C" fn(Device, i32, *mut u32) -> i32>(b"nvmlDeviceGetMaxClockInfo\0").is_ok_and(|f| f(n.device, CORE, &mut clock) == 0) }.then_some(clock);
    #[repr(C)]
    struct Bar1 { total: u64, free: u64, used: u64 }
    let mut bar = Bar1 { total: 0, free: 0, used: 0 };
    // SAFETY: device and a structure from nvml.h (nvmlBAR1Memory_t).
    let bar1_mib = unsafe { n.get::<unsafe extern "C" fn(Device, *mut Bar1) -> i32>(b"nvmlDeviceGetBAR1MemoryInfo\0").is_ok_and(|f| f(n.device, &mut bar) == 0) }.then_some(bar.total / 1_048_576).filter(|m| *m > 0);
    Ok(Card {
        // SAFETY: NVML terminates the name.
        name: unsafe { CStr::from_ptr(name.as_ptr()) }.to_string_lossy().into_owned(),
        power,
        power_default: watts(n.number(b"nvmlDeviceGetPowerManagementDefaultLimit\0").unwrap_or(0)),
        core: both(n.offset(CORE), states.as_ref().and_then(|s| s.offset(CORE))), memory: both(n.offset(MEMORY), states.as_ref().and_then(|s| s.offset(MEMORY))), max_clock, bar1_mib,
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
    if c.power.is_some_and(|p| card.power.is_none_or(|r| p < r.min || p > r.max)) || !inside(c.core, card.core, MAX_CORE) || !inside(c.memory, card.memory, MAX_MEMORY)
        || c.ceiling.is_some_and(|v| v != 0 && (v < 500 || card.max_clock.is_some_and(|m| v > m + MAX_CORE as u32))) { return Err("Wartość poza zakresem tej karty.".into()); }
    Ok(())
}

/// The card as `set_all` sees it, so that cards nobody here has can be tested too. Setters return NVML's code.
trait Hardware { fn card(&self) -> Result<Card, String>; fn power(&self, w: i32) -> i32; /** In one of the [`WAYS`]. */ fn offset(&self, way: usize, kind: i32, mhz: i32) -> i32; fn ceiling(&self, mhz: u32) -> i32; fn pause(&self) {} }
impl Hardware for Nvml {
    fn card(&self) -> Result<Card, String> { read() }
    fn power(&self, w: i32) -> i32 { self.set_power(w) }
    fn offset(&self, way: usize, kind: i32, mhz: i32) -> i32 { self.set_offset(way, kind, mhz) }
    fn pause(&self) { std::thread::sleep(Duration::from_millis(100)); }
    fn ceiling(&self, mhz: u32) -> i32 { self.set_ceiling(mhz) }
}

/// Cards round offsets to their own steps.
const ROUNDING: [i32; 2] = [15, 50];
fn close(want: Option<i32>, got: Option<i32>, by: i32) -> bool { want.is_none_or(|w| got.is_some_and(|g| (w - g).abs() <= by && (w == 0) == (g == 0))) }
/// Whether the card runs with these settings now. A ceiling cannot be read.
pub fn active(c: &Change, card: &Card) -> bool { close(c.power, card.power.map(|r| r.now), 1) && close(c.core, card.core.map(|r| r.now), ROUNDING[0]) && close(c.memory, card.memory.map(|r| r.now), ROUNDING[1]) }

fn offset_of(c: &Card, kind: i32) -> Option<i32> { if kind == CORE { c.core } else { c.memory }.map(|r| r.now) }
/// Waits until the card shows the value; some need a moment. Returns what it shows in the end.
fn settled(h: &dyn Hardware, want: i32, by: i32, value: &dyn Fn(&Card) -> Option<i32>) -> Result<(), Option<i32>> {
    let mut got = None;
    for _ in 0..8 {
        got = h.card().ok().and_then(|c| value(&c));
        if close(Some(want), got, by) { return Ok(()); }
        h.pause();
    }
    Err(got)
}
fn unconfirmed(want: i32, got: Option<i32>) -> String { format!("Karta nie potwierdziła zmiany: miało być {want}, jest {}.", got.map_or("?".into(), |g| g.to_string())) }
/// Tries one way after another until the card really shows the offset.
fn set_clock(h: &dyn Hardware, kind: i32, mhz: i32) -> Result<(), String> {
    let (mut refused, mut ignored) = (None, None);
    for way in 0..WAYS {
        match h.offset(way, kind, mhz) {
            0 => match settled(h, mhz, ROUNDING[(kind != CORE) as usize], &|c| offset_of(c, kind)) { Ok(()) => return Ok(()), Err(got) => ignored = Some(unconfirmed(mhz, got)) },
            code => { refused.get_or_insert(code); }
        }
    }
    Err(ignored.unwrap_or_else(|| check("NVML", refused.unwrap_or(NOT_SUPPORTED)).unwrap_err()))
}

/// Sets only what differs from the present state. Cards refuse different things, so one refusal doesn't stop the rest;
/// the first one is returned at the end.
fn set_all(h: &dyn Hardware, c: &Change) -> Result<(), String> {
    let card = h.card()?;
    allowed(c, &card)?;
    let named = |name: &str, r: Result<(), String>| r.map_err(|e| format!("{name}: {e}"));
    let mut first = Ok(());
    if let Some(p) = c.power.filter(|p| card.power.is_none_or(|r| r.now != *p)) {
        first = named("Limit mocy", check("NVML", h.power(p)).and_then(|_| settled(h, p, 1, &|c| c.power.map(|r| r.now)).map_err(|got| unconfirmed(p, got))));
    }
    match c.ceiling {
        // a card that can't have a ceiling has nothing to remove
        Some(0) => { let code = h.ceiling(0); if code != NOT_SUPPORTED && code != MISSING { named("Najwyższy zegar", check("NVML", code))?; } }
        // a raised offset was only tested below this ceiling, so it isn't set without it
        Some(v) => named("Najwyższy zegar", check("NVML", h.ceiling(v)))?,
        None => {}
    }
    // memory first: on some cards (GTX 16) setting it clears the core offset, which is why the state is read again
    for (kind, name, want) in [(MEMORY, "Zegar pamięci", c.memory), (CORE, "Zegar rdzenia", c.core.or(offset_of(&card, CORE)))] {
        let Some(v) = want else { continue };
        if offset_of(&h.card()?, kind) != Some(v) { let r = named(name, set_clock(h, kind, v)); first = first.and(r); }
    }
    first
}
/// Sets and verifies. Needs administrator rights, so it runs in the helper (see [`agent`]).
pub fn apply(c: &Change) -> Result<(), String> { set_all(&Nvml::open()?, c) }
/// The present state as a change that brings it back.
pub fn current() -> Result<Change, String> { Ok(present(&read()?, load().found.as_ref())) }
/// A ceiling cannot be read. When the card runs with the settings NEXUS found, theirs is known; leaving it out would
/// keep a raised clock offset without the limit it was tested with.
fn present(c: &Card, found: Option<&Found>) -> Change {
    let ceiling = found.filter(|f| f.card == c.name && active(&f.change, c)).and_then(|f| f.change.ceiling).unwrap_or(0);
    Change { power: c.power.map(|r| r.now), core: c.core.map(|r| r.now), memory: c.memory.map(|r| r.now), ceiling: Some(ceiling) }
}
/// Factory settings.
pub fn stock(card: &Card) -> Change { Change { power: card.power.map(|_| card.power_default), core: card.core.map(|_| 0), memory: card.memory.map(|_| 0), ceiling: Some(0) } }

/// What this card accepts, for a bug report. Needs administrator rights, holds no personal data. With `probe` it tries
/// every way for a moment with slightly lower, so always safe, values and brings the present ones back; without it only
/// the present values are written.
pub fn report(probe: bool) -> Result<String, String> {
    let n = Nvml::open()?;
    let mut driver = [0 as c_char; 96];
    // SAFETY: the buffer length is passed; NVML terminates the text.
    let driver = unsafe { n.get::<unsafe extern "C" fn(*mut c_char, u32) -> i32>(b"nvmlSystemGetDriverVersion\0")?(driver.as_mut_ptr(), 96); CStr::from_ptr(driver.as_ptr()) }.to_string_lossy().into_owned();
    let s = States::open();
    let seen = |kind: i32| format!("nvml {:?} nvapi {:?}", n.offset(kind).map(|r| r.now), s.as_ref().and_then(|s| s.offset(kind)).map(|r| r.now));
    Ok(format!("NEXUS {} | driver {driver} | laptop {}\ncore {}\nmemory {}\n{}", env!("CARGO_PKG_VERSION"), crate::power::here() == crate::power::Why::Laptop, seen(CORE), seen(MEMORY), tries(&n, probe)?))
}
fn tries(h: &dyn Hardware, probe: bool) -> Result<String, String> {
    let c = h.card()?;
    let mut out = format!("{} | max clock {:?}", c.name, c.max_clock);
    let shown = |r: Result<(), Option<i32>>| match r { Ok(()) => "ok".into(), Err(got) => format!("shows {}", got.map_or("?".into(), |g| g.to_string())) };
    match c.power {
        Some(r) => {
            let v = if probe { (r.now - 1).max(r.min) } else { r.now };
            let code = h.power(v);
            out += &format!("\npower {} ({}..{}) default {} | {v}: {code} {}", r.now, r.min, r.max, c.power_default, if code == 0 { shown(settled(h, v, 0, &|c| c.power.map(|r| r.now))) } else { String::new() });
        }
        None => out += "\npower none",
    }
    for (kind, name, range, less) in [(MEMORY, "memory", c.memory, 100), (CORE, "core", c.core, 30)] {
        let Some(r) = range else { out += &format!("\n{name} none"); continue };
        out += &format!("\n{name} {} ({}..{})", r.now, r.min, r.max);
        let v = if probe { (r.now - less).max(r.min) } else { r.now };
        for way in 0..WAYS {
            let code = h.offset(way, kind, v);
            out += &format!(" | way {way} {v}: {code} {}", if code == 0 { shown(settled(h, v, 0, &|c| offset_of(c, kind))) } else { String::new() });
            if probe && code == 0 { let _ = set_clock(h, kind, r.now); }
        }
    }
    if let Err(e) = set_all(h, &Change { power: c.power.map(|r| r.now), core: offset_of(&c, CORE), memory: offset_of(&c, MEMORY), ceiling: None }) { out += &format!("\nbringing back: {e}"); }
    Ok(out)
}

// ───────────────────────────── what was found, and what froze the computer ─────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Goal { /** Same games, less heat and noise. */ Quiet, /** More frames, more heat. */ Faster }

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub struct Reading { pub watts: f32, pub temp: f32, pub mhz: f32, /** Work done per second, only for comparing readings of the same load. */ pub speed: f32 }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Found { pub at: String, pub card: String, pub goal: Goal, pub change: Change, pub before: Reading, pub after: Reading, /** From a configuration file, not from a search on this card. */ #[serde(default)] pub imported: bool }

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
/// Less than this part of the expected work means a step only looks faster. The same load repeats within 0.3 %, also with a busy desktop.
const LOSS: f32 = 0.98;
/// Memory that is really faster shows at least this much; its steps are about 2 % or more.
const GAIN: f32 = 1.005;

/// Without a reading there is nothing to judge.
fn lost(now: f32, expected: f32) -> bool { now > 0.0 && expected > 0.0 && now < expected * LOSS }
fn no_gain(now: f32, best: f32) -> bool { now > 0.0 && best > 0.0 && now < best * GAIN }
/// Neither faster nor slower: the first memory step can look like this, although the next ones gain a lot.
fn even(now: f32, best: f32) -> bool { no_gain(now, best) && now * GAIN >= best }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome { Passed, /** Wrong results, or the card stopped answering. */ Errors, /** No errors, but less work than the clock promises. */ Slower, /** The card doesn't take the value. */ Refused }

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Stage { #[default] Baseline, Core, Memory, Final }
#[derive(Clone, Default)]
pub struct Progress {
    pub stage: Stage,
    /// The change being tested and the ones already tested, with the outcome.
    pub now: Change,
    pub tried: Vec<(Change, Outcome)>,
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
    // a load that must end without errors and must not be `bad`
    let load = |light: bool, vram: bool, seconds: u64, bad: &dyn Fn(&Reading) -> bool| -> Result<Result<Reading, Outcome>, String> {
        let Some(r) = b.run(light, vram, seconds)? else { return Ok(Err(Outcome::Errors)) };
        s.stopped()?;
        if !bad(&r) { return Ok(Ok(r)); }
        // another program may have used the card for a moment, so once more
        let Some(again) = b.run(light, vram, seconds.min(12))? else { return Ok(Err(Outcome::Errors)) };
        s.stopped()?;
        Ok(if bad(&again) { Err(Outcome::Slower) } else { Ok(Reading { mhz: again.mhz, speed: again.speed, ..r }) })
    };
    let mut base = stock(card);
    step(Stage::Baseline, base);
    // laptops may show a power limit and not let it change; the clocks can still be tuned
    let fixed = Card { power: None, ..card.clone() };
    let mut card = card;
    if let Err(e) = b.set(&base) {
        if base.power.is_none() { return Err(e); }
        (base, card) = (stock(&fixed), &fixed);
        b.set(&base)?;
    }
    let before = b.run(false, false, 25)?.ok_or("Karta robi błędy już na fabrycznych ustawieniach. Zrób test stabilności.")?;
    lock(&s.progress).before = Some(before);
    s.stopped()?;
    let per_mhz = |r: &Reading| if r.mhz > 0.0 { r.speed / r.mhz } else { 0.0 };
    let usual = per_mhz(&before);
    let mut best = base;
    match goal {
        Goal::Quiet => {
            // the ceiling is a little below the usual clock: there the voltage falls the most
            let capped = Change { ceiling: (before.mhz > 600.0).then_some((before.mhz * 0.96 / 15.0) as u32 * 15), ..base };
            // older cards have no ceiling; a lower power limit cools them too
            let less = card.power.map(|r| Change { power: Some((card.power_default * 85 / 100).max(r.min)), ..base });
            best = if capped.ceiling.is_some() && b.set(&capped).is_ok() { capped } else if let Some(l) = less.filter(|l| b.set(l).is_ok()) { l } else { return Err("Ta karta nie pozwala ograniczyć zegara ani mocy.".into()) };
        }
        Goal::Faster => {
            if card.core.is_none() && card.memory.is_none() { return Err("Ta karta albo jej sterownik nie pozwala zmieniać zegarów.".into()); }
            let more = Change { power: card.power.map(|r| r.max), ..base };
            if b.set(&more).is_ok() { best = more; }
        }
    }
    // how fast the light scene runs before any offset
    let light = b.run(true, false, 8)?.ok_or("Karta robi błędy już na fabrycznych ustawieniach. Zrób test stabilności.")?.speed;
    s.stopped()?;
    // `work`: calculations per second to keep up with, `scene`: the same for the light scene
    let full = |seconds: u64, work: f32, scene: f32| -> Result<Result<(Reading, Reading), Outcome>, String> {
        let hot = match load(false, false, seconds * 6 / 10, &|r| lost(per_mhz(r), usual) || lost(r.speed, work))? { Ok(r) => r, Err(o) => return Ok(Err(o)) };
        // a light scene lets the clock go to the top, where too little voltage shows first; it depends on memory too,
        // so it is compared as a whole and not per MHz
        Ok(load(true, false, seconds * 4 / 10, &|r| lost(r.speed, scene))?.map(|l| (hot, l)))
    };
    // the best so far of the light scene, and the speed of the memory and of calculations before the memory is touched
    let (scene, memory_speed, work) = (std::cell::Cell::new(light), std::cell::Cell::new(0.0), std::cell::Cell::new(0.0));
    // why the card refused a clock, if it did
    let refused = std::cell::RefCell::new(None);
    // the last memory step failed only because it changed nothing
    let same = std::cell::Cell::new(false);
    let test = |stage: Stage, c: Change, vram: bool| -> Result<bool, String> {
        s.stopped()?;
        step(stage, c);
        if let Err(e) = b.set(&c) {
            // not an unstable clock but one the card won't take: the search goes on with the rest
            refused.borrow_mut().get_or_insert(e);
            lock(&s.progress).tried.push((c, Outcome::Refused));
            return Ok(false);
        }
        b.note(Some((c.core.unwrap_or(0), c.memory.unwrap_or(0))));
        let outcome = if vram {
            // the memory must really be faster, and must not take so much power that the core slows down
            match load(false, true, 12, &|r| { same.set(even(r.speed, memory_speed.get())); no_gain(r.speed, memory_speed.get()) })? {
                Ok(m) => match full(12, work.get(), light)? { Ok(_) => { memory_speed.set(m.speed); Outcome::Passed } Err(o) => o },
                Err(o) => o,
            }
        } else {
            match full(20, 0.0, scene.get())? { Ok((_, l)) => { scene.set(scene.get().max(l.speed)); Outcome::Passed } Err(o) => o }
        };
        b.note(None);
        if outcome != Outcome::Slower { same.set(false); }
        lock(&s.progress).tried.push((c, outcome));
        Ok(outcome == Outcome::Passed)
    };
    let top = card.core.map_or(0, |r| r.max).min(CORE_END).min(froze_at.map_or(i32::MAX, |f| f - CORE_STEP));
    let core = climb((CORE_START..=top).step_by(CORE_STEP as usize), |v| test(Stage::Core, Change { core: Some(v), ..best }, false))?;
    best.core = card.core.map(|_| (core - MARGIN).max(0));
    if goal == Goal::Faster {
        let top = card.memory.map_or(0, |r| r.max).min(MEMORY_END);
        if top >= MEMORY_STEP {
            step(Stage::Memory, best);
            if b.set(&best).is_ok() {
                b.note(Some((best.core.unwrap_or(0), 0)));
                if let Some(m) = b.run(false, true, 12)? { memory_speed.set(m.speed); }
                s.stopped()?;
                if let Some(c) = b.run(false, false, 8)? { work.set(c.speed); }
                s.stopped()?;
                b.note(None);
            }
        }
        // one step that changes nothing is passed over; it is never the result itself
        let (mut memory, mut skipped) = (0, false);
        for v in (MEMORY_STEP..=top).step_by(MEMORY_STEP as usize) {
            if test(Stage::Memory, Change { memory: Some(v), ..best }, true)? { (memory, skipped) = (v, false); }
            else if same.replace(false) && !skipped { skipped = true; }
            else { break; }
        }
        // memory corrects its own errors by working slower, so half a step back
        best.memory = card.memory.map(|_| (memory - MEMORY_STEP / 2).max(0));
        if let Some(e) = refused.take().filter(|_| core == 0 && memory == 0) { return Err(e); }
    }
    for _ in 0..3 {
        s.stopped()?;
        step(Stage::Final, best);
        b.set(&best)?;
        b.note(Some((best.core.unwrap_or(0), best.memory.unwrap_or(0))));
        let r = full(180, 0.0, light)?;
        b.note(None);
        lock(&s.progress).tried.push((best, r.err().unwrap_or(Outcome::Passed)));
        if let Ok((after, _)) = r { return Ok((best, before, after)); }
        best.core = best.core.map(|c| (c - MARGIN).max(0));
        best.memory = best.memory.map(|c| (c - MEMORY_STEP).max(0));
    }
    Err("Nie znaleziono stabilnego ustawienia.".into())
}

/// The load has run much longer than asked: the card stopped answering.
fn hung(ran: Duration, seconds: u64) -> bool { ran > Duration::from_secs(seconds + 30) }

/// Every measurement of the last search as text, to see why it ended where it did.
fn note_line(line: &str, first: bool) {
    use std::io::Write;
    let path = crate::install::app_data_dir().join("gpu-search.txt");
    let file = if first { std::fs::File::create(path) } else { std::fs::OpenOptions::new().append(true).open(path) };
    if let Ok(mut f) = file { let _ = writeln!(f, "{line}"); }
}

struct Real<'a> { s: &'a Search, gpu: stress::gpu::Adapter, /** Calculation per picture found by the first run; the same in every step, or their speeds can't be compared. */ burn: std::cell::Cell<Option<u32>> }
impl Bench for Real<'_> {
    fn set(&self, c: &Change) -> Result<(), String> { let r = agent::ask(Ask::Gpu(*c)); note_line(&format!("{c:?} {r:?}"), false); r }
    fn run(&self, light: bool, vram: bool, seconds: u64) -> Result<Option<Reading>, String> {
        let r = self.measure(light, vram, seconds);
        note_line(&format!("  {} {seconds} s: {r:?}", if vram { "memory" } else if light { "light" } else { "full" }), false);
        r
    }
    fn note(&self, trying: Option<(i32, i32)>) { let mut m = load(); m.trying = trying; let _ = save(&m); }
}
impl Real<'_> {
    fn measure(&self, light: bool, vram: bool, seconds: u64) -> Result<Option<Reading>, String> {
        let test = if vram { stress::Test::Vram } else { stress::Test::Gpu };
        let load = stress::start(stress::Config { test, limit: Some(Duration::from_secs(seconds)), mode: stress::cpu::Mode::Small, isa: stress::cpu::Isa::Sse, gpu: Some(self.gpu.clone()), gpu_limit: 87.0, light, burn: self.burn.get(), timed: true });
        *lock(&self.s.load) = Some(load.clone());
        // a card at a clock it can't take may stop answering without an error: then the load never ends
        let started = std::time::Instant::now();
        while load.live().end.is_none() {
            std::thread::sleep(Duration::from_millis(50));
            if hung(started.elapsed(), seconds) {
                load.stop();
                let asked = std::time::Instant::now();
                // give it a moment to let go of the card before the next, lower clock is set
                while load.live().end.is_none() && asked.elapsed() < Duration::from_secs(10) { std::thread::sleep(Duration::from_millis(50)); }
                // stopped or still stuck, the step did not pass; a stop by the user is noticed right after
                return Ok(None);
            }
        }
        if !light && !vram && self.burn.get().is_none() { self.burn.set(Some(load.burn.load(Ordering::Relaxed) as u32).filter(|b| *b > 0)); }
        let quickest = load.quickest();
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
        Ok(Some(Reading { watts: avg(|s| s.r.gpu_watts.unwrap_or(0.0)), temp: avg(|s| s.r.gpu_temp.unwrap_or(0.0)), mhz: avg(|s| s.r.gpu_mhz.unwrap_or(0.0)), speed: quickest.unwrap_or(if vram { avg(|s| s.memory_speed) } else { avg(|s| s.gpu_speed) }) }))
    }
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
            note_line(&format!("NEXUS {} {} {goal:?}", env!("CARGO_PKG_VERSION"), card.name), true);
            let r = search(goal, &card, load().froze_at, &Real { s: &me, gpu: gpu.clone(), burn: Default::default() }, &me);
            let mut m = load();
            m.trying = None;
            let r = match r {
                Ok((change, b, a)) => { let f = Found { at: crate::tweaks::state::now(), card: card.name, goal, change, before: b, after: a, imported: false }; m.found = Some(f.clone()); Ok(f) }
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

    fn card() -> Card { Card { name: "X".into(), power: Some(Range { now: 180, min: 150, max: 220 }), power_default: 180, core: Some(Range { now: 0, min: -1000, max: 1000 }), memory: Some(Range { now: 0, min: -2000, max: 6000 }), max_clock: Some(3000), bar1_mib: None } }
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

    /// A card with its own idea of what may be changed.
    struct Picky { card: RefCell<Card>, power: i32, core: i32, memory: i32, ceiling: i32, step: i32, /** The only way that works; the others say yes and do nothing. */ way: Option<usize>, /** Memory clears the core offset. */ clears: bool, calls: RefCell<Vec<&'static str>> }
    impl Picky {
        fn new(card: Card) -> Picky { Picky { card: RefCell::new(card), power: 0, core: 0, memory: 0, ceiling: 0, step: 1, way: None, clears: false, calls: RefCell::default() } }
    }
    impl Hardware for Picky {
        fn card(&self) -> Result<Card, String> { Ok(self.card.borrow().clone()) }
        fn power(&self, w: i32) -> i32 { self.calls.borrow_mut().push("power"); if self.power == 0 { if let Some(r) = &mut self.card.borrow_mut().power { r.now = w; } } self.power }
        fn offset(&self, way: usize, kind: i32, mhz: i32) -> i32 {
            if self.way.is_some_and(|w| w != way) { return 0; }
            self.calls.borrow_mut().push(if kind == CORE { "core" } else { "memory" });
            let code = if kind == CORE { self.core } else { self.memory };
            let mut c = self.card.borrow_mut();
            if code == 0 { if let Some(r) = if kind == CORE { &mut c.core } else { &mut c.memory } { r.now = mhz / self.step * self.step; } }
            if code == 0 && kind == MEMORY && self.clears { if let Some(r) = &mut c.core { r.now = 0; } }
            code
        }
        fn ceiling(&self, _: u32) -> i32 { self.calls.borrow_mut().push("ceiling"); self.ceiling }
    }

    /// A card that never makes an error: above `stretch` the shown clock still rises and the work falls, above `repeats` the memory does.
    struct Sly { stretch: i32, repeats: i32, /** Memory offsets up to this one change nothing. */ idle: i32, /** Runs that another program slows down, by their number. */ busy: Vec<usize>, now: Cell<Change>, runs: Cell<usize> }
    impl Bench for Sly {
        fn set(&self, c: &Change) -> Result<(), String> { self.now.set(*c); Ok(()) }
        fn run(&self, light: bool, vram: bool, _: u64) -> Result<Option<Reading>, String> {
            let (c, n) = (self.now.get(), self.runs.get());
            self.runs.set(n + 1);
            let (core, memory) = (c.core.unwrap_or(0), c.memory.unwrap_or(0));
            let mhz = if c.ceiling.unwrap_or(0) > 0 { 2670.0 } else { 2790.0 + core as f32 };
            let real = mhz - (core - self.stretch).max(0) as f32 * 3.0;
            let memory = if memory <= self.idle { 0 } else { memory };
            let speed = if vram { 370.0 + (memory.min(self.repeats) - (memory - self.repeats).max(0)) as f32 / 80.0 } else if light { real / 900.0 } else { real * 5.14 };
            Ok(Some(Reading { mhz, speed: if self.busy.contains(&n) { speed * 0.9 } else { speed }, ..Default::default() }))
        }
        fn note(&self, _: Option<(i32, i32)>) {}
    }
    fn watch(goal: Goal, stretch: i32, repeats: i32, busy: Vec<usize>) -> (Change, Vec<(i32, i32, Outcome)>) { watch_idle(goal, stretch, repeats, 0, busy) }
    fn watch_idle(goal: Goal, stretch: i32, repeats: i32, idle: i32, busy: Vec<usize>) -> (Change, Vec<(i32, i32, Outcome)>) {
        let b = Sly { stretch, repeats, idle, busy, now: Cell::default(), runs: Cell::default() };
        let s = Search { stop: AtomicBool::new(false), progress: Mutex::default(), load: Mutex::new(None) };
        let r = search(goal, &card(), None, &b, &s).unwrap().0;
        (r, s.get().tried.iter().map(|(c, o)| (c.core.unwrap(), c.memory.unwrap(), *o)).collect())
    }

    #[test]
    fn a_higher_clock_must_do_more_work() {
        use Outcome::*;
        // 180 is the last honest step, 210 only looks faster
        let (c, tried) = watch(Goal::Quiet, 180, 9000, vec![]);
        assert_eq!((c.core, &tried[4..]), (Some(135), &[(180, 0, Passed), (210, 0, Slower), (135, 0, Passed)][..]));
        // memory that repeats its transfers above 1000 is slower at 1500, without a single error
        let (c, tried) = watch(Goal::Faster, 180, 1000, vec![]);
        assert_eq!((c.core, c.memory, tried.iter().find(|t| t.1 == 1500).unwrap().2), (Some(135), Some(750), Slower));
        // memory that gains nothing stays as it was
        assert_eq!(watch(Goal::Faster, 180, 0, vec![]).0.memory, Some(0));
        // an honest card goes as far as before
        assert_eq!(watch(Goal::Faster, 900, 9000, vec![]).0, Change { power: Some(220), core: Some(255), memory: Some(1250), ceiling: Some(0) });
        // a short disturbance (runs: base, light, then two per step) is measured again and changes nothing
        assert_eq!(watch(Goal::Faster, 900, 9000, vec![2, 6, 10]).0.core, Some(255));
    }

    #[test]
    fn a_memory_step_without_gain_is_passed_over() {
        use Outcome::*;
        let memory = |idle, repeats| { let (c, tried) = watch_idle(Goal::Faster, 900, repeats, idle, vec![]); (c.memory.unwrap(), tried.iter().filter(|t| t.1 % 500 == 0 && t.1 > 0).map(|t| (t.1, t.2)).collect::<Vec<_>>()) };
        // seen on an RTX 5060 Ti: +500 gains nothing, +1000 and +1500 do
        assert_eq!(memory(500, 9000), (1250, vec![(500, Slower), (1000, Passed), (1500, Passed)]));
        // two in a row end the search, and the result stays at the factory clock
        assert_eq!(memory(9000, 9000), (0, vec![(500, Slower), (1000, Slower)]));
        // memory that got slower is not pushed any further
        assert_eq!(memory(0, 0), (0, vec![(500, Slower)]));
        assert!(even(408.1, 407.5) && even(406.0, 407.5) && !even(410.0, 407.5) && !even(405.0, 407.5) && !even(0.0, 407.5));
    }

    #[test]
    fn small_waves_are_not_a_loss() {
        assert!(!lost(4.93, 5.0) && lost(4.89, 5.0) && !lost(0.0, 5.0) && !lost(4.0, 0.0));
        assert!(no_gain(370.0, 370.0) && no_gain(371.5, 370.0) && !no_gain(375.0, 370.0) && !no_gain(0.0, 370.0) && !no_gain(1.0, 0.0));
    }

    #[test]
    fn older_cards_use_what_they_have() {
        // everything already as asked and no ceiling on this card: nothing to do, no error
        let h = Picky { power: 3, core: 3, memory: 3, ceiling: 3, ..Picky::new(card()) };
        assert_eq!((set_all(&h, &stock(&card())), h.calls.borrow().clone()), (Ok(()), vec!["ceiling"]));
        // a laptop with a fixed power limit still takes clocks
        let laptop = Card { power: None, ..card() };
        let h = Picky { ceiling: 13, ..Picky::new(laptop.clone()) };
        assert_eq!(set_all(&h, &Change { core: Some(90), ..stock(&laptop) }), Ok(()));
        assert_eq!(h.card.borrow().core.unwrap().now, 90);
        assert!(set_all(&h, &Change { power: Some(100), ..Default::default() }).is_err());
        // rounding to the card's own step is fine, ignoring the change is not
        let h = Picky { step: 13, ..Picky::new(card()) };
        assert_eq!(set_all(&h, &Change { core: Some(60), memory: Some(500), ..Default::default() }), Ok(()));
        assert!(active(&Change { core: Some(60), memory: Some(500), ..Default::default() }, &h.card.borrow()));
        let h = Picky { step: 1000, ..Picky::new(card()) };
        assert_eq!(set_all(&h, &Change { core: Some(60), ..Default::default() }), Err("Zegar rdzenia: Karta nie potwierdziła zmiany: miało być 60, jest 0.".into()));
        // a refusal names the part
        let h = Picky { memory: 3, ..Picky::new(card()) };
        assert_eq!(set_all(&h, &Change { memory: Some(500), ..Default::default() }), Err("Zegar pamięci: Ta karta nie pozwala na tę zmianę.".into()));
        assert_eq!(set_all(&Picky { power: 4, ..Picky::new(card()) }, &Change { power: Some(200), ..Default::default() }), Err("Limit mocy: Zmiana wymaga uprawnień administratora.".into()));
    }

    /// The search on a card that refuses some of the changes; it fails with errors above 200 MHz and 1100 MHz.
    struct Refusing { card: Card, h: Picky }
    impl Bench for Refusing {
        fn set(&self, c: &Change) -> Result<(), String> { set_all(&self.h, c) }
        fn run(&self, _: bool, _: bool, _: u64) -> Result<Option<Reading>, String> { let c = self.h.card.borrow(); let now = |r: Option<Range>| r.map_or(0, |r| r.now); Ok((now(c.core) <= 200 && now(c.memory) <= 1100).then_some(Reading { mhz: 1900.0, ..Default::default() })) }
        fn note(&self, _: Option<(i32, i32)>) {}
    }
    fn seek(goal: Goal, card: Card, h: impl Fn(Picky) -> Picky) -> Result<Change, String> {
        let b = Refusing { h: h(Picky::new(card.clone())), card };
        search(goal, &b.card, None, &b, &Search { stop: AtomicBool::new(false), progress: Mutex::default(), load: Mutex::new(None) }).map(|r| r.0)
    }

    #[test]
    fn a_silent_refusal_leads_to_the_next_way() {
        let both = Change { core: Some(60), memory: Some(500), ..Default::default() };
        for way in 0..WAYS {
            let h = Picky { way: Some(way), clears: true, ..Picky::new(card()) };
            assert_eq!(set_all(&h, &both), Ok(()));
            assert!(active(&both, &h.card.borrow()));
            // memory alone must not lose the core offset set before
            assert_eq!(set_all(&h, &Change { memory: Some(1000), ..Default::default() }), Ok(()));
            assert_eq!((h.card.borrow().core.unwrap().now, h.card.borrow().memory.unwrap().now), (60, 1000));
            // the report leaves everything as it was
            let was = h.card.borrow().clone();
            let text = tries(&h, true).unwrap();
            assert_eq!(*h.card.borrow(), was, "{text}");
            assert!(text.contains(&format!("way {way} 900: 0 ok")) && text.contains("shows 1000"), "{text}");
        }
        // a refused power limit doesn't keep the clocks from being set
        let h = Picky { power: 3, ..Picky::new(card()) };
        assert_eq!((set_all(&h, &Change { power: Some(200), ..both }), h.card.borrow().core.unwrap().now), (Err("Limit mocy: Ta karta nie pozwala na tę zmianę.".into()), 60));
    }

    #[test]
    fn the_clock_table() {
        let mut t = table_with(MEMORY, 1250);
        assert_eq!((t[0], t[7], t[10] as i32), (0x21cf8, 4, 625_000));
        assert_eq!(table_offset(&t, MEMORY), None); // not marked as changeable
        (t[9], t[11], t[12]) = (1, -1_000_000i32 as u32, 3_000_000);
        assert_eq!((table_offset(&t, MEMORY), table_offset(&t, CORE)), (Some(Range { now: 1250, min: -2000, max: 6000 }), None));
        assert_eq!(table_with(CORE, -30)[10] as i32, -30_000);
        let at = |now| Some(Range { now, min: -1, max: 1 });
        assert_eq!((both(at(0), at(90)), both(at(60), at(0)), both(None, at(0)), both(at(0), None)), (at(90), at(60), at(0), at(0)));
    }

    /// Only reads: both libraries must describe the card the same way.
    #[test]
    #[ignore]
    fn both_libraries_here() {
        let (n, s) = (Nvml::open().unwrap(), States::open().unwrap());
        for kind in [CORE, MEMORY] { println!("{:?} {:?}", n.offset(kind), s.offset(kind)); assert_eq!(n.offset(kind), s.offset(kind)); }
    }

    #[test]
    fn a_known_ceiling_is_brought_back() {
        let at = |core| Card { core: Some(Range { now: core, min: -1000, max: 1000 }), ..card() };
        let found = Found { at: String::new(), card: "X".into(), goal: Goal::Quiet, change: Change { power: Some(180), core: Some(135), memory: Some(0), ceiling: Some(2670) }, before: Reading::default(), after: Reading::default(), imported: false };
        assert_eq!(present(&at(135), Some(&found)).ceiling, Some(2670));
        // other settings, or another card: nothing is known
        assert_eq!((present(&at(0), Some(&found)).ceiling, present(&at(135), None).ceiling, present(&Card { name: "Y".into(), ..at(135) }, Some(&found)).ceiling), (Some(0), Some(0), Some(0)));
    }

    #[test]
    fn search_works_around_refusals() {
        let turing = Card { name: "NVIDIA GeForce GTX 1660 Ti".into(), power: Some(Range { now: 120, min: 70, max: 120 }), power_default: 120, max_clock: Some(2100), ..card() };
        // no ceiling: a lower power limit instead
        assert_eq!(seek(Goal::Quiet, turing.clone(), |h| Picky { ceiling: 3, ..h }), Ok(Change { power: Some(102), core: Some(135), memory: Some(0), ceiling: Some(0) }));
        // the power limit can't be moved
        assert_eq!(seek(Goal::Faster, Card { power: Some(Range { now: 120, min: 70, max: 130 }), ..turing.clone() }, |h| Picky { power: 3, ..h }), Ok(Change { power: Some(120), core: Some(135), memory: Some(750), ceiling: Some(0) }));
        // a laptop without a power limit, and memory that refuses
        assert_eq!(seek(Goal::Faster, Card { power: None, ..turing.clone() }, |h| Picky { memory: 3, ceiling: 3, ..h }), Ok(Change { power: None, core: Some(135), memory: Some(0), ceiling: Some(0) }));
        // nothing can be changed: the reason is told
        assert_eq!(seek(Goal::Faster, turing.clone(), |h| Picky { core: 3, memory: 3, ..h }), Err("Zegar rdzenia: Ta karta nie pozwala na tę zmianę.".into()));
        assert!(seek(Goal::Faster, Card { core: None, memory: None, ..turing.clone() }, |h| h).is_err());
        assert!(seek(Goal::Quiet, Card { power: None, ..turing }, |h| Picky { ceiling: 3, ..h }).is_err());
    }

    #[test]
    fn limits_are_checked() {
        let ok = |c: Change| allowed(&c, &card()).is_ok();
        assert!(ok(stock(&card())) && ok(Change { power: Some(150), core: Some(300), memory: Some(1500), ceiling: Some(2670) }));
        for bad in [Change { power: Some(140), ..Default::default() }, Change { power: Some(230), ..Default::default() }, Change { core: Some(500), ..Default::default() }, Change { memory: Some(3000), ..Default::default() }, Change { ceiling: Some(100), ..Default::default() }] { assert!(!ok(bad), "{bad:?}"); }
        assert!(allowed(&Change { core: Some(30), ..Default::default() }, &Card { core: None, ..card() }).is_err());
    }

    #[test]
    fn a_card_that_stops_answering_fails_the_step() {
        assert!(!hung(Duration::from_secs(40), 12) && hung(Duration::from_secs(43), 12) && !hung(Duration::from_secs(200), 180));
    }

    #[test]
    fn a_freeze_becomes_a_limit() {
        let mut m = Memory { trying: Some((210, 0)), froze_at: Some(240), ..Default::default() };
        assert_eq!((m.settle(), m.froze_at, m.settle()), (Some(210), Some(210), None));
    }

    /// How much the measured speed wavers here by itself; changes nothing: `cargo test --release -- --ignored --nocapture speed_wavers`
    #[test]
    #[ignore]
    fn speed_wavers() {
        let gpu = stress::gpu::adapters().into_iter().find(|a| a.nvidia).unwrap();
        let s = Search { stop: AtomicBool::new(false), progress: Mutex::default(), load: Mutex::new(None) };
        let b = Real { s: &s, gpu, burn: Default::default() };
        for (what, light, vram, seconds) in [("full", false, false, 7), ("light", true, false, 6), ("memory", false, true, 7)] {
            for _ in 0..3 { let r = b.run(light, vram, seconds).unwrap().unwrap(); println!("{what:6} {:8.2} at {:6.1} MHz = {:.5} per MHz, {:.0} W {:.0}°C", r.speed, r.mhz, r.speed / r.mhz, r.watts, r.temp); let l = lock(&s.load).clone().unwrap(); let l = l.live(); let tail = &l.samples[l.samples.len() / 2..]; println!("       counted by hand {:.4}", tail.iter().map(|s| if vram { s.memory_speed } else { s.gpu_speed }).sum::<f32>() / tail.len() as f32); }
        }
    }

    /// Reads the real card, then writes its present values back: `cargo test --release -- --ignored --nocapture card_`
    #[test]
    #[ignore]
    fn card_is_readable() { println!("{:?}\n{:?}", read(), current()); }
}
