//! Brings back the tested card settings after Windows starts; the driver itself forgets them at every restart.
//!
//! A scheduled task starts a copy of NEXUS that lives in a folder only administrators can change. It runs for a moment
//! after the user signs in, sets the card and ends. Each time it first asks the Windows log whether the computer went
//! down suddenly or the graphics driver was reset since the settings were last put on. If so, it leaves the card at
//! factory settings until the user decides, so a bad setting can't stop the computer twice.
//!
//! The same protected copy also serves the shortcuts "quiet", "fast" and "factory": each has its own task that Windows
//! starts only when asked, so no permission window appears in the middle of a game. The tasks take no values from
//! outside: they can only set what a search on this card has found.
use crate::gputune::{self, Change, Goal};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const ARG: &str = "--nexus-card-start";
const FORGET: &str = "--forget-card";
const FORGET_ADMIN: &str = "--nexus-card-forget";
const TASK: &str = "NEXUS Optimizer card settings";
const EXE: &str = "nexus-card.exe";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Plan {
    pub change: Change,
    pub card: String,
    /// SID of the account the task belongs to.
    pub user: String,
    /// The NEXUS that asked for it. Once it is gone, the task removes itself.
    pub owner: String,
}

/// What happened the last time.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub enum Last {
    /// Turned on, no start of Windows since.
    #[default] Waiting,
    Done,
    Failed(String),
    OtherCard(String),
    /// The computer went down suddenly with these settings; the card is left alone.
    Restart,
    /// The graphics driver was reset with these settings; the card is left alone.
    Reset,
}
impl Last { pub fn held(&self) -> bool { matches!(self, Last::Restart | Last::Reset) } }

/// The newest entry of each kind in the Windows log. Entries are numbered, so a changed clock doesn't matter.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
struct Trouble { restart: Option<u64>, reset: Option<u64> }

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
struct Note { last: Last, seen: Trouble }

/// Whether the card may be set now; `None` when it may.
fn verdict(before: &Note, now: Trouble) -> Option<Last> {
    if before.last.held() { return Some(before.last.clone()); }
    let new = |now: Option<u64>, seen: Option<u64>| now.is_some() && now != seen;
    if new(now.restart, before.seen.restart) { Some(Last::Restart) } else if new(now.reset, before.seen.reset) { Some(Last::Reset) } else { None }
}

// ───────────────────────────── the Windows log, read only ─────────────────────────────

/// Number of the newest entry with this source and id in the System log.
fn newest(source: &str, id: u32) -> Option<u64> {
    use windows_sys::Win32::System::EventLog::*;
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let (log, query) = (wide("System"), wide(&format!("*[System[Provider[@Name='{source}'] and EventID={id}]]")));
    // SAFETY: NUL-terminated strings that outlive the calls; the buffer's size is passed in bytes; handles are closed once.
    let text = unsafe {
        let q = EvtQuery(0, log.as_ptr(), query.as_ptr(), EvtQueryChannelPath | EvtQueryReverseDirection);
        if q == 0 { return None; }
        let (mut event, mut n) = (0, 0u32);
        let got = EvtNext(q, 1, &mut event, 2000, 0, &mut n) != 0 && n == 1;
        let mut text = None;
        if got {
            let (mut buf, mut used, mut parts) = (vec![0u16; 16 << 10], 0u32, 0u32);
            if EvtRender(0, event, EvtRenderEventXml, (buf.len() * 2) as u32, buf.as_mut_ptr().cast(), &mut used, &mut parts) != 0 {
                text = Some(String::from_utf16_lossy(&buf[..(used as usize / 2).min(buf.len())]));
            }
            EvtClose(event);
        }
        EvtClose(q);
        text
    };
    record_id(&text?)
}
fn record_id(xml: &str) -> Option<u64> { xml.split("<EventRecordID>").nth(1)?.split('<').next()?.trim().parse().ok() }
fn trouble() -> Trouble { Trouble { restart: newest("Microsoft-Windows-Kernel-Power", 41), reset: newest("Display", 4101) } }

