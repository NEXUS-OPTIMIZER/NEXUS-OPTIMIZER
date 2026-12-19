//! Real "liquid glass" for small always-on-top windows (performance overlay, tray monitor).
//!
//! Such a window sits on top of *other* applications (games), so a glass effect can only refract what is behind it if
//! we can see it. A background thread captures the screen region under the window (plus a margin, so the edges can
//! bend in light from outside) **without the window itself**:
//!
//! 1. Preferred: the Windows Magnification API with an *exclude* filter — the window stays visible to OBS, Discord
//!    and screenshots, while our own capture skips it (no feedback loop).
//! 2. Fallback: `WDA_EXCLUDEFROMCAPTURE` + GDI capture — works everywhere on Windows 10 2004+, but then the window is
//!    hidden from every capture (OBS/screenshots too).
//!
//! The frame is uploaded as a texture and drawn by the GPU on a dense mesh whose texture coordinates are displaced
//! like a thick lens near the rim, three times (R, G, B with slightly different strength) for chromatic dispersion.
use eframe::egui::{self, Color32, Mesh, Painter, Pos2, Rect, Shape, TextureHandle, TextureId, Vec2, pos2, vec2};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU8, Ordering}};

/// Extra pixels captured around the window so the rim can refract content from just outside the glass.
pub const MARGIN: i32 = 48;

/// One captured frame (BGRA converted to RGBA), in physical screen pixels.
pub struct Frame {
    /// Screen position of the captured image's top-left pixel.
    pub origin: [i32; 2],
    /// Screen position of the window's client area top-left pixel.
    pub client: [i32; 2],
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

/// How the backdrop is being captured.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Starting,
    /// Magnification API: the glass window stays visible in OBS / Discord / screenshots.
    VisibleInCapture,
    /// Display-affinity fallback: the glass window is hidden from every capture.
    HiddenFromCapture,
}

/// State shared with the capture thread.
struct Shared {
    stop: AtomicBool,
    mode: AtomicU8,
    latest: Mutex<Option<Frame>>,
}

/// Geometry of the texture currently on the GPU.
#[derive(Clone, Copy)]
pub struct Backdrop {
    pub tex: TextureId,
    pub origin: [i32; 2],
    pub client: [i32; 2],
    pub size: [usize; 2],
}

/// Running capture + the GPU texture it feeds. Dropping it stops the thread (and restores capture visibility).
pub struct GlassState {
    shared: Arc<Shared>,
    tex: Option<TextureHandle>,
    meta: Option<([i32; 2], [i32; 2], [usize; 2])>,
    hwnd: isize,
    name: &'static str,
}

impl GlassState {
    /// Starts capturing behind `hwnd`. `None` if not supported on this system.
    pub fn start(hwnd: isize, name: &'static str) -> Option<GlassState> {
        let shared = Arc::new(Shared { stop: AtomicBool::new(false), mode: AtomicU8::new(0), latest: Mutex::new(None) });
        platform::start(hwnd, shared.clone())?;
        Some(GlassState { shared, tex: None, meta: None, hwnd, name })
    }

    pub fn mode(&self) -> Mode {
        match self.shared.mode.load(Ordering::Relaxed) {
            1 => Mode::VisibleInCapture,
            2 => Mode::HiddenFromCapture,
            _ => Mode::Starting,
        }
    }

    /// Uploads the newest captured frame (if any) and returns what the window should sample.
    pub fn backdrop(&mut self, ctx: &egui::Context) -> Option<Backdrop> {
        let frame = self.shared.latest.lock().ok().and_then(|mut g| g.take());
        if let Some(f) = frame {
            let img = egui::ColorImage::from_rgba_unmultiplied(f.size, &f.rgba);
            match &mut self.tex {
                Some(t) => t.set(img, egui::TextureOptions::LINEAR),
                None => self.tex = Some(ctx.load_texture(self.name, img, egui::TextureOptions::LINEAR)),
            }
            self.meta = Some((f.origin, f.client, f.size));
        }
        let (origin, client, size) = self.meta?;
        Some(Backdrop { tex: self.tex.as_ref()?.id(), origin, client, size })
    }
}

