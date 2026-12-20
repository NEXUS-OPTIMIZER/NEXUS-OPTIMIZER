//! Memory test: fills most of the free memory with patterns and reads them back.
//! Memory that Windows and other programs use cannot be reached from a normal program.
use super::{End, Fault, Shared};
use std::{alloc::{alloc_zeroed, dealloc, Layout}, sync::atomic::Ordering};

/// Numbers handled between two looks at the stop button (1 MB).
const BLOCK: usize = 1 << 17;
pub const PATTERNS: usize = 6;

struct Region { ptr: *mut u64, len: usize }
impl Region {
    fn layout(len: usize) -> Layout { Layout::from_size_align(len * 8, 4096).expect("whole blocks") }
    /// Takes as much as Windows gives, starting at `bytes`.
    fn new(mut bytes: usize) -> Option<Region> {
        while bytes >= 64 << 20 {
            let len = bytes / 8 / BLOCK * BLOCK;
            // SAFETY: the size is not zero.
            let ptr = unsafe { alloc_zeroed(Self::layout(len)) }.cast::<u64>();
            if !ptr.is_null() { return Some(Region { ptr, len }); }
            bytes = bytes / 10 * 8;
        }
        None
    }
}
impl Drop for Region {
    fn drop(&mut self) {
        // SAFETY: allocated in `new` with the same layout.
        unsafe { dealloc(self.ptr.cast(), Self::layout(self.len)); }
    }
}

/// What belongs at a place: its own number scrambled, then the opposite bits, then fixed and moving bit patterns.
fn value(pattern: usize, round: u64, i: usize) -> u64 {
    let id = (i as u64 ^ (round << 40)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let moving = 1u64 << ((i as u64 + round) % 64);
    match pattern { 0 => id, 1 => !id, 2 => 0x5555_5555_5555_5555, 3 => 0xAAAA_AAAA_AAAA_AAAA, 4 => moving, _ => !moving }
}
fn fill(block: &mut [u64], at: usize, pattern: usize, round: u64) {
    for (i, v) in block.iter_mut().enumerate() { *v = value(pattern, round, at + i); }
}
/// Number of wrong places and all bits that were wrong.
fn check(block: &[u64], at: usize, pattern: usize, round: u64) -> (u64, u64) {
    let diff = |(i, v): (usize, &u64)| *v ^ value(pattern, round, at + i);
    let bits = block.iter().enumerate().fold(0u64, |a, x| a | diff(x));
    if bits == 0 { return (0, 0); }
    (block.iter().enumerate().filter(|x| diff(*x) != 0).count() as u64, bits)
}

/// How much to test: what is free, minus a reserve that keeps Windows from swapping.
pub fn room(free: u64, total: u64) -> u64 { free.saturating_sub((total / 10).max(1536 << 20)) }

pub fn run(sh: &Shared, bytes: u64) -> Result<(), End> {
    let region = Region::new(bytes as usize).ok_or(End::NoMemory)?;
    sh.tested_bytes.store(region.len as u64 * 8, Ordering::Relaxed);
    // SAFETY: the region is `len` initialised numbers, used only through this slice.
    let all = unsafe { std::slice::from_raw_parts_mut(region.ptr, region.len) };
    let part = (region.len / BLOCK).div_ceil(super::cpu::threads()) * BLOCK;
    let spoil = super::spoiled("ram");
    std::thread::scope(|s| {
        for (w, mine) in all.chunks_mut(part).enumerate() {
            s.spawn(move || {
                super::cpu::quiet();
                for round in 0u64.. {
                    for pattern in 0..PATTERNS {
                        // every part is far bigger than its share of the cache, so reading comes from the memory itself
                        for (b, block) in mine.chunks_mut(BLOCK).enumerate() {
                            if sh.halted() { return; }
                            fill(block, w * part + b * BLOCK, pattern, round);
                            sh.ram_bytes.fetch_add(BLOCK as u64 * 8, Ordering::Relaxed);
                        }
                        if spoil && (w, round, pattern) == (0, 0, 2) { mine[5] ^= 1 << 17; }
                        for (b, block) in mine.chunks(BLOCK).enumerate() {
                            if sh.halted() { return; }
                            let (count, bits) = check(block, w * part + b * BLOCK, pattern, round);
                            sh.ram_bytes.fetch_add(BLOCK as u64 * 8, Ordering::Relaxed);
                            if count > 0 { sh.fault(Fault::Ram { bits }, count); }
                        }
                        if w == 0 { sh.checks.fetch_add(1, Ordering::Relaxed); }
                    }
                }
            });
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_bits_are_found_in_every_pattern() {
        let mut v = vec![0u64; BLOCK];
        for p in 0..PATTERNS {
            fill(&mut v, 3 * BLOCK, p, 2);
            assert_eq!(check(&v, 3 * BLOCK, p, 2), (0, 0));
            v[100] ^= 1 << 9;
            v[BLOCK - 1] ^= 1 << 40;
            assert_eq!(check(&v, 3 * BLOCK, p, 2), (2, 1 << 9 | 1 << 40));
        }
    }

    #[test]
    fn windows_keeps_a_reserve() {
        let gb = 1u64 << 30;
        assert_eq!(room(20 * gb, 32 * gb), 20 * gb - 32 * gb / 10);
        assert_eq!(room(gb, 8 * gb), 0);
    }
}
