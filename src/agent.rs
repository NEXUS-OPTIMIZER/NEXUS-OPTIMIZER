//! A helper that runs as administrator while NEXUS needs it: it reads frame times and sets the graphics card.
//!
//! NEXUS opens two pipes and starts its own EXE through UAC. Both sides check who is at the other end. The helper
//! accepts only the jobs in [`Ask`], each with limits checked on its side, and ends when NEXUS closes the pipe.
use crate::{board, etw, fans, gputune, nvidia, startup};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, VecDeque},
    fs::File,
    io::{BufRead, BufReader, Write},
    os::windows::io::{AsRawHandle, FromRawHandle},
    sync::{atomic::{AtomicU64, Ordering}, Condvar, Mutex, MutexGuard, OnceLock},
    time::{Duration, Instant},
};

const ARG: &str = "--nexus-agent";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub enum Ask {
    Frames(bool),
    Gpu(gputune::Change),
    /// Text about what the card accepts.
    GpuReport(/** Try slightly lower values for a moment. */ bool),
    /// While on, the card goes back to how it was when NEXUS disappears.
    Hold(bool),
    Nvidia(nvidia::Job),
    /// Follow this curve, or give the fans back to the driver.
    Fans(Option<fans::Curve>),
    /// Succeeds while the curve is being followed.
    FansAlive,
    /// Processor temperature and motherboard fans, read only.
    /// Holds the path of the reader; `None` ends the readings.
    Board(Option<String>),
    /// Set the card after every start of Windows, or stop doing it.
    Startup(Option<startup::Plan>),
    /// Shortcuts that switch the card between tested settings.
    Presets(Option<startup::Presets>),
}
#[derive(Serialize, Deserialize, Debug)]
enum Answer { Done(u64, Result<String, String>), /** Process and the times of its frames in units of 100 ns. */ Frames(u32, Vec<i64>), Board(board::Readings) }

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Status { #[default] Off, Starting, Ready, Failed(String) }

/// Frame times of one process.
pub struct Stream { pub times: VecDeque<i64>, pub seen: Instant }

#[derive(Default)]
struct Inner { status: Mutex<Status>, down: Mutex<Option<File>>, replies: Mutex<HashMap<u64, Result<String, String>>>, answered: Condvar, next: AtomicU64, frames: Mutex<HashMap<u32, Stream>> }

fn inner() -> &'static Inner { static I: OnceLock<Inner> = OnceLock::new(); I.get_or_init(Inner::default) }
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }
pub fn status() -> Status { lock(&inner().status).clone() }
pub fn frames() -> MutexGuard<'static, HashMap<u32, Stream>> { lock(&inner().frames) }

/// How much history is kept, in units of 100 ns.
const KEEP: i64 = 90 * 10_000_000;

/// Starts the helper if needed and waits until it is ready. Blocks: call it from a worker thread.
pub fn ensure() -> Result<(), String> {
    static STARTING: Mutex<()> = Mutex::new(());
    let _one = lock(&STARTING);
    if status() == Status::Ready { return Ok(()); }
    *lock(&inner().status) = Status::Starting;
    let r = connect();
    *lock(&inner().status) = match &r { Ok(()) => Status::Ready, Err(e) => Status::Failed(e.clone()) };
    r
}

