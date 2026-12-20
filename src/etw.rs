//! Frame times of every program, from events Windows itself records when a picture is presented.
//! Nothing is loaded into the game, which is why anti-cheats have no reason to mind. Needs administrator rights.
use std::{collections::HashMap, sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex}, time::Duration};
use windows_sys::{core::GUID, Win32::{Foundation::ERROR_ALREADY_EXISTS, System::Diagnostics::Etw::*}};

const SESSION: &str = "NEXUS-FPS";
const DXGI: GUID = GUID::from_u128(0xCA11C036_0102_4A2D_A6AD_F03CFED5D3C9);
const D3D9: GUID = GUID::from_u128(0x783ACA0A_790E_4D7F_8451_AA850511C6B9);
const KERNEL: GUID = GUID::from_u128(0x802EC45A_1E99_4B83_9920_87C98277BA9D);
/// Providers, the keywords to ask for, and the events that mean "a picture was presented".
/// The kernel one also covers Vulkan and OpenGL; it is used only for programs the others don't see.
const SOURCES: [(GUID, u64, &[u16]); 3] = [(DXGI, u64::MAX, &[42, 55]), (D3D9, u64::MAX, &[1]), (KERNEL, 0x800_0000, &[184])];

#[derive(Default)]
struct Seen { direct: Vec<i64>, kernel: Vec<i64> }
static SEEN: Mutex<Option<HashMap<u32, Seen>>> = Mutex::new(None);

fn same(a: &GUID, b: &GUID) -> bool { (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4) }

unsafe extern "system" fn on_event(r: *mut EVENT_RECORD) {
    // SAFETY: Windows passes a valid record for the time of the call.
    let h = unsafe { &(*r).EventHeader };
    let Some(i) = SOURCES.iter().position(|(g, _, ids)| same(g, &h.ProviderId) && ids.contains(&h.EventDescriptor.Id)) else { return };
    if let Some(map) = SEEN.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let s = map.entry(h.ProcessId).or_default();
        if i == 2 { s.kernel.push(h.TimeStamp) } else { s.direct.push(h.TimeStamp) }
    }
}

/// The properties block followed by room for the session name.
#[repr(C)]
struct Props { p: EVENT_TRACE_PROPERTIES, name: [u16; 64] }
fn props() -> Box<Props> {
    // SAFETY: plain numbers; all zero is valid.
    let mut b: Box<Props> = Box::new(unsafe { std::mem::zeroed() });
    b.p.Wnode.BufferSize = std::mem::size_of::<Props>() as u32;
    b.p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    b.p.Wnode.ClientContext = 1;
    b.p.BufferSize = 64;
    b.p.MinimumBuffers = 16;
    b.p.MaximumBuffers = 64;
    b.p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    b.p.LoggerNameOffset = std::mem::offset_of!(Props, name) as u32;
    b
}
/// Controls the session with this handle, or the one that has the name when the handle is 0. A helper that is just
/// ending must never stop the session of the next one, so the name is used only for leftovers.
fn control(session: u64, code: EVENT_TRACE_CONTROL) {
    let name: Vec<u16> = SESSION.encode_utf16().chain(Some(0)).collect();
    // SAFETY: the block is as large as it says and the name is NUL-terminated.
    unsafe { ControlTraceW(CONTROLTRACE_HANDLE { Value: session }, if session == 0 { name.as_ptr() } else { std::ptr::null() }, &mut props().p, code); }
}

pub struct Trace { session: u64, stop: Arc<AtomicBool>, sender: Option<std::thread::JoinHandle<()>> }
impl Trace {
    /// `send` gets a process and the times of its new frames four times a second.
    pub fn start(send: impl Fn(u32, Vec<i64>) + Send + 'static) -> Result<Trace, String> {
        let name: Vec<u16> = SESSION.encode_utf16().chain(Some(0)).collect();
        let session;
        let fail = |what: &str, code: u32| format!("{what}: {}", std::io::Error::from_raw_os_error(code as i32));
        // SAFETY: structures are sized as Windows expects; the name lives until the reading thread has opened the session.
        unsafe {
            let mut h = CONTROLTRACE_HANDLE { Value: 0 };
            let mut r = StartTraceW(&mut h, name.as_ptr(), &mut props().p);
            if r == ERROR_ALREADY_EXISTS {
                // left by a helper that was killed
                control(0, EVENT_TRACE_CONTROL_STOP);
                r = StartTraceW(&mut h, name.as_ptr(), &mut props().p);
            }
            if r != 0 { return Err(fail("StartTrace", r)); }
            session = h.Value;
            for (guid, keywords, ids) in &SOURCES {
                // only the needed events are delivered: filter-in flag, count, ids
                let mut list: Vec<u16> = vec![1, ids.len() as u16];
                list.extend_from_slice(ids);
                let mut filter = EVENT_FILTER_DESCRIPTOR { Ptr: list.as_ptr() as u64, Size: (list.len() * 2) as u32, Type: EVENT_FILTER_TYPE_EVENT_ID };
                let mut p: ENABLE_TRACE_PARAMETERS = std::mem::zeroed();
                p.Version = ENABLE_TRACE_PARAMETERS_VERSION_2;
                p.EnableFilterDesc = &mut filter;
                p.FilterDescCount = 1;
                EnableTraceEx2(h, guid, EVENT_CONTROL_CODE_ENABLE_PROVIDER, TRACE_LEVEL_INFORMATION as u8, *keywords, 0, 0, &p);
            }
            let mut log: EVENT_TRACE_LOGFILEW = std::mem::zeroed();
            let mut reader = name.clone();
            log.LoggerName = reader.as_mut_ptr();
            log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD;
            log.Anonymous2.EventRecordCallback = Some(on_event);
            let t = OpenTraceW(&mut log);
            if t.Value == u64::MAX {
                let e = std::io::Error::last_os_error();
                control(session, EVENT_TRACE_CONTROL_STOP);
                return Err(format!("OpenTrace: {e}"));
            }
            *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(HashMap::new());
            let t = t.Value;
            std::thread::spawn(move || { let t = PROCESSTRACE_HANDLE { Value: t }; /* blocks until the session is stopped, then closes it */ ProcessTrace(&t, 1, std::ptr::null(), std::ptr::null()); CloseTrace(t); });
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let sender = std::thread::spawn(move || {
            // programs that presented through Direct3D recently: their kernel events would count every frame twice
            let mut direct: HashMap<u32, u32> = HashMap::new();
            let mut round = 0u32;
            while !stopped.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(250));
                control(session, EVENT_TRACE_CONTROL_FLUSH);
                round += 1;
                let new = SEEN.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(std::mem::take).unwrap_or_default();
                for (pid, s) in new {
                    if !s.direct.is_empty() { direct.insert(pid, round); }
                    let known = direct.get(&pid).is_some_and(|r| round - r < 40);
                    let mut t = if known { s.direct } else { s.kernel };
                    if !t.is_empty() { t.sort_unstable(); send(pid, t); }
                }
            }
        });
        Ok(Trace { session, stop, sender: Some(sender) })
    }
}
impl Drop for Trace {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.sender.take() { let _ = t.join(); }
        control(self.session, EVENT_TRACE_CONTROL_STOP);
        *SEEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
}
