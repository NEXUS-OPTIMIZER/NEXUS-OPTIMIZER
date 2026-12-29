//! Graphics card tests on Direct3D 11.
//!
//! The 3D test draws the same few pictures over and over and compares the exact bits of every calculation with the
//! first time: a healthy card never differs from itself. The memory test fills the card's free memory and reads it back.
//! Work is sent in pieces of about 6 ms, far below the 2 s after which Windows resets a driver.
use super::{End, Fault, Preview, Shared};
use std::{sync::atomic::Ordering, time::{Duration, Instant}};
use windows::core::{Interface, PCSTR};
use windows::Win32::{Foundation::HMODULE, Graphics::{Direct3D::{Fxc::D3DCompile, *}, Direct3D11::*, Dxgi::{Common::*, *}}};

#[derive(Clone, Debug, PartialEq)]
pub struct Adapter { pub name: String, pub luid: i64, pub nvidia: bool, /** Dedicated memory in bytes. */ pub memory: u64 }

pub(super) type Res<T> = windows::core::Result<T>;

fn each_adapter() -> Res<Vec<(IDXGIAdapter1, Adapter)>> {
    // SAFETY: plain COM calls; the descriptions are copied out.
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut out: Vec<(IDXGIAdapter1, Adapter)> = vec![];
        for i in 0.. {
            let Ok(a) = factory.EnumAdapters1(i) else { break };
            let mut d = DXGI_ADAPTER_DESC1::default();
            a.GetDesc1(&mut d)?;
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || d.VendorId == 0x1414 { continue; }
            let name = String::from_utf16_lossy(&d.Description).split('\0').next().unwrap_or("").trim().to_string();
            let luid = (d.AdapterLuid.HighPart as i64) << 32 | d.AdapterLuid.LowPart as i64;
            out.push((a, Adapter { name, luid, nvidia: d.VendorId == 0x10DE, memory: d.DedicatedVideoMemory as u64 }));
        }
        Ok(out)
    }
}
pub(super) fn find(want: &Adapter) -> Res<IDXGIAdapter1> { each_adapter()?.into_iter().find(|(_, a)| a.luid == want.luid).map(|(a, _)| a).ok_or_else(|| windows::core::Error::new(DXGI_ERROR_NOT_FOUND, "no such adapter")) }
/// Memory of the card that programs may still use.
fn free_of(adapter: &IDXGIAdapter1) -> u64 {
    let mut i = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
    // SAFETY: the structure is written by the call.
    let ok = adapter.cast::<IDXGIAdapter3>().is_ok_and(|a| unsafe { a.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut i) }.is_ok());
    if ok { i.Budget.saturating_sub(i.CurrentUsage) } else { 0 }
}
pub(super) fn free_now(adapter: Option<&Adapter>) -> u64 { adapter.and_then(|a| find(a).ok()).map_or(0, |a| free_of(&a)) }
/// Real graphics cards, the one with the most memory first.
pub fn adapters() -> Vec<Adapter> {
    let mut v: Vec<Adapter> = each_adapter().unwrap_or_default().into_iter().map(|(_, a)| a).collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.memory));
    v
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Params { pub time: f32, pub burn: u32, pub size: [f32; 2], pub seed: u32, pub words: u32, pub unused: [u32; 2] }

struct Card { dev: ID3D11Device, ctx: ID3D11DeviceContext, adapter: IDXGIAdapter1, params: ID3D11Buffer }

/// A finished piece of work: its query, the copied error counter, and what it was.
struct Slot { done: ID3D11Query, out: ID3D11Buffer }

/// Measures on the card itself how long a piece takes, so that waiting for other programs isn't counted.
struct Watch { valid: ID3D11Query, start: ID3D11Query, end: ID3D11Query }