/// Sends a job and waits for its result.
pub fn ask(job: Ask) -> Result<(), String> { ask_text(job).map(|_| ()) }
/// The same for jobs that answer with text.
pub fn ask_text(job: Ask) -> Result<String, String> {
    ensure()?;
    let i = inner();
    let id = i.next.fetch_add(1, Ordering::Relaxed);
    let line = serde_json::to_string(&(id, job)).map_err(|e| e.to_string())? + "\n";
    lock(&i.down).as_mut().ok_or("Pomocnik administratora nie działa.")?.write_all(line.as_bytes()).map_err(|e| e.to_string())?;
    let (mut r, _) = i.answered.wait_timeout_while(lock(&i.replies), Duration::from_secs(20), |r| !r.contains_key(&id)).unwrap_or_else(|e| e.into_inner());
    r.remove(&id).unwrap_or(Err("Pomocnik administratora nie odpowiada.".into()))
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

/// One end of a pipe that only NEXUS created (a name taken by someone else is refused).
fn pipe(name: &str, inbound: bool) -> Result<File, String> {
    use windows_sys::Win32::{Foundation::INVALID_HANDLE_VALUE, Storage::FileSystem::*, System::Pipes::*};
    let mode = if inbound { PIPE_ACCESS_INBOUND } else { PIPE_ACCESS_OUTBOUND } | FILE_FLAG_FIRST_PIPE_INSTANCE;
    // SAFETY: the name is NUL-terminated; the handle is checked and owned by the returned file.
    unsafe {
        let h = CreateNamedPipeW(wide(name).as_ptr(), mode, PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 1 << 16, 1 << 16, 0, std::ptr::null());
        if h == INVALID_HANDLE_VALUE { return Err(format!("CreateNamedPipe: {}", std::io::Error::last_os_error())); }
        Ok(File::from_raw_handle(h))
    }
}
/// Waits for the helper at the other end and checks that it is really the started process.
fn accept(f: &File, name: &str, pid: u32, wait: Duration) -> Result<(), String> {
    use windows_sys::Win32::{Foundation::{GetLastError, ERROR_PIPE_CONNECTED}, System::Pipes::*};
    let h = f.as_raw_handle();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (finished, name) = (done.clone(), name.to_string());
    // Windows offers no time limit here, so when nobody comes NEXUS connects to itself to end the waiting
    std::thread::spawn(move || {
        let until = Instant::now() + wait;
        while !finished.load(Ordering::Relaxed) {
            if Instant::now() > until { let _ = std::fs::OpenOptions::new().read(true).open(&name).or_else(|_| std::fs::OpenOptions::new().write(true).open(&name)); return; }
            std::thread::sleep(Duration::from_millis(50));
        }
    });
    // SAFETY: the handle is a live pipe; the out parameter is a plain number.
    unsafe {
        let ok = ConnectNamedPipe(h, std::ptr::null_mut()) != 0 || GetLastError() == ERROR_PIPE_CONNECTED;
        done.store(true, Ordering::Relaxed);
        let mut client = 0;
        if !ok || GetNamedPipeClientProcessId(h, &mut client) == 0 || client == std::process::id() && pid != client { return Err("Pomocnik administratora nie uruchomił się.".into()); }
        if client != pid { return Err("Do NEXUSA zgłosił się obcy program.".into()); }
    }
    Ok(())
}

fn connect() -> Result<(), String> {
    use std::hash::{BuildHasher, Hasher};
    let random = std::collections::hash_map::RandomState::new().build_hasher().finish();
    let name = format!("\\\\.\\pipe\\nexus-{:x}-{random:x}", std::process::id());
    let names = [format!("{name}-up"), format!("{name}-down")];
    let (up, down) = (pipe(&names[0], true)?, pipe(&names[1], false)?);
    let pid = start(&format!("{ARG} {name} {}", std::process::id()))?;
    accept(&up, &names[0], pid, Duration::from_secs(15))?;
    accept(&down, &names[1], pid, Duration::from_secs(5))?;
    *lock(&inner().down) = Some(down);
    std::thread::spawn(move || {
        for line in BufReader::new(up).lines().map_while(Result::ok) {
            match serde_json::from_str(&line) {
                Ok(Answer::Done(id, r)) => { lock(&inner().replies).insert(id, r); inner().answered.notify_all(); }
                Ok(Answer::Frames(pid, t)) => {
                    let mut all = frames();
                    let s = all.entry(pid).or_insert_with(|| Stream { times: VecDeque::new(), seen: Instant::now() });
                    s.seen = Instant::now();
                    s.times.extend(t);
                    if let Some(last) = s.times.back().copied() { while s.times.front().is_some_and(|f| last - f > KEEP) { s.times.pop_front(); } }
                    all.retain(|_, s| s.seen.elapsed() < Duration::from_secs(20));
                }
                Ok(Answer::Board(r)) => board::store(r),
                Err(_) => {}
            }
        }
        // the helper is gone: the next job starts a new one
        *lock(&inner().down) = None;
        frames().clear();
        *lock(&inner().status) = Status::Off;
    });
    Ok(())
}

/// Starts the helper as administrator and returns its process id.
fn start(params: &str) -> Result<u32, String> {
    use windows_sys::Win32::{Foundation::{CloseHandle, GetLastError, ERROR_CANCELLED}, System::Threading::GetProcessId, UI::Shell::*};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (exe, params, verb) = (wide(&exe.to_string_lossy()), wide(params), wide("runas"));
    // SAFETY: the strings outlive the call and the returned process handle is closed once.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = verb.as_ptr();
        info.lpFile = exe.as_ptr();
        info.lpParameters = params.as_ptr();
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return Err(if GetLastError() == ERROR_CANCELLED { "Nie udzielono zgody administratora." } else { "Nie można uruchomić pomocnika z uprawnieniami administratora." }.into());
        }
        let pid = GetProcessId(info.hProcess);
        CloseHandle(info.hProcess);
        Ok(pid)
    }
}

