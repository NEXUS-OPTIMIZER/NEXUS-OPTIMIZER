//! Fans of an NVIDIA card that follow the user's curve.
//!
//! The administrator helper (see [`crate::agent`]) reads the temperature every second and sets the speed. Whenever
//! anything goes wrong, or NEXUS closes, the fans go back to the driver's own control.
use crate::gputune::{check, Nvml};
use serde::{Deserialize, Serialize};
use std::{ffi::c_void, path::PathBuf, sync::{atomic::{AtomicBool, Ordering}, Arc}, time::Duration};

/// Above this temperature the fans run at full speed, whatever the curve says.
pub const FULL_AT: f32 = 85.0;
pub const TEMPS: (f32, f32) = (30.0, 90.0);
/// Degrees the card must cool down before the fans slow down, so that they don't keep changing.
const COOL_DOWN: f32 = 3.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Curve {
    /// Temperature in °C and speed in percent, both rising.
    pub points: Vec<(f32, f32)>,
    /// Below this temperature the driver decides; most cards then stop the fans.
    pub rest: Option<f32>,
}
impl Curve {
    pub const PRESETS: [[(f32, f32); 5]; 3] = [
        [(40.0, 30.0), (55.0, 35.0), (65.0, 45.0), (75.0, 65.0), (83.0, 100.0)],
        [(40.0, 30.0), (52.0, 40.0), (62.0, 55.0), (72.0, 75.0), (80.0, 100.0)],
        [(35.0, 40.0), (45.0, 50.0), (55.0, 65.0), (65.0, 85.0), (75.0, 100.0)],
    ];
    pub fn preset(i: usize) -> Curve { Curve { points: Self::PRESETS[i].to_vec(), rest: (i < 2).then_some(50.0) } }
    pub fn valid(&self) -> bool {
        self.points.len() == 5 && self.points.iter().all(|(t, s)| (TEMPS.0..=TEMPS.1).contains(t) && (0.0..=100.0).contains(s))
            && self.points.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 <= w[1].1) && self.rest.is_none_or(|r| (30.0..=60.0).contains(&r))
    }
    /// Speed for a temperature: straight lines between the points, flat outside them.
    pub fn speed(&self, t: f32) -> f32 {
        let p = &self.points;
        if t >= FULL_AT { return 100.0; }
        match p.iter().position(|x| x.0 > t) {
            None => p.last().map_or(100.0, |x| x.1),
            Some(0) => p[0].1,
            Some(i) => { let (a, b) = (p[i - 1], p[i]); a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0) }
        }
    }
    /// Moves a point and keeps the order: neighbours stop it sideways and are pushed up or down.
    pub fn drag(&mut self, i: usize, to: (f32, f32)) {
        let n = self.points.len();
        let left = if i == 0 { TEMPS.0 } else { self.points[i - 1].0 + 2.0 };
        let right = if i + 1 == n { TEMPS.1 } else { self.points[i + 1].0 - 2.0 };
        let s = to.1.clamp(0.0, 100.0).round();
        self.points[i] = (to.0.clamp(left, right.max(left)).round(), s);
        for p in &mut self.points[..i] { p.1 = p.1.min(s); }
        for p in &mut self.points[i + 1..] { p.1 = p.1.max(s); }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Order { Driver, Speed(u32) }
/// Turns temperatures into calm orders.
struct Regulator { curve: Curve, /** The temperature the present speed was chosen for. */ held: Option<f32>, resting: bool }
impl Regulator {
    fn new(curve: Curve) -> Self { Regulator { curve, held: None, resting: false } }
    fn step(&mut self, temp: Option<f32>, least: u32) -> Order {
        // without a reading the driver knows best
        let Some(t) = temp else { self.held = None; return Order::Driver };
        if let Some(r) = self.curve.rest {
            self.resting = if self.resting { t < r + COOL_DOWN } else { t < r - COOL_DOWN || self.held.is_none() && t < r };
            if self.resting { self.held = Some(t); return Order::Driver; }
        }
        // faster at once, slower only after it has really cooled down
        let at = match self.held { Some(h) if t < h && t > h - COOL_DOWN => h, _ => t };
        self.held = Some(at);
        Order::Speed((self.curve.speed(at).round() as u32).clamp(least, 100))
    }
}

type Device = *mut c_void;
struct Fans { nvml: Nvml, count: u32, least: u32 }
impl Fans {
    fn open() -> Result<Fans, String> {
        let nvml = Nvml::open()?;
        let count = nvml.number(b"nvmlDeviceGetNumFans\0").filter(|n| *n > 0).ok_or("Ta karta nie pozwala sterować wentylatorami.")?;
        let (mut least, mut most) = (30, 100);
        // SAFETY: signature from NVIDIA's nvml.h.
        unsafe { if let Ok(f) = nvml.get::<unsafe extern "C" fn(Device, *mut u32, *mut u32) -> i32>(b"nvmlDeviceGetMinMaxFanSpeed\0") { if f(nvml.device, &mut least, &mut most) != 0 { least = 30; } } }
        Ok(Fans { nvml, count, least })
    }
    fn temp(&self) -> Option<f32> {
        let mut t = 0u32;
        // SAFETY: device, sensor 0 (the chip), number to fill.
        let ok = unsafe { self.nvml.get::<unsafe extern "C" fn(Device, i32, *mut u32) -> i32>(b"nvmlDeviceGetTemperature\0").is_ok_and(|f| f(self.nvml.device, 0, &mut t) == 0) };
        (ok && (5..130).contains(&t)).then_some(t as f32)
    }
    fn of_fan(&self, name: &[u8], fan: u32) -> Option<u32> {
        let mut v = 0u32;
        // SAFETY: the functions used here take device, fan number and a number to fill.
        unsafe { (self.nvml.get::<unsafe extern "C" fn(Device, u32, *mut u32) -> i32>(name).ok()?(self.nvml.device, fan, &mut v) == 0).then_some(v) }
    }
    fn set(&self, speed: u32) -> Result<(), String> {
        for fan in 0..self.count {
            // already there, and still under manual control (waking from sleep may reset it)
            if self.of_fan(b"nvmlDeviceGetTargetFanSpeed\0", fan) == Some(speed) && self.of_fan(b"nvmlDeviceGetFanControlPolicy_v2\0", fan) == Some(1) { continue; }
            // SAFETY: signature from nvml.h; the speed is within the card's limits.
            unsafe { check("nvmlDeviceSetFanSpeed", self.nvml.get::<unsafe extern "C" fn(Device, u32, u32) -> i32>(b"nvmlDeviceSetFanSpeed_v2\0")?(self.nvml.device, fan, speed))?; }
        }
        Ok(())
    }
    /// Gives the fans back to the driver.
    fn release(&self) -> Result<(), String> {
        let mut r = Ok(());
        for fan in 0..self.count {
            // SAFETY: signature from nvml.h.
            let one = unsafe { self.nvml.get::<unsafe extern "C" fn(Device, u32) -> i32>(b"nvmlDeviceSetDefaultFanSpeed_v2\0").and_then(|f| check("nvmlDeviceSetDefaultFanSpeed", f(self.nvml.device, fan))) };
            r = r.and(one);
        }
        r
    }
    fn carry_out(&self, o: Order, last: Option<Order>) -> Result<(), String> {
        match o { Order::Speed(s) => self.set(s), Order::Driver if last == Some(Order::Driver) => Ok(()), Order::Driver => self.release() }
    }
}

/// What the window shows. Reading needs no special rights.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Now { pub temp: Option<f32>, /** Percent. */ pub speed: Option<f32>, /** Somebody, not necessarily NEXUS, controls the fan by hand. */ pub manual: bool }
pub fn now() -> Result<Now, String> {
    let f = Fans::open()?;
    Ok(Now { temp: f.temp(), speed: f.of_fan(b"nvmlDeviceGetFanSpeed_v2\0", 0).map(|v| v as f32), manual: f.of_fan(b"nvmlDeviceGetFanControlPolicy_v2\0", 0) == Some(1) })
}
/// Back to the driver's control; used in the helper.
pub fn release() -> Result<(), String> { Fans::open()?.release() }

/// The running control, in the helper. Dropping it gives the fans back.
pub struct Control { stop: Arc<AtomicBool>, thread: Option<std::thread::JoinHandle<()>> }
impl Control {
    pub fn start(curve: Curve) -> Result<Control, String> {
        if !curve.valid() { return Err("Nieprawidłowa krzywa wentylatora.".into()); }
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        let thread = std::thread::spawn(move || {
            let fans = match Fans::open() { Ok(f) => f, Err(e) => { let _ = tx.send(Err(e)); return; } };
            let mut r = Regulator::new(curve);
            let mut last = None;
            let mut errors = 0;
            // the first step tells whether the card agrees at all
            let mut first = Some(tx);
            while !stopped.load(Ordering::Relaxed) {
                let o = r.step(fans.temp(), fans.least);
                let done = fans.carry_out(o, last);
                last = Some(o);
                errors = if done.is_ok() { 0 } else { errors + 1 };
                let failed = first.is_some() && done.is_err();
                if let Some(tx) = first.take() { let _ = tx.send(done); }
                if failed || errors >= 3 { break; }
                for _ in 0..10 { if !stopped.load(Ordering::Relaxed) { std::thread::sleep(Duration::from_millis(100)); } }
            }
            let _ = fans.release();
        });
        let c = Control { stop, thread: Some(thread) };
        rx.recv_timeout(Duration::from_secs(8)).map_err(|_| "Karta nie odpowiada.".to_string())??;
        Ok(c)
    }
    /// False when the control gave up after repeated errors.
    pub fn alive(&self) -> bool { self.thread.as_ref().is_some_and(|t| !t.is_finished()) }
}
impl Drop for Control {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
    }
}