const W: u32 = 1920;
const H: u32 = 1080;
const PREVIEW: (u32, u32) = (480, 270);
/// How many different pictures the 3D test repeats.
const SCENES: usize = 4;
const CHUNK: u32 = 128 << 20;
/// Gigabytes per second. Even the slowest cards move more in their own memory, so less means that another program took it and
/// Windows keeps moving our part out of the card: then nothing is really tested. A GTX 1660 showed 0.4 instead of 169, an
/// RTX 5060 Ti 2.7 instead of 377.
pub const CROWDED: f32 = 5.0;
/// The memory test doesn't go below half a gigabyte.
const FEWEST: usize = 4;
/// Notices a card without enough room, from how fast the work goes.
struct Room { /** Slower than this is never right. */ least: f64, best: f64, since: Option<Instant>, bytes: u64, slow: i32 }
#[derive(PartialEq, Debug)]
enum Fit { Good, /** Go on with this many blocks. */ Fewer(usize), /** Not even the smallest test fits. */ None }
impl Room {
    fn new(least: f32) -> Room { Room { least: least as f64, best: 0.0, since: None, bytes: 0, slow: 0 } }
    /// A piece of `bytes` ended `now`. Looks at half a second at a time; once may be a coincidence, twice in a row is not.
    fn piece(&mut self, bytes: u64, now: Instant, blocks: usize) -> Fit {
        // the first piece also covers the start of the card
        let Some(since) = self.since else { self.since = Some(now); return Fit::Good };
        self.bytes += bytes;
        let seconds = now.duration_since(since).as_secs_f64();
        if seconds < 0.5 { return Fit::Good; }
        let speed = std::mem::take(&mut self.bytes) as f64 / 1e9 / seconds;
        self.since = Some(now);
        self.best = self.best.max(speed);
        self.slow = if speed < self.least || speed < self.best / 10.0 { self.slow + 1 } else { 0 };
        if self.slow < 2 { return Fit::Good; }
        // what is left needs a moment to come back into the card
        (self.since, self.slow) = (None, -1);
        if blocks > FEWEST { Fit::Fewer((blocks / 2).max(FEWEST)) } else { Fit::None }
    }
}
/// Groups of 64 threads in a timed calculation.
const PROBE: u32 = 4096;