/// Test hook: `nexus-optimizer --agent-test` starts the helper, prints frame rates for a few seconds, and writes the
/// graphics card's present values back unchanged.
pub fn self_test() {
    println!("helper: {:?}", ensure());
    println!("frames: {:?}", ask(Ask::Frames(true)));
    for _ in 0..8 {
        std::thread::sleep(Duration::from_secs(1));
        let all: Vec<(u32, usize)> = frames().iter().map(|(p, s)| (*p, s.times.len())).collect();
        println!("{:?}", all.iter().map(|(p, n)| format!("{} {n} ({:?})", exe_of(*p).as_deref().map_or("?".into(), crate::games::exe_name), crate::fps::stats(&crate::fps::recent(*p, 3.0)).map(|s| (s.avg.round(), s.low.round())))).collect::<Vec<_>>());
    }
    println!("game: {:?}", crate::fps::game());
    let same = gputune::read().map(|c| gputune::Change { power: c.power.map(|r| r.now), core: c.core.map(|r| r.now), memory: c.memory.map(|r| r.now), ceiling: None });
    println!("card {same:?}: {:?}", same.clone().and_then(|c| ask(Ask::Gpu(c))));
    println!("report:\n{}", ask_text(Ask::GpuReport(false)).unwrap_or_else(|e| e));
    println!("out of range: {:?}", ask(Ask::Gpu(gputune::Change { power: Some(9999), ..Default::default() })));
    println!("board: {:?}", board::program().and_then(|p| ask(Ask::Board(Some(p.to_string_lossy().into_owned())))));
    std::thread::sleep(Duration::from_secs(5));
    println!("{:?}\nboard off: {:?}", board::now(), ask(Ask::Board(None)));
    println!("fans {:?}, back to the driver: {:?}", fans::now(), ask(Ask::Fans(None)));
    println!("stop: {:?}", ask(Ask::Frames(false)));
}

// ───────────────────────────── the helper's side ─────────────────────────────

/// The EXE of a process.
pub fn exe_of(pid: u32) -> Option<String> {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};
    // SAFETY: the handle is checked and closed; the length tells how much of the buffer was filled.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() { return None; }
        let (mut buf, mut len) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(h);
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn open_end(name: &str, write: bool, owner: u32) -> Option<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::{Storage::FileSystem::SECURITY_IDENTIFICATION, System::Pipes::GetNamedPipeServerProcessId};
    let f = std::fs::OpenOptions::new().read(!write).write(write).security_qos_flags(SECURITY_IDENTIFICATION).open(name).ok()?;
    let mut pid = 0;
    // SAFETY: a live pipe handle and a plain out parameter.
    (unsafe { GetNamedPipeServerProcessId(f.as_raw_handle(), &mut pid) } != 0 && pid == owner).then_some(f)
}

/// Runs the helper when the program was started as one.
pub fn run_if_helper() -> Option<i32> {
    let mut args = std::env::args().skip(1);
    if args.next()? != ARG { return None; }
    Some(match (args.next(), args.next().and_then(|p| p.parse().ok())) { (Some(name), Some(owner)) => serve(&name, owner).map_or(1, |_| 0), _ => 1 })
}

