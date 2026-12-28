//! The graphics card under Direct3D 12, loaded the way newer games do it.
//!
//! Under Direct3D 11 one kind of work runs at a time. Here three queues work at once: one draws and compares pictures,
//! one fills and checks memory, one keeps moving that memory. The load also keeps changing between heavy, light and none,
//! because a card short of voltage often fails at the jump and not during steady work. Every result is still exact:
//! pictures are compared bit by bit with the first ones and the copied memory with the pattern it must hold.
use super::{gpu::{self, Adapter, Params, Res}, End, Fault, Preview, Shared};
use std::{mem::ManuallyDrop, sync::atomic::{AtomicBool, Ordering}, time::{Duration, Instant}};
use windows::core::Interface;
use windows::Win32::{Foundation::RECT, Graphics::{Direct3D::*, Direct3D12::*, Dxgi::{Common::*, *}}};

const W: u32 = 1920;
const H: u32 = 1080;
const PREVIEW: (u32, u32) = (480, 270);
/// Different pictures for the heavy and for the light part.
const SCENES: usize = 3;
/// Pieces of work on their way to the card at once.
const FLIGHT: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part { /** Everything at once. */ Heavy, /** Only the plain picture: the highest clock. */ Light, /** Nothing for a moment. */ Rest }
const ROUND: f32 = 5.0;
/// Times the same data goes from one block to the other and back before it is checked. An odd number ends in the second.
const HOPS: usize = 31;
fn part(seconds: f32) -> Part { match seconds % ROUND { s if s < 3.0 => Part::Heavy, s if s < 4.6 => Part::Light, _ => Part::Rest } }

/// The order of the parameters in the root signature.
const NUMBERS: u32 = 0;
const RESULT: u32 = 1;
const MEMORY: u32 = 2;
const PICTURES: u32 = 3;

struct Dev { dev: ID3D12Device, root: ID3D12RootSignature }

/// A list of commands with everything needed to send it and to learn that it is done.
struct Slot { alloc: ID3D12CommandAllocator, list: ID3D12GraphicsCommandList, out: ID3D12Resource, value: u64 }

/// One queue of the card and its counter of finished work.
struct Queue<'a> { d: &'a Dev, queue: ID3D12CommandQueue, fence: ID3D12Fence, last: u64, kind: D3D12_COMMAND_LIST_TYPE }

/// A pointer for a description that must not release it.
fn lend<T: Interface>(v: &T) -> ManuallyDrop<Option<T>> {
    // SAFETY: the same pointer without counting it; the description lives shorter than `v` and never drops it.
    unsafe { std::mem::transmute_copy(v) }
}
fn change(r: &ID3D12Resource, from: D3D12_RESOURCE_STATES, to: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE, Anonymous: D3D12_RESOURCE_BARRIER_0 { Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER { pResource: lend(r), Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, StateBefore: from, StateAfter: to }) } }
}
fn written(r: &ID3D12Resource) -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE, Anonymous: D3D12_RESOURCE_BARRIER_0 { UAV: ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: lend(r) }) } }
}

