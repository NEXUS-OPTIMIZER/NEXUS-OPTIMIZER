//! Processor load with a known answer.
//!
//! Every worker rotates pairs of numbers, which keeps them at the same size but carries any wrong bit to the end.
//! IEEE arithmetic gives the same bits on every correct processor, so the checksum of a round is a constant
//! (see [`Plan::expected`]). Anything else is a calculation error of this processor.
use super::{Fault, Shared};
use std::{arch::x86_64::*, sync::{atomic::Ordering, Barrier}, time::{Duration, Instant}};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Isa { Sse, Avx2, Avx512 }
impl Isa {
    pub fn name(self) -> &'static str { match self { Isa::Sse => "SSE2", Isa::Avx2 => "AVX2", Isa::Avx512 => "AVX-512" } }
    /// What this processor supports, weakest first.
    pub fn available() -> Vec<Isa> {
        let mut v = vec![Isa::Sse];
        if is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma") { v.push(Isa::Avx2); }
        if is_x86_feature_detected!("avx512f") { v.push(Isa::Avx512); }
        v
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Data in the L1 cache: the most heat.
    Small,
    /// Data far bigger than the cache: the memory controller works too.
    Large,
    /// Load that comes and goes, which shakes the voltage.
    Variable,
    /// One core after another at its highest clock.
    Cores,
}

#[derive(Clone, Copy)]
#[repr(align(64))]
struct Lane([f64; 8]);

/// How much one round calculates.
#[derive(Clone, Copy)]
pub struct Plan { lanes: usize, turns: usize, passes: usize }
pub const SMALL: Plan = Plan { lanes: 128, turns: 256, passes: 200 };
pub const LARGE: Plan = Plan { lanes: 262_144, turns: 8, passes: 2 };

impl Plan {
    /// Each pair of numbers costs 4 multiplications and 2 additions per turn.
    pub fn flops(self) -> u64 { (self.lanes * 8 / 2 * 6 * self.turns * self.passes) as u64 }
    /// The checksum of a round. Fused multiply-add rounds once instead of twice, hence two answers.
    pub fn expected(self, isa: Isa) -> u64 {
        match (self.turns == SMALL.turns, isa == Isa::Sse) { (true, false) => 0xAF97_E910_815C_A261, (true, true) => 0xF2C4_63EB_56EF_6921, (false, false) => 0x1E58_5A41_7A7C_2622, (false, true) => 0x00CB_4C93_4C90_CB02 }
    }
}

pub struct Work { plan: Plan, data: Vec<Lane> }

#[inline]
#[target_feature(enable = "sse2")]
fn fms_sse(a: __m128d, b: __m128d, c: __m128d) -> __m128d { _mm_sub_pd(_mm_mul_pd(a, b), c) }
#[inline]
#[target_feature(enable = "sse2")]
fn fma_sse(a: __m128d, b: __m128d, c: __m128d) -> __m128d { _mm_add_pd(_mm_mul_pd(a, b), c) }

macro_rules! kernel {
    ($name:ident, $feature:literal, $w:expr, $set:ident, $load:ident, $store:ident, $mul:ident, $fms:ident, $fma:ident) => {
        #[target_feature(enable = $feature)]
        unsafe fn $name(xs: *mut f64, ys: *mut f64, n: usize, turns: usize) {
            // cosine and sine of 0.5
            let (c, s) = ($set(0.8775825618903728), $set(0.479425538604203));
            let mut i = 0;
            while i < n {
                let (a, b) = (xs.add(i), ys.add(i));
                let (mut x0, mut x1, mut x2, mut x3) = ($load(a), $load(a.add($w)), $load(a.add(2 * $w)), $load(a.add(3 * $w)));
                let (mut y0, mut y1, mut y2, mut y3) = ($load(b), $load(b.add($w)), $load(b.add(2 * $w)), $load(b.add(3 * $w)));
                for _ in 0..turns {
                    (x0, y0) = ($fms(x0, c, $mul(y0, s)), $fma(y0, c, $mul(x0, s)));
                    (x1, y1) = ($fms(x1, c, $mul(y1, s)), $fma(y1, c, $mul(x1, s)));
                    (x2, y2) = ($fms(x2, c, $mul(y2, s)), $fma(y2, c, $mul(x2, s)));
                    (x3, y3) = ($fms(x3, c, $mul(y3, s)), $fma(y3, c, $mul(x3, s)));
                }
                $store(a, x0); $store(a.add($w), x1); $store(a.add(2 * $w), x2); $store(a.add(3 * $w), x3);
                $store(b, y0); $store(b.add($w), y1); $store(b.add(2 * $w), y2); $store(b.add(3 * $w), y3);
                i += 4 * $w;
            }
        }
    };
}
kernel!(turn_sse, "sse2", 2, _mm_set1_pd, _mm_load_pd, _mm_store_pd, _mm_mul_pd, fms_sse, fma_sse);
kernel!(turn_avx2, "avx2,fma", 4, _mm256_set1_pd, _mm256_load_pd, _mm256_store_pd, _mm256_mul_pd, _mm256_fmsub_pd, _mm256_fmadd_pd);
kernel!(turn_avx512, "avx512f", 8, _mm512_set1_pd, _mm512_load_pd, _mm512_store_pd, _mm512_mul_pd, _mm512_fmsub_pd, _mm512_fmadd_pd);

fn mix(i: u64) -> u64 {
    let mut z = i.wrapping_add(1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z ^ (z >> 27)
}

impl Work {
    pub fn new(plan: Plan) -> Work { Work { plan, data: vec![Lane([0.0; 8]); plan.lanes] } }

    /// One round from the same start; returns its checksum.
    pub fn round(&mut self, isa: Isa) -> u64 {
        let n = self.data.len() * 8 / 2;
        // numbers from 1 to 2
        for (i, l) in self.data.iter_mut().enumerate() {
            for (j, v) in l.0.iter_mut().enumerate() { *v = f64::from_bits(0x3FF0_0000_0000_0000 | (mix((i * 8 + j) as u64) >> 12)); }
        }
        let xs = self.data.as_mut_ptr().cast::<f64>();
        for _ in 0..self.plan.passes {
            // SAFETY: both halves hold `n` aligned numbers, `n` is a multiple of 32, and `isa` comes from `available`.
            unsafe {
                let ys = xs.add(n);
                match isa {
                    Isa::Sse => turn_sse(xs, ys, n, self.plan.turns),
                    Isa::Avx2 => turn_avx2(xs, ys, n, self.plan.turns),
                    Isa::Avx512 => turn_avx512(xs, ys, n, self.plan.turns),
                }
            }
        }
        self.sum()
    }
    fn sum(&self) -> u64 {
        self.data.iter().flat_map(|l| l.0).fold(0u64, |h, v| (h ^ v.to_bits()).wrapping_mul(0x0000_0100_0000_01B3).rotate_left(23))
    }
}

/// Logical processors of every physical core.
pub fn cores() -> Vec<Vec<usize>> {
    use windows_sys::Win32::System::SystemInformation::*;
    let size = std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
    let mut len = 0u32;
    // SAFETY: the first call only asks for the size, the second gets a buffer of that size.
    let list = unsafe {
        GetLogicalProcessorInformation(std::ptr::null_mut(), &mut len);
        let mut v: Vec<SYSTEM_LOGICAL_PROCESSOR_INFORMATION> = vec![std::mem::zeroed(); len as usize / size];
        if v.is_empty() || GetLogicalProcessorInformation(v.as_mut_ptr(), &mut len) == 0 { vec![] } else { v }
    };
    let cores: Vec<Vec<usize>> = list.iter().filter(|i| i.Relationship == RelationProcessorCore)
        .map(|i| (0..usize::BITS as usize).filter(|b| i.ProcessorMask >> b & 1 == 1).collect()).collect();
    if cores.is_empty() { (0..threads()).map(|i| vec![i]).collect() } else { cores }
}
pub fn threads() -> usize { std::thread::available_parallelism().map_or(1, |n| n.get()) }

/// Keeps the thread on one logical processor, and below the priority of the window so that it stays usable.
fn settle(cpu: usize, quiet: bool) {
    use windows_sys::Win32::System::Threading::*;
    // SAFETY: plain calls on the current thread's pseudo handle.
    unsafe {
        if cpu < usize::BITS as usize { SetThreadAffinityMask(GetCurrentThread(), 1 << cpu); }
        if quiet { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL); }
    }
}
/// Lets the window go first.
pub fn quiet() { settle(usize::MAX, true); }

/// How long one core works before the next takes over.
pub const CORE_SECONDS: u64 = 20;
/// Which core works `t` after the start.
pub fn active_core(t: Duration, cores: usize) -> usize { (t.as_secs() / CORE_SECONDS) as usize % cores.max(1) }
/// Ten seconds of long swings, then ten of fast ones.
fn on_now(t: Duration) -> bool {
    let ms = t.as_millis() as u64;
    let half = if (ms / 10_000).is_multiple_of(2) { 1000 } else { 40 };
    (ms / half).is_multiple_of(2)
}

/// The load of one logical processor until the test ends.
pub fn load(sh: &Shared, mode: Mode, isa: Isa, core: usize, cpu: usize, first_of_core: bool) {
    if mode == Mode::Cores && !first_of_core { return; }
    settle(cpu, true);
    let plan = if mode == Mode::Large { LARGE } else { SMALL };
    let mut work = Work::new(plan);
    // test hook: one wrong answer, to see that it is reported
    let mut spoil = first_of_core && core == 3 && super::spoiled("cpu");
    while !sh.halted() {
        let t = sh.started.elapsed();
        let rest = match mode { Mode::Variable => !on_now(t), Mode::Cores => active_core(t, sh.cores) != core, _ => false };
        if rest { std::thread::sleep(Duration::from_millis(if mode == Mode::Variable { 2 } else { 50 })); continue; }
        let mut got = work.round(isa);
        if std::mem::take(&mut spoil) { got ^= 1; }
        sh.cpu_ops.fetch_add(plan.flops(), Ordering::Relaxed);
        sh.checks.fetch_add(1, Ordering::Relaxed);
        if got != plan.expected(isa) { sh.fault(Fault::Cpu { core: core as u32 }, 1); }
    }
}

// ───────────────────────────── benchmark ─────────────────────────────

/// Runs `job` on the given logical processors at once and returns the work done per second.
fn measure<T>(cpus: &[usize], seconds: f64, prepare: impl Fn() -> T + Sync, job: impl Fn(&mut T) -> f64 + Sync) -> f64 {
    let gate = Barrier::new(cpus.len());
    std::thread::scope(|s| {
        let runs: Vec<_> = cpus.iter().map(|&cpu| {
            let (gate, prepare, job) = (&gate, &prepare, &job);
            s.spawn(move || {
                settle(cpu, false);
                let mut t = prepare();
                job(&mut t);
                gate.wait();
                let (start, mut done) = (Instant::now(), 0.0);
                while start.elapsed().as_secs_f64() < seconds { done += job(&mut t); }
                done / start.elapsed().as_secs_f64()
            })
        }).collect();
        runs.into_iter().map(|r| r.join().unwrap_or(0.0)).sum()
    })
}

/// Billions of floating-point operations per second.
pub fn gflops(isa: Isa, cpus: &[usize], seconds: f64) -> f64 {
    measure(cpus, seconds, || Work::new(SMALL), |w| { std::hint::black_box(w.round(isa)); w.plan.flops() as f64 }) / 1e9
}

/// Millions of numbers sorted per second: branches and integers, closer to everyday programs.
pub fn sorting(cpus: &[usize], seconds: f64) -> f64 {
    const N: usize = 1 << 16;
    let source: Vec<u64> = (0..N as u64).map(mix).collect();
    measure(cpus, seconds, || source.clone(), |v| { v.copy_from_slice(&source); v.sort_unstable(); std::hint::black_box(&v[N / 2]); N as f64 }) / 1e6
}

#[derive(Clone, Copy, PartialEq)]
pub enum Memory { Read, Write, Copy }

#[target_feature(enable = "avx2")]
unsafe fn read_avx2(p: *const __m256i, n: usize) -> i64 {
    let mut a = [_mm256_setzero_si256(); 4];
    for i in (0..n).step_by(4) { for (k, a) in a.iter_mut().enumerate() { *a = _mm256_or_si256(*a, _mm256_load_si256(p.add(i + k))); } }
    _mm256_extract_epi64::<0>(_mm256_or_si256(_mm256_or_si256(a[0], a[1]), _mm256_or_si256(a[2], a[3])))
}

/// Gigabytes per second moved by all cores together, past the cache.
pub fn memory(cpus: &[usize], what: Memory, seconds: f64) -> f64 {
    const LANES: usize = 1 << 20; // 64 MB per core
    let avx2 = is_x86_feature_detected!("avx2");
    measure(cpus, seconds, || vec![Lane([1.0; 8]); LANES], |v| {
        let p = v.as_mut_ptr().cast::<f64>();
        // SAFETY: every pointer stays inside the 64-byte aligned buffer; streaming stores need only SSE2.
        unsafe {
            match what {
                Memory::Read if avx2 => { std::hint::black_box(read_avx2(p.cast(), LANES * 2)); }
                Memory::Read => { std::hint::black_box(v.iter().flat_map(|l| l.0).fold(0u64, |a, x| a | x.to_bits())); }
                Memory::Write => {
                    let x = _mm_set1_pd(1.5);
                    for i in (0..LANES * 8).step_by(2) { _mm_stream_pd(p.add(i), x); }
                    _mm_sfence();
                }
                Memory::Copy => {
                    let half = LANES * 4;
                    for i in (0..half).step_by(2) { _mm_stream_pd(p.add(half + i), _mm_load_pd(p.add(i))); }
                    _mm_sfence();
                }
            }
        }
        (LANES * 64 / if what == Memory::Copy { 2 } else { 1 }) as f64
    }) / 1e9
}

/// Nanoseconds to fetch one number from a random place in 256 MB.
pub fn latency() -> f64 {
    const N: usize = 1 << 22;
    const STEPS: usize = 8_000_000;
    let mut order: Vec<u32> = (0..N as u32).collect();
    // one cycle through all places (Sattolo), so that nothing can be guessed
    for i in (1..N).rev() { order.swap(i, (mix(i as u64) % i as u64) as usize); }
    let mut v = vec![Lane([0.0; 8]); N];
    for (l, next) in v.iter_mut().zip(&order) { l.0[0] = f64::from_bits(*next as u64); }
    let (mut at, start) = (0usize, Instant::now());
    for _ in 0..STEPS { at = v[at].0[0].to_bits() as usize; }
    std::hint::black_box(at);
    start.elapsed().as_secs_f64() * 1e9 / STEPS as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_instruction_set_gives_the_known_answer() {
        let mut bad = vec![];
        for plan in [SMALL, LARGE] {
            for isa in Isa::available() {
                let mut w = Work::new(plan);
                let got = w.round(isa);
                if got != plan.expected(isa) { bad.push(format!("{} turns {}: {got:#018X}", isa.name(), plan.turns)); }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    #[test]
    fn one_wrong_bit_changes_the_answer() {
        let mut w = Work::new(SMALL);
        w.round(Isa::Sse);
        let before = w.sum();
        w.data[7].0[3] = f64::from_bits(w.data[7].0[3].to_bits() ^ 1);
        assert_ne!(before, w.sum());
    }

    #[test]
    fn cores_take_turns() {
        assert!(!cores().is_empty() && cores().iter().all(|c| !c.is_empty()));
        assert_eq!([0, 19, 20, 239, 240].map(|s| active_core(Duration::from_secs(s), 12)), [0, 0, 1, 11, 0]);
        let on = |ms| on_now(Duration::from_millis(ms));
        assert!(on(500) && !on(1500) && on(10_010) && !on(10_050));
    }
}