impl Card {
    fn open(want: &Adapter) -> Res<Card> {
        let adapter = find(want)?;
        let (mut dev, mut ctx) = (None, None);
        // SAFETY: the out parameters are valid options; both are set on success.
        unsafe { D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_FLAG(0), Some(&[D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?; }
        let (dev, ctx): (ID3D11Device, ID3D11DeviceContext) = (dev.expect("created"), ctx.expect("created"));
        let params = buffer(&dev, 32, D3D11_USAGE_DEFAULT, D3D11_BIND_CONSTANT_BUFFER.0, 0)?;
        // the desktop and the window of NEXUS go first, so they stay smooth
        // SAFETY: a plain setting of a live device.
        if let Ok(d) = dev.cast::<IDXGIDevice>() { let _ = unsafe { d.SetGPUThreadPriority(-7) }; }
        // SAFETY: binding of live objects.
        unsafe { ctx.VSSetConstantBuffers(0, Some(&[Some(params.clone())])); ctx.PSSetConstantBuffers(0, Some(&[Some(params.clone())])); ctx.CSSetConstantBuffers(0, Some(&[Some(params.clone())])); }
        Ok(Card { dev, ctx, adapter, params })
    }
    fn set(&self, p: Params) {
        // SAFETY: the buffer has exactly the size of `Params`.
        unsafe { self.ctx.UpdateSubresource(&self.params, 0, None, (&p as *const Params).cast(), 0, 0); }
    }
    fn slot(&self) -> Res<Slot> {
        let mut done = None;
        // SAFETY: the out parameter is set on success.
        unsafe { self.dev.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut done))?; }
        Ok(Slot { done: done.expect("created"), out: buffer(&self.dev, 16, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0)? })
    }
    /// Sends everything queued so far, with a copy of the error counter after it.
    fn submit(&self, slot: &Slot, counter: &ID3D11Buffer) {
        // SAFETY: same-sized buffers and a live query.
        unsafe { self.ctx.CopyResource(&slot.out, counter); self.ctx.End(&slot.done); self.ctx.Flush(); }
    }
    /// Waits for the piece; returns wrong places and wrong bits counted since the start.
    fn wait(&self, slot: &Slot) -> Res<(u32, u32)> {
        // SAFETY: the query result is one BOOL; the mapped buffer holds 16 bytes.
        unsafe {
            let start = Instant::now();
            loop {
                let mut ready = 0i32;
                self.ctx.GetData(&slot.done, Some((&mut ready as *mut i32).cast()), 4, 0)?;
                if ready != 0 { break; }
                self.dev.GetDeviceRemovedReason()?;
                if start.elapsed() > Duration::from_secs(10) { return Err(windows::core::Error::new(DXGI_ERROR_DEVICE_HUNG, "no answer for 10 s")); }
                std::thread::sleep(Duration::from_micros(300));
            }
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&slot.out, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            let v = std::slice::from_raw_parts(m.pData.cast::<u32>(), 2);
            let v = (v[0], v[1]);
            self.ctx.Unmap(&slot.out, 0);
            Ok(v)
        }
    }
    fn watch(&self) -> Res<Watch> {
        let query = |what: D3D11_QUERY| -> Res<ID3D11Query> {
            let mut q = None;
            // SAFETY: the out parameter is set on success.
            unsafe { self.dev.CreateQuery(&D3D11_QUERY_DESC { Query: what, MiscFlags: 0 }, Some(&mut q))?; }
            Ok(q.expect("created"))
        };
        Ok(Watch { valid: query(D3D11_QUERY_TIMESTAMP_DISJOINT)?, start: query(D3D11_QUERY_TIMESTAMP)?, end: query(D3D11_QUERY_TIMESTAMP)? })
    }
    fn start(&self, w: &Watch) {
        // SAFETY: live queries; the first one encloses both times.
        unsafe { self.ctx.Begin(&w.valid); self.ctx.End(&w.start); }
    }
    fn end(&self, w: &Watch) {
        // SAFETY: as in `start`.
        unsafe { self.ctx.End(&w.end); self.ctx.End(&w.valid); }
    }
    /// Seconds between the two marks of a finished piece; `None` when the card's clock was not steady meanwhile.
    fn seconds(&self, w: &Watch) -> Option<f64> {
        let (mut v, mut t) = (D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default(), [0u64; 2]);
        // SAFETY: each result is written into a variable of its size; a result that isn't ready leaves zeros.
        unsafe {
            self.ctx.GetData(&w.valid, Some((&mut v as *mut D3D11_QUERY_DATA_TIMESTAMP_DISJOINT).cast()), std::mem::size_of_val(&v) as u32, 0).ok()?;
            for (q, t) in [&w.start, &w.end].into_iter().zip(&mut t) { self.ctx.GetData(q, Some((t as *mut u64).cast()), 8, 0).ok()?; }
        }
        (!v.Disjoint.as_bool() && v.Frequency > 0 && t[0] > 0 && t[1] > t[0]).then(|| (t[1] - t[0]) as f64 / v.Frequency as f64)
    }
    fn compute(&self, entry: &str) -> Res<ID3D11ComputeShader> {
        let code = compile(entry, "cs_5_0")?;
        let mut s = None;
        // SAFETY: compiled code; the out parameter is set on success.
        unsafe { self.dev.CreateComputeShader(&code, None, Some(&mut s))?; }
        Ok(s.expect("created"))
    }
    /// A raw buffer that shaders can write.
    fn raw(&self, bytes: u32) -> Res<(ID3D11Buffer, ID3D11UnorderedAccessView)> {
        let mut b = None;
        let desc = D3D11_BUFFER_DESC { ByteWidth: bytes, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_UNORDERED_ACCESS.0 as u32, CPUAccessFlags: 0, MiscFlags: D3D11_RESOURCE_MISC_BUFFER_ALLOW_RAW_VIEWS.0 as u32, StructureByteStride: 0 };
        let view = D3D11_UNORDERED_ACCESS_VIEW_DESC { Format: DXGI_FORMAT_R32_TYPELESS, ViewDimension: D3D11_UAV_DIMENSION_BUFFER, Anonymous: D3D11_UNORDERED_ACCESS_VIEW_DESC_0 { Buffer: D3D11_BUFFER_UAV { FirstElement: 0, NumElements: bytes / 4, Flags: D3D11_BUFFER_UAV_FLAG_RAW.0 as u32 } } };
        // SAFETY: descriptions match the buffer; out parameters are set on success.
        unsafe {
            self.dev.CreateBuffer(&desc, None, Some(&mut b))?;
            let b: ID3D11Buffer = b.expect("created");
            let mut v = None;
            self.dev.CreateUnorderedAccessView(&b, Some(&view), Some(&mut v))?;
            let v: ID3D11UnorderedAccessView = v.expect("created");
            Ok((b, v))
        }
    }
    /// The error counter, zeroed and bound as the first output.
    fn counter(&self) -> Res<ID3D11Buffer> {
        let (b, v) = self.raw(16)?;
        // SAFETY: live view, bound without a hidden counter.
        unsafe { self.ctx.ClearUnorderedAccessViewUint(&v, &[0; 4]); self.ctx.CSSetUnorderedAccessViews(0, 1, Some(&Some(v)), None); }
        Ok(b)
    }
    fn free(&self) -> u64 { free_of(&self.adapter) }
}

fn buffer(dev: &ID3D11Device, bytes: u32, usage: D3D11_USAGE, bind: i32, cpu: i32) -> Res<ID3D11Buffer> {
    let mut b = None;
    let desc = D3D11_BUFFER_DESC { ByteWidth: bytes, Usage: usage, BindFlags: bind as u32, CPUAccessFlags: cpu as u32, MiscFlags: 0, StructureByteStride: 0 };
    // SAFETY: the out parameter is set on success.
    unsafe { dev.CreateBuffer(&desc, None, Some(&mut b))?; }
    Ok(b.expect("created"))
}

