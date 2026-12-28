//! Readings during a test: processor clock and load from Windows, the graphics card from its driver.
//! Windows gives no processor temperature to normal programs, so it is read only from HWiNFO or Core Temp when one runs.
use std::{io::{BufRead, BufReader}, process::{Child, Stdio}, sync::{Arc, Mutex}};
use windows_sys::Wdk::Graphics::Direct3D::*;
use windows_sys::Win32::{Foundation::{CloseHandle, HANDLE, LUID}, System::{JobObjects::*, Memory::*, Performance::*}};

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Reading {
    pub cpu_load: Option<f32>,
    pub cpu_mhz: Option<f32>,
    pub cpu_temp: Option<f32>,
    pub gpu_load: Option<f32>,
    pub gpu_mhz: Option<f32>,
    pub gpu_temp: Option<f32>,
    pub gpu_watts: Option<f32>,
    pub gpu_volts: Option<f32>,
    pub memory_mhz: Option<f32>,
    /// Performance state: 0 is the fastest.
    pub gpu_state: Option<u8>,
    /// Percent and turns per minute.
    pub fan: Option<f32>,
    pub fan_rpm: Option<u32>,
    pub memory_temp: Option<f32>,
    pub hotspot: Option<f32>,
    /// What holds the clock down, as bits of NVML.
    pub limits: Option<u64>,
    /// The driver itself slows the card down because of heat.
    pub gpu_hot: bool,
}

/// PDH_FMT_NOCAP100: a boosted clock is more than 100 % of the base one.
const NOCAP100: u32 = 0x8000;
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

struct Counters { query: isize, perf: isize, load: isize, base_mhz: f32 }
impl Counters {
    fn new() -> Option<Counters> {
        let key = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0").ok()?;
        let mut c = Counters { query: 0, perf: 0, load: 0, base_mhz: key.get_value::<u32, _>("~MHz").ok()? as f32 };
        // SAFETY: the handles are written by PDH and closed in `drop`.
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut c.query) != 0 { return None; }
            PdhAddEnglishCounterW(c.query, wide("\\Processor Information(_Total)\\% Processor Performance").as_ptr(), 0, &mut c.perf);
            PdhAddEnglishCounterW(c.query, wide("\\Processor Information(_Total)\\% Processor Time").as_ptr(), 0, &mut c.load);
            PdhCollectQueryData(c.query);
        }
        Some(c)
    }
    fn value(counter: isize) -> Option<f32> {
        // SAFETY: PDH fills the structure; the double is the valid member for PDH_FMT_DOUBLE.
        unsafe {
            let mut v: PDH_FMT_COUNTERVALUE = std::mem::zeroed();
            let ok = counter != 0 && PdhGetFormattedCounterValue(counter, PDH_FMT_DOUBLE | NOCAP100, std::ptr::null_mut(), &mut v) == 0;
            ok.then_some(v.Anonymous.doubleValue as f32)
        }
    }
    /// Load in percent and clock in MHz since the last call.
    fn read(&self) -> (Option<f32>, Option<f32>) {
        // SAFETY: the query is open.
        unsafe { PdhCollectQueryData(self.query); }
        (Self::value(self.load).map(|v| v.clamp(0.0, 100.0)), Self::value(self.perf).map(|p| p / 100.0 * self.base_mhz))
    }
}
impl Drop for Counters {
    fn drop(&mut self) {
        // SAFETY: opened in `new`.
        unsafe { PdhCloseQuery(self.query); }
    }
}

/// Temperature of any card with a current driver (the source Task Manager uses).
fn adapter_temp(luid: i64) -> Option<f32> {
    // SAFETY: the structures have the sizes Windows expects, and the handle is closed.
    unsafe {
        let mut open: D3DKMT_OPENADAPTERFROMLUID = std::mem::zeroed();
        open.AdapterLuid = LUID { LowPart: luid as u32, HighPart: (luid >> 32) as i32 };
        if D3DKMTOpenAdapterFromLuid(&mut open) != 0 { return None; }
        let mut data: D3DKMT_ADAPTER_PERFDATA = std::mem::zeroed();
        let mut q: D3DKMT_QUERYADAPTERINFO = std::mem::zeroed();
        q.hAdapter = open.hAdapter;
        q.Type = KMTQAITYPE_ADAPTERPERFDATA;
        q.pPrivateDriverData = (&mut data as *mut D3DKMT_ADAPTER_PERFDATA).cast();
        q.PrivateDriverDataSize = std::mem::size_of_val(&data) as u32;
        let ok = D3DKMTQueryAdapterInfo(&mut q) == 0;
        D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: open.hAdapter });
        // tenths of a degree; 0 means no sensor
        (ok && (10..1500).contains(&data.Temperature)).then_some(data.Temperature as f32 / 10.0)
    }
}

