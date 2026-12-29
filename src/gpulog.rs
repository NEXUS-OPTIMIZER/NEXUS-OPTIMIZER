//! The last search for GPU settings as a table: every second of every load, for comparing profiles in other programs.
//! The format is described in `docs/LOG-KARTY.md`; new columns go at the end and old ones keep their names.
//! It is written to the disk while the search runs, because the last seconds before a freeze are the most interesting ones.
//! It holds the card and the driver version, nothing about the user or the computer.
use crate::{gputune::{Change, Goal, Outcome, Progress, Stage}, stress::{sensors, Sample, STEADY}};
use std::{fmt::Write, fs::File, path::{Path, PathBuf}};

/// One load of the search.
#[derive(Clone, Debug)]
pub struct Run {
    pub stage: Stage,
    pub change: Change,
    pub light: bool,
    pub vram: bool,
    /// The changing Direct3D 12 load: it only looks for errors, so it has no score.
    pub dx12: bool,
    /// Seconds from the start of the search.
    pub at: f32,
    pub samples: Vec<Sample>,
    /// Work per second measured by the card itself; comparable only between runs of the same load.
    pub score: f32,
    /// The same from the middle piece of work, not from the quick ones.
    pub typical: Option<f32>,
    /// Frames per second of the slowest 1 % of pictures.
    pub low: Option<f32>,
    pub end: Ended,
    /// How many steps had their outcome when this load started: the place of its own step in [`Progress::tried`].
    pub step: usize,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ended { /** The load still runs. */ Running, Ok, Errors, Stopped }
/// What the whole search has in common.
#[derive(Clone, Debug)]
pub struct Head { pub card: String, pub driver: String, pub goal: Goal }

const COLUMNS: &str = "time_s,run,stage,load,power_limit_w,core_offset_mhz,memory_offset_mhz,clock_limit_mhz,gpu_temp_c,gpu_clock_mhz,gpu_voltage_v,gpu_power_w,gpu_load_pct,fps,score,result,chosen,steady,mem_clock_mhz,pstate,fan_pct,fan_rpm,gpu_mem_temp_c,gpu_hotspot_temp_c,limits,fps_1pct_low,score_median";

/// What holds the clock down. The driver's own reasons (power, heat and so on) come first. An RTX 5060 Ti says "voltage"
/// (NVIDIA calls it "reliability") without a break, even at rest, so that alone means little: a card with little to do is
/// "idle", and a clock at the set ceiling is held by the "clock_setting".
fn limits(r: &sensors::Reading, ceiling: Option<u32>) -> Option<String> {
    const VOLTAGE: u64 = 0x400;
    // the clock moves in steps of 15 MHz and stays one or two of them below the ceiling
    let held = ceiling.filter(|c| *c > 0).is_some_and(|c| r.gpu_mhz.is_some_and(|m| m + 30.0 >= c as f32));
    Some(match r.limits? {
        b if b & !VOLTAGE != 0 => names(b & !VOLTAGE),
        _ if r.gpu_load.is_some_and(|l| l < 50.0) => "idle".into(),
        _ if held => "clock_setting".into(),
        b => names(b),
    })
}
fn names(bits: u64) -> String {
    const NAMES: [(u64, &str); 10] = [(0x1, "idle"), (0x2, "clock_setting"), (0x4, "power"), (0x8, "hw_slowdown"), (0x10, "sync"), (0x20, "heat"), (0x40, "hw_heat"), (0x80, "hw_power"), (0x100, "display"), (0x400, "voltage")];
    let mut v: Vec<String> = NAMES.iter().filter(|n| bits & n.0 != 0).map(|n| n.1.into()).collect();
    let rest = NAMES.iter().fold(bits, |b, n| b & !n.0);
    if rest != 0 { v.push(format!("0x{rest:x}")); }
    if v.is_empty() { "none".into() } else { v.join("+") }
}

pub fn table(head: &Head, runs: &[Run], p: &Progress) -> String {
    let Head { card, driver, goal } = head;
    let goal = match goal { Goal::Quiet => "quiet", Goal::Faster => "faster" };
    let end = match &p.end { Some(Ok(_)) => "found", Some(Err(e)) if e == crate::gputune::STOPPED => "stopped", Some(Err(_)) => "failed", None => "running" };
    let mut out = format!("# NEXUS GPU log 1\n# nexus: {}\n# card: {card}\n# driver: {driver}\n# goal: {goal}\n# end: {end}\n{COLUMNS}\n", env!("CARGO_PKG_VERSION"));
    for (i, r) in runs.iter().enumerate() {
        // measurements between the steps belong to no step
        let outcome = p.tried.get(r.step).filter(|t| t.0 == r.change && !matches!(r.stage, Stage::Warmup | Stage::Baseline)).map(|t| t.1);
        let result = match (r.end, outcome) {
            (Ended::Running, _) => RUNNING,
            (Ended::Stopped, _) => "stopped",
            (Ended::Errors, _) => "errors",
            // a step ends with the load that failed; the ones before it were fine
            (_, Some(Outcome::Slower)) if runs.iter().rfind(|o| (o.step, o.change) == (r.step, r.change)).is_some_and(|o| (o.light, o.vram) == (r.light, r.vram)) => "slower",
            (_, Some(Outcome::Refused)) => "refused",
            _ => "ok",
        };
        let chosen = r.stage == Stage::Final && matches!(&p.end, Some(Ok(f)) if f.change == r.change);
        rows(&mut out, i + 1, r, &r.samples, result, chosen);
    }
    out
}
fn rows(out: &mut String, number: usize, r: &Run, samples: &[Sample], result: &str, chosen: bool) {
    let whole = |v: Option<i32>| v.map(|v| v.to_string()).unwrap_or_default();
    let part = |v: Option<f32>, digits: usize| v.map(|v| format!("{v:.digits$}")).unwrap_or_default();
    let stage = match r.stage { Stage::Warmup => "warmup", Stage::Baseline => "factory", Stage::Core => "core", Stage::Memory => "memory", Stage::Final => "final" };
    let load = if r.dx12 { "dx12" } else if r.vram { "memory" } else if r.light { "light" } else { "full" };
    for s in samples {
        let _ = writeln!(out, "{:.1},{number},{stage},{load},{},{},{},{},{},{},{},{},{},{},{},{result},{},{},{},{},{},{},{},{},{},{},{}", r.at + s.t,
            whole(r.change.power), whole(r.change.core), whole(r.change.memory), r.change.ceiling.filter(|c| *c != 0).map(|c| c.to_string()).unwrap_or_default(),
            part(s.r.gpu_temp, 1), part(s.r.gpu_mhz, 0), part(s.r.gpu_volts, 3), part(s.r.gpu_watts, 1), part(s.r.gpu_load, 0),
            part(Some(s.fps).filter(|f| *f > 0.0), 1), part(Some(r.score).filter(|v| *v > 0.0), 2), chosen as u8,
            (s.t >= STEADY && s.r.gpu_load.is_none_or(|l| l >= 90.0)) as u8, part(s.r.memory_mhz, 0), s.r.gpu_state.map(|p| format!("P{p}")).unwrap_or_default(),
            part(s.r.fan, 0), s.r.fan_rpm.map(|r| r.to_string()).unwrap_or_default(), part(s.r.memory_temp, 1), part(s.r.hotspot, 1),
            limits(&s.r, r.change.ceiling).unwrap_or_default(), part(r.low, 1), part(r.typical, 2));
    }
}

const RUNNING: &str = "running";
/// The end of a table whose search never ended: the computer froze or restarted, or NEXUS was closed.
const CUT: &str = "cut";

/// Adds the seconds of one load to the table on the disk as they come.
pub struct Live { file: File, run: Run, number: usize, done: usize }
impl Live {
    /// Writes everything known so far, then waits for the seconds of `run`. The log is an extra: when the disk refuses,
    /// the search goes on without it.
    pub fn begin(head: &Head, before: &[Run], p: &Progress, run: &Run) -> Option<Live> { Live::begin_in(&file(), head, before, p, run) }
    fn begin_in(path: &Path, head: &Head, before: &[Run], p: &Progress, run: &Run) -> Option<Live> {
        replace(path, &table(head, before, p)).ok()?;
        Some(Live { file: File::options().append(true).open(path).ok()?, run: run.clone(), number: before.len() + 1, done: 0 })
    }
    /// `samples` are all of this load so far.
    pub fn add(&mut self, samples: &[Sample]) {
        let Some(new) = samples.get(self.done..).filter(|n| !n.is_empty()) else { return };
        let mut text = String::new();
        rows(&mut text, self.number, &self.run, new, RUNNING, false);
        // on the disk at once, not in the memory of Windows: a freeze would take it
        let _ = std::io::Write::write_all(&mut self.file, text.as_bytes()).and_then(|_| self.file.sync_data());
        self.done = samples.len();
    }
    pub fn seen(&self) -> usize { self.done }
}
/// The old table stays whole until the new one is on the disk.
fn replace(path: &Path, table: &str) -> std::io::Result<()> {
    let new = path.with_extension("tmp");
    let mut f = File::create(&new)?;
    std::io::Write::write_all(&mut f, table.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&new, path)
}
/// Closes a table whose search never ended; `None` when it did. A freeze may leave the last line half written or as zeros.
fn mended(table: &str) -> Option<String> {
    let running = format!("# end: {RUNNING}");
    if !table.lines().any(|l| l == running) { return None; }
    let columns = COLUMNS.split(',').count();
    let mut out = String::new();
    for l in table.split_inclusive('\n').filter_map(|l| l.strip_suffix('\n')) {
        if l == running { let _ = writeln!(out, "# end: {CUT}"); }
        else if l.starts_with('#') || (l.split(',').count() == columns && !l.contains('\0')) { let _ = writeln!(out, "{}", l.replace(&format!(",{RUNNING},"), &format!(",{CUT},"))); }
    }
    Some(out)
}
/// At startup, when no search runs.
pub fn mend() {
    let Ok(bytes) = std::fs::read(file()) else { return };
    if let Some(t) = mended(&String::from_utf8_lossy(&bytes)) { let _ = replace(&file(), &t); }
}

fn file() -> PathBuf { crate::install::app_data_dir().join("gpu-search.csv") }
/// A new search starts: the old table no longer belongs to the last one.
pub fn forget() { let _ = std::fs::remove_file(file()); }
pub fn keep(table: &str) -> Result<(), String> { replace(&file(), table).map_err(|e| e.to_string()) }
pub fn exists() -> bool { file().is_file() }
pub fn copy_to(to: &Path) -> Result<(), String> { std::fs::copy(file(), to).map(|_| ()).map_err(|e| e.to_string()) }
/// "NEXUS-log-RTX-5060-Ti-quiet.csv": with the goal, so that logs of both searches fit in one folder.
pub fn file_name(card: &str) -> String { named(card, &std::fs::read_to_string(file()).unwrap_or_default()) }
fn named(card: &str, table: &str) -> String {
    let short = card.replace("NVIDIA", "").replace("GeForce", "");
    let mut words: Vec<&str> = short.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() { words.push("GPU"); }
    words.extend(table.lines().find_map(|l| l.strip_prefix("# goal: ")));
    format!("NEXUS-log-{}.csv", words.join("-"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{gputune::{Found, Reading}, stress::sensors};

    #[test]
    fn what_holds_the_clock() {
        let at = |bits, load, mhz, ceiling| limits(&sensors::Reading { limits: bits, gpu_load: Some(load), gpu_mhz: Some(mhz), ..Default::default() }, ceiling).unwrap_or_default();
        // the driver says the same all the time (seen on an RTX 5060 Ti)
        assert_eq!([at(Some(0x400), 9.0, 2197.0, Some(0)), at(Some(0x400), 98.0, 2655.0, Some(2670)), at(Some(0x400), 98.0, 2790.0, Some(0)), at(Some(0x400), 98.0, 2500.0, Some(2670))], ["idle", "clock_setting", "voltage", "voltage"]);
        // its other reasons are more exact than ours
        assert_eq!([at(Some(0x404), 98.0, 2655.0, Some(2670)), at(Some(0x660), 98.0, 2655.0, None), at(Some(0x3000), 9.0, 300.0, None), at(Some(0x1), 0.0, 300.0, None)], ["power", "heat+hw_heat+0x200", "0x3000", "idle"]);
        assert_eq!([at(Some(0), 98.0, 2790.0, None), at(None, 98.0, 2790.0, None)], ["none", ""]);
    }

    #[test]
    fn every_second_becomes_a_row() {
        let stock = Change { power: Some(180), core: Some(0), memory: Some(0), ceiling: Some(0) };
        let at = |core| Change { core: Some(core), ceiling: Some(2670), ..stock };
        let sample = |t| Sample { t, fps: 61.26, r: sensors::Reading { gpu_temp: Some(66.0), gpu_mhz: Some(2670.0), gpu_volts: Some(0.915), gpu_watts: Some(140.25), gpu_load: Some(98.0), memory_mhz: Some(14626.0), gpu_state: Some(0), fan: Some(34.0), fan_rpm: Some(1193), memory_temp: Some(54.0), limits: Some(0x400), ..Default::default() }, ..Default::default() };
        let run = |stage, change, step, end| Run { stage, change, light: false, vram: false, dx12: false, at: 10.0, samples: vec![sample(1.0), sample(3.0)], score: 20736.414, typical: Some(20700.0), low: Some(55.0), end, step };
        let runs = [run(Stage::Baseline, stock, 0, Ended::Ok), run(Stage::Core, at(60), 0, Ended::Ok), run(Stage::Core, at(90), 1, Ended::Ok), run(Stage::Core, at(120), 2, Ended::Errors), run(Stage::Final, at(45), 3, Ended::Ok)];
        let found = Found { at: String::new(), card: "X".into(), goal: Goal::Quiet, change: at(45), before: Reading::default(), after: Reading::default(), imported: false, crowded: false };
        let p = Progress { tried: vec![(at(60), Outcome::Passed), (at(90), Outcome::Slower), (at(120), Outcome::Errors), (at(45), Outcome::Passed)], end: Some(Ok(found)), ..Default::default() };
        let head = Head { card: "X".into(), driver: "621.47".into(), goal: Goal::Quiet };
        let t = table(&head, &runs, &p);
        let rows: Vec<Vec<&str>> = t.lines().filter(|l| !l.starts_with('#')).map(|l| l.split(',').collect()).collect();
        assert_eq!(rows.len(), 11);
        assert!(rows.iter().all(|r| r.len() == rows[0].len()), "{t}");
        assert_eq!(rows[1].join(","), "11.0,1,factory,full,180,0,0,,66.0,2670,0.915,140.2,98,61.3,20736.41,ok,0,0,14626,P0,34,1193,54.0,,voltage,55.0,20700.00");
        assert_eq!((rows[1][17], rows[2][17]), ("0", "1"));
        assert_eq!(rows[3][24], "clock_setting");
        let last = |i: usize| (rows[i][2], rows[i][5], rows[i][7], rows[i][15], rows[i][16]);
        assert_eq!([last(3), last(5), last(7), last(9)], [("core", "60", "2670", "ok", "0"), ("core", "90", "2670", "slower", "0"), ("core", "120", "2670", "errors", "0"), ("final", "45", "2670", "ok", "1")]);
        // only the load that failed is marked, not the whole step
        let light = |r: &Run| Run { light: true, ..r.clone() };
        let step = |second: Run| table(&head, &[Run { end: Ended::Ok, ..second.clone() }, light(&second)], &p).lines().filter(|l| !l.starts_with('#')).skip(1).step_by(2).map(|l| l.split(',').nth(15).unwrap().to_string()).collect::<Vec<_>>();
        assert_eq!((step(runs[2].clone()), step(runs[3].clone())), (vec!["ok".to_string(), "slower".into()], vec!["ok".to_string(), "errors".into()]));
        // the changing load has a name of its own and nothing to compare
        let t12 = table(&head, &[Run { dx12: true, score: 0.0, typical: None, low: None, ..runs[4].clone() }], &p);
        let row: Vec<&str> = t12.lines().last().unwrap().split(',').collect();
        assert_eq!((row[3], row[14], row[15], row[25], row[26]), ("dx12", "", "ok", "", ""));
        // stopped by the user: nothing is chosen
        let p = Progress { end: Some(Err(crate::gputune::STOPPED.into())), ..p };
        let t = table(&head, &runs, &p);
        assert!(t.contains("# end: stopped") && t.lines().filter(|l| !l.starts_with('#')).skip(1).all(|l| l.split(',').nth(16) == Some("0")));
    }

    #[test]
    fn a_freeze_leaves_the_table_up_to_the_last_second() {
        let dir = std::env::temp_dir().join(format!("nexus-gpulog-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("log.csv");
        let c = Change { power: Some(180), core: Some(240), memory: Some(0), ceiling: Some(2670) };
        let sample = |t| Sample { t, ..Default::default() };
        let done = Run { stage: Stage::Baseline, change: Change { core: Some(0), ..c }, light: false, vram: false, dx12: false, at: 0.0, samples: vec![sample(1.0)], score: 5.0, typical: None, low: None, end: Ended::Ok, step: 0 };
        let run = Run { stage: Stage::Core, change: c, at: 10.0, samples: vec![], score: 0.0, end: Ended::Running, ..done.clone() };
        let head = Head { card: "X".into(), driver: String::new(), goal: Goal::Quiet };
        let mut live = Live::begin_in(&path, &head, &[done.clone()], &Progress::default(), &run).unwrap();
        live.add(&[sample(1.0)]);
        live.add(&[sample(1.0), sample(2.0)]);
        live.add(&[sample(1.0), sample(2.0)]);
        let t = std::fs::read_to_string(&path).unwrap();
        // the same as if the table had been written at once
        assert_eq!(t, table(&head, &[done, Run { samples: vec![sample(1.0), sample(2.0)], ..run }], &Progress::default()));
        // the computer froze while the third second was being written
        for rest in ["", "13.0,2,co", "13.0,2,core,full,180,240,0,2670,,,,,,,,running,0,0,,,,,,", "\0\0\0\0\0\n", "13.0,2,core,full,180\0\0\0"] {
            let m = mended(&format!("{t}{rest}")).unwrap();
            let rows: Vec<&str> = m.lines().filter(|l| !l.starts_with('#')).skip(1).collect();
            assert!(m.contains("# end: cut\n") && m.contains(COLUMNS) && !m.contains(RUNNING), "{m}");
            assert_eq!(rows, ["1.0,1,factory,full,180,0,0,2670,,,,,,,5.00,ok,0,0,,,,,,,,,", "11.0,2,core,full,180,240,0,2670,,,,,,,,cut,0,0,,,,,,,,,", "12.0,2,core,full,180,240,0,2670,,,,,,,,cut,0,0,,,,,,,,,"]);
            assert_eq!(mended(&m), None);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_name_from_any_card() {
        let t = table(&Head { card: "X".into(), driver: String::new(), goal: Goal::Faster }, &[], &Progress::default());
        assert_eq!(named("NVIDIA GeForce RTX 5060 Ti", &t), "NEXUS-log-RTX-5060-Ti-faster.csv");
        assert_eq!((named("A/B:C", ""), named("", "")), ("NEXUS-log-A-B-C.csv".into(), "NEXUS-log-GPU.csv".into()));
    }
}
