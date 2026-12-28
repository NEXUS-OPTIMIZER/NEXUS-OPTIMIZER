//! Every library item and Smart Scan hint as a PowerShell script from `assets/library.ps1`.
//!
//! The scripts are compiled into the EXE. The user sees exactly the text that runs: `Script::code` is both shown and
//! executed. The elevated helper gets only script ids, so nothing outside the EXE can decide what runs as administrator.
use crate::tweaks::{
    defs::{Hive, Location, RegValue},
    elevate, state,
    system::system32,
};
use std::{path::PathBuf, process::Command, sync::OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Check, Change, Open, Restart }

#[derive(Debug)]
pub struct Script {
    pub id: &'static str,
    pub kind: Kind,
    pub admin: bool,
    /// Asks the user to choose from a list, so it can't be part of a batch.
    pub pick: bool,
    /// Takes long or loads the PC, so only the thorough check includes it.
    pub slow: bool,
    name: Option<&'static str>,
    /// Library items this script does.
    pub titles: Vec<&'static str>,
    /// Smart Scan hints this script does.
    pub hints: Vec<&'static str>,
    pub about: &'static str,
    /// Typical running time, without waiting for the user.
    pub secs: f32,
    pub warning: Option<&'static str>,
    body: String,
    undo: Option<String>,
}

const SOURCE: &str = include_str!("../assets/library.ps1");

fn parse(text: &'static str) -> Result<Vec<Script>, String> {
    let mut helpers: Vec<(&str, String)> = vec![];
    let mut out: Vec<Script> = vec![];
    let mut helper = false;
    for line in text.lines() {
        let Some(tag) = line.strip_prefix('#').filter(|t| t.starts_with(['@', 'n', 't', 'r', 'd', 's', 'w', 'i', 'u']) && !line.starts_with("# ")) else {
            let target = if helper { helpers.last_mut().map(|h| &mut h.1) } else { out.last_mut().map(|s| s.undo.as_mut().unwrap_or(&mut s.body)) };
            if let Some(t) = target { t.push_str(line); t.push('\n'); }
            continue;
        };
        if let Some(name) = tag.strip_prefix("@include ") { helpers.push((name, String::new())); helper = true; continue; }
        if let Some(head) = tag.strip_prefix("@ ") {
            let mut w = head.split(' ');
            let id = w.next().unwrap_or_default();
            let kind = match w.next() { Some("check") => Kind::Check, Some("change") => Kind::Change, Some("open") => Kind::Open, Some("restart") => Kind::Restart, k => return Err(format!("{id}: {k:?}")) };
            let rest: Vec<&str> = w.collect();
            if let Some(x) = rest.iter().find(|x| !["admin", "pick", "slow"].contains(x)) { return Err(format!("{id}: {x}")); }
            out.push(Script { id, kind, admin: rest.contains(&"admin"), pick: rest.contains(&"pick"), slow: rest.contains(&"slow"), name: None, titles: vec![], hints: vec![], about: "", secs: 0.0, warning: None, body: String::new(), undo: None });
            helper = false;
            continue;
        }
        let s = out.last_mut().ok_or_else(|| format!("poza skryptem: {line}"))?;
        match tag.split_once(' ').unwrap_or((tag, "")) {
            ("n", v) => s.name = Some(v),
            ("t", v) => s.titles.push(v),
            ("r", v) => s.hints.push(v),
            ("d", v) => s.about = v,
            ("s", v) => s.secs = v.parse().map_err(|_| format!("{}: {line}", s.id))?,
            ("w", v) => s.warning = Some(v),
            ("undo", _) => s.undo = Some(String::new()),
            ("include", v) => {
                let h = &helpers.iter().find(|h| h.0 == v).ok_or_else(|| format!("{}: brak pomocnika {v}", s.id))?.1;
                s.undo.as_mut().unwrap_or(&mut s.body).push_str(h);
            }
            _ => return Err(format!("{}: {line}", s.id)),
        }
    }
    Ok(out)
}

pub fn all() -> &'static [Script] {
    static S: OnceLock<Vec<Script>> = OnceLock::new();
    S.get_or_init(|| parse(SOURCE).expect("assets/library.ps1 is valid (covered by a test)"))
}
pub fn find(id: &str) -> Option<&'static Script> { all().iter().find(|s| s.id == id) }

/// `%ProgramData%`, taken from the system drive and not from a variable the user could change.
fn program_data() -> PathBuf {
    let sys = system32("");
    sys.ancestors().nth(2).map_or_else(|| PathBuf::from("C:\\"), |p| p.to_path_buf()).join("ProgramData")
}

impl Script {
    pub fn title(&self) -> &'static str { self.name.or(self.titles.first().copied()).or(self.hints.first().copied()).unwrap_or(self.id) }
    pub fn batch(&self) -> bool { !self.pick && matches!(self.kind, Kind::Check | Kind::Change) }
    pub fn has_undo(&self) -> bool { self.undo.is_some() }
    /// The state saved by the last run; it exists only while there is something to undo.
    fn undo_file(&self) -> PathBuf { (if self.admin { program_data().join("NEXUS-OPTIMIZER") } else { crate::install::app_data_dir() }).join("undo").join(format!("{}.json", self.id)) }
    pub fn can_undo(&self) -> bool { self.has_undo() && self.undo_file().is_file() }

