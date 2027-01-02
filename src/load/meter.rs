//! Reads how much of the processor and of the graphics card every program uses. Windows gives this to any program:
//! no administrator rights are needed and no other program is opened, so anti-cheats have nothing to object to.
use super::{Sample, Use};
use std::collections::HashMap;
use windows_sys::Win32::{Foundation::UNICODE_STRING, System::Performance::*};
use windows_sys::Wdk::System::SystemInformation::NtQuerySystemInformation;

const PROCESSES: i32 = 5;
const PROCESSORS: i32 = 8;
const IMAGE_OF: i32 = 88;
const TOO_SMALL: i32 = 0xC000_0004_u32 as i32;

/// SYSTEM_PROCESS_INFORMATION up to the process number; times in 100 ns.
#[repr(C)]
struct Entry { next: u32, threads: u32, private: i64, faults: u32, most_threads: u32, cycles: u64, created: i64, user: i64, kernel: i64, name: UNICODE_STRING, priority: i32, pid: usize }
/// SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION; `kernel` contains the three others.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Processor { idle: i64, kernel: i64, user: i64, dpc: i64, interrupt: i64, count: u32 }

struct Process { pid: u32, created: i64, name: String, time: i64 }

fn processes(buf: &mut Vec<u64>) -> Vec<Process> {
    if buf.is_empty() { buf.resize(64 * 1024, 0); }
    loop {
        let mut need = 0;
        // SAFETY: the size is that of the buffer, which is aligned for the structures.
        let r = unsafe { NtQuerySystemInformation(PROCESSES, buf.as_mut_ptr().cast(), (buf.len() * 8) as u32, &mut need) };
        if r == TOO_SMALL && buf.len() < 8 << 20 { let more = (need as usize / 8 + 8192).max(buf.len() * 2); buf.resize(more, 0); continue; }
        if r < 0 { return vec![]; }
        break;
    }
    let (mut out, mut at) = (vec![], buf.as_ptr().cast::<u8>());
    loop {
        // SAFETY: Windows filled the buffer with entries; `next` leads to the following one and is 0 in the last.
        // The name points into the same buffer and its length is in bytes.
        unsafe {
            let e = &*at.cast::<Entry>();
            let name = if e.name.Buffer.is_null() { String::new() } else { String::from_utf16_lossy(std::slice::from_raw_parts(e.name.Buffer, e.name.Length as usize / 2)) };
            if e.pid != 0 { out.push(Process { pid: e.pid as u32, created: e.created, name, time: e.user + e.kernel }); }
            if e.next == 0 { return out; }
            at = at.add(e.next as usize);
        }
    }
}

/// All time, busy time, and the part of it that drivers took and that belongs to no program.
fn processors() -> Option<[i64; 3]> {
    let mut list = [Processor::default(); 256];
    let mut got = 0;
    // SAFETY: the size is that of the array; `got` tells how much was filled.
    let r = unsafe { NtQuerySystemInformation(PROCESSORS, list.as_mut_ptr().cast(), std::mem::size_of_val(&list) as u32, &mut got) };
    let n = got as usize / std::mem::size_of::<Processor>();
    (r >= 0 && n > 0).then(|| list[..n.min(256)].iter().fold([0; 3], |a, p| [a[0] + p.kernel + p.user, a[1] + p.kernel + p.user - p.idle, a[2] + p.dpc + p.interrupt]))
}

/// The file of a process, asked by its number and without opening it.
fn path_of(pid: u32) -> Option<String> {
    #[repr(C)]
    struct Ask { pid: usize, name: UNICODE_STRING }
    let mut buf = [0u16; 1024];
    let mut ask = Ask { pid: pid as usize, name: UNICODE_STRING { Length: 0, MaximumLength: 2048, Buffer: buf.as_mut_ptr() } };
    // SAFETY: the structure and the buffer it points to outlive the call, and the sizes match.
    let r = unsafe { NtQuerySystemInformation(IMAGE_OF, (&mut ask as *mut Ask).cast(), std::mem::size_of::<Ask>() as u32, std::ptr::null_mut()) };
    if r < 0 || ask.name.Length == 0 { return None; }
    dos_path(&String::from_utf16_lossy(&buf[..ask.name.Length as usize / 2]))
}

/// `\Device\HarddiskVolume3\Windows\x.exe` → `C:\Windows\x.exe`
fn dos_path(nt: &str) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::QueryDosDeviceW;
    ('A'..='Z').find_map(|d| {
        let (drive, mut buf) = ([d as u16, b':' as u16, 0], [0u16; 512]);
        // SAFETY: a NUL-terminated name and a buffer with its length in characters.
        let n = unsafe { QueryDosDeviceW(drive.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
        let device = String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(0)]);
        let rest = nt.strip_prefix(&device).filter(|r| n > 0 && !device.is_empty() && r.starts_with('\\'))?;
        Some(format!("{d}:{rest}"))
    })
}