/// Compiles one function of `gpu.hlsl`.
pub(super) fn compile(entry: &str, target: &str) -> Res<Vec<u8>> {
    let src = include_str!("gpu.hlsl");
    let (entry, target) = (format!("{entry}\0"), format!("{target}\0"));
    let (mut code, mut errors) = (None, None);
    const OPTIMIZE: u32 = 1 << 15;
    // SAFETY: zero-terminated names; blobs are copied before they are released.
    unsafe {
        let r = D3DCompile(src.as_ptr().cast(), src.len(), PCSTR::null(), None, None, PCSTR(entry.as_ptr()), PCSTR(target.as_ptr()), OPTIMIZE, 0, &mut code, Some(&mut errors));
        let bytes = |b: ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize()).to_vec();
        if let Err(e) = r { return Err(windows::core::Error::new(e.code(), errors.map(|e| String::from_utf8_lossy(&bytes(e)).to_string()).unwrap_or_default())); }
        Ok(bytes(code.expect("compiled")))
    }
}

/// A picture the card draws into: colours to look at and the exact bits to compare.
struct Target { color: ID3D11Texture2D, views: [Option<ID3D11RenderTargetView>; 2], read: ID3D11ShaderResourceView, size: (u32, u32) }

struct Scene { card: Card, vs: ID3D11VertexShader, ps: ID3D11PixelShader }
impl Scene {
    fn new(card: Card) -> Res<Scene> {
        let (v, p) = (compile("vs", "vs_5_0")?, compile("ps", "ps_5_0")?);
        let (mut vs, mut ps) = (None, None);
        // SAFETY: compiled code; out parameters are set on success.
        unsafe { card.dev.CreateVertexShader(&v, None, Some(&mut vs))?; card.dev.CreatePixelShader(&p, None, Some(&mut ps))?; }
        Ok(Scene { card, vs: vs.expect("created"), ps: ps.expect("created") })
    }
    fn texture(&self, (w, h): (u32, u32), format: DXGI_FORMAT, usage: D3D11_USAGE, bind: i32, cpu: i32) -> Res<ID3D11Texture2D> {
        let desc = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Usage: usage, BindFlags: bind as u32, CPUAccessFlags: cpu as u32, MiscFlags: 0 };
        let mut t = None;
        // SAFETY: the out parameter is set on success.
        unsafe { self.card.dev.CreateTexture2D(&desc, None, Some(&mut t))?; }
        Ok(t.expect("created"))
    }
    fn target(&self, size: (u32, u32)) -> Res<Target> {
        let bind = D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0;
        let color = self.texture(size, DXGI_FORMAT_R8G8B8A8_UNORM, D3D11_USAGE_DEFAULT, bind, 0)?;
        let bits = self.texture(size, DXGI_FORMAT_R32G32_UINT, D3D11_USAGE_DEFAULT, bind, 0)?;
        let (mut a, mut b, mut read) = (None, None, None);
        // SAFETY: default views of live textures.
        unsafe {
            self.card.dev.CreateRenderTargetView(&color, None, Some(&mut a))?;
            self.card.dev.CreateRenderTargetView(&bits, None, Some(&mut b))?;
            self.card.dev.CreateShaderResourceView(&bits, None, Some(&mut read))?;
        }
        Ok(Target { color, views: [a, b], read: read.expect("created"), size })
    }
    fn draw(&self, t: &Target, time: f32, burn: u32) {
        let (w, h) = (t.size.0 as f32, t.size.1 as f32);
        self.card.set(Params { time, burn, size: [w, h], ..Default::default() });
        let c = &self.card.ctx;
        // SAFETY: live objects of the same device; outputs are unbound so that they can be read next.
        unsafe {
            c.CSSetShaderResources(0, Some(&[None, None]));
            c.OMSetRenderTargets(Some(&t.views), None);
            c.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: w, Height: h, MinDepth: 0.0, MaxDepth: 1.0 }]));
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vs, None);
            c.PSSetShader(&self.ps, None);
            c.Draw(3, 0);
            c.OMSetRenderTargets(Some(&[None, None]), None);
        }
    }
    /// Finds how much calculation fills about 6 ms.
    fn calibrate(&self, t: &Target, slot: &Slot, counter: &ID3D11Buffer) -> Res<u32> {
        let mut burn = 32;
        loop {
            let start = Instant::now();
            self.draw(t, 1.0, burn);
            self.card.submit(slot, counter);
            self.card.wait(slot)?;
            self.draw(t, 1.0, burn);
            let start = if burn == 32 { Instant::now() } else { start };
            self.card.submit(slot, counter);
            self.card.wait(slot)?;
            let ms = start.elapsed().as_secs_f32() * 1000.0 / if burn == 32 { 1.0 } else { 2.0 };
            if ms >= 4.5 || burn >= 1 << 18 { return Ok(burn); }
            burn = ((burn as f32 * (6.0 / ms.max(0.5)).min(4.0)) as u32).max(burn + 32);
        }
    }
}

