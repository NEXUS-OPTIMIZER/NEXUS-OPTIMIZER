//! System-tray icon (the "hidden icons" area next to the clock), single-instance handling and
//! helpers to hide the main window into the tray. Plain Win32 — no extra crates, a sleeping thread
//! with its own message loop, so the tray itself costs practically nothing.
use eframe::egui;
use std::sync::{Arc, Mutex, OnceLock};

/// Something the user did in the tray, handled by the UI thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrayEvent {
    /// Left click on the icon: toggle the glass mini-monitor. `anchor` = icon rectangle in screen pixels.
    TogglePopup { anchor: [i32; 4] },
    /// "Open NEXUS" (menu, double click, or a second launch of the app).
    Open,
    /// "Live monitor" in the menu: open the app on that page.
    OpenMonitor,
    /// Toggle the performance overlay.
    ToggleOverlay,
    Quit,
}

pub const MAIN_TITLE: &str = "NEXUS OPTIMIZER";
const TRAY_CLASS: &str = "NexusOptimizerTray";

struct Shared {
    events: Mutex<Vec<TrayEvent>>,
    ctx: egui::Context,
    labels: [String; 4],
    tip: String,
}
static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

/// A notification from a program without a window: its icon stays next to the clock only as long as the message.
pub fn tell(title: &str, text: &str, bad: bool) { platform::tell(title, text, bad); }

/// Handle to the running tray icon; dropping it removes the icon.
pub struct Tray { hwnd: isize, pub icon_added: bool }

impl Tray {
    /// Adds the icon. `labels` = menu texts: open, live monitor, overlay, quit.
    pub fn start(ctx: &egui::Context, tip: &str, labels: [&str; 4]) -> Option<Tray> {
        let shared = Arc::new(Shared {
            events: Mutex::new(Vec::new()),
            ctx: ctx.clone(),
            labels: labels.map(str::to_string),
            tip: tip.to_string(),
        });
        let _ = SHARED.set(shared);
        let (hwnd, icon_added) = platform::spawn()?;
        Some(Tray { hwnd, icon_added })
    }
    /// A Windows notification next to the icon; clicking it opens NEXUS.
    pub fn balloon(&self, title: &str, text: &str) { platform::balloon(self.hwnd, title, text); }
    pub fn take_events(&self) -> Vec<TrayEvent> {
        SHARED.get().and_then(|s| s.events.lock().ok().map(|mut e| std::mem::take(&mut *e))).unwrap_or_default()
    }
}
impl Drop for Tray {
    fn drop(&mut self) { platform::close(self.hwnd); }
}

fn push(ev: TrayEvent) {
    if let Some(s) = SHARED.get() {
        if let Ok(mut e) = s.events.lock() { e.push(ev); }
        s.ctx.request_repaint();
    }
}

pub use platform::{hide_main_window, own_window, show_main_window, signal_running_instance};