    /// The complete script in the chosen language, as shown and as run.
    pub fn code(&self, undo: bool) -> String { crate::lang::script(&self.source(undo), crate::lang::current()) }
    /// The same in Polish, as written in `library.ps1`.
    pub fn source(&self, undo: bool) -> String {
        let body = if undo { self.undo.as_deref().unwrap_or_default() } else { &self.body };
        let mut o = format!("# {}{}\n# {}\n", if undo { "Cofnij: " } else { "" }, self.title(), self.about);
        if self.admin { o += "# Wymaga uprawnień administratora.\n"; }
        o += "[Console]::OutputEncoding = [Text.Encoding]::UTF8\n$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'\ntrap { \"Błąd: $($_.Exception.Message)\"; exit 1 }\n";
        if self.kind == Kind::Check { o += "function Ok($text) { \"[OK] $text\" }\nfunction Bad($text, $fix) { \"[!$fix] $text\" }\n"; }
        if body.contains("$undoFile") { o += &format!("$undoFile = \"$env:{}\\NEXUS-OPTIMIZER\\undo\\{}.json\"\n", if self.admin { "ProgramData" } else { "APPDATA" }, self.id); }
        o += "\n";
        o += body.trim();
        o.push('\n');
        if undo {
            if !body.contains("$undoFile") { o += &format!("$undoFile = \"$env:ProgramData\\NEXUS-OPTIMIZER\\undo\\{}.json\"\n", self.id); }
            o += "Remove-Item $undoFile -ErrorAction SilentlyContinue\n";
        }
        o
    }
}

/// One thing a check found wrong, with what repairs it.
#[derive(Clone, PartialEq, Debug)]
pub struct Problem { pub check: &'static str, pub text: String, pub fix: Fix }
#[derive(Clone, Copy, Debug)]
pub enum Fix { Script(&'static Script), Tweak(&'static str) }
impl PartialEq for Fix { fn eq(&self, o: &Self) -> bool { self.id() == o.id() } }
impl Fix {
    pub fn id(&self) -> &'static str { match self { Fix::Script(s) => s.id, Fix::Tweak(id) => id } }
    /// Can it run together with other repairs, without questions or a restart?
    pub fn batch(&self) -> bool { match self { Fix::Script(s) => s.batch(), Fix::Tweak(_) => true } }
    fn parse(id: &str) -> Option<Fix> {
        match id.strip_prefix("tweak:") { Some(t) => crate::tweaks::defs::find(t).map(|t| Fix::Tweak(&t.id)), None => find(id).map(Fix::Script) }
    }
}
#[derive(Clone, PartialEq, Debug)]
pub enum Verdict { Good, Bad(Vec<Problem>), Info }

/// What a check itself concluded.
pub fn verdict(check: &'static str, text: &str) -> Verdict {
    let mut good = false;
    let mut bad = vec![];
    for l in text.lines() {
        if l.starts_with("[OK] ") { good = true; }
        else if let Some((id, t)) = l.strip_prefix("[!").and_then(|l| l.split_once("] ")) { if let Some(fix) = Fix::parse(id) { bad.push(Problem { check, text: t.into(), fix }); } }
    }
    if !bad.is_empty() { Verdict::Bad(bad) } else if good { Verdict::Good } else { Verdict::Info }
}
/// One line of a result, sorted for people.
#[derive(Clone, Debug)]
pub enum Line { Good(String), Bad(String, Option<Fix>), Note(String) }
/// A result line by line: what is fine, what needs a repair (and which), and plain information.
pub fn lines(text: &str) -> Vec<Line> {
    text.lines().map(str::trim).filter(|l| !l.is_empty()).map(|l| {
        if let Some(t) = l.strip_prefix("[OK] ").or_else(|| l.strip_prefix("✔ ")) { return Line::Good(t.into()); }
        if let Some((id, t)) = l.strip_prefix("[!").and_then(|l| l.split_once("] ")) { return Line::Bad(t.into(), Fix::parse(id)); }
        if let Some(t) = l.strip_prefix("⚠ ").or_else(|| l.strip_prefix("✖ ")) { return Line::Bad(t.into(), None); }
        Line::Note(l.into())
    }).collect()
}
/// The same text for people.
pub fn pretty(text: &str) -> String {
    text.lines().map(|l| match l.strip_prefix("[OK] ") { Some(t) => format!("✔ {t}"), None => match l.strip_prefix("[!").and_then(|l| l.split_once("] ")) { Some((_, t)) => format!("⚠ {t}"), None => l.to_string() } }).collect::<Vec<_>>().join("\n")
}

/// Checks for the automatic check-up: the quick ones, or all of them.
pub fn checkup(full: bool) -> Vec<&'static Script> { all().iter().filter(|s| s.kind == Kind::Check && (full || !s.slow && !s.admin)).collect() }

/// What a library item or a hint does when clicked.
#[derive(Clone, Copy, Debug)]
pub enum Target { Script(&'static Script), Tweak(&'static str), UndoLast }

pub fn target(name: &str) -> Option<Target> {
    Some(match name {
        "Ogranicz aplikacje działające w tle" => Target::Tweak("browsers_background_off"),
        "Włącz Windows Game Mode" | "Włącz Gaming Mode" => Target::Tweak("game_mode_on"),
        "Ustaw właściwy tryb wyświetlania gry" => Target::Tweak("windowed_games"),
        "Sprawdź VRR / Adaptive Sync" => Target::Tweak("vrr_on"),
        "Wyłącz akcelerację myszy" => Target::Tweak("mouse_accel_off"),
        "Skróć opóźnienie menu Windows" => Target::Tweak("menu_delay_short"),
        "Hibernacja zajmuje miejsce na dysku" => Target::Tweak("hibernation_off"),
        "Cofnij ostatnią zmianę po pogorszeniu stabilności" => Target::UndoLast,
        _ => Target::Script(all().iter().find(|s| s.titles.contains(&name) || s.hints.contains(&name) || s.id == name)?),
    })
}

/// How long a script should take here. A check does the same work every time, so its last run on this PC is the best
/// estimate; a change may have had nothing to do last time, or waited for the user.
pub fn estimate(s: &Script, runs: &Runs) -> f32 {
    runs.get(s.id).filter(|r| s.kind == Kind::Check && r.ok && r.secs > 0.0).map_or(s.secs, |r| r.secs)
}
/// `około 2 s`, `około 25 s`, `około 4 min`.
pub fn show_time(secs: f32, en: bool) -> String {
    let about = if en { "about" } else { "około" };
    if secs < 10.0 { format!("{about} {:.0} s", secs.max(1.0)) }
    else if secs < 57.5 { format!("{about} {:.0} s", (secs / 5.0).round() * 5.0) }
    else { format!("{about} {:.0} min", (secs / 60.0).round().max(1.0)) }
}

// ───────────────────────────── running ─────────────────────────────
pub fn powershell(code: &str, elevated: bool) -> Result<String, String> {
    let mut c: Command = crate::hidden_command(system32("WindowsPowerShell\\v1.0\\powershell.exe"));
    if elevated {
        // these variables may come from the user's own settings
        c.env("PSModulePath", system32("WindowsPowerShell\\v1.0\\Modules")).env("ProgramData", program_data()).current_dir(system32(""));
    }
    let out = c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "RemoteSigned", "-Command", code]).output().map_err(|e| format!("Nie można uruchomić PowerShell: {e}"))?;
    // some Windows tools answer in UTF-16
    let clean = |b: &[u8]| String::from_utf8_lossy(b).replace(['\0', '\u{feff}'], "").replace('\r', "").trim().to_string();
    let (text, err) = (clean(&out.stdout), clean(&out.stderr));
    let text = text.lines().map(str::trim_end).collect::<Vec<_>>().join("\n");
    if out.status.success() { Ok(if text.is_empty() { "Gotowe.".into() } else { text }) }
    else { Err(match (text.is_empty(), err.is_empty()) { (false, _) => text, (true, false) => err, _ => format!("Skrypt zakończył się kodem {:?}.", out.status.code()) }) }
}