pub(super) fn lost(sh: &Shared, e: windows::core::Error) -> End {
    let text = format!("{} ({:#010X})", e.message().trim(), e.code().0);
    if sh.checks.load(Ordering::Relaxed) + sh.vram_bytes.load(Ordering::Relaxed) == 0 { End::NotStarted(text) } else { End::GpuLost(text) }
}

/// The 3D test, until it is stopped.
pub fn stress(sh: &Shared, adapter: &Adapter) -> Result<(), End> { stress_inner(sh, adapter).map_err(|e| lost(sh, e)) }
fn stress_inner(sh: &Shared, adapter: &Adapter) -> Res<()> {
    let scene = Scene::new(Card::open(adapter)?)?;
    let card = &scene.card;
    let counter = card.counter()?;
    let compare = card.compute("compare")?;
    let frame = scene.target((W, H))?;
    let small = scene.target(PREVIEW)?;
    let copies = [scene.texture(PREVIEW, DXGI_FORMAT_R8G8B8A8_UNORM, D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0)?];
    let slots = [card.slot()?, card.slot()?, card.slot()?];
    let burn = match sh.cfg.burn { _ if sh.cfg.light => 0, Some(b) => b, None => scene.calibrate(&frame, &slots[0], &counter)? };
    sh.burn.store(burn as u64, Ordering::Relaxed);
    let firsts = (0..SCENES).map(|i| {
        let t = scene.target((W, H))?;
        scene.draw(&t, i as f32 * 3.0 + 1.0, burn);
        Ok(t)
    }).collect::<Res<Vec<_>>>()?;
    // 24 operations per turn: two groups of four numbers, 3 each; the light scene has no turns and counts its points
    let work = W as u64 * H as u64 * (burn as u64 * 24).max(1);
    let watches = if sh.cfg.timed { vec![card.watch()?, card.watch()?, card.watch()?] } else { vec![] };
    // a short calculation between the pictures: the desktop, drawn many times a second, always gets into a whole picture
    let probe = card.compute("flops")?;
    let turns = (work / 15 / (PROBE as u64 * 64 * 48)).max(1) as u32;
    let probed = PROBE as f64 * 64.0 * 48.0 * turns as f64 / 1e9;
    let mut spoil = super::spoiled("gpu");
    let (mut seen, mut queued, mut next_preview) = (0, [false; 3], Instant::now());
    for n in 0usize.. {
        if sh.halted() { break; }
        let slot = n % slots.len();
        if std::mem::take(&mut queued[slot]) {
            let (count, bits) = card.wait(&slots[slot])?;
            if count != seen { sh.fault(Fault::Gpu { bits: bits as u64 }, (count.wrapping_sub(seen)) as u64); seen = count; }
            if let Some(t) = watches.get(slot).and_then(|w| card.seconds(w)) { if sh.cfg.light { sh.time((n - slots.len()) % SCENES, t); } else { sh.time(0, t / probed); } }
            sh.gpu_ops.fetch_add(work, Ordering::Relaxed);
            sh.frames.fetch_add(1, Ordering::Relaxed);
            if sh.cfg.timed { sh.picture(); }
            sh.checks.fetch_add(1, Ordering::Relaxed);
        }
        let i = n % SCENES;
        let wrong = if n > 60 && std::mem::take(&mut spoil) { 0.001 } else { 0.0 };
        let watch = watches.get(slot);
        if let Some(w) = watch.filter(|_| sh.cfg.light) { card.start(w); }
        scene.draw(&frame, i as f32 * 3.0 + 1.0 + wrong, burn);
        // SAFETY: live objects; the pictures are only read here.
        unsafe {
            card.ctx.CSSetShader(&compare, None);
            card.ctx.CSSetShaderResources(0, Some(&[Some(frame.read.clone()), Some(firsts[i].read.clone())]));
            card.ctx.Dispatch(W / 8, H / 8, 1);
        }
        if let Some(w) = watch {
            if !sh.cfg.light {
                card.start(w);
                card.set(Params { time: 0.5, burn: turns, ..Default::default() });
                // SAFETY: live shader; its output is the error counter.
                unsafe { card.ctx.CSSetShader(&probe, None); card.ctx.Dispatch(PROBE, 1, 1); }
            }
            card.end(w);
        }
        // nobody looks at a timed run, and the small picture would be its slowest 1 %
        let show = !sh.cfg.timed && Instant::now() >= next_preview;
        if show {
            next_preview = Instant::now() + Duration::from_millis(33);
            scene.draw(&small, sh.started.elapsed().as_secs_f32(), 0);
            // SAFETY: same size and format.
            unsafe { card.ctx.CopyResource(&copies[0], &small.color); }
        }
        card.submit(&slots[slot], &counter);
        queued[slot] = true;
        if show { read_preview(card, &copies[0], sh)?; }
    }
    Ok(())
}