/// Saved choice of the user.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings { pub curve: Curve, /** On when NEXUS last had the fans; still on at the start means it did not close properly. */ pub on: bool }
impl Default for Settings { fn default() -> Self { Settings { curve: Curve::preset(1), on: false } } }
fn file() -> PathBuf { crate::install::app_data_dir().join("fans.json") }
pub fn load() -> Settings { std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str::<Settings>(&t).ok()).filter(|s| s.curve.valid()).unwrap_or_default() }
pub fn save(s: &Settings) -> Result<(), String> {
    std::fs::create_dir_all(crate::install::app_data_dir()).map_err(|e| e.to_string())?;
    std::fs::write(file(), serde_json::to_string(s).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_are_followed() {
        for i in 0..3 { assert!(Curve::preset(i).valid()); }
        let c = Curve { points: vec![(40.0, 30.0), (50.0, 40.0), (60.0, 60.0), (70.0, 80.0), (80.0, 90.0)], rest: None };
        assert_eq!([20.0, 40.0, 45.0, 65.0, 82.0, 85.0].map(|t| c.speed(t)), [30.0, 30.0, 35.0, 70.0, 90.0, 100.0]);
    }

    #[test]
    fn dragging_keeps_the_curve_valid() {
        let mut c = Curve::preset(1);
        for (i, to) in [(0, (200.0, 90.0)), (4, (0.0, 5.0)), (2, (-5.0, 400.0)), (3, (55.0, -3.0)), (1, (64.4, 33.3))] { c.drag(i, to); assert!(c.valid(), "{i} {to:?} {c:?}"); }
    }

    #[test]
    fn fans_stay_calm_and_safe() {
        let mut r = Regulator::new(Curve { points: vec![(40.0, 30.0), (50.0, 40.0), (60.0, 60.0), (70.0, 80.0), (80.0, 90.0)], rest: None });
        assert_eq!([60.0, 59.0, 58.0, 56.0, 61.0, 90.0].map(|t| r.step(Some(t), 30)), [60, 60, 60, 52, 62, 100].map(Order::Speed));
        assert_eq!(r.step(None, 30), Order::Driver);
        // the card's own minimum wins over the curve
        assert_eq!(Regulator::new(Curve { points: vec![(40.0, 0.0), (50.0, 0.0), (60.0, 0.0), (70.0, 0.0), (80.0, 0.0)], rest: None }).step(Some(50.0), 30), Order::Speed(30));
    }

    #[test]
    fn a_cool_card_rests() {
        let mut r = Regulator::new(Curve { rest: Some(50.0), ..Curve::preset(1) });
        assert_eq!(r.step(Some(45.0), 30), Order::Driver);
        assert_eq!(r.step(Some(52.0), 30), Order::Driver);
        assert!(matches!(r.step(Some(54.0), 30), Order::Speed(_)));
        // not right back at the first degree below
        assert!(matches!(r.step(Some(49.0), 30), Order::Speed(_)));
        assert_eq!(r.step(Some(46.0), 30), Order::Driver);
    }

    /// `cargo test -- --ignored --nocapture fans_here` only reads.
    #[test]
    #[ignore]
    fn fans_here() { println!("{:?}", now()); }
}