// ───────────────────────────── the folder and the task ─────────────────────────────

fn folder() -> Option<PathBuf> {
    // asked from the registry: an environment variable could point a program with full rights anywhere
    let hklm = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE);
    let dir: String = hklm.open_subkey("SOFTWARE\\Microsoft\\Windows\\CurrentVersion").ok()?.get_value("ProgramFilesDir").ok()?;
    Some(PathBuf::from(dir).join("NEXUS Card"))
}
fn get<T: serde::de::DeserializeOwned>(file: &Path) -> Option<T> { serde_json::from_str(&std::fs::read_to_string(file).ok()?).ok() }
/// On the disk before the card is touched: a freeze right after would lose it otherwise.
fn put<T: Serialize>(file: &Path, v: &T) -> Result<(), String> {
    let mut f = std::fs::File::create(file).map_err(|e| format!("{}: {e}", file.display()))?;
    std::io::Write::write_all(&mut f, serde_json::to_string(v).map_err(|e| e.to_string())?.as_bytes()).and_then(|_| f.sync_all()).map_err(|e| e.to_string())
}

/// What is set to happen after Windows starts, and how it went the last time. Anyone may read it.
pub fn now() -> Option<(Plan, Last)> {
    let dir = folder()?;
    let plan = get(&dir.join("plan.json"))?;
    Some((plan, get::<Note>(&dir.join("note.json")).unwrap_or_default().last))
}
pub fn plan(change: Change, card: String) -> Result<Plan, String> {
    Ok(Plan { change, card, user: crate::tweaks::elevate::current_sid().ok_or("SID")?, owner: std::env::current_exe().map_err(|e| e.to_string())?.to_string_lossy().into_owned() })
}

/// Makes the folder with a copy of this program.
fn prepare(dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let own = std::env::current_exe().and_then(std::fs::read).map_err(|e| e.to_string())?;
    let exe = dir.join(EXE);
    if std::fs::read(&exe).ok().as_ref() != Some(&own) { std::fs::write(&exe, &own).map_err(|e| format!("{}: {e}", exe.display()))?; }
    Ok(exe)
}
/// Gives Windows a task and checks that it is there.
fn add_task(dir: &Path, name: &str, text: &str) -> Result<(), String> {
    let xml = dir.join("task.xml");
    std::fs::write(&xml, [0xFEFFu16].into_iter().chain(text.encode_utf16()).flat_map(u16::to_le_bytes).collect::<Vec<u8>>()).map_err(|e| e.to_string())?;
    let added = schtasks(&["/create", "/tn", name, "/xml", &xml.to_string_lossy(), "/f"]);
    let _ = std::fs::remove_file(&xml);
    if !added? || !schtasks(&["/query", "/tn", name])? { return Err("Windows nie przyjął zadania, które włącza ustawienia po starcie.".into()); }
    Ok(())
}
fn drop_task(name: &str) -> Result<(), String> {
    if schtasks(&["/query", "/tn", name])? { let _ = schtasks(&["/delete", "/tn", name, "/f"]); }
    if schtasks(&["/query", "/tn", name])? { return Err("Windows nie usunął zadania, które włącza ustawienia po starcie.".into()); }
    Ok(())
}
/// Removes the folder, unless the other feature still needs it.
fn clean(dir: &Path) {
    if dir.join("plan.json").exists() || dir.join("presets.json").exists() || !dir.exists() || std::fs::remove_dir_all(dir).is_ok() { return; }
    // a task that removes itself runs from inside its own folder: Windows takes the rest away at the next start
    for p in [&dir.join(EXE), dir] {
        use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_DELAY_UNTIL_REBOOT};
        let p: Vec<u16> = p.to_string_lossy().encode_utf16().chain(Some(0)).collect();
        // SAFETY: a NUL-terminated path; no target means removal.
        unsafe { MoveFileExW(p.as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT); }
    }
}
/// The rights and the card a plan was made for.
fn fits(user: &str, card_name: &str) -> Result<gputune::Card, String> {
    // a task for another account would not have the rights to set the card
    if crate::tweaks::elevate::current_sid().as_deref() != Some(user) { return Err("To działa tylko na koncie Windows z prawami administratora.".into()); }
    let card = gputune::read()?;
    if card.name != card_name { return Err("W komputerze jest inna karta graficzna.".into()); }
    Ok(card)
}