fn serve(name: &str, owner: u32) -> Option<()> {
    if !name.starts_with("\\\\.\\pipe\\nexus-") || exe_of(owner)?.to_lowercase() != exe_of(std::process::id())?.to_lowercase() { return None; }
    let up = std::sync::Arc::new(Mutex::new(open_end(&format!("{name}-up"), true, owner)?));
    let down = open_end(&format!("{name}-down"), false, owner)?;
    let say = |up: &Mutex<File>, a: &Answer| -> bool { serde_json::to_string(a).is_ok_and(|t| lock(up).write_all((t + "\n").as_bytes()).is_ok()) };
    let mut trace: Option<etw::Trace> = None;
    let mut before: Option<gputune::Change> = None;
    let mut control: Option<fans::Control> = None;
    let mut reader: Option<board::Reader> = None;
    let mut text = String::new();
    for line in BufReader::new(down).lines().map_while(Result::ok) {
        let Ok((id, job)) = serde_json::from_str::<(u64, Ask)>(&line) else { continue };
        let r = match job {
            Ask::Frames(false) => { trace = None; Ok(()) }
            Ask::Frames(true) if trace.is_some() => Ok(()),
            Ask::Frames(true) => {
                let up = up.clone();
                etw::Trace::start(move |pid, times| { say(&up, &Answer::Frames(pid, times)); }).map(|t| trace = Some(t))
            }
            Ask::Gpu(c) => gputune::apply(&c),
            Ask::GpuReport(probe) => gputune::report(probe).map(|t| text = t),
            Ask::Hold(true) => gputune::current().map(|c| before = Some(c)),
            Ask::Hold(false) => { before = None; Ok(()) }
            Ask::Nvidia(j) => nvidia::apply(&j),
            // the old control ends first, otherwise it would give away the fans the new one has just taken
            Ask::Fans(None) => { control = None; fans::release() }
            Ask::Fans(Some(c)) => { control = None; fans::Control::start(c).map(|c| control = Some(c)) }
            Ask::Board(None) => { reader = None; Ok(()) }
            Ask::Board(Some(_)) if reader.is_some() => Ok(()),
            Ask::Board(Some(file)) => { let up = up.clone(); board::Reader::start(&file, move |r| { say(&up, &Answer::Board(r)); }).map(|r| reader = Some(r)) }
            Ask::Startup(Some(p)) => startup::enable(&p),
            Ask::Startup(None) => startup::disable(),
            Ask::Presets(Some(p)) => startup::enable_presets(&p),
            Ask::Presets(None) => startup::disable_presets(),
            Ask::FansAlive => if control.as_ref().is_some_and(|c| c.alive()) { Ok(()) } else { Err(String::new()) },
        };
        if !say(&up, &Answer::Done(id, r.map(|_| std::mem::take(&mut text)))) { break; }
    }
    drop(control);
    drop(reader);
    drop(trace);
    if let Some(c) = before { let _ = gputune::apply(&c); }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_survive_the_pipe() {
        let a = (7u64, Ask::Gpu(gputune::Change { core: Some(-30), ..Default::default() }));
        assert_eq!(serde_json::from_str::<(u64, Ask)>(&serde_json::to_string(&a).unwrap()).unwrap(), a);
        assert!(matches!(serde_json::from_str(&serde_json::to_string(&Answer::Frames(4, vec![1, 2])).unwrap()), Ok(Answer::Frames(4, t)) if t == [1, 2]));
    }

    #[test]
    fn only_the_started_process_may_connect() {
        let name = format!("\\\\.\\pipe\\nexus-test-{}", std::process::id());
        let server = pipe(&name, true).unwrap();
        assert!(pipe(&name, true).is_err(), "the name is taken");
        assert!(open_end(&name, true, 1).is_none(), "wrong owner");
        drop(server);
        let server = pipe(&name, true).unwrap();
        let _client = open_end(&name, true, std::process::id()).unwrap();
        let wait = Duration::from_millis(300);
        assert!(accept(&server, &name, 1, wait).is_err());
        assert!(accept(&server, &name, std::process::id(), wait).is_ok());
        // nobody comes: the waiting ends by itself
        let name = format!("{name}-b");
        assert!(accept(&pipe(&name, true).unwrap(), &name, 1, wait).is_err());
    }
}