/// Memory of the card that all programs together use now, in bytes.
pub fn memory_used(luid: i64) -> Option<u64> {
    let path = format!("\\GPU Adapter Memory(luid_0x{:08X}_0x{:08X}_phys_0)\\Dedicated Usage", (luid >> 32) as u32, luid as u32);
    // SAFETY: the query is closed at the end; the double is the valid member for PDH_FMT_DOUBLE.
    unsafe {
        let (mut query, mut counter) = (0, 0);
        if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 { return None; }
        PdhAddEnglishCounterW(query, wide(&path).as_ptr(), 0, &mut counter);
        PdhCollectQueryData(query);
        let v = Counters::value(counter);
        PdhCloseQuery(query);
        v.map(|v| v as u64)
    }
}

/// A copy of the memory another program shares under `name`.
fn shared(name: &str, max: usize) -> Option<Vec<u8>> {
    // SAFETY: only the mapped region reported by VirtualQuery is copied.
    unsafe {
        let h = OpenFileMappingW(FILE_MAP_READ, 0, wide(name).as_ptr());
        if h.is_null() { return None; }
        let view = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0);
        let mut out = None;
        if !view.Value.is_null() {
            let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            if VirtualQuery(view.Value, &mut info, std::mem::size_of_val(&info)) != 0 {
                out = Some(std::slice::from_raw_parts(view.Value.cast::<u8>(), info.RegionSize.min(max)).to_vec());
            }
            UnmapViewOfFile(view);
        }
        CloseHandle(h);
        out
    }
}
fn u32_at(b: &[u8], at: usize) -> Option<u32> { Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?)) }
fn sane(t: f32) -> Option<f32> { (1.0..130.0).contains(&t).then_some(t) }

/// Core Temp shares: load[256], limit[128], cores, processors, temperature[256], …, "in °F" and "distance to the limit" flags.
fn core_temp(b: &[u8]) -> Option<f32> {
    let (fahrenheit, below_limit) = (*b.get(2684)? != 0, *b.get(2685)? != 0);
    let (limit, cores) = (u32_at(b, 1024)? as f32, u32_at(b, 1536)? as usize);
    let temps = (0..cores.min(256)).filter_map(|i| u32_at(b, 1544 + i * 4).map(f32::from_bits));
    let hottest = temps.map(|t| if below_limit { limit - t } else { t }).fold(f32::MIN, f32::max);
    sane(if fahrenheit { (hottest - 32.0) / 1.8 } else { hottest })
}
/// HWiNFO shares a header, then readings of a fixed size with a type (1 = temperature), a label and a value.
fn hwinfo(b: &[u8]) -> Option<f32> {
    if b.get(..4)? != b"HWiS" && b.get(..4)? != b"SiWH" { return None; }
    let (off, size, count) = (u32_at(b, 32)? as usize, u32_at(b, 36)? as usize, u32_at(b, 40)? as usize);
    if size < 292 { return None; }
    let mut best: Option<(usize, f32)> = None;
    for r in b.get(off..)?.chunks_exact(size).take(count) {
        if u32_at(r, 0) != Some(1) { continue; }
        let label = String::from_utf8_lossy(&r[12..140]).split('\0').next().unwrap_or("").to_lowercase();
        let rank = ["cpu (tctl/tdie)", "cpu package", "cpu die (average)", "cpu"].iter().position(|n| label == *n);
        let value = f64::from_le_bytes(r[284..292].try_into().ok()?) as f32;
        if let (Some(rank), Some(v)) = (rank, sane(value)) { if best.is_none_or(|(b, _)| rank < b) { best = Some((rank, v)); } }
    }
    best.map(|(_, v)| v)
}

/// Windows ends the processes in it when NEXUS disappears, even after a crash.
pub(crate) struct Job(HANDLE);
impl Job {
    pub(crate) fn holding(child: &Child) -> Option<Job> {
        use std::os::windows::io::AsRawHandle;
        // SAFETY: the structure has the size Windows expects; the job is closed in `drop`.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() { return None; }
            let job = Job(job);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(), std::mem::size_of_val(&limits) as u32);
            AssignProcessToJobObject(job.0, child.as_raw_handle());
            Some(job)
        }
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: created in `holding`.
        unsafe { CloseHandle(self.0); }
    }
}