#[cfg(windows)]
mod platform {
    use super::{push, TrayEvent, SHARED, TRAY_CLASS};
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Rect32 { l: i32, t: i32, r: i32, b: i32 }
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Point32 { x: i32, y: i32 }
    #[repr(C)]
    struct WndClassExW { size: u32, style: u32, proc_: *const c_void, cls_extra: i32, wnd_extra: i32, instance: isize, icon: isize, cursor: isize, background: isize, menu: *const u16, class_name: *const u16, icon_sm: isize }
    #[repr(C)]
    struct Msg { hwnd: isize, message: u32, wparam: usize, lparam: isize, time: u32, pt: Point32, private: u32 }
    #[repr(C)]
    struct NotifyIconData {
        size: u32, hwnd: isize, id: u32, flags: u32, callback_message: u32, icon: isize, tip: [u16; 128],
        state: u32, state_mask: u32, info: [u16; 256], version: u32, info_title: [u16; 64], info_flags: u32,
        guid: [u8; 16], balloon_icon: isize,
    }
    #[repr(C)]
    struct NotifyIconIdentifier { size: u32, hwnd: isize, id: u32, guid: [u8; 16] }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(wc: *const WndClassExW) -> u16;
        fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: isize, menu: isize, inst: isize, param: *const c_void) -> isize;
        fn DestroyWindow(hwnd: isize) -> i32;
        fn DefWindowProcW(hwnd: isize, msg: u32, w: usize, l: isize) -> isize;
        fn GetMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
        fn PostMessageW(hwnd: isize, msg: u32, w: usize, l: isize) -> i32;
        fn PostQuitMessage(code: i32);
        fn RegisterWindowMessageW(name: *const u16) -> u32;
        fn LoadImageW(inst: isize, name: *const u16, kind: u32, cx: i32, cy: i32, flags: u32) -> isize;
        fn GetSystemMetrics(index: i32) -> i32;
        fn CreatePopupMenu() -> isize;
        fn AppendMenuW(menu: isize, flags: u32, id: usize, text: *const u16) -> i32;
        fn TrackPopupMenu(menu: isize, flags: u32, x: i32, y: i32, reserved: i32, hwnd: isize, rect: *const Rect32) -> i32;
        fn DestroyMenu(menu: isize) -> i32;
        fn GetCursorPos(p: *mut Point32) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn FindWindowW(class: *const u16, title: *const u16) -> isize;
        fn EnumWindows(cb: unsafe extern "system" fn(isize, isize) -> i32, lparam: isize) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
        fn GetWindowTextW(hwnd: isize, buf: *mut u16, max: i32) -> i32;
        fn GetWindowRect(hwnd: isize, r: *mut Rect32) -> i32;
        fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn Shell_NotifyIconW(msg: u32, data: *const NotifyIconData) -> i32;
        fn Shell_NotifyIconGetRect(id: *const NotifyIconIdentifier, rect: *mut Rect32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
        fn GetCurrentProcessId() -> u32;
        fn CreateMutexW(attr: *const c_void, owner: i32, name: *const u16) -> isize;
        fn GetLastError() -> u32;
    }

    const WM_CLOSE: u32 = 0x0010;
    const WM_DESTROY: u32 = 0x0002;
    const WM_APP_TRAY: u32 = 0x8000 + 1;
    const WM_APP_SHOW: u32 = 0x8000 + 2;
    const NIM_ADD: u32 = 0;
    const NIM_MODIFY: u32 = 1;
    const NIM_DELETE: u32 = 2;
    const NIF_INFO: u32 = 0x10;
    const NIM_SETVERSION: u32 = 4;
    const NIF_MESSAGE: u32 = 1;
    const NIF_ICON: u32 = 2;
    const NIF_TIP: u32 = 4;

    static mut TASKBAR_CREATED: u32 = 0;

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

    unsafe fn icon_data(hwnd: isize) -> NotifyIconData {
        let mut d: NotifyIconData = std::mem::zeroed();
        d.size = std::mem::size_of::<NotifyIconData>() as u32;
        d.hwnd = hwnd;
        d.id = 1;
        d
    }

    unsafe fn add_icon(hwnd: isize) -> bool {
        let mut d = icon_data(hwnd);
        d.flags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        d.callback_message = WM_APP_TRAY;
        let (cx, cy) = (GetSystemMetrics(49), GetSystemMetrics(50)); // SM_CXSMICON / SM_CYSMICON
        // icon resource #1 embedded by build.rs
        d.icon = LoadImageW(GetModuleHandleW(std::ptr::null()), std::ptr::without_provenance::<u16>(1), 1, cx, cy, 0); // MAKEINTRESOURCE(1)
        if let Some(s) = SHARED.get() {
            for (dst, src) in d.tip.iter_mut().zip(s.tip.encode_utf16().take(127)) { *dst = src; }
        }
        let ok = Shell_NotifyIconW(NIM_ADD, &d) != 0;
        d.version = 4; // NOTIFYICON_VERSION_4
        Shell_NotifyIconW(NIM_SETVERSION, &d);
        ok
    }

    pub fn tell(title: &str, text: &str, bad: bool) {
        // SAFETY: a never-shown window of a system class, made and destroyed on this thread, only to own the icon.
        unsafe {
            let hwnd = CreateWindowExW(0x80, wide("STATIC").as_ptr(), std::ptr::null(), 0x8000_0000, 0, 0, 0, 0, 0, 0, GetModuleHandleW(std::ptr::null()), std::ptr::null());
            if hwnd == 0 || !add_icon(hwnd) { return; }
            message(hwnd, title, text, if bad { 2 } else { 1 });
            std::thread::sleep(std::time::Duration::from_secs(6));
            let d = icon_data(hwnd);
            Shell_NotifyIconW(NIM_DELETE, &d);
            DestroyWindow(hwnd);
        }
    }

    pub fn balloon(hwnd: isize, title: &str, text: &str) { message(hwnd, title, text, 2); }
    /// `kind`: 1 a plain message, 2 a warning.
    fn message(hwnd: isize, title: &str, text: &str, kind: u32) {
        // SAFETY: the structure is zeroed and sized; the texts are cut to fit their fixed buffers.
        unsafe {
            let mut d = icon_data(hwnd);
            d.flags = NIF_INFO;
            for (dst, src) in d.info_title.iter_mut().zip(title.encode_utf16().take(63)) { *dst = src; }
            for (dst, src) in d.info.iter_mut().zip(text.encode_utf16().take(255)) { *dst = src; }
            d.info_flags = kind;
            Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }

    unsafe fn icon_rect(hwnd: isize) -> [i32; 4] {
        let id = NotifyIconIdentifier { size: std::mem::size_of::<NotifyIconIdentifier>() as u32, hwnd, id: 1, guid: [0; 16] };
        let mut r = Rect32::default();
        if Shell_NotifyIconGetRect(&id, &mut r) == 0 {
            [r.l, r.t, r.r, r.b]
        } else {
            let mut p = Point32::default();
            GetCursorPos(&mut p);
            [p.x - 8, p.y - 8, p.x + 8, p.y + 8]
        }
    }

    unsafe fn menu(hwnd: isize) {
        let Some(s) = SHARED.get() else { return };
        let m = CreatePopupMenu();
        let labels: Vec<Vec<u16>> = s.labels.iter().map(|l| wide(l)).collect();
        AppendMenuW(m, 0, 1, labels[0].as_ptr());
        AppendMenuW(m, 0, 2, labels[1].as_ptr());
        AppendMenuW(m, 0, 3, labels[2].as_ptr());
        AppendMenuW(m, 0x0800, 0, std::ptr::null()); // separator
        AppendMenuW(m, 0, 4, labels[3].as_ptr());
        let mut p = Point32::default();
        GetCursorPos(&mut p);
        SetForegroundWindow(hwnd); // required so the menu closes when clicking elsewhere
        let cmd = TrackPopupMenu(m, 0x0100 | 0x0002 | 0x0020, p.x, p.y, 0, hwnd, std::ptr::null()); // RETURNCMD|RIGHTBUTTON|BOTTOMALIGN
        DestroyMenu(m);
        match cmd {
            1 => push(TrayEvent::Open),
            2 => push(TrayEvent::OpenMonitor),
            3 => push(TrayEvent::ToggleOverlay),
            4 => push(TrayEvent::Quit),
            _ => {}
        }
    }

    unsafe extern "system" fn proc_(hwnd: isize, msg: u32, w: usize, l: isize) -> isize {
        match msg {
            WM_APP_TRAY => {
                // NOTIFYICON_VERSION_4: the mouse message is in LOWORD(lParam)
                match (l as u32) & 0xFFFF {
                    0x0202 => push(TrayEvent::TogglePopup { anchor: icon_rect(hwnd) }), // WM_LBUTTONUP
                    0x0203 | 0x0405 => push(TrayEvent::Open),                           // WM_LBUTTONDBLCLK / NIN_BALLOONUSERCLICK
                    0x0205 | 0x007B => menu(hwnd),                                       // WM_RBUTTONUP / WM_CONTEXTMENU
                    _ => {}
                }
                0
            }
            WM_APP_SHOW => { push(TrayEvent::Open); 0 }
            WM_CLOSE => {
                let d = icon_data(hwnd);
                Shell_NotifyIconW(NIM_DELETE, &d);
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => { PostQuitMessage(0); 0 }
            // Explorer restarted: put the icon back
            m if m != 0 && m == TASKBAR_CREATED => { add_icon(hwnd); 0 }
            _ => DefWindowProcW(hwnd, msg, w, l),
        }
    }

    pub fn spawn() -> Option<(isize, bool)> {
        let (tx, rx) = std::sync::mpsc::channel::<(isize, bool)>();
        std::thread::spawn(move || {
            // SAFETY: the window, icon and menus are created and destroyed on this thread; structs are #[repr(C)].
            unsafe {
                TASKBAR_CREATED = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
                let inst = GetModuleHandleW(std::ptr::null());
                let class = wide(TRAY_CLASS);
                let wc = WndClassExW { size: std::mem::size_of::<WndClassExW>() as u32, style: 0, proc_: proc_ as *const c_void, cls_extra: 0, wnd_extra: 0, instance: inst, icon: 0, cursor: 0, background: 0, menu: std::ptr::null(), class_name: class.as_ptr(), icon_sm: 0 };
                RegisterClassExW(&wc);
                // a never-shown top-level tool window (message-only windows miss the TaskbarCreated broadcast)
                let hwnd = CreateWindowExW(0x80, class.as_ptr(), wide("NEXUS tray").as_ptr(), 0x8000_0000, 0, 0, 0, 0, 0, 0, inst, std::ptr::null());
                if hwnd == 0 { let _ = tx.send((0, false)); return; }
                let ok = add_icon(hwnd);
                let _ = tx.send((hwnd, ok));
                let mut msg: Msg = std::mem::zeroed();
                while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        });
        rx.recv().ok().filter(|(h, _)| *h != 0)
    }

    pub fn close(hwnd: isize) {
        // SAFETY: posting to our own window; ignored if it's gone.
        unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
    }

    /// If NEXUS is already running, asks it to show itself and returns true (this process should then exit).
    pub fn signal_running_instance() -> bool {
        // SAFETY: plain Win32 calls; the mutex handle is intentionally kept for the process lifetime.
        unsafe {
            let m = CreateMutexW(std::ptr::null(), 0, wide("Local\\NEXUS-Optimizer-SingleInstance").as_ptr());
            if m == 0 || GetLastError() != 183 { return false; } // ERROR_ALREADY_EXISTS
            let existing = FindWindowW(wide(TRAY_CLASS).as_ptr(), std::ptr::null());
            if existing != 0 { PostMessageW(existing, WM_APP_SHOW, 0, 0); }
            true
        }
    }

    struct Find { title: Vec<u16>, pid: u32, found: isize }
    unsafe extern "system" fn enum_cb(hwnd: isize, l: isize) -> i32 {
        let f = &mut *(l as *mut Find);
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != f.pid { return 1; }
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(hwnd, buf.as_mut_ptr(), 256).max(0) as usize;
        if buf[..n] == f.title[..f.title.len() - 1] { f.found = hwnd; return 0; }
        1
    }
    /// Finds a top-level window of *this* process by title (never another NEXUS copy's window).
    pub fn own_window(title: &str) -> Option<isize> {
        // SAFETY: EnumWindows calls back synchronously with a pointer to our stack `Find`.
        unsafe {
            let mut f = Find { title: wide(title), pid: GetCurrentProcessId(), found: 0 };
            EnumWindows(enum_cb, &mut f as *mut Find as isize);
            (f.found != 0).then_some(f.found)
        }
    }

    // ── ITaskbarList (raw COM): add/remove the window's taskbar button without touching its styles ──
    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const CLSID_TASKBAR_LIST: Guid = Guid(0x56FD_F344, 0xFD6D, 0x11D0, [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90]);
    const IID_ITASKBAR_LIST: Guid = Guid(0x56FD_F342, 0xFD6D, 0x11D0, [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90]);
    #[repr(C)]
    struct TaskbarListVtbl {
        query_interface: usize,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
        hr_init: unsafe extern "system" fn(*mut c_void) -> i32,
        add_tab: unsafe extern "system" fn(*mut c_void, isize) -> i32,
        delete_tab: unsafe extern "system" fn(*mut c_void, isize) -> i32,
    }
    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(reserved: *const c_void, flags: u32) -> i32;
        fn CoCreateInstance(clsid: *const Guid, outer: *const c_void, ctx: u32, iid: *const Guid, out: *mut *mut c_void) -> i32;
    }
    unsafe fn taskbar_button(h: isize, show: bool) {
        CoInitializeEx(std::ptr::null(), 2); // STA; harmless if already initialised
        let mut obj: *mut c_void = std::ptr::null_mut();
        if CoCreateInstance(&CLSID_TASKBAR_LIST, std::ptr::null(), 1, &IID_ITASKBAR_LIST, &mut obj) < 0 || obj.is_null() { return; }
        let vtbl = &**(obj as *mut *const TaskbarListVtbl);
        if (vtbl.hr_init)(obj) >= 0 {
            if show { (vtbl.add_tab)(obj, h); } else { (vtbl.delete_tab)(obj, h); }
        }
        (vtbl.release)(obj);
    }

    static SAVED_POS: std::sync::Mutex<Option<(i32, i32)>> = std::sync::Mutex::new(None);

    /// Parks the main window off-screen and removes its taskbar button. It keeps running and painting
    /// (egui needs a live root window to draw the tray popup and the overlay), but costs almost nothing.
    pub fn hide_main_window() -> bool {
        let Some(h) = own_window(super::MAIN_TITLE) else { return false };
        // SAFETY: position / taskbar changes on our own window.
        unsafe {
            if IsIconic(h) != 0 { ShowWindow(h, 9); } // restore so it keeps painting
            let mut r = Rect32::default();
            GetWindowRect(h, &mut r);
            if r.l > -20000 { if let Ok(mut p) = SAVED_POS.lock() { *p = Some((r.l, r.t)); } }
            SetWindowPos(h, 0, -32000 + 1, -32000 + 1, 0, 0, 0x0001 | 0x0004 | 0x0010); // NOSIZE|NOZORDER|NOACTIVATE
            taskbar_button(h, false);
        }
        true
    }
    pub fn show_main_window() -> bool {
        let Some(h) = own_window(super::MAIN_TITLE) else { return false };
        // SAFETY: position / taskbar changes on our own window.
        unsafe {
            let (x, y) = SAVED_POS.lock().ok().and_then(|p| *p).unwrap_or((120, 80));
            SetWindowPos(h, 0, x, y, 0, 0, 0x0001 | 0x0004);
            taskbar_button(h, true);
            ShowWindow(h, 5); // SW_SHOW
            SetForegroundWindow(h);
        }
        true
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn spawn() -> Option<(isize, bool)> { None }
    pub fn close(_hwnd: isize) {}
    pub fn tell(_title: &str, _text: &str, _bad: bool) {}
    pub fn balloon(_hwnd: isize, _title: &str, _text: &str) {}
    pub fn signal_running_instance() -> bool { false }
    pub fn own_window(_title: &str) -> Option<isize> { None }
    pub fn hide_main_window() -> bool { false }
    pub fn show_main_window() -> bool { false }
}