fn read_preview(card: &Card, t: &ID3D11Texture2D, sh: &Shared) -> Res<()> {
    let (w, h) = (PREVIEW.0 as usize, PREVIEW.1 as usize);
    let mut rgba = Vec::with_capacity(w * h * 4);
    // SAFETY: the mapped picture has `h` rows of `RowPitch` bytes, each with `w` pixels.
    unsafe {
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        card.ctx.Map(t, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        for y in 0..h { rgba.extend_from_slice(std::slice::from_raw_parts(m.pData.cast::<u8>().add(y * m.RowPitch as usize), w * 4)); }
        card.ctx.Unmap(t, 0);
    }
    sh.live().preview = Some(Preview { size: [w, h], rgba });
    Ok(())
}

/// The memory test, until it is stopped.
pub fn vram(sh: &Shared, adapter: &Adapter) -> Result<(), End> { vram_inner(sh, adapter).map_err(|e| lost(sh, e))? }
fn vram_inner(sh: &Shared, adapter: &Adapter) -> Res<Result<(), End>> {
    let card = Card::open(adapter)?;
    let counter = card.counter()?;
    let (fill, check) = (card.compute("fill")?, card.compute("check")?);
    // a tenth, and at least 512 MB, stays for the desktop
    let free = card.free();
    let borrowed = free > adapter.memory / 4 * 5;
    let room = if borrowed {
        // a card without its own memory takes it from the computer's
        let mut m = sysinfo::System::new();
        m.refresh_memory();
        free.min(super::ram::room(m.available_memory(), m.total_memory()) / 2)
    } else {
        // Windows counts only this program here, so what others use is asked separately
        free.min(adapter.memory.saturating_sub(super::sensors::memory_used(adapter.luid).unwrap_or(adapter.memory / 4)))
    };
    let room = room.saturating_sub((room / 10).max(512 << 20));
    let mut chunks = vec![];
    while (chunks.len() as u64 + 1) * CHUNK as u64 <= room { match card.raw(CHUNK) { Ok(c) => chunks.push(c.1), Err(_) => break } }
    if chunks.is_empty() { return Ok(Err(End::NoMemory)); }
    sh.tested_bytes.store(chunks.len() as u64 * CHUNK as u64, Ordering::Relaxed);
    let slots = [card.slot()?, card.slot()?];
    let watches = if sh.cfg.timed { vec![card.watch()?, card.watch()?] } else { vec![] };
    let mut kinds = [0; 2];
    let groups = (CHUNK / 16).div_ceil(256);
    let mut spoil = super::spoiled("vram");
    let (mut seen, mut queued, mut slot, mut fit) = (0, [0u64; 2], 0, Room::new(if borrowed { 0.0 } else { CROWDED }));
    for round in 0u32.. {
        'pattern: for pattern in 0..super::ram::PATTERNS as u32 {
            for (step, shader) in [&fill, &check].into_iter().enumerate() {
                for (i, chunk) in chunks.iter().enumerate() {
                    if sh.halted() { return Ok(Ok(())); }
                    let shift = if step == 1 && round > 0 && std::mem::take(&mut spoil) { 1 } else { 0 };
                    card.set(Params { burn: pattern, seed: round * 31 + i as u32 + shift, words: CHUNK / 4, ..Default::default() });
                    if let Some(w) = watches.get(slot).filter(|_| queued[slot] == 0) { card.start(w); }
                    // SAFETY: live view of a buffer with `words` numbers.
                    unsafe { card.ctx.CSSetShader(shader, None); card.ctx.CSSetUnorderedAccessViews(1, 1, Some(&Some(chunk.clone())), None); card.ctx.Dispatch(groups, 1, 1); }
                    queued[slot] += CHUNK as u64;
                    // half a gigabyte at a time, or the last piece
                    if queued[slot] < 512 << 20 && i + 1 < chunks.len() { continue; }
                    if let Some(w) = watches.get(slot) { card.end(w); kinds[slot] = step; }
                    card.submit(&slots[slot], &counter);
                    slot = 1 - slot;
                    if queued[slot] > 0 {
                        let (count, bits) = card.wait(&slots[slot])?;
                        if let Some(t) = watches.get(slot).and_then(|w| card.seconds(w)) { sh.time(kinds[slot], t / (queued[slot] as f64 / 1e9)); }
                        if count != seen { sh.fault(Fault::Vram { bits: bits as u64 }, count.wrapping_sub(seen) as u64); seen = count; }
                        sh.vram_bytes.fetch_add(queued[slot], Ordering::Relaxed);
                        let done = std::mem::take(&mut queued[slot]);
                        match fit.piece(done, Instant::now(), chunks.len()) {
                            Fit::Good => {}
                            Fit::None => return Ok(Err(End::NoMemory)),
                            Fit::Fewer(n) => {
                                chunks.truncate(n);
                                sh.tested_bytes.store(n as u64 * CHUNK as u64, Ordering::Relaxed);
                                // every pattern starts by filling, so nothing old is compared
                                continue 'pattern;
                            }
                        }
                    }
                }
            }
            sh.checks.fetch_add(1, Ordering::Relaxed);
        }
    }
    Ok(Ok(()))
}