impl Drop for GlassState {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        platform::release(self.hwnd);
    }
}

/// Signed distance from `p` to a rounded rectangle (negative inside).
fn sd_rrect(p: Pos2, r: Rect, radius: f32) -> f32 {
    let half = r.size() / 2.0 - vec2(radius, radius);
    let q = (p - r.center()).abs() - half;
    vec2(q.x.max(0.0), q.y.max(0.0)).length() + q.x.max(q.y).min(0.0) - radius
}

fn clamp_rrect(p: Pos2, rect: Rect, r: f32) -> Pos2 {
    let inner = rect.shrink(r);
    let q = pos2(p.x.clamp(inner.left(), inner.right()), p.y.clamp(inner.top(), inner.bottom()));
    let d = p - q;
    let l = d.length();
    if l > r && l > 0.0 { q + d * (r / l) } else { p }
}

/// Draws the refracting glass body.
/// * `rect`/`radius`: the glass slab in window points.
/// * `ppp`: physical pixels per point of the window.
/// * `bend`: lens strength at the rim, in points.
pub fn paint_refraction(p: &Painter, rect: Rect, radius: f32, b: Backdrop, ppp: f32, bend: f32) {
    let nx = ((rect.width() / 7.0) as usize).clamp(16, 56);
    let ny = ((rect.height() / 7.0) as usize).clamp(16, 64);
    let edge = 26.0_f32.min(rect.width().min(rect.height()) * 0.3); // width of the curved rim zone, in points
    let c = rect.center();
    // per-vertex geometry shared by the three colour passes
    let mut pts = Vec::with_capacity((nx + 1) * (ny + 1));
    for y in 0..=ny {
        for x in 0..=nx {
            let q = pos2(rect.left() + rect.width() * x as f32 / nx as f32, rect.top() + rect.height() * y as f32 / ny as f32);
            let qc = clamp_rrect(q, rect, radius);
            let sd = sd_rrect(qc, rect, radius);
            // outward normal from the SDF gradient
            let e = 0.75;
            let n = vec2(
                sd_rrect(qc + vec2(e, 0.0), rect, radius) - sd_rrect(qc - vec2(e, 0.0), rect, radius),
                sd_rrect(qc + vec2(0.0, e), rect, radius) - sd_rrect(qc - vec2(0.0, e), rect, radius),
            );
            let n = if n.length() > 1e-4 { n.normalized() } else { Vec2::ZERO };
            // 0 at the rim → 1 inside the flat area; a squircle-like profile gives the "liquid" bulge
            let t = ((-sd) / edge).clamp(0.0, 1.0);
            let lens = (1.0 - t).powf(2.4);
            pts.push((qc, n, lens));
        }
    }
    let to_uv = |s: Pos2| {
        let px = b.client[0] as f32 + s.x * ppp;
        let py = b.client[1] as f32 + s.y * ppp;
        egui::pos2((px - b.origin[0] as f32) / b.size[0] as f32, (py - b.origin[1] as f32) / b.size[1] as f32)
    };
    // R (opaque base), then G and B added on top (premultiplied alpha 0 = additive)
    let passes = [
        (Color32::from_rgba_premultiplied(255, 0, 0, 255), 1.00f32),
        (Color32::from_rgba_premultiplied(0, 255, 0, 0), 1.07),
        (Color32::from_rgba_premultiplied(0, 0, 255, 0), 1.15),
    ];
    for (color, k) in passes {
        let mut mesh = Mesh::with_texture(b.tex);
        for &(qc, n, lens) in &pts {
            // slight overall magnification + strong pull from outside the rim (thick-lens look)
            let s = c + (qc - c) * 0.985 + n * (lens * bend * k);
            mesh.vertices.push(egui::epaint::Vertex { pos: qc, uv: to_uv(s), color });
        }
        let w = (nx + 1) as u32;
        for y in 0..ny as u32 {
            for x in 0..nx as u32 {
                let i = y * w + x;
                mesh.add_triangle(i, i + 1, i + w + 1);
                mesh.add_triangle(i, i + w + 1, i + w);
            }
        }
        p.add(Shape::mesh(mesh));
    }
}