fn escaped(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") }
/// `at_logon`: runs after signing in; otherwise only when asked.
fn task_xml(user: &str, exe: &str, arg: &str, at_logon: bool) -> String {
    let (about, trigger) = if at_logon { ("Puts the tested graphics card settings back after you sign in.", format!("<LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId><Delay>PT15S</Delay></LogonTrigger>")) } else { ("Switches the graphics card to tested settings when you use a NEXUS shortcut.", String::new()) };
    let on_demand = !at_logon;
    format!(r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo><Author>NEXUS Optimizer</Author><Description>{about} Turn it off in NEXUS Optimizer, on the GPU overclocking page.</Description></RegistrationInfo>
  <Triggers>{trigger}</Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><AllowStartOnDemand>{on_demand}</AllowStartOnDemand><ExecutionTimeLimit>PT5M</ExecutionTimeLimit></Settings>
  <Actions Context="Author"><Exec><Command>{}</Command><Arguments>{arg}</Arguments></Exec></Actions>
</Task>
"#, escaped(exe))
}

/// Windows' own program for scheduled tasks, by its full path.
fn schtasks(args: &[&str]) -> Result<bool, String> {
    use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
    let mut buf = [0u16; 260];
    // SAFETY: the size of the buffer is passed; the result is its used length.
    let n = unsafe { GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32) } as usize;
    if n == 0 || n >= buf.len() { return Err("schtasks.exe".into()); }
    crate::hidden_command(PathBuf::from(String::from_utf16_lossy(&buf[..n])).join("schtasks.exe")).args(args).output().map(|o| o.status.success()).map_err(|e| e.to_string())
}

/// Turns it on, or with the same plan makes a fresh start after trouble. Runs in the administrator helper.
pub fn enable(plan: &Plan) -> Result<(), String> {
    gputune::allowed(&plan.change, &fits(&plan.user, &plan.card)?)?;
    let dir = folder().ok_or("ProgramFilesDir")?;
    let made = || -> Result<(), String> {
        let exe = prepare(&dir)?;
        put(&dir.join("note.json"), &Note { last: Last::Waiting, seen: trouble() })?;
        add_task(&dir, TASK, &task_xml(&plan.user, &exe.to_string_lossy(), ARG, true))?;
        // last: the plan is what the window shows as turned on
        put(&dir.join("plan.json"), plan)
    };
    made().inspect_err(|_| { let _ = disable(); })
}

/// Turns it off and removes everything it needed. Runs in the administrator helper.
pub fn disable() -> Result<(), String> {
    let Some(dir) = folder() else { return Ok(()) };
    drop_task(TASK)?;
    for f in ["plan.json", "note.json"] { let _ = std::fs::remove_file(dir.join(f)); }
    clean(&dir);
    Ok(())
}

// ───────────────────────────── shortcuts: quiet, fast, factory ─────────────────────────────

const SHORTCUT: &str = "--card";
const PRESET: &str = "--nexus-card-preset";

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Preset { Quiet, Fast, Factory }
impl Preset {
    pub const ALL: [Preset; 3] = [Preset::Quiet, Preset::Fast, Preset::Factory];
    pub fn word(self) -> &'static str { ["quiet", "fast", "factory"][self as usize] }
    fn from_word(w: &str) -> Option<Preset> { Preset::ALL.into_iter().find(|p| p.word() == w) }
    fn task(self) -> String { format!("NEXUS Optimizer card {}", self.word()) }
}

/// What the shortcuts may set.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Presets { pub card: String, pub user: String, pub owner: String, pub quiet: Option<Change>, pub fast: Option<Change> }
impl Presets {
    pub fn of(m: &gputune::Memory, card: &str) -> Result<Presets, String> {
        let p = plan(Change::default(), card.into())?;
        Ok(Presets { card: p.card, user: p.user, owner: p.owner, quiet: m.tested(card, Goal::Quiet), fast: m.tested(card, Goal::Faster) })
    }
    pub fn has(&self, p: Preset) -> bool { match p { Preset::Quiet => self.quiet.is_some(), Preset::Fast => self.fast.is_some(), Preset::Factory => true } }
    fn change(&self, p: Preset, card: &gputune::Card) -> Option<Change> { match p { Preset::Quiet => self.quiet, Preset::Fast => self.fast, Preset::Factory => Some(gputune::stock(card)) } }
}

/// What the last use of a shortcut did.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Used { /** Milliseconds since 1970: tells one use from another. */ pub at: u64, pub preset: Preset, pub result: Result<(), String> }

/// What the shortcuts are set to; `None` when they are off. Anyone may read it.
pub fn presets() -> Option<Presets> { get(&folder()?.join("presets.json")) }
pub fn used() -> Option<Used> { get(&folder()?.join("used.json")) }

/// Turns the shortcuts on, or gives them new values. Runs in the administrator helper.
pub fn enable_presets(p: &Presets) -> Result<(), String> {
    let card = fits(&p.user, &p.card)?;
    for c in p.quiet.iter().chain(&p.fast) { gputune::allowed(c, &card)?; }
    let dir = folder().ok_or("ProgramFilesDir")?;
    let made = || -> Result<(), String> {
        let exe = prepare(&dir)?;
        for x in Preset::ALL {
            if p.has(x) { add_task(&dir, &x.task(), &task_xml(&p.user, &exe.to_string_lossy(), &format!("{PRESET} {}", x.word()), false))?; } else { drop_task(&x.task())?; }
        }
        put(&dir.join("presets.json"), p)
    };
    made().inspect_err(|_| { let _ = disable_presets(); })
}
/// Runs in the administrator helper.
pub fn disable_presets() -> Result<(), String> {
    let Some(dir) = folder() else { return Ok(()) };
    for x in Preset::ALL { drop_task(&x.task())?; }
    for f in ["presets.json", "used.json"] { let _ = std::fs::remove_file(dir.join(f)); }
    clean(&dir);
    Ok(())
}

/// The task behind a shortcut; runs with administrator rights from the protected copy.
fn use_preset(word: &str) -> Result<(), String> {
    let dir = folder().ok_or("ProgramFilesDir")?;
    if std::env::current_exe().map_err(|e| e.to_string())?.parent() != Some(&dir) { return Err("folder".into()); }
    let p: Presets = get(&dir.join("presets.json")).ok_or("presets.json")?;
    let preset = Preset::from_word(word).ok_or("word")?;
    if gone(Path::new(&p.owner), &crate::install::installed_exe()) { return disable_presets(); }
    let result = (|| {
        if gputune::searching() { return Err("Trwa szukanie ustawień karty. Poczekaj, aż się skończy.".into()); }
        let card = fits(&p.user, &p.card)?;
        gputune::apply(&p.change(preset, &card).ok_or("Tego skrótu już nie ma. Włącz skróty jeszcze raz w NEXUSIE.")?)
    })();
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    put(&dir.join("used.json"), &Used { at, preset, result: result.clone() })?;
    result
}

/// The part the shortcut itself starts: without rights, it asks Windows for the task and says how it went.
fn shortcut(word: &str) -> Result<(), String> {
    use crate::lang::{self, tx, Lang};
    let l = lang::load();
    lang::set(l);
    let tr = |pl: &str, en: &str| tx(if l == Lang::Pl { pl } else { en });
    let result = (|| {
        let p = Preset::from_word(word).filter(|p| presets().is_some_and(|s| s.has(*p))).ok_or("Tego skrótu już nie ma. Włącz skróty jeszcze raz w NEXUSIE.")?;
        let before = used().map(|u| u.at);
        if !schtasks(&["/run", "/tn", &p.task()])? { return Err("Windows nie uruchomił zadania tego skrótu. Włącz skróty jeszcze raz w NEXUSIE.".to_string()); }
        for _ in 0..200 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if let Some(u) = used().filter(|u| Some(u.at) != before) { return u.result.map(|()| p); }
        }
        Err("Karta nie odpowiedziała na czas. Sprawdź ją w NEXUSIE.".into())
    })();
    let text = match &result {
        Ok(Preset::Quiet) => tr("Ciszej i chłodniej", "Quieter and cooler"),
        Ok(Preset::Fast) => tr("Więcej FPS", "More FPS"),
        Ok(Preset::Factory) => tr("Ustawienia fabryczne", "Factory settings"),
        Err(e) => tx(e.as_str()),
    };
    crate::tray::tell(&tr("Karta graficzna", "Graphics card"), &text, result.is_err());
    result.map(|_| ())
}