// ───────────────────────────── benchmark ─────────────────────────────

#[derive(Clone, Copy, PartialEq)]
pub enum Bench { /** Billions of operations per second. */ Flops, /** Pictures of the 3D scene per second. */ Scene, /** Gigabytes copied per second. */ Copy }

/// Repeats `work` for `seconds` with a few pieces in flight and returns how many were done per second.
fn rate(card: &Card, counter: &ID3D11Buffer, seconds: f64, stop: &dyn Fn() -> bool, mut work: impl FnMut(usize)) -> Res<f64> {
    let slots = [card.slot()?, card.slot()?, card.slot()?];
    for s in &slots { work(0); card.submit(s, counter); }
    card.wait(&slots[2])?;
    let start = Instant::now();
    let mut n = 0;
    while start.elapsed().as_secs_f64() < seconds && !stop() {
        if n >= slots.len() { card.wait(&slots[n % slots.len()])?; }
        work(n);
        card.submit(&slots[n % slots.len()], counter);
        n += 1;
    }
    for s in slots.iter().take(n) { card.wait(s)?; }
    Ok(n as f64 / start.elapsed().as_secs_f64())
}

pub fn bench(adapter: &Adapter, what: Bench, seconds: f64, stop: &dyn Fn() -> bool) -> Result<f64, String> {
    let run = || -> Res<f64> {
        let card = Card::open(adapter)?;
        let counter = card.counter()?;
        match what {
            Bench::Flops => {
                let shader = card.compute("flops")?;
                const GROUPS: u32 = 4096;
                // SAFETY: live shader.
                unsafe { card.ctx.CSSetShader(&shader, None); }
                let turn = |burn: u32| { card.set(Params { time: 0.5, burn, ..Default::default() }); /* SAFETY: shader and outputs are bound. */ unsafe { card.ctx.Dispatch(GROUPS, 1, 1); } };
                // grow the piece until it takes about 15 ms
                let (slot, mut burn) = (card.slot()?, 256u32);
                loop {
                    let start = Instant::now();
                    turn(burn);
                    card.submit(&slot, &counter);
                    card.wait(&slot)?;
                    if start.elapsed().as_millis() >= 15 || burn >= 1 << 22 { break; }
                    burn *= 2;
                }
                // 6 multiply-adds on 4 numbers
                Ok(rate(&card, &counter, seconds, stop, |_| turn(burn))? * (GROUPS as f64 * 64.0) * burn as f64 * 48.0 / 1e9)
            }
            Bench::Scene => {
                let scene = Scene::new(card)?;
                let t = scene.target((W, H))?;
                const EACH: usize = 4;
                Ok(rate(&scene.card, &counter, seconds, stop, |n| for k in 0..EACH { scene.draw(&t, ((n * EACH + k) % 240) as f32 / 12.0, 0); })? * EACH as f64)
            }
            Bench::Copy => {
                let (a, b) = (card.raw(CHUNK)?, card.raw(CHUNK)?);
                // SAFETY: live views and same-sized buffers.
                unsafe { card.ctx.ClearUnorderedAccessViewUint(&a.1, &[0x1234_5678; 4]); }
                const EACH: u32 = 8;
                Ok(rate(&card, &counter, seconds, stop, |_| for k in 0..EACH { let (x, y) = if k % 2 == 0 { (&a.0, &b.0) } else { (&b.0, &a.0) }; /* SAFETY: as above. */ unsafe { card.ctx.CopyResource(x, y); } })? * (EACH as f64 * CHUNK as f64) / 1e9)
            }
        }
    };
    run().map_err(|e| format!("{} ({:#010X})", e.message().trim(), e.code().0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_card_is_tested_in_smaller_parts() {
        const PIECE: u64 = 512 << 20;
        // every piece takes this many milliseconds
        let run = |ms: &[u64], blocks: usize| {
            let (mut room, mut now, mut blocks, mut seen) = (Room::new(CROWDED), Instant::now(), blocks, Vec::<usize>::new());
            for ms in ms {
                now += Duration::from_millis(*ms);
                match room.piece(PIECE, now, blocks) { Fit::Good => {} Fit::Fewer(n) => { blocks = n; seen.push(n); } Fit::None => { seen.push(0); break; } }
            }
            seen
        };
        let (fast, old) = ([3; 2000], [45; 200]);
        // 170 GB/s, and a slow card with 12 GB/s: nothing to do, also when the first piece waits for the card to wake up
        assert!(run(&[&[900], &fast[..]].concat(), 40).is_empty() && run(&[&[900], &old[..]].concat(), 8).is_empty());
        // one slow moment is a coincidence, and so is a card that has to share its time
        assert!(run(&[&fast[..], &[1400], &fast[..], &[1400], &fast[..], &[12; 500]].concat(), 40).is_empty());
        // 0.4 GB/s as on the GTX 1660: half the memory each time, until it fits
        assert_eq!(run(&[&[1400; 4], &fast[..]].concat(), 40), vec![20]);
        // memory taken in the middle of the test; 9 GB/s is too much for an old card's limit but far below what this one did
        assert_eq!(run(&[&fast[..], &[60; 30], &fast[..]].concat(), 40), vec![20]);
        // never enough: down to half a gigabyte, then the test says that there is no room
        assert_eq!(run(&[1400; 40], 40), vec![20, 10, 5, 4, 0]);
        assert_eq!(run(&[1400; 40], 3), vec![0]);
    }

    /// Real hardware, about 15 s, the desktop may stutter: another device takes `NEXUS_GB` (8) of the card's memory during the
    /// memory test. `cargo test --release -- --ignored --nocapture a_card_taken_by_another_program`
    #[test]
    #[ignore]
    fn a_card_taken_by_another_program() {
        let gb = std::env::var("NEXUS_GB").ok().and_then(|s| s.parse().ok()).unwrap_or(8);
        let g = adapters().remove(0);
        let sh = super::super::start(super::super::Config { test: super::super::Test::Vram, limit: Some(Duration::from_secs(14)), mode: super::super::cpu::Mode::Small, isa: super::super::cpu::Isa::Sse, gpu: Some(g.clone()), gpu_limit: 87.0, light: false, burn: None, timed: true });
        std::thread::sleep(Duration::from_secs(3));
        let card = Card::open(&g).unwrap();
        let (counter, fill, slot) = (card.counter().unwrap(), card.compute("fill").unwrap(), card.slot().unwrap());
        let blocks: Vec<_> = (0..gb * 8).map_while(|_| card.raw(CHUNK).ok()).collect();
        println!("taken: {} blocks", blocks.len());
        let mut size = 0;
        while sh.live().end.is_none() {
            let now = sh.tested_bytes.load(Ordering::Relaxed);
            if now != size { println!("{:5.1} s: testing {:.1} GB", sh.started.elapsed().as_secs_f32(), now as f64 / 1e9); size = now; }
            for (_, view) in &blocks {
                card.set(Params { words: CHUNK / 4, ..Default::default() });
                // SAFETY: live view of a buffer with `words` numbers.
                unsafe { card.ctx.CSSetShader(&fill, None); card.ctx.CSSetUnorderedAccessViews(1, 1, Some(&Some(view.clone())), None); card.ctx.Dispatch((CHUNK / 16).div_ceil(256), 1, 1); }
                card.submit(&slot, &counter);
                if card.wait(&slot).is_err() { break; }
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        for s in &sh.live().samples { println!("{:5.1} s {:6.1} GB/s {:3.0}% {}", s.t, s.memory_speed, s.r.gpu_load.unwrap_or(0.0), s.r.gpu_state.map(|p| format!("P{p}")).unwrap_or_default()); }
        let speed = sh.quickest();
        let (end, found) = { let l = sh.live(); (l.end.clone(), l.found.len()) };
        println!("{end:?}, errors {found}, speed {speed:?}");
        // it went on in what was left of the card
        assert!(end == Some(End::Done) && found == 0 && speed.is_some_and(|s| s > CROWDED));
    }

    #[test]
    fn shaders_compile() {
        for (entry, target) in [("vs", "vs_5_0"), ("ps", "ps_5_0"), ("compare", "cs_5_0"), ("fill", "cs_5_0"), ("check", "cs_5_0"), ("flops", "cs_5_0")] {
            if let Err(e) = compile(entry, target) { panic!("{entry}: {}", e.message()); }
        }
    }
}