// ───────────────────────────── platform capture ─────────────────────────────
#[cfg(windows)]
mod platform {
    use super::{Frame, Shared, MARGIN};
    use std::cell::RefCell;
    use std::ffi::c_void;
    use std::sync::{Arc, atomic::Ordering};

    #[repr(C)]
    struct BitmapInfoHeader { size: u32, width: i32, height: i32, planes: u16, bit_count: u16, compression: u32, size_image: u32, xppm: i32, yppm: i32, clr_used: u32, clr_important: u32 }
    #[repr(C)]
    struct BitmapInfo { header: BitmapInfoHeader, colors: [u32; 1] }
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct Rect32 { l: i32, t: i32, r: i32, b: i32 }
    #[repr(C)]
    #[derive(Default)]
    struct Point32 { x: i32, y: i32 }
    #[repr(C)]
    struct WndClassExW { size: u32, style: u32, proc_: *const c_void, cls_extra: i32, wnd_extra: i32, instance: isize, icon: isize, cursor: isize, background: isize, menu: *const u16, class_name: *const u16, icon_sm: isize }
    #[repr(C)]
    struct Msg { hwnd: isize, message: u32, wparam: usize, lparam: isize, time: u32, pt: Point32, private: u32 }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct MagImageHeader { width: u32, height: u32, format: [u8; 16], stride: u32, offset: u32, cb_size: usize }