/// "pid_1234_luid_0x00000000_0x0000C5AA_phys_0_eng_3_engtype_Compute_0" → 1234 and the part that names the engine
fn engine(instance: &str) -> Option<(u32, &str)> {
    let (pid, rest) = instance.strip_prefix("pid_")?.split_once('_')?;
    Some((pid.parse().ok()?, rest.split("_engtype").next()?))
}

struct Gpu { query: isize, counter: isize, buf: Vec<u64> }
impl Gpu {
    fn new() -> Option<Gpu> {
        let path: Vec<u16> = "\\GPU Engine(*)\\Utilization Percentage\0".encode_utf16().collect();
        let mut g = Gpu { query: 0, counter: 0, buf: vec![] };
        // SAFETY: the handles are written by PDH and closed in `drop`.
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut g.query) != 0 { return None; }
            if PdhAddEnglishCounterW(g.query, path.as_ptr(), 0, &mut g.counter) != 0 { return None; }
            PdhCollectQueryData(g.query);
        }
        Some(g)
    }
    /// Percent by process and engine since the last call.
    fn read(&mut self) -> Vec<(u32, String, f32)> {
        let (mut bytes, mut count) = (0, 0);
        // SAFETY: the first call asks for the size, the second one fills a buffer of that size, aligned for the items.
        // The names point into the same buffer and end with NUL.
        unsafe {
            if PdhCollectQueryData(self.query) != 0 { return vec![]; }
            if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, std::ptr::null_mut()) != PDH_MORE_DATA { return vec![]; }
            self.buf.resize(bytes as usize / 8 + 1, 0);
            let items = self.buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, items) != 0 { return vec![]; }
            std::slice::from_raw_parts(items, count as usize).iter().filter_map(|i| {
                let v = i.FmtValue.Anonymous.doubleValue as f32;
                if i.FmtValue.CStatus > PDH_CSTATUS_NEW_DATA || v.is_nan() || v < 0.05 { return None; }
                let len = (0..).take_while(|n| *i.szName.add(*n) != 0).count();
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(i.szName, len));
                engine(&name).map(|(pid, e)| (pid, e.to_string(), v))
            }).collect()
        }
    }
}
impl Drop for Gpu {
    fn drop(&mut self) {
        // SAFETY: opened in `new`.
        unsafe { PdhCloseQuery(self.query); }
    }
}

/// Seconds since the last key or mouse movement.
fn away() -> u32 {
    use windows_sys::Win32::{System::SystemInformation::GetTickCount, UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO}};
    // SAFETY: a plain structure with its size set.
    unsafe {
        let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        if GetLastInputInfo(&mut i) == 0 { return 0; }
        GetTickCount().wrapping_sub(i.dwTime) / 1000
    }
}
/// The process whose window is in front.
fn front() -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0;
    // SAFETY: a window handle may be stale or null; the call then leaves the number alone.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid); }
    pid
}