impl Dev {
    fn open(want: &Adapter) -> Res<Dev> {
        let adapter = gpu::find(want)?;
        let mut dev: Option<ID3D12Device> = None;
        // SAFETY: the out parameter is set on success.
        unsafe { D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut dev)?; }
        let dev = dev.expect("created");
        let view = |register| D3D12_ROOT_PARAMETER_0 { Descriptor: D3D12_ROOT_DESCRIPTOR { ShaderRegister: register, RegisterSpace: 0 } };
        let ranges = [D3D12_DESCRIPTOR_RANGE { RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV, NumDescriptors: 2, BaseShaderRegister: 0, RegisterSpace: 0, OffsetInDescriptorsFromTableStart: 0 }];
        let p = |kind, value| D3D12_ROOT_PARAMETER { ParameterType: kind, Anonymous: value, ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL };
        let params = [
            p(D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS, D3D12_ROOT_PARAMETER_0 { Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: 8 } }),
            p(D3D12_ROOT_PARAMETER_TYPE_UAV, view(0)),
            p(D3D12_ROOT_PARAMETER_TYPE_UAV, view(1)),
            p(D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE, D3D12_ROOT_PARAMETER_0 { DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: ranges.as_ptr() } }),
        ];
        let desc = D3D12_ROOT_SIGNATURE_DESC { NumParameters: params.len() as u32, pParameters: params.as_ptr(), ..Default::default() };
        let mut blob = None;
        // SAFETY: the description and all it points to outlive the call; the blob is read while it lives.
        let root = unsafe {
            D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
            let b = blob.expect("made");
            dev.CreateRootSignature(0, std::slice::from_raw_parts(b.GetBufferPointer().cast(), b.GetBufferSize()))?
        };
        Ok(Dev { dev, root })
    }
    fn resource(&self, heap: D3D12_HEAP_TYPE, desc: &D3D12_RESOURCE_DESC, state: D3D12_RESOURCE_STATES) -> Res<ID3D12Resource> {
        let mut r = None;
        // SAFETY: plain descriptions; the out parameter is set on success. New memory is zeroed.
        unsafe { self.dev.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() }, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut r)?; }
        Ok(r.expect("created"))
    }
    fn buffer(&self, heap: D3D12_HEAP_TYPE, bytes: u64) -> Res<ID3D12Resource> {
        let (flags, state) = if heap == D3D12_HEAP_TYPE_READBACK { (D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST) } else { (D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON) };
        self.resource(heap, &D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: bytes, Height: 1, DepthOrArraySize: 1, MipLevels: 1, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, Flags: flags, ..Default::default() }, state)
    }
    fn picture(&self, (w, h): (u32, u32), format: DXGI_FORMAT) -> Res<ID3D12Resource> {
        self.resource(D3D12_HEAP_TYPE_DEFAULT, &D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D, Width: w as u64, Height: h, DepthOrArraySize: 1, MipLevels: 1, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Flags: D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, ..Default::default() }, D3D12_RESOURCE_STATE_RENDER_TARGET)
    }
    fn heap(&self, kind: D3D12_DESCRIPTOR_HEAP_TYPE, n: usize) -> Res<ID3D12DescriptorHeap> {
        let flags = if kind == D3D12_DESCRIPTOR_HEAP_TYPE_RTV { D3D12_DESCRIPTOR_HEAP_FLAG_NONE } else { D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE };
        // SAFETY: a plain description.
        unsafe { self.dev.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: kind, NumDescriptors: n as u32, Flags: flags, NodeMask: 0 }) }
    }
    fn compute(&self, entry: &str) -> Res<ID3D12PipelineState> {
        let code = gpu::compile(entry, "cs_5_0")?;
        // SAFETY: the code and the root signature outlive the call.
        unsafe { self.dev.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: lend(&self.root), CS: shader(&code), ..Default::default() }) }
    }
    fn drawing(&self) -> Res<ID3D12PipelineState> {
        let (vs, ps) = (gpu::compile("vs", "vs_5_0")?, gpu::compile("ps", "ps_5_0")?);
        let mut formats = [DXGI_FORMAT_UNKNOWN; 8];
        (formats[0], formats[1]) = (DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_FORMAT_R32G32_UINT);
        let mut blend = D3D12_BLEND_DESC::default();
        for t in &mut blend.RenderTarget { t.RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8; }
        let desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            pRootSignature: lend(&self.root), VS: shader(&vs), PS: shader(&ps), BlendState: blend, SampleMask: u32::MAX,
            RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, DepthClipEnable: true.into(), ..Default::default() },
            PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE, NumRenderTargets: 2, RTVFormats: formats, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, ..Default::default()
        };
        // SAFETY: the code and the root signature outlive the call.
        unsafe { self.dev.CreateGraphicsPipelineState(&desc) }
    }
    fn queue(&self, kind: D3D12_COMMAND_LIST_TYPE) -> Res<Queue<'_>> {
        // SAFETY: plain descriptions.
        unsafe { Ok(Queue { d: self, queue: self.dev.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: kind, ..Default::default() })?, fence: self.dev.CreateFence(0, D3D12_FENCE_FLAG_NONE)?, last: 0, kind }) }
    }
}
fn shader(code: &[u8]) -> D3D12_SHADER_BYTECODE { D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() } }