    #[link(name = "user32")]
    extern "system" {
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, dc: isize) -> i32;
        fn GetClientRect(hwnd: isize, r: *mut Rect32) -> i32;
        fn ClientToScreen(hwnd: isize, p: *mut Point32) -> i32;
        fn SetWindowDisplayAffinity(hwnd: isize, affinity: u32) -> i32;
        fn IsWindow(hwnd: isize) -> i32;
        fn IsWindowVisible(hwnd: isize) -> i32;
        fn RegisterClassExW(wc: *const WndClassExW) -> u16;
        fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: isize, menu: isize, inst: isize, param: *const c_void) -> isize;
        fn DestroyWindow(hwnd: isize) -> i32;
        fn DefWindowProcW(hwnd: isize, msg: u32, w: usize, l: isize) -> isize;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        fn SetWindowPos(hwnd: isize, after: isize, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        fn PeekMessageW(msg: *mut Msg, hwnd: isize, min: u32, max: u32, remove: u32) -> i32;
        fn TranslateMessage(msg: *const Msg) -> i32;
        fn DispatchMessageW(msg: *const Msg) -> isize;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(dc: isize) -> isize;
        fn DeleteDC(dc: isize) -> i32;
        fn CreateDIBSection(dc: isize, bmi: *const BitmapInfo, usage: u32, bits: *mut *mut c_void, section: isize, offset: u32) -> isize;
        fn SelectObject(dc: isize, obj: isize) -> isize;
        fn DeleteObject(obj: isize) -> i32;
        fn BitBlt(dst: isize, x: i32, y: i32, w: i32, h: i32, src: isize, sx: i32, sy: i32, rop: u32) -> i32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> isize;
        fn GetProcAddress(module: isize, name: *const u8) -> *const c_void;
        fn GetModuleHandleW(name: *const u16) -> isize;
    }

    const WDA_NONE: u32 = 0;
    const WDA_EXCLUDEFROMCAPTURE: u32 = 0x11;
    const SRCCOPY: u32 = 0x00CC_0020;
    const CAPTUREBLT: u32 = 0x4000_0000;

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

    /// Test hook: `NEXUS_GLASS_DEBUG_DX=<px>` samples a region shifted sideways (never itself) and keeps the window
    /// visible to screenshots even in the fallback mode. Only for checking the effect in screenshots.
    fn debug_dx() -> Option<i32> { std::env::var("NEXUS_GLASS_DEBUG_DX").ok().and_then(|v| v.parse().ok()) }

    pub fn release(hwnd: isize) {
        // SAFETY: plain Win32 call; harmless if the window is already gone.
        unsafe { SetWindowDisplayAffinity(hwnd, WDA_NONE) };
    }

    /// Where the capture should come from: (screen origin of the image, client origin, size).
    unsafe fn geometry(hwnd: isize, dx: i32) -> Option<([i32; 2], [i32; 2], i32, i32)> {
        let mut rc = Rect32::default();
        let mut pt = Point32::default();
        if GetClientRect(hwnd, &mut rc) == 0 || ClientToScreen(hwnd, &mut pt) == 0 { return None; }
        let (w, h) = (rc.r - rc.l + 2 * MARGIN, rc.b - rc.t + 2 * MARGIN);
        if w <= 2 * MARGIN || h <= 2 * MARGIN { return None; }
        Some(([pt.x - MARGIN + dx, pt.y - MARGIN], [pt.x, pt.y], w, h))
    }

    fn to_rgba(src: &[u8], w: usize, h: usize, stride: usize) -> Vec<u8> {
        let mut rgba = vec![0u8; w * h * 4];
        for y in 0..h {
            let row = &src[y * stride..y * stride + w * 4];
            for (d, s) in rgba[y * w * 4..(y + 1) * w * 4].as_chunks_mut::<4>().0.iter_mut().zip(row.as_chunks::<4>().0) {
                *d = [s[2], s[1], s[0], 255];
            }
        }
        rgba
    }

    // ── Magnification API (loaded dynamically; the window stays visible to OBS/Discord) ──
    type ScalingCallback = unsafe extern "system" fn(isize, *mut c_void, MagImageHeader, *mut c_void, MagImageHeader, Rect32, Rect32, isize) -> i32;
    struct MagApi {
        set_source: unsafe extern "system" fn(isize, Rect32) -> i32,
        set_filter: unsafe extern "system" fn(isize, u32, i32, *const isize) -> i32,
        set_callback: unsafe extern "system" fn(isize, ScalingCallback) -> i32,
    }
    thread_local! {
        /// Filled by the scaling callback, which runs synchronously inside `MagSetWindowSource` on this thread.
        static MAG_FRAME: RefCell<Option<(usize, usize, Vec<u8>)>> = const { RefCell::new(None) };
    }
    unsafe extern "system" fn on_mag_image(_hwnd: isize, src: *mut c_void, hdr: MagImageHeader, _dst: *mut c_void, _dhdr: MagImageHeader, _u: Rect32, _c: Rect32, _dirty: isize) -> i32 {
        let (w, h, stride) = (hdr.width as usize, hdr.height as usize, hdr.stride as usize);
        if src.is_null() || w == 0 || h == 0 || stride < w * 4 { return 1; }
        // SAFETY: the magnifier guarantees `src + offset` points at `height * stride` bytes of 32-bit pixels.
        let data = std::slice::from_raw_parts((src as *const u8).add(hdr.offset as usize), stride * h);
        let rgba = to_rgba(data, w, h, stride);
        MAG_FRAME.with(|f| *f.borrow_mut() = Some((w, h, rgba)));
        1
    }
    unsafe extern "system" fn host_proc(hwnd: isize, msg: u32, w: usize, l: isize) -> isize { DefWindowProcW(hwnd, msg, w, l) }

    struct Magnifier { api: MagApi, host: isize, mag: isize }
    impl Magnifier {
        unsafe fn new(exclude: isize) -> Option<Magnifier> {
            let lib = LoadLibraryW(wide("Magnification.dll").as_ptr());
            if lib == 0 { return None; }
            let f = |n: &[u8]| { let p = GetProcAddress(lib, n.as_ptr()); if p.is_null() { None } else { Some(p) } };
            let init: unsafe extern "system" fn() -> i32 = std::mem::transmute(f(b"MagInitialize\0")?);
            let api = MagApi {
                set_source: std::mem::transmute::<*const c_void, unsafe extern "system" fn(isize, Rect32) -> i32>(f(b"MagSetWindowSource\0")?),
                set_filter: std::mem::transmute::<*const c_void, unsafe extern "system" fn(isize, u32, i32, *const isize) -> i32>(f(b"MagSetWindowFilterList\0")?),
                set_callback: std::mem::transmute::<*const c_void, unsafe extern "system" fn(isize, ScalingCallback) -> i32>(f(b"MagSetImageScalingCallback\0")?),
            };
            if init() == 0 { return None; }
            let inst = GetModuleHandleW(std::ptr::null());
            let class = wide("NexusGlassMagHost");
            let wc = WndClassExW { size: std::mem::size_of::<WndClassExW>() as u32, style: 0, proc_: host_proc as *const c_void, cls_extra: 0, wnd_extra: 0, instance: inst, icon: 0, cursor: 0, background: 0, menu: std::ptr::null(), class_name: class.as_ptr(), icon_sm: 0 };
            RegisterClassExW(&wc); // may already exist (second glass window) — fine
            // hidden layered tool window hosting the magnifier control
            let host = CreateWindowExW(0x0008_0000 | 0x0000_0080, class.as_ptr(), wide("NEXUS glass capture").as_ptr(), 0x8000_0000, 0, 0, 0, 0, 0, 0, inst, std::ptr::null());
            if host == 0 { return None; }
            let mag = CreateWindowExW(0, wide("Magnifier").as_ptr(), wide("NEXUS magnifier").as_ptr(), 0x4000_0000 | 0x1000_0000, 0, 0, 0, 0, host, 0, inst, std::ptr::null());
            if mag == 0 { DestroyWindow(host); return None; }
            ShowWindow(host, 0);
            let list = [exclude];
            if (api.set_filter)(mag, 0, 1, list.as_ptr()) == 0 || (api.set_callback)(mag, on_mag_image) == 0 {
                DestroyWindow(host);
                return None;
            }
            Some(Magnifier { api, host, mag })
        }
        /// Captures `w×h` pixels at screen `origin`, excluding the glass window. `None` if the callback didn't fire.
        unsafe fn grab(&self, origin: [i32; 2], w: i32, h: i32) -> Option<(usize, usize, Vec<u8>)> {
            SetWindowPos(self.mag, 0, 0, 0, w, h, 0x0002 | 0x0004 | 0x0010); // NOMOVE|NOZORDER|NOACTIVATE
            MAG_FRAME.with(|f| *f.borrow_mut() = None);
            let src = Rect32 { l: origin[0], t: origin[1], r: origin[0] + w, b: origin[1] + h };
            if (self.api.set_source)(self.mag, src) == 0 { return None; }
            MAG_FRAME.with(|f| f.borrow_mut().take())
        }
    }
    impl Drop for Magnifier {
        fn drop(&mut self) {
            // SAFETY: windows created on this thread.
            unsafe { DestroyWindow(self.host) };
        }
    }

    // ── GDI fallback (needs the window excluded from capture) ──
    struct Gdi { screen: isize, mem: isize, bmp: isize, bits: *mut c_void, size: (i32, i32) }
    impl Gdi {
        unsafe fn new() -> Gdi { let screen = GetDC(0); Gdi { screen, mem: CreateCompatibleDC(screen), bmp: 0, bits: std::ptr::null_mut(), size: (0, 0) } }
        unsafe fn grab(&mut self, origin: [i32; 2], w: i32, h: i32) -> Option<(usize, usize, Vec<u8>)> {
            if self.size != (w, h) {
                if self.bmp != 0 { DeleteObject(self.bmp); }
                let bmi = BitmapInfo {
                    header: BitmapInfoHeader { size: std::mem::size_of::<BitmapInfoHeader>() as u32, width: w, height: -h, planes: 1, bit_count: 32, compression: 0, size_image: 0, xppm: 0, yppm: 0, clr_used: 0, clr_important: 0 },
                    colors: [0],
                };
                self.bmp = CreateDIBSection(self.mem, &bmi, 0, &mut self.bits, 0, 0);
                SelectObject(self.mem, self.bmp);
                self.size = (w, h);
            }
            if self.bmp == 0 || self.bits.is_null() || BitBlt(self.mem, 0, 0, w, h, self.screen, origin[0], origin[1], SRCCOPY | CAPTUREBLT) == 0 { return None; }
            let (wu, hu) = (w as usize, h as usize);
            let src = std::slice::from_raw_parts(self.bits as *const u8, wu * hu * 4);
            Some((wu, hu, to_rgba(src, wu, hu, wu * 4)))
        }
    }
    impl Drop for Gdi {
        fn drop(&mut self) {
            // SAFETY: GDI objects owned by this struct.
            unsafe {
                if self.bmp != 0 { DeleteObject(self.bmp); }
                DeleteDC(self.mem);
                ReleaseDC(0, self.screen);
            }
        }
    }

    pub fn start(hwnd: isize, shared: Arc<Shared>) -> Option<()> {
        let dx = debug_dx();
        std::thread::spawn(move || {
            // SAFETY: every handle below is created, used and released on this thread; see the structs above.
            unsafe {
                let mut mag = Magnifier::new(hwnd);
                let mut gdi: Option<Gdi> = None;
                let pump = || {
                    let mut msg: Msg = std::mem::zeroed();
                    while PeekMessageW(&mut msg, 0, 0, 0, 1) != 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
                };
                while !shared.stop.load(Ordering::Relaxed) && IsWindow(hwnd) != 0 {
                    let started = std::time::Instant::now();
                    pump();
                    if IsWindowVisible(hwnd) != 0 {
                        if let Some((origin, client, w, h)) = geometry(hwnd, dx.unwrap_or(0)) {
                            let mut got = mag.as_ref().and_then(|m| m.grab(origin, w, h));
                            if got.is_some() {
                                shared.mode.store(1, Ordering::Relaxed);
                            } else if mag.is_some() {
                                // magnifier exists but produced nothing → this system doesn't support it; fall back
                                mag = None;
                            }
                            if got.is_none() {
                                if gdi.is_none() {
                                    if dx.is_none() && SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE) == 0 { break; }
                                    gdi = Some(Gdi::new());
                                    shared.mode.store(2, Ordering::Relaxed);
                                }
                                got = gdi.as_mut().and_then(|g| g.grab(origin, w, h));
                            }
                            if let Some((wu, hu, rgba)) = got {
                                let frame = Frame { origin: [origin[0] - dx.unwrap_or(0), origin[1]], client, size: [wu, hu], rgba };
                                if let Ok(mut g) = shared.latest.lock() { *g = Some(frame); }
                            }
                        }
                    }
                    // ~60 captures per second at most
                    let spent = started.elapsed();
                    if spent < std::time::Duration::from_millis(15) { std::thread::sleep(std::time::Duration::from_millis(15) - spent); }
                }
            }
        });
        Some(())
    }
}

#[cfg(not(windows))]
mod platform {
    use super::Shared;
    use std::sync::Arc;
    pub fn start(_hwnd: isize, _shared: Arc<Shared>) -> Option<()> { None }
    pub fn release(_hwnd: isize) {}
}