// ───────────────────────────── the moment after signing in ─────────────────────────────

/// NEXUS was uninstalled. A program on a drive that isn't connected right now doesn't count as gone.
fn gone(owner: &Path, installed: &Path) -> bool { !owner.is_file() && !installed.is_file() && owner.ancestors().last().is_some_and(Path::exists) }

fn after_start() -> Result<(), String> {
    let dir = folder().ok_or("ProgramFilesDir")?;
    // only the protected copy may do this
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    if own.parent() != Some(&dir) { return Err("folder".into()); }
    let plan: Plan = get(&dir.join("plan.json")).ok_or("plan.json")?;
    if gone(Path::new(&plan.owner), &crate::install::installed_exe()) { return disable().and(disable_presets()); }
    let file = dir.join("note.json");
    let before: Note = get(&file).ok_or("note.json")?;
    let seen = trouble();
    if let Some(last) = verdict(&before, seen) { return put(&file, &Note { last, seen }); }
    // right after signing in the driver may still be starting
    let mut card = gputune::read();
    for _ in 0..12 {
        if card.is_ok() { break; }
        std::thread::sleep(std::time::Duration::from_secs(5));
        card = gputune::read();
    }
    let done = match card {
        Err(e) => Last::Failed(e),
        Ok(c) if c.name != plan.card => Last::OtherCard(c.name),
        Ok(_) => {
            // noted before the card is touched, so that a freeze from here on is recognised at the next start
            put(&file, &Note { last: Last::Waiting, seen })?;
            match gputune::apply(&plan.change) { Ok(()) => Last::Done, Err(e) => Last::Failed(e) }
        }
    };
    put(&file, &Note { last: done, seen })
}