impl Queue<'_> {
    fn slot(&self, out: u64) -> Res<Slot> {
        // SAFETY: the list belongs to its allocator; it is closed so that every use starts with `begin`.
        unsafe {
            let alloc: ID3D12CommandAllocator = self.d.dev.CreateCommandAllocator(self.kind)?;
            let list: ID3D12GraphicsCommandList = self.d.dev.CreateCommandList(0, self.kind, &alloc, None)?;
            list.Close()?;
            Ok(Slot { alloc, list, out: self.d.buffer(D3D12_HEAP_TYPE_READBACK, out)?, value: 0 })
        }
    }
    /// Starts a new list. The slot's earlier work must be done.
    fn begin(&self, s: &Slot) -> Res<()> {
        // SAFETY: nothing of this allocator is still running, see above.
        unsafe {
            s.alloc.Reset()?;
            s.list.Reset(&s.alloc, None)?;
            if self.kind != D3D12_COMMAND_LIST_TYPE_COPY { s.list.SetComputeRootSignature(&self.d.root); }
        }
        Ok(())
    }
    fn send(&mut self, s: &mut Slot) -> Res<()> {
        self.last += 1;
        s.value = self.last;
        // SAFETY: a closed list of this queue's kind.
        unsafe { s.list.Close()?; self.queue.ExecuteCommandLists(&[Some(s.list.cast()?)]); self.queue.Signal(&self.fence, self.last) }
    }
    /// This queue goes on only after `other` has done all it was given so far.
    fn after(&self, other: &Queue) -> Res<()> { /* SAFETY: a live fence. */ unsafe { self.queue.Wait(&other.fence, other.last) } }
    fn wait(&self, value: u64) -> Res<()> {
        let start = Instant::now();
        loop {
            // SAFETY: live objects.
            let done = unsafe { self.fence.GetCompletedValue() };
            // a lost card reports the highest number
            if done == u64::MAX { unsafe { self.d.dev.GetDeviceRemovedReason()?; } return Err(windows::core::Error::new(DXGI_ERROR_DEVICE_REMOVED, "device removed")); }
            if done >= value { return Ok(()); }
            if start.elapsed() > Duration::from_secs(10) { return Err(windows::core::Error::new(DXGI_ERROR_DEVICE_HUNG, "no answer for 10 s")); }
            std::thread::sleep(Duration::from_micros(300));
        }
    }
    /// The error counter copied at the end of a finished list: wrong places and wrong bits since the start.
    fn counted(&self, s: &Slot) -> Res<(u32, u32)> { read(&s.out, 0, 8, |b| (u32::from_ne_bytes(b[..4].try_into().expect("4")), u32::from_ne_bytes(b[4..8].try_into().expect("4")))) }
}
fn read<T>(r: &ID3D12Resource, from: usize, bytes: usize, f: impl FnOnce(&[u8]) -> T) -> Res<T> {
    // SAFETY: a readback buffer of at least `from + bytes` bytes that no running list writes.
    unsafe {
        let mut p = std::ptr::null_mut();
        r.Map(0, Some(&D3D12_RANGE { Begin: from, End: from + bytes }), Some(&mut p))?;
        let v = f(std::slice::from_raw_parts(p.cast::<u8>().add(from), bytes));
        r.Unmap(0, Some(&D3D12_RANGE { Begin: 0, End: 0 }));
        Ok(v)
    }
}
/// Ends a list with a copy of the error counter.
fn note(s: &Slot, counter: &ID3D12Resource) {
    // SAFETY: live buffers; the counter is only used by the queue of this list.
    unsafe {
        s.list.ResourceBarrier(&[change(counter, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
        s.list.CopyBufferRegion(&s.out, 0, counter, 0, 16);
        s.list.ResourceBarrier(&[change(counter, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
    }
}

/// A picture with its two layers and where their descriptions are.
struct Target { color: ID3D12Resource, bits: ID3D12Resource, views: D3D12_CPU_DESCRIPTOR_HANDLE, size: (u32, u32) }

struct Scene<'a> { d: &'a Dev, draw: ID3D12PipelineState, compare: ID3D12PipelineState, targets: ID3D12DescriptorHeap, reads: ID3D12DescriptorHeap, steps: (usize, usize), made: std::cell::Cell<usize> }
impl<'a> Scene<'a> {
    /// Room for `pictures`; the first one is compared with each of the `pairs`.
    fn new(d: &'a Dev, pictures: usize, pairs: usize) -> Res<Scene<'a>> {
        // SAFETY: plain questions.
        let steps = unsafe { (d.dev.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) as usize, d.dev.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize) };
        Ok(Scene { d, draw: d.drawing()?, compare: d.compute("compare")?, targets: d.heap(D3D12_DESCRIPTOR_HEAP_TYPE_RTV, pictures * 2)?, reads: d.heap(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, pairs * 2)?, steps, made: 0.into() })
    }
    fn target(&self, size: (u32, u32)) -> Res<Target> {
        let (color, bits) = (self.d.picture(size, DXGI_FORMAT_R8G8B8A8_UNORM)?, self.d.picture(size, DXGI_FORMAT_R32G32_UINT)?);
        let n = self.made.replace(self.made.get() + 1);
        // SAFETY: the heap has two places for each picture.
        unsafe {
            let views = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.targets.GetCPUDescriptorHandleForHeapStart().ptr + n * 2 * self.steps.0 };
            self.d.dev.CreateRenderTargetView(&color, None, views);
            self.d.dev.CreateRenderTargetView(&bits, None, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: views.ptr + self.steps.0 });
            Ok(Target { color, bits, views, size })
        }
    }
    /// Remembers which two pictures comparison `n` reads.
    fn pair(&self, n: usize, a: &Target, b: &Target) {
        // SAFETY: the heap has two places for each pair.
        unsafe { for (i, t) in [a, b].into_iter().enumerate() { self.d.dev.CreateShaderResourceView(&t.bits, None, D3D12_CPU_DESCRIPTOR_HANDLE { ptr: self.reads.GetCPUDescriptorHandleForHeapStart().ptr + (n * 2 + i) * self.steps.1 }); } }
    }
    fn draw(&self, l: &ID3D12GraphicsCommandList, t: &Target, time: f32, burn: u32) {
        let (w, h) = t.size;
        let p = Params { time, burn, size: [w as f32, h as f32], ..Default::default() };
        // SAFETY: live objects; the numbers have exactly the size told.
        unsafe {
            l.SetGraphicsRootSignature(&self.d.root);
            l.SetPipelineState(&self.draw);
            l.SetGraphicsRoot32BitConstants(NUMBERS, 8, (&p as *const Params).cast(), 0);
            l.OMSetRenderTargets(2, Some(&t.views), true, None);
            l.RSSetViewports(&[D3D12_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: w as f32, Height: h as f32, MinDepth: 0.0, MaxDepth: 1.0 }]);
            l.RSSetScissorRects(&[RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }]);
            l.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            l.DrawInstanced(3, 1, 0, 0);
        }
    }
    /// Counts the places where pair `n` differs; its first picture was just drawn, the second waits to be read.
    fn compare(&self, l: &ID3D12GraphicsCommandList, n: usize, drawn: &Target, counter: &ID3D12Resource) {
        // SAFETY: live objects of the same card.
        unsafe {
            l.ResourceBarrier(&[change(&drawn.bits, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]);
            l.SetPipelineState(&self.compare);
            l.SetDescriptorHeaps(&[Some(self.reads.clone())]);
            l.SetComputeRootUnorderedAccessView(RESULT, counter.GetGPUVirtualAddress());
            l.SetComputeRootDescriptorTable(PICTURES, D3D12_GPU_DESCRIPTOR_HANDLE { ptr: self.reads.GetGPUDescriptorHandleForHeapStart().ptr + (n * 2 * self.steps.1) as u64 });
            l.Dispatch(W / 8, H / 8, 1);
            l.ResourceBarrier(&[written(counter), change(&drawn.bits, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
        }
    }
}

/// The test, until it is stopped.
pub fn stress(sh: &Shared, adapter: &Adapter) -> Result<(), End> { run(sh, adapter).map_err(|e| gpu::lost(sh, e)) }
fn run(sh: &Shared, adapter: &Adapter) -> Res<()> {
    let d = Dev::open(adapter)?;
    // whichever half fails first ends the other
    let failed = AtomicBool::new(false);
    let watch = |r: Res<()>| { if r.is_err() { failed.store(true, Ordering::Relaxed); } r };
    std::thread::scope(|s| {
        let memory = s.spawn(|| watch(memory(sh, &d, &failed)));
        let pictures = watch(pictures(sh, &d, &failed));
        pictures.and(memory.join().unwrap_or(Ok(())))
    })
}

/// Draws and compares.
fn pictures(sh: &Shared, d: &Dev, failed: &AtomicBool) -> Res<()> {
    let scene = Scene::new(d, SCENES * 2 + 2, SCENES * 2)?;
    let mut q = d.queue(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
    let counter = d.buffer(D3D12_HEAP_TYPE_DEFAULT, 16)?;
    let frame = scene.target((W, H))?;
    let mut slots = (0..FLIGHT).map(|_| q.slot(256)).collect::<Res<Vec<_>>>()?;
    // the preview: rows of a picture in a buffer start every 256 bytes
    let small = scene.target(PREVIEW)?;
    let row = (PREVIEW.0 * 4).next_multiple_of(256);
    let copy = d.buffer(D3D12_HEAP_TYPE_READBACK, row as u64 * PREVIEW.1 as u64)?;
    let mut look = q.slot(256)?;

    // how much calculation fills about 6 ms
    let mut burn = 32u32;
    loop {
        let mut ms = 0.0;
        for _ in 0..2 {
            q.begin(&slots[0])?;
            scene.draw(&slots[0].list, &frame, 1.0, burn);
            let start = Instant::now();
            q.send(&mut slots[0])?;
            q.wait(slots[0].value)?;
            ms = start.elapsed().as_secs_f32() * 1000.0;
        }
        if ms >= 4.5 || burn >= 1 << 18 { break; }
        burn = ((burn as f32 * (6.0 / ms.max(0.5)).min(4.0)) as u32).max(burn + 32);
    }
    sh.burn.store(burn as u64, Ordering::Relaxed);
    let time = |i: usize| i as f32 * 3.0 + 1.0;
    let mut firsts = vec![];
    for i in 0..SCENES * 2 {
        let t = scene.target((W, H))?;
        q.begin(&slots[0])?;
        scene.draw(&slots[0].list, &t, time(i), if i < SCENES { burn } else { 0 });
        // SAFETY: from now on this picture is only read.
        unsafe { slots[0].list.ResourceBarrier(&[change(&t.bits, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE)]); }
        q.send(&mut slots[0])?;
        q.wait(slots[0].value)?;
        scene.pair(i, &frame, &t);
        firsts.push(t);
    }

    let mut spoil = super::spoiled("gpu12");
    let mut kinds = [None::<Part>; FLIGHT];
    let (mut seen, mut next_preview, mut showing) = (0, Instant::now(), false);
    for n in 0usize.. {
        let stop = sh.halted() || failed.load(Ordering::Relaxed);
        let i = n % FLIGHT;
        if let Some(kind) = kinds[i].take() {
            q.wait(slots[i].value)?;
            let (count, bits) = q.counted(&slots[i])?;
            if count != seen { sh.fault(Fault::Gpu { bits: bits as u64 }, count.wrapping_sub(seen) as u64); seen = count; }
            sh.gpu_ops.fetch_add(W as u64 * H as u64 * if kind == Part::Heavy { burn as u64 * 24 } else { 1 }, Ordering::Relaxed);
            sh.frames.fetch_add(1, Ordering::Relaxed);
            sh.checks.fetch_add(1, Ordering::Relaxed);
        }
        if stop {
            // nothing may be released while the card still uses it
            if kinds.iter().all(Option::is_none) { q.wait(q.last)?; break; }
            continue;
        }
        let kind = part(sh.started.elapsed().as_secs_f32());
        if kind == Part::Rest { std::thread::sleep(Duration::from_millis(5)); continue; }
        let which = n % SCENES + if kind == Part::Heavy { 0 } else { SCENES };
        let wrong = if n > 60 && std::mem::take(&mut spoil) { 0.001 } else { 0.0 };
        let s = &mut slots[i];
        q.begin(s)?;
        // SAFETY: the counter starts every list as plain memory and is the shader's from here on.
        unsafe { s.list.ResourceBarrier(&[change(&counter, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]); }
        scene.draw(&s.list, &frame, time(which) + wrong, if kind == Part::Heavy { burn } else { 0 });
        scene.compare(&s.list, which, &frame, &counter);
        note(s, &counter);
        // SAFETY: as above, back to plain memory.
        unsafe { s.list.ResourceBarrier(&[change(&counter, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON)]); }
        q.send(s)?;
        kinds[i] = Some(kind);
        if showing {
            // SAFETY: a plain question.
            if unsafe { q.fence.GetCompletedValue() } >= look.value { showing = false; show(sh, &copy, row as usize)?; }
        } else if Instant::now() >= next_preview {
            next_preview = Instant::now() + Duration::from_millis(33);
            q.begin(&look)?;
            scene.draw(&look.list, &small, sh.started.elapsed().as_secs_f32(), 0);
            // SAFETY: the buffer has room for every row of the picture.
            unsafe {
                look.list.ResourceBarrier(&[change(&small.color, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                let to = D3D12_TEXTURE_COPY_LOCATION { pResource: lend(&copy), Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT { Offset: 0, Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT_R8G8B8A8_UNORM, Width: PREVIEW.0, Height: PREVIEW.1, Depth: 1, RowPitch: row } } } };
                let from = D3D12_TEXTURE_COPY_LOCATION { pResource: lend(&small.color), Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 } };
                look.list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
                look.list.ResourceBarrier(&[change(&small.color, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
            }
            q.send(&mut look)?;
            showing = true;
        }
    }
    Ok(())
}
fn show(sh: &Shared, copy: &ID3D12Resource, row: usize) -> Res<()> {
    let (w, h) = (PREVIEW.0 as usize, PREVIEW.1 as usize);
    let rgba = read(copy, 0, row * h, |b| b.chunks(row).flat_map(|r| &r[..w * 4]).copied().collect())?;
    sh.live().preview = Some(Preview { size: [w, h], rgba });
    Ok(())
}

/// Fills one block, lets the copying queue carry it to a second one, and checks both.
fn memory(sh: &Shared, d: &Dev, failed: &AtomicBool) -> Res<()> {
    let (mut q, mut mover) = (d.queue(D3D12_COMMAND_LIST_TYPE_COMPUTE)?, d.queue(D3D12_COMMAND_LIST_TYPE_COPY)?);
    let (fill, check) = (d.compute("fill")?, d.compute("check")?);
    let counter = d.buffer(D3D12_HEAP_TYPE_DEFAULT, 16)?;
    // a small card keeps most of its memory for the pictures and the desktop
    let bytes: u32 = if gpu::free_now(sh.cfg.gpu.as_ref()) > 3 << 30 { 256 << 20 } else { 32 << 20 };
    struct Pair { a: ID3D12Resource, b: ID3D12Resource, first: Slot, carry: Slot, last: Slot, busy: bool }
    let mut pairs = (0..2).map(|_| Ok(Pair { a: d.buffer(D3D12_HEAP_TYPE_DEFAULT, bytes as u64)?, b: d.buffer(D3D12_HEAP_TYPE_DEFAULT, bytes as u64)?, first: q.slot(256)?, carry: mover.slot(256)?, last: q.slot(256)?, busy: false })).collect::<Res<Vec<_>>>()?;
    let groups = (bytes / 16).div_ceil(256);
    let mut spoil = super::spoiled("vram12");
    let mut seen = 0;
    let work = |s: &Slot, what: &ID3D12PipelineState, on: &ID3D12Resource, pattern: u32, seed: u32| {
        let p = Params { burn: pattern, seed, words: bytes / 4, ..Default::default() };
        // SAFETY: live buffers of `words` numbers; the numbers have exactly the size told.
        unsafe {
            s.list.SetPipelineState(what);
            s.list.SetComputeRoot32BitConstants(NUMBERS, 8, (&p as *const Params).cast(), 0);
            s.list.SetComputeRootUnorderedAccessView(RESULT, counter.GetGPUVirtualAddress());
            s.list.SetComputeRootUnorderedAccessView(MEMORY, on.GetGPUVirtualAddress());
            s.list.Dispatch(groups, 1, 1);
        }
    };
    for n in 0u32.. {
        let stop = sh.halted() || failed.load(Ordering::Relaxed);
        let p = &mut pairs[n as usize % 2];
        if std::mem::take(&mut p.busy) {
            q.wait(p.last.value)?;
            let (count, bits) = q.counted(&p.last)?;
            if count != seen { sh.fault(Fault::Vram { bits: bits as u64 }, count.wrapping_sub(seen) as u64); seen = count; }
            // written once, read and written by every copy, read twice
            sh.vram_bytes.fetch_add(bytes as u64 * (3 + 2 * HOPS as u64), Ordering::Relaxed);
        }
        if stop {
            if pairs.iter().all(|p| !p.busy) { q.wait(q.last)?; mover.wait(mover.last)?; break; }
            continue;
        }
        if part(sh.started.elapsed().as_secs_f32()) != Part::Heavy { std::thread::sleep(Duration::from_millis(5)); continue; }
        let (pattern, seed) = (n / 2 % super::ram::PATTERNS as u32, n % 4096);
        let shift = if n > 20 && std::mem::take(&mut spoil) { 1 } else { 0 };
        q.begin(&p.first)?;
        work(&p.first, &fill, &p.a, pattern, seed);
        q.send(&mut p.first)?;
        mover.after(&q)?;
        mover.begin(&p.carry)?;
        // SAFETY: same-sized buffers; the wait above orders them after the fill. Each copy waits for the one before.
        unsafe {
            for hop in 0..HOPS {
                let (from, to) = if hop % 2 == 0 { (&p.a, &p.b) } else { (&p.b, &p.a) };
                if hop > 0 { p.carry.list.ResourceBarrier(&[change(from, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE), change(to, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]); }
                p.carry.list.CopyBufferRegion(to, 0, from, 0, bytes as u64);
            }
        }
        mover.send(&mut p.carry)?;
        q.after(&mover)?;
        q.begin(&p.last)?;
        // SAFETY: the counter starts every list as plain memory and is the shader's from here on.
        unsafe { p.last.list.ResourceBarrier(&[change(&counter, D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]); }
        work(&p.last, &check, &p.b, pattern, seed + shift);
        work(&p.last, &check, &p.a, pattern, seed);
        // SAFETY: as above.
        unsafe { p.last.list.ResourceBarrier(&[written(&counter)]); }
        note(&p.last, &counter);
        // SAFETY: as above, back to plain memory.
        unsafe { p.last.list.ResourceBarrier(&[change(&counter, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON)]); }
        q.send(&mut p.last)?;
        p.busy = true;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_load_keeps_changing() {
        assert_eq!([0.0, 2.9, 3.1, 4.5, 4.7, 5.1].map(part), [Part::Heavy, Part::Heavy, Part::Light, Part::Light, Part::Rest, Part::Heavy]);
        assert_eq!(std::mem::size_of::<Params>(), 32, "eight numbers in the root signature");
    }
}