pub struct Sensors { counters: Option<Counters>, luid: Option<i64>, smi: Option<(Child, Option<Job>)>, nvidia: Arc<Mutex<Option<Reading>>>, more: Option<crate::gputune::More> }
impl Sensors {
    /// `luid` is the tested card and `nvidia` its name if NVIDIA made it; the NVIDIA tool keeps printing one line a second.
    pub fn new(luid: Option<i64>, nvidia: Option<&str>) -> Sensors {
        let last = Arc::new(Mutex::new(None));
        let smi = nvidia.and_then(|want| {
            let fields = "--query-gpu=name,temperature.gpu,clocks.gr,power.draw,utilization.gpu,clocks_throttle_reasons.active,clocks.mem,fan.speed,pstate";
            let mut child = crate::nvidia_smi_command().args([fields, "--format=csv,noheader,nounits", "-l", "1"]).stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null()).spawn().ok()?;
            let (out, last, want) = (child.stdout.take()?, last.clone(), want.to_string());
            std::thread::spawn(move || for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(r) = nvidia_line(&line, &want) { *last.lock().unwrap_or_else(|e| e.into_inner()) = Some(r); }
            });
            let job = Job::holding(&child);
            Some((child, job))
        });
        Sensors { counters: Counters::new(), luid, smi, nvidia: last, more: nvidia.map(crate::gputune::More::open) }
    }
    pub fn read(&self) -> Reading {
        let mut r = self.nvidia.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or_default();
        if r.gpu_temp.is_none() { r.gpu_temp = self.luid.and_then(adapter_temp); }
        if let Some(m) = &self.more { m.read(&mut r); }
        if let Some(c) = &self.counters { (r.cpu_load, r.cpu_mhz) = c.read(); }
        r.cpu_temp = crate::board::cpu_temp().or_else(|| shared("Global\\HWiNFO_SENS_SM2", 4 << 20).as_deref().and_then(hwinfo))
            .or_else(|| shared("CoreTempMappingObjectEx", 1 << 16).or_else(|| shared("CoreTempMappingObject", 1 << 16)).as_deref().and_then(core_temp));
        r
    }
}
impl Drop for Sensors {
    fn drop(&mut self) { if let Some((c, _)) = &mut self.smi { let _ = c.kill(); let _ = c.wait(); } }
}

fn nvidia_line(line: &str, want: &str) -> Option<Reading> {
    let f: Vec<&str> = line.split(',').map(str::trim).collect();
    if f.len() < 6 || !(want.contains(f[0]) || f[0].contains(want)) { return None; }
    let n = |i: usize| f[i].parse::<f32>().ok();
    let limits = u64::from_str_radix(f[5].trim_start_matches("0x"), 16).ok();
    let last = |i: usize| f.get(i).copied().unwrap_or_default();
    Some(Reading { gpu_temp: n(1), gpu_mhz: n(2), gpu_watts: n(3), gpu_load: n(4), gpu_hot: limits.unwrap_or(0) & 0x60 != 0, limits, memory_mhz: last(6).parse().ok(), fan: last(7).parse().ok(), gpu_state: last(8).strip_prefix('P').and_then(|p| p.parse().ok()), ..Default::default() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nvidia_lines_are_read() {
        let r = nvidia_line("NVIDIA GeForce RTX 5060 Ti, 49.21, 2850, 47.81, 18, 0x0000000000000400", "NVIDIA GeForce RTX 5060 Ti").unwrap();
        assert_eq!((r.gpu_temp, r.gpu_mhz, r.gpu_watts, r.gpu_load, r.gpu_hot), (Some(49.21), Some(2850.0), Some(47.81), Some(18.0), false));
        assert_eq!((r.memory_mhz, r.fan, r.gpu_state, r.limits), (None, None, None, Some(0x400)));
        let r = nvidia_line("X, 69, 3045, 165.1, 98, 0x0000000000000400, 14626, 47, P0", "X").unwrap();
        assert_eq!((r.memory_mhz, r.fan, r.gpu_state), (Some(14626.0), Some(47.0), Some(0)));
        assert!(nvidia_line("X, 69, 1, 2, 3, 0x0, 14626, [N/A], P8", "X").is_some_and(|r| r.fan.is_none() && r.gpu_state == Some(8)));
        assert!(nvidia_line("X, [N/A], 1, [N/A], 2, 0x20", "X").is_some_and(|r| r.gpu_hot && r.gpu_temp.is_none()));
        assert!(nvidia_line("Other, 1, 2, 3, 4, 0x0", "NVIDIA GeForce").is_none() && nvidia_line("No devices were found", "X").is_none());
    }

    #[test]
    fn temperatures_of_other_programs() {
        let mut b = vec![0u8; 2688];
        let mut put = |at: usize, v: [u8; 4]| b[at..at + 4].copy_from_slice(&v);
        put(1024, 95u32.to_le_bytes());
        put(1536, 2u32.to_le_bytes());
        put(1544, 61.0f32.to_le_bytes());
        put(1548, 72.5f32.to_le_bytes());
        assert_eq!(core_temp(&b), Some(72.5));
        assert_eq!(core_temp(&b[..100]), None);
        let mut h = vec![0u8; 44 + 2 * 320];
        h[..4].copy_from_slice(b"HWiS");
        for (at, v) in [(32, 44u32), (36, 320), (40, 2)] { h[at..at + 4].copy_from_slice(&v.to_le_bytes()); }
        for (i, (label, t)) in [("CPU", 40.0f64), ("CPU (Tctl/Tdie)", 81.5)].iter().enumerate() {
            let r = 44 + i * 320;
            h[r] = 1;
            h[r + 12..r + 12 + label.len()].copy_from_slice(label.as_bytes());
            h[r + 284..r + 292].copy_from_slice(&t.to_le_bytes());
        }
        assert_eq!(hwinfo(&h), Some(81.5));
        assert_eq!(hwinfo(&[0; 64]), None);
    }
}