/// Runs the part without a window when the program was started for it.
pub fn run_if_task() -> Option<i32> {
    let code = |r: Result<(), String>| Some(r.map_or(1, |_| 0));
    let word = || std::env::args().nth(2).unwrap_or_default();
    match std::env::args().nth(1)?.as_str() {
        ARG => code(after_start()),
        PRESET => code(use_preset(&word())),
        SHORTCUT => code(shortcut(&word())),
        FORGET_ADMIN => code(disable().and(disable_presets())),
        // from the uninstaller: asks for an administrator only when there is something to remove
        FORGET => {
            let _ = crate::install::card_shortcuts(&[]);
            Some(if folder().is_some_and(|d| d.exists()) { crate::tweaks::elevate::runas(FORGET_ADMIN).map_or(1, |_| 0) } else { 0 })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trouble_since_the_last_time_leaves_the_card_alone() {
        let seen = Trouble { restart: Some(10), reset: None };
        let note = |last| Note { last, seen };
        assert_eq!(verdict(&note(Last::Waiting), seen), None);
        assert_eq!(verdict(&note(Last::Done), Trouble { restart: Some(11), ..seen }), Some(Last::Restart));
        assert_eq!(verdict(&note(Last::Done), Trouble { reset: Some(3), ..seen }), Some(Last::Reset));
        // a failed attempt or another card is tried again, a cleared log is no trouble
        for l in [Last::Failed("x".into()), Last::OtherCard("Y".into())] { assert_eq!(verdict(&note(l), seen), None); }
        assert_eq!(verdict(&note(Last::Done), Trouble::default()), None);
        // once held, it stays so until the user turns it on again
        for l in [Last::Restart, Last::Reset] { assert_eq!(verdict(&note(l.clone()), seen), Some(l)); }
    }

    #[test]
    fn the_task_names_the_right_program_and_account() {
        let x = task_xml("S-1-5-21-1", r"C:\Program Files\A & B\nexus-card.exe", ARG, true);
        assert!(x.contains(r"<Command>C:\Program Files\A &amp; B\nexus-card.exe</Command><Arguments>--nexus-card-start</Arguments>"));
        assert_eq!(x.matches("<UserId>S-1-5-21-1</UserId>").count(), 2);
        // the task of a shortcut never starts by itself
        let y = task_xml("S-1-5-21-1", "x.exe", "--nexus-card-preset quiet", false);
        assert!(y.contains("<Triggers></Triggers>") && y.contains("<AllowStartOnDemand>true</AllowStartOnDemand>") && y.contains("<Arguments>--nexus-card-preset quiet</Arguments>"));
        assert!(x.contains("<AllowStartOnDemand>false</AllowStartOnDemand>"));
        assert_eq!(record_id("<a><EventRecordID>42</EventRecordID></a>"), Some(42));
        assert_eq!(record_id("<a/>"), None);
    }

    #[test]
    fn an_uninstalled_nexus_is_noticed() {
        let (here, no) = (std::env::current_exe().unwrap(), Path::new(r"C:\no\such\nexus.exe"));
        assert!(gone(no, no) && !gone(&here, no) && !gone(no, &here));
        assert!(!gone(Path::new(r"\\?\Volume{0}\nexus.exe"), no), "its drive is missing");
    }

    /// Only the protected copy sets the card: here the same code must refuse.
    #[test]
    fn a_copy_elsewhere_does_nothing() { assert!(after_start().is_err() && use_preset("factory").is_err()); }

    #[test]
    fn a_shortcut_sets_only_what_was_found() {
        let quiet = Change { core: Some(200), ..Default::default() };
        let p = Presets { card: "X".into(), user: "S".into(), owner: "o".into(), quiet: Some(quiet), fast: None };
        let card = gputune::Card { name: "X".into(), ..Default::default() };
        assert_eq!((p.change(Preset::Quiet, &card), p.change(Preset::Fast, &card)), (Some(quiet), None));
        assert_eq!(Preset::ALL.map(|x| (Preset::from_word(x.word()) == Some(x), p.has(x))), [(true, true), (true, false), (true, true)]);
        assert_eq!(Preset::from_word("quiet /x"), None);
    }

    /// Prints what this computer's log says and the task for Windows to check. Changes nothing.
    #[test]
    #[ignore]
    fn show() {
        println!("{:?}\n{:?}", trouble(), now());
        std::fs::write(std::env::var("NEXUS_OUT").unwrap(), task_xml(&crate::tweaks::elevate::current_sid().unwrap(), &folder().unwrap().join(EXE).to_string_lossy(), "--nexus-card-preset quiet", std::env::var_os("NEXUS_LOGON").is_some())).unwrap();
    }
}