/// Result of one script in a batch.
pub struct Outcome { pub id: &'static str, pub result: Result<String, String>, pub secs: f32 }

fn timed(s: &Script, undo: bool, elevated: bool) -> (Result<String, String>, f32) { timed_in(s, undo, elevated, None) }
fn timed_in(s: &Script, undo: bool, elevated: bool, delay: Option<u32>) -> (Result<String, String>, f32) {
    let t = std::time::Instant::now();
    let code = match delay { Some(secs) if !undo => s.code(false).replacen(DELAY, &format!("$delay = {secs}"), 1), _ => s.code(undo) };
    let r = powershell(&code, elevated);
    (r, t.elapsed().as_secs_f32())
}

/// Runs scripts one after another. All those needing administrator rights share a single UAC prompt.
/// They go first, so the prompt comes while the user is still there.
pub fn run(list: &[&'static Script], undo: bool) -> Vec<Outcome> {
    let (admin, plain): (Vec<&'static Script>, Vec<&'static Script>) = list.iter().copied().partition(|s| s.admin);
    let mut out: Vec<Outcome> = vec![];
    if !admin.is_empty() {
        match run_elevated(&admin, undo) {
            Ok(v) => out.extend(admin.iter().zip(v).map(|(s, (result, secs))| Outcome { id: s.id, result, secs })),
            Err(e) => out.extend(admin.iter().map(|s| Outcome { id: s.id, result: Err(e.clone()), secs: 0.0 })),
        }
    }
    out.extend(plain.iter().map(|s| { let (result, secs) = timed(s, undo, false); Outcome { id: s.id, result, secs } }));
    out
}

/// The line in a restart script that sets its countdown, so the user can pick the moment.
const DELAY: &str = "$delay = 60";
/// Longest countdown NEXUS offers: one day.
pub const MAX_DELAY: u32 = 86_400;
/// Can this script restart the PC at a moment the user picks?
pub fn timed_restart(s: &Script) -> bool { s.kind == Kind::Restart && s.code(false).contains(DELAY) }

/// Runs a restart script with its countdown set to `secs`.
pub fn restart_in(s: &'static Script, secs: u32) -> Outcome {
    let secs = secs.min(MAX_DELAY);
    let (result, secs_taken) = if s.admin {
        match run_elevated_as(&[s], &format!("in{secs}")) { Ok(mut v) => v.remove(0), Err(e) => (Err(e), 0.0) }
    } else { timed_in(s, false, false, Some(secs)) };
    Outcome { id: s.id, result, secs: secs_taken }
}

/// When a script last ran and what it said. Kept in the user's data folder, so updates of NEXUS don't touch it.
#[derive(Clone, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub struct LastRun { pub at: String, pub ok: bool, #[serde(default)] pub text: String, #[serde(default)] pub secs: f32 }
pub type Runs = std::collections::BTreeMap<String, LastRun>;

pub fn runs_file() -> PathBuf { crate::install::app_data_dir().join("script-runs.json") }
pub fn load_runs(path: &std::path::Path) -> Runs {
    let Ok(text) = std::fs::read_to_string(path) else { return Runs::new() };
    // a damaged file is set aside, not overwritten
    serde_json::from_str(&text).unwrap_or_else(|_| { let _ = std::fs::rename(path, path.with_extension("bad.json")); Runs::new() })
}
pub fn save_runs(path: &std::path::Path, list: &[Outcome]) -> Result<(), String> {
    let mut runs = load_runs(path);
    for o in list {
        let (Ok(t) | Err(t)) = &o.result;
        runs.insert(o.id.into(), LastRun { at: state::now(), ok: o.result.is_ok(), text: t.chars().take(6000).collect(), secs: o.secs });
    }
    state::write_atomic(path, &serde_json::to_string(&runs).map_err(|e| e.to_string())?)
}

/// Runs checks: administrator ones first, then the quick ones side by side, then those that load the PC one by one.
/// `done` counts finished checks; setting `stop` ends the run early and keeps what is ready.
pub fn run_checks(list: &[&'static Script], done: &std::sync::atomic::AtomicUsize, stop: &std::sync::atomic::AtomicBool) -> Vec<Outcome> {
    use std::sync::{atomic::{AtomicUsize, Ordering::Relaxed}, Mutex};
    let mut out = vec![];
    let admin: Vec<&'static Script> = list.iter().copied().filter(|s| s.admin).collect();
    if !admin.is_empty() { out = run(&admin, false); done.fetch_add(admin.len(), Relaxed); }
    let (slow, quick): (Vec<&'static Script>, Vec<&'static Script>) = list.iter().copied().filter(|s| !s.admin).partition(|s| s.slow);
    for (group, workers) in [(quick, 4), (slow, 1)] {
        let (next, ready) = (AtomicUsize::new(0), Mutex::new(vec![]));
        std::thread::scope(|t| for _ in 0..workers {
            t.spawn(|| while let Some(s) = group.get(next.fetch_add(1, Relaxed)) {
                if stop.load(Relaxed) { return; }
                let (result, secs) = timed(s, false, false);
                ready.lock().unwrap_or_else(|e| e.into_inner()).push(Outcome { id: s.id, result, secs });
                done.fetch_add(1, Relaxed);
            });
        });
        out.extend(ready.into_inner().unwrap_or_else(|e| e.into_inner()));
    }
    out
}

const ARG: &str = "--nexus-script";

fn run_elevated(list: &[&'static Script], undo: bool) -> Result<Vec<(Result<String, String>, f32)>, String> { run_elevated_as(list, if undo { "undo" } else { "run" }) }
fn run_elevated_as(list: &[&'static Script], mode: &str) -> Result<Vec<(Result<String, String>, f32)>, String> {
    let token = format!("{:x}{:x}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
    let ids: Vec<&str> = list.iter().map(|s| s.id).collect();
    elevate::runas(&format!("{ARG} {token} {mode} {} {}", ids.join(","), crate::lang::current().code())).map_err(|f| f.msg)?;
    let text = std::fs::read_to_string(result_file(&token)).map_err(|_| "Skrypt nie zwrócił wyniku.".to_string())?;
    let v: Vec<(Result<String, String>, f32)> = serde_json::from_str(&text).map_err(|_| "Nie można odczytać wyniku skryptu.".to_string())?;
    if v.len() == list.len() { Ok(v) } else { Err("Niepełny wynik skryptu.".into()) }
}
fn result_file(token: &str) -> PathBuf { program_data().join("NEXUS-OPTIMIZER").join(format!("out-{token}.json")) }

/// Entry point of the elevated helper: `Some(exit code)` when this process was started as one.
pub fn run_if_helper() -> Option<i32> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first()? != ARG { return None; }
    Some(match helper_job(&a) { Some((token, mode, list, lang)) => { crate::lang::set(lang); carry_out(token, mode, &list) } None => 21 })
}
/// What the elevated helper is asked to do.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode { Run, Undo, /** a restart script, with its countdown in seconds */ In(u32) }
/// Accepts only known ids and a token that can't leave the folder.
fn helper_job(a: &[String]) -> Option<(&str, Mode, Vec<&'static Script>, crate::lang::Lang)> {
    let [_, token, mode, ids, lang] = a else { return None };
    if token.is_empty() || token.len() > 64 || !token.chars().all(|c| c.is_ascii_hexdigit()) { return None; }
    let mode = match mode.as_str() {
        "run" => Mode::Run, "undo" => Mode::Undo,
        m => Mode::In(m.strip_prefix("in").filter(|n| !n.is_empty() && n.len() <= 6 && n.bytes().all(|b| b.is_ascii_digit()))?.parse().ok().filter(|n| *n <= MAX_DELAY)?),
    };
    let list: Vec<_> = ids.split(',').map(find).collect::<Option<_>>()?;
    let fits = |s: &&Script| s.admin && match mode { Mode::Run => true, Mode::Undo => s.has_undo(), Mode::In(_) => timed_restart(s) };
    list.iter().all(fits).then_some((token, mode, list, crate::lang::Lang::from_code(lang)?))
}
fn carry_out(token: &str, mode: Mode, list: &[&'static Script]) -> i32 {
    use std::io::Write;
    let file = result_file(token);
    let Some(dir) = file.parent() else { return 21 };
    if std::fs::create_dir_all(dir).is_err() { return 21; }
    // results of earlier runs; they belong to the administrator, so NEXUS itself can't remove them
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.starts_with("out-") && n.ends_with(".json") { let _ = std::fs::remove_file(e.path()); }
    }
    let Ok(mut f) = std::fs::OpenOptions::new().write(true).create_new(true).open(&file) else { return 21 };
    let results: Vec<(Result<String, String>, f32)> = list.iter().map(|s| match mode { Mode::Run => timed(s, false, true), Mode::Undo => timed(s, true, true), Mode::In(n) => timed_in(s, false, true, Some(n)) }).collect();
    match serde_json::to_vec(&results).map(|b| f.write_all(&b)) { Ok(Ok(())) => 0, _ => 22 }
}

// ───────────────────────── scripts for tweaks, DNS and caches ─────────────────────────
fn quote(s: &str) -> String { format!("'{}'", s.replace('\'', "''")) }

/// The same registry change as a script. NEXUS itself makes it through its engine, which also backs it up and checks it.
pub fn registry_code(title: &str, about: &str, ops: &[(Location, RegValue)]) -> String {
    let (title, about) = (&crate::lang::tx(title), &crate::lang::tx(about));
    let mut o = format!("# {title}\n# {about}\n");
    if ops.iter().any(|(at, _)| at.needs_admin()) { o += &format!("# {}\n", crate::lang::tx("Wymaga uprawnień administratora.")); }
    o += "$ErrorActionPreference = 'Stop'\n";
    for (at, v) in ops {
        o.push('\n');
        if at.via.is_some() { o += &format!("powercfg.exe /hibernate {}\n", if matches!(v, RegValue::Dword { value: 0 } | RegValue::Absent) { "off" } else { "on" }); continue; }
        let (key, name) = (format!("$key = {}\n", quote(&format!("{}:\\{}", match at.hive { Hive::Hkcu => "HKCU", Hive::Hklm => "HKLM" }, at.key))), quote(&at.name));
        o += &key;
        if let Some(flag) = &at.flag {
            // one name=value; item inside a longer text
            o += &format!("$old = (Get-ItemProperty $key -ErrorAction SilentlyContinue).{}\n$items = @(\"$old\" -split ';' | Where-Object {{ $_ -and $_ -notlike {} }})\n", at.name, quote(&format!("{flag}=*")));
            if let RegValue::String { value } = v { o += &format!("$items += {}\n", quote(&format!("{flag}={value}"))); }
            o += &format!("if (-not (Test-Path $key)) {{ New-Item $key -Force | Out-Null }}\nif ($items) {{ New-ItemProperty $key -Name {name} -Value (($items -join ';') + ';') -PropertyType String -Force | Out-Null }}\nelse {{ Remove-ItemProperty $key -Name {name} -ErrorAction SilentlyContinue }}\n");
            continue;
        }
        let (value, kind) = match v {
            RegValue::Absent if at.name.is_empty() => { o += "Remove-Item $key -Recurse -ErrorAction SilentlyContinue\n"; continue; }
            RegValue::String { value } if at.name.is_empty() => { o += &format!("if (-not (Test-Path $key)) {{ New-Item $key -Force | Out-Null }}\nSet-Item $key -Value {}\n", quote(value)); continue; }
            RegValue::Absent => { o += &format!("Remove-ItemProperty $key -Name {name} -ErrorAction SilentlyContinue\n"); continue; }
            RegValue::Dword { value } => (value.to_string(), "DWord"),
            RegValue::String { value } => (quote(value), "String"),
            RegValue::Raw { reg_type: 3, hex } => (format!("([byte[]]({}))", hex.as_bytes().chunks(2).map(|c| format!("0x{}", String::from_utf8_lossy(c))).collect::<Vec<_>>().join(",")), "Binary"),
            RegValue::Raw { reg_type, hex } => { o += &format!("# {}: typ {reg_type}, dane {hex}. Tę wartość przywraca tylko NEXUS.\n", at.name); continue; }
        };
        o += &format!("if (-not (Test-Path $key)) {{ New-Item $key -Force | Out-Null }}\nNew-ItemProperty $key -Name {name} -Value {value} -PropertyType {kind} -Force | Out-Null\n");
    }
    o
}

pub fn dns_code(title: &str, adapter: &str, servers: &state::DnsServers) -> String {
    let list: Vec<String> = servers.ipv4.iter().map(|a| quote(&a.to_string())).chain(servers.ipv6.iter().map(|a| quote(&a.to_string()))).collect();
    let set = if list.is_empty() { "-ResetServerAddresses".into() } else { format!("-ServerAddresses {}", list.join(", ")) };
    format!("# DNS: {title}\n# {}\n$ErrorActionPreference = 'Stop'\nSet-DnsClientServerAddress -InterfaceAlias {} {set}\nClear-DnsClientCache\n", crate::lang::tx("Wymaga uprawnień administratora."), quote(adapter))
}

pub fn write_ps1(path: &std::path::Path, admin: bool, code: &str) -> Result<(), String> {
    if let Some(d) = path.parent() { std::fs::create_dir_all(d).map_err(|e| e.to_string())?; }
    // the mark makes Windows PowerShell read Polish letters correctly
    let text = format!("\u{feff}{}{code}", if admin { "#Requires -RunAsAdministrator\n" } else { "" }).replace('\n', "\r\n");
    std::fs::write(path, text).map_err(|e| e.to_string())
}

/// Writes every script as a `.ps1` file, ready to read or run outside NEXUS. Returns how many.
pub fn export(dir: &std::path::Path, build: u32) -> Result<usize, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut n = 0;
    let mut save = |name: String, admin: bool, code: String| -> Result<(), String> {
        n += 1;
        write_ps1(&dir.join(format!("{name}.ps1")), admin, &code)
    };
    for s in all() {
        save(s.id.into(), s.admin, s.code(false))?;
        if s.has_undo() { save(format!("{}-cofnij", s.id), s.admin, s.code(true))?; }
    }
    for t in crate::tweaks::defs::all().iter().filter(|t| t.supports(build)) {
        let ops: Vec<_> = t.ops(build).map(|o| (o.at.clone(), o.target.clone())).collect();
        save(format!("tweak-{}", t.id), t.needs_admin(build), registry_code(t.title(false), t.description(false), &ops))?;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_library_item_and_hint_does_something() {
        for i in crate::optimization_catalog::catalog() { assert!(target(i.title).is_some(), "{}", i.title); }
        for t in ["game_mode_on", "browsers_background_off", "windowed_games", "vrr_on", "hibernation_off", "mouse_accel_off", "menu_delay_short"] { assert!(crate::tweaks::defs::find(t).is_some(), "{t}"); }
        let hints = crate::all_hints();
        assert!(hints.len() >= 18, "{}", hints.len());
        for h in hints { assert!(target(&h).is_some(), "{h}"); }
    }

    #[test]
    fn results_read_line_by_line() {
        let l = lines("Ostatnie uruchomienie: 21.12.2026\n[OK] Secure Boot jest włączony.\n\n[!restart_pc] Windows działa od 9 dni.\n[!nothing_like_this] x\n⚠ Uwaga\n✔ Gotowe");
        let kinds: Vec<String> = l.iter().map(|x| match x { Line::Good(t) => format!("ok {t}"), Line::Bad(t, f) => format!("bad {t} {}", f.map_or("-", |f| f.id())), Line::Note(t) => format!("note {t}") }).collect();
        assert_eq!(kinds, ["note Ostatnie uruchomienie: 21.12.2026", "ok Secure Boot jest włączony.", "bad Windows działa od 9 dni. restart_pc", "bad x -", "bad Uwaga -", "ok Gotowe"]);
    }

    #[test]
    fn scripts_are_complete() {
        let mut ids = std::collections::HashSet::new();
        for s in all() {
            assert!(ids.insert(s.id) && s.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'), "{}", s.id);
            assert!(s.secs >= 1.0 && s.secs <= 600.0, "{}", s.id);
            assert!(!s.about.is_empty() && !s.titles.is_empty() | !s.hints.is_empty() | s.name.is_some(), "{}", s.id);
            if s.kind == Kind::Check {
                // every problem a check can report leads to a repair that exists
                let fixes: Vec<&str> = s.body.split("Bad ").skip(1).filter_map(|p| p.lines().next()).filter_map(|l| { let q: Vec<&str> = l.split('\'').collect(); q.iter().copied().find(|w| Fix::parse(w).is_some()) }).collect();
                assert_eq!(fixes.len(), s.body.matches("Bad \"").count() + s.body.matches("Bad '").count(), "{}", s.id);
            }
            // Windows accepts at most 32767 characters on a command line
            for undo in [false, true] { assert!(s.code(undo).len() < 20_000, "{}", s.id); }
            // what the script itself does, without the shared functions it includes
            let own = SOURCE.split(&format!("\n#@ {} ", s.id)).nth(1).and_then(|t| t.split("\n#@ ").next()).unwrap().split("\n#undo").next().unwrap();
            let saves = ["Add-Undo @{", "Set-Reg ", "Set-Cs2Value ", "Set-Screen ", "Set-Content $undoFile"].iter().any(|x| own.contains(x));
            assert_eq!(saves, s.has_undo(), "{}", s.id);
            if s.kind == Kind::Check { assert!(!s.has_undo() && !s.pick, "{}", s.id); }
            // an administrator script may run under another account, so it must not touch the user's own settings
            if s.admin { assert!(!s.body.contains("HKCU") && !s.body.contains("$env:APPDATA"), "{}", s.id); }
        }
    }

    #[test]
    fn forbidden_changes_stay_out() {
        for s in all() {
            let c = s.code(false).to_lowercase();
            for bad in ["disablerealtimemonitoring $true", "-enabled false", "useplatformclock", "disabledynamictick", "tcpackfrequency", "tcpnodelay", "stop-service", "cpmincores"] { assert!(!c.contains(bad), "{}: {bad}", s.id); }
        }
    }

    #[test]
    fn powershell_accepts_every_script() {
        let dir = std::env::temp_dir().join(format!("nexus-scripts-{}", std::process::id()));
        let n = export(&dir, 26100).unwrap();
        for l in crate::lang::Lang::ALL { for s in all() { for undo in [false, true] { write_ps1(&dir.join(format!("{}-{undo}-{}.ps1", s.id, l.code())), false, &crate::lang::script(&s.source(undo), l)).unwrap(); } } }
        let check = format!("$bad=@(Get-ChildItem {} -Filter *.ps1 | ForEach-Object {{ $e=$null; $t=$null; [void][Management.Automation.Language.Parser]::ParseFile($_.FullName,[ref]$t,[ref]$e); if($e.Count){{ \"$($_.Name): $($e[0].Message)\" }} }}); if($bad.Count){{ $bad; exit 1 }}; 'ok'", quote(&dir.display().to_string()));
        let r = powershell(&check, false);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(n > 180, "{n}");
        assert_eq!(r, Ok("ok".into()));
    }

    #[test]
    fn last_runs_are_kept() {
        let p = std::env::temp_dir().join(format!("nexus-runs-{}.json", std::process::id()));
        // an entry of a script this version doesn't know must survive
        std::fs::write(&p, r#"{"removed_script":{"at":"2026-01-01T00:00:00Z","ok":true}}"#).unwrap();
        save_runs(&p, &[Outcome { id: "heat_check", result: Ok("a".into()), secs: 15.0 }, Outcome { id: "ram_check", result: Err("b".into()), secs: 90.0 }]).unwrap();
        save_runs(&p, &[Outcome { id: "heat_check", result: Ok("ż".repeat(9000)), secs: 21.0 }, Outcome { id: "driver_gpu", result: Ok("c".into()), secs: 3.0 }]).unwrap();
        let r = load_runs(&p);
        assert_eq!((r.len(), r["ram_check"].ok, r["ram_check"].text.as_str(), r["heat_check"].text.chars().count()), (4, false, "b", 6000));
        // measured time only for a check that worked
        let time = |id: &str| estimate(find(id).unwrap(), &r);
        assert_eq!((time("heat_check"), time("ram_check"), time("driver_gpu")), (21.0, find("ram_check").unwrap().secs, 240.0));
        assert!(state::parse_utc(&r["heat_check"].at).is_some());
        std::fs::write(&p, "broken").unwrap();
        assert!(load_runs(&p).is_empty() && p.with_extension("bad.json").exists());
        std::fs::remove_file(p.with_extension("bad.json")).unwrap();
    }

    #[test]
    fn checks_judge_themselves() {
        let v = verdict("ram_check", "[OK] a\n[!bios_restart] wolno\n[!tweak:vrr_on] x\ninfo");
        let Verdict::Bad(p) = &v else { panic!("{v:?}") };
        assert_eq!((p.len(), p[0].fix.id(), p[0].text.as_str(), p[1].fix.id(), p[0].fix.batch(), p[1].fix.batch()), (2, "bios_restart", "wolno", "vrr_on", false, true));
        assert_eq!((verdict("ram_check", "[OK] a\nb"), verdict("ram_check", "b")), (Verdict::Good, Verdict::Info));
        assert_eq!(pretty("[OK] a\n[!x] b\nc"), "✔ a\n⚠ b\nc");
        let (quick, full) = (checkup(false), checkup(true));
        assert!(quick.len() >= 45 && full.len() > quick.len() && quick.iter().all(|s| !s.admin && !s.slow), "{} {}", quick.len(), full.len());
    }

    #[test]
    fn times_are_rounded() {
        for (s, t) in [(0.2, "około 1 s"), (4.4, "około 4 s"), (12.0, "około 10 s"), (13.0, "około 15 s"), (57.0, "około 55 s"), (58.0, "około 1 min"), (100.0, "około 2 min"), (310.0, "około 5 min")] { assert_eq!(show_time(s, false), t); }
    }

    #[test]
    fn helper_takes_only_known_jobs() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).chain(["de".to_string()]).collect::<Vec<_>>();
        assert!(helper_job(&a(&[ARG, "1f", "run", "disk_heat,pua_on"])).is_some_and(|j| j.2.len() == 2 && j.1 == Mode::Run && j.3 == crate::lang::Lang::De));
        assert!(helper_job(&a(&[ARG, "1f", "in900", "bios_restart"])).is_some_and(|j| j.1 == Mode::In(900)));
        assert!(timed_restart(find("restart_pc").unwrap()) && timed_restart(find("bios_restart").unwrap()) && !timed_restart(find("memtest").unwrap()));
        for bad in [&[ARG, "..\\x", "run", "disk_heat"][..], &[ARG, "1f", "run", "nope"], &[ARG, "1f", "undo", "disk_heat"], &[ARG, "1f", "run", "heat_check"], &[ARG, "1f", "go", "disk_heat"], &[ARG, "1f", "run"], &[ARG, "1f", "run", "disk_heat", "x"], &[ARG, "1f", "in600", "disk_heat"], &[ARG, "1f", "in99999999", "bios_restart"], &[ARG, "1f", "in-5", "bios_restart"], &[ARG, "1f", "in", "bios_restart"], &[ARG, "1f", "in86401", "bios_restart"]] { assert!(helper_job(&a(bad)).is_none(), "{bad:?}"); }
    }

    #[test]
    fn errors_and_polish_letters_come_back() {
        assert_eq!(powershell("[Console]::OutputEncoding = [Text.Encoding]::UTF8\n'zażółć \"gęślą\"'", false), Ok("zażółć \"gęślą\"".into()));
        assert_eq!(powershell("[Console]::OutputEncoding = [Text.Encoding]::UTF8\ntrap { \"Błąd: $($_.Exception.Message)\"; exit 1 }\nthrow 'nie działa'", false), Err("Błąd: nie działa".into()));
    }

    /// The generated registry script does what the engine would do, on a throw-away key.
    #[test]
    fn registry_script_writes_and_reverts() {
        let key = format!("Software\\NEXUS-scripts-test-{}", std::process::id());
        let at = |name: &str, flag: Option<&str>| Location { hive: Hive::Hkcu, key: key.clone(), name: name.into(), flag: flag.map(str::to_string), via: None };
        let root = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        root.create_subkey(&key).unwrap().0.set_value("F", &"A=1;B=2;").unwrap();
        let set = |v: &[(Location, RegValue)]| { let r = powershell(&registry_code("t", "o", v), false); assert!(r.is_ok(), "{r:?}"); };
        set(&[(at("N", None), RegValue::Dword { value: 7 }), (at("S", None), RegValue::String { value: "it's".into() }), (at("F", Some("B")), RegValue::String { value: "9".into() })]);
        let k = root.open_subkey(&key).unwrap();
        assert_eq!((k.get_value::<u32, _>("N").unwrap(), k.get_value::<String, _>("S").unwrap(), k.get_value::<String, _>("F").unwrap()), (7, "it's".into(), "A=1;B=9;".into()));
        set(&[(at("N", None), RegValue::Absent), (at("F", Some("B")), RegValue::Absent)]);
        assert!(k.get_value::<u32, _>("N").is_err() && k.get_value::<String, _>("F").unwrap() == "A=1;");
        root.delete_subkey_all(&key).unwrap();
    }

    /// The shared undo functions restore exactly what was there, on a throw-away key and file.
    #[test]
    fn undo_functions_restore_the_original() {
        let dir = std::env::temp_dir().join(format!("nexus-undo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = "\"video.cfg\"\r\n{\r\n\t\"setting.fullscreen\"\t\t\"0\"\r\n\t\"setting.coop_fullscreen\"\t\t\"1\"\r\n}\r\n";
        std::fs::write(dir.join("cs2.txt"), cfg).unwrap();
        let include = |n: &str| SOURCE.split(&format!("\n#@include {n}\n")).nth(1).unwrap().split("\n#@").next().unwrap();
        let code = format!(r#"$ErrorActionPreference = 'Stop'; $undoFile = {}; {}
{}
{}
function Get-Process {{ }}
$k = 'HKCU:\Software\NEXUS-undo-test-{}'; New-Item $k -Force | Out-Null; New-ItemProperty $k -Name Old -Value 'tekst' -PropertyType String | Out-Null
Set-Reg $k 'Old' 5; Set-Reg $k 'New' 1; Set-Reg $k 'Old' 6
"zmiana: $((Get-Item $k).GetValue('Old')) $((Get-Item $k).GetValue('New'))"
Restore-Reg | Out-Null
"cofnięte: $((Get-Item $k).GetValue('Old')) $((Get-Item $k).GetValueKind('Old')) $((Get-Item $k).GetValueNames().Count)"
Remove-Item $k; Remove-Item $undoFile
$f = Get-Item {}
Set-Cs2Value $f 'setting.fullscreen' '1'
[IO.File]::ReadAllText($f.FullName) -match 'setting.fullscreen"\s+"1"' -and [IO.File]::ReadAllText($f.FullName) -match 'coop_fullscreen"\s+"1"'
Restore-Cs2 | Out-Null"#, quote(&dir.join("sub\\u.json").display().to_string()), include("undo"), include("reg"), include("cs2"), std::process::id(), quote(&dir.join("cs2.txt").display().to_string()));
        let r = powershell(&format!("[Console]::OutputEncoding = [Text.Encoding]::UTF8\n{code}"), false);
        let after = std::fs::read_to_string(dir.join("cs2.txt")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(r, Ok("zmiana: 6 1\ncofnięte: tekst String 1\nsetting.fullscreen: 0 -> 1\nTrue".into()));
        assert_eq!(after, cfg);
    }

    /// Runs the real SMB 1 scripts against made-up Windows features: only the parts that were on come back, and a PC
    /// that never had SMB 1 doesn't get it from an undo.
    #[test]
    fn smb1_comes_back_exactly_as_it_was() {
        const FAKES: &str = r#"
function State { ($f.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join ' ' }
function Get-WindowsOptionalFeature { [CmdletBinding()] param([switch]$Online, $FeatureName) $f.GetEnumerator() | Where-Object { $_.Key -eq $FeatureName } | ForEach-Object { [pscustomobject]@{ FeatureName = $_.Key; State = $_.Value } } }
function Disable-WindowsOptionalFeature { [CmdletBinding()] param([switch]$Online, [string[]]$FeatureName, [switch]$NoRestart)
    foreach ($n in $FeatureName) { foreach ($k in @($f.Keys)) { if ($k -eq $n -or $k -like "$n-*") { $f[$k] = 'Off' } } } }
function Enable-WindowsOptionalFeature { [CmdletBinding()] param([switch]$Online, [string[]]$FeatureName, [switch]$All, [switch]$NoRestart)
    foreach ($n in $FeatureName) {
        if ($n -like '*-*' -and $f['SMB1Protocol'] -ne 'Enabled' -and -not $All) { throw 'the parent is off' }
        # like Windows: the parent brings all its parts
        foreach ($k in @($f.Keys)) { if ($k -like 'SMB1Protocol*') { $f[$k] = 'Enabled' } } } }
"#;
        let s = find("smb1_off").unwrap();
        let run = |name: &str, features: &str, saved: Option<&str>, steps: &[bool]| {
            let file = std::env::temp_dir().join(format!("nexus-smb1-{name}-{}.json", std::process::id()));
            let _ = std::fs::remove_file(&file);
            if let Some(t) = saved { std::fs::write(&file, t).unwrap(); }
            let mut code = format!("$f = [ordered]@{{ {features} }}\n{FAKES}\n");
            for undo in steps {
                let text = s.source(*undo);
                let place = "$undoFile = \"$env:ProgramData\\NEXUS-OPTIMIZER\\undo\\smb1_off.json\"";
                assert_eq!(text.matches(place).count(), 1);
                code += &text.replace(place, &format!("$undoFile = {}", quote(&file.display().to_string())));
                code += "State\n";
            }
            let r = powershell(&code, false);
            let left = std::fs::remove_file(&file).is_ok();
            (r, left)
        };
        let client = "'SMB1Protocol' = 'Enabled'; 'SMB1Protocol-Client' = 'Enabled'; 'SMB1Protocol-Server' = 'Off'; 'Telnet' = 'Enabled'";
        let off = "'SMB1Protocol' = 'Off'; 'SMB1Protocol-Client' = 'Off'; 'SMB1Protocol-Server' = 'Off'; 'Telnet' = 'Enabled'";
        std::thread::scope(|t| {
            let back = t.spawn(|| run("back", client, None, &[false, true]));
            let never = t.spawn(|| run("never", off, None, &[false]));
            let old = t.spawn(|| run("old", off, Some(r#"[{"key":"smb1"}]"#), &[true]));
            assert_eq!(back.join().unwrap(), (Ok("Wyłączono SMB 1. Zadziała w pełni po restarcie.\nSMB1Protocol=Off SMB1Protocol-Client=Off SMB1Protocol-Server=Off Telnet=Enabled\nWłączono SMB 1.\nSMB1Protocol=Enabled SMB1Protocol-Client=Enabled SMB1Protocol-Server=Off Telnet=Enabled".into()), false));
            assert_eq!(never.join().unwrap(), (Ok("Już wyłączone, nic nie zmieniono.".into()), false));
            assert_eq!(old.join().unwrap(), (Ok("Włączono SMB 1.\nSMB1Protocol=Enabled SMB1Protocol-Client=Enabled SMB1Protocol-Server=Enabled Telnet=Enabled".into()), false));
        });
    }

    /// Runs every read-only script that needs no administrator on this PC: `cargo test -- --ignored --nocapture live_checks`.
    #[test]
    #[ignore]
    fn live_checks() {
        let mut failed = vec![];
        let (done, stop) = (Default::default(), Default::default());
        let t = std::time::Instant::now();
        let quick = checkup(false);
        println!("CHECKUP: {} checks in {:.0}s", run_checks(&quick, &done, &stop).len(), t.elapsed().as_secs_f32());
        for s in all().iter().filter(|s| s.kind == Kind::Check && !s.admin) {
            let t = std::time::Instant::now();
            let r = powershell(&s.code(false), false);
            println!("=== {} [{}] {:.1}s {}\n{}", s.id, s.title(), t.elapsed().as_secs_f32(), if r.is_ok() { "OK" } else { "FAILED" }, r.as_ref().unwrap_or_else(|e| e).chars().take(500).collect::<String>());
            if r.is_err() { failed.push(s.id); }
        }
        println!("FAILED: {failed:?}");
        // the helper's way of returning results, here without administrator rights
        let list = vec![find("disk_heat").unwrap()];
        assert_eq!(carry_out("abc123", Mode::Run, &list), 0);
        println!("HELPER: {}", std::fs::read_to_string(result_file("abc123")).unwrap());
        std::fs::remove_file(result_file("abc123")).unwrap();
    }
}