/// Counts from one call to the next, so the first one gives nothing.
pub struct Meter { gpu: Option<Gpu>, times: HashMap<(u32, i64), i64>, cpu: Option<[i64; 3]>, paths: HashMap<(u32, i64), String>, buf: Vec<u64>, me: String }
impl Meter {
    pub fn new() -> Meter {
        let mut m = Meter { gpu: Gpu::new(), times: HashMap::new(), cpu: None, paths: HashMap::new(), buf: vec![], me: std::env::current_exe().map_or_else(|_| String::new(), |p| p.to_string_lossy().into()) };
        m.read();
        m
    }
    /// The program's file, or only its name when Windows doesn't tell.
    fn path(&mut self, p: &Process) -> String { self.paths.entry((p.pid, p.created)).or_insert_with(|| path_of(p.pid).unwrap_or_else(|| p.name.clone())).clone() }
    pub fn read(&mut self) -> Option<Sample> {
        let list = processes(&mut self.buf);
        let now = processors()?;
        let engines = self.gpu.as_mut().map(Gpu::read).unwrap_or_default();
        let before = self.cpu.replace(now);
        let times: HashMap<(u32, i64), i64> = list.iter().map(|p| ((p.pid, p.created), p.time)).collect();
        let old = std::mem::replace(&mut self.times, times);
        let before = before?;
        let all = (now[0] - before[0]).max(1) as f32;
        let percent = |t: i64| (t.max(0) as f32 / all * 100.0).min(100.0);
        let front = front();
        let task_manager = |p: &Process| p.name.eq_ignore_ascii_case(super::TASK_MANAGER);
        let watching = list.iter().any(task_manager);
        // NEXUS with its helpers, and Task Manager
        let mut ours = vec![];
        for p in &list { if task_manager(p) || p.name.eq_ignore_ascii_case(super::name_of(&self.me)) && self.path(p).eq_ignore_ascii_case(&self.me) { ours.push(p.pid); } }
        let (busy, drivers) = (percent(now[1] - before[1]), percent(now[2] - before[2]));

        let (mut total, mut engine_sum, mut gpu_of) = (Use::default(), HashMap::<&str, f32>::new(), HashMap::<u32, f32>::new());
        for (pid, e, v) in engines.iter().filter(|e| !ours.contains(&e.0)) {
            *engine_sum.entry(e).or_default() += v;
            let most = gpu_of.entry(*pid).or_default();
            *most = most.max(*v);
        }
        total.gpu = engine_sum.values().fold(0.0, |a: f32, v| a.max(*v)).min(100.0);

        let (mut sum, mut by, mut in_front) = (0.0, HashMap::<String, Use>::new(), None);
        for p in &list {
            // a program that started in the meantime counts from its start
            let cpu = percent(p.time - old.get(&(p.pid, p.created)).copied().unwrap_or(0));
            sum += cpu;
            if ours.contains(&p.pid) { total.cpu -= cpu; continue; }
            let u = Use { cpu, gpu: gpu_of.get(&p.pid).copied().unwrap_or(0.0).min(100.0) };
            if u.cpu < 0.5 && u.gpu < 1.0 && p.pid != front { continue; }
            let path = self.path(p);
            if p.pid == front { in_front = Some(path.clone()); }
            let entry = by.entry(path).or_default();
            entry.cpu += u.cpu;
            entry.gpu = (entry.gpu + u.gpu).min(100.0);
        }
        total.cpu = (total.cpu + busy).max(0.0);
        self.paths.retain(|k, _| self.times.contains_key(k));
        Some(Sample { total, by, unseen: (busy - drivers - sum).max(0.0), away: away(), front: in_front, watching })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engines_of_the_card_are_told_apart() {
        assert_eq!(engine("pid_1234_luid_0x00000000_0x0000C5AA_phys_0_eng_3_engtype_Compute_0"), Some((1234, "luid_0x00000000_0x0000C5AA_phys_0_eng_3")));
        assert_eq!(engine("_Total"), None);
    }
    #[test]
    fn files_are_found_without_opening_programs() {
        let me = std::env::current_exe().unwrap().to_string_lossy().to_lowercase();
        assert_eq!(path_of(std::process::id()).unwrap().to_lowercase(), me);
        // a service that an ordinary program may not open
        let services = processes(&mut vec![]).into_iter().find(|p| p.name.eq_ignore_ascii_case("services.exe")).unwrap();
        assert!(path_of(services.pid).unwrap().to_lowercase().ends_with("\\windows\\system32\\services.exe"));
    }
    #[test]
    fn a_busy_program_is_measured() {
        let mut child = std::process::Command::new(crate::tweaks::system::system32("WindowsPowerShell\\v1.0\\powershell.exe")).args(["-NoProfile", "-Command", "while($true){}"]).spawn().unwrap();
        std::thread::sleep(std::time::Duration::from_secs(2));
        let mut m = Meter::new();
        std::thread::sleep(std::time::Duration::from_secs(2));
        let s = m.read().unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        let one_core = 100.0 / std::thread::available_parallelism().unwrap().get() as f32;
        let seen = s.by.iter().filter(|(p, _)| p.to_lowercase().ends_with("powershell.exe")).map(|(_, u)| u.cpu).fold(0.0, f32::max);
        assert!(seen > one_core * 0.2, "{seen} of {one_core}: {:?}", s.by);
        assert!(s.total.cpu + 1.0 >= seen && s.total.cpu <= 100.0, "{:?}", s.total);
    }
    /// Shows what loads this PC: `cargo test what_loads_this_pc -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn what_loads_this_pc() {
        let mut m = Meter::new();
        for _ in 0..4 {
            std::thread::sleep(std::time::Duration::from_millis(2500));
            let t = std::time::Instant::now();
            let s = m.read().unwrap();
            println!("{:?} unseen {:.1}% away {} s front {:?} watching {:?}, read in {:.1} ms", s.total, s.unseen, s.away, s.front, s.watching, t.elapsed().as_secs_f32() * 1000.0);
            let mut l: Vec<_> = s.by.iter().collect();
            l.sort_by(|a, b| b.1.most().total_cmp(&a.1.most()));
            for (p, u) in l.iter().take(6) { println!("   {:5.1}% {:5.1}%  {p}", u.cpu, u.gpu); }
        }
    }
}
