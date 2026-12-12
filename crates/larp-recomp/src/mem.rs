//! Clean-room Rust replacement of the title's Heap 0 / Heap 2 GPU resource
//! memory allocator & deallocator (`game_scarlett_master.exe` 1.0.2.1):
//!
//! - `vic_AllocResourceMemoryFromHeap0or2` (`+0x2474690`, 61 B)
//! - `vic_FreeResourceMemoryFromHeap0or2` (`+0x1086b0`, 61 B)
//!
//! The replacements forward each call to the title's underlying per-heap
//! allocator/freer and bump atomic counters (`STATS.mem_allocs` /
//! `STATS.mem_frees`) for diagnostics. This provides a concrete consumer
//! of the detour infrastructure with measurable output.

use std::sync::atomic::{AtomicUsize, Ordering::{Relaxed, Release}};

use super::{FunctionTarget, RecompStatus, STATS};

// ---------------------------------------------------------------------------
// Image offsets & verified prologue signatures (game_scarlett_master.exe 1.0.2.1).

pub const ALLOC_HEAP0OR2_RVA: usize = 0x247_4690;
pub const FREE_HEAP0OR2_RVA: usize = 0x10_86b0;

const ALLOC_HEAP2_WC_RVA: usize = 0x221_ad20;
const ALLOC_HEAP0_CACHED_RVA: usize = 0x247_46d0;

const CHECK_SPECIAL_POOL_RVA: usize = 0x247_2e80;
const FREE_HEAP2_WC_RVA: usize = 0x247_2ef0;
const FREE_HEAP0_CACHED_RVA: usize = 0x0bf_ae70;

pub(crate) const ALLOC_HEAP0OR2_PROLOGUE: &[u8] = &[
    0x4d, 0x85, 0xc0, 0x74, 0x2d, 0xf6, 0xc1, 0x01, 0x74, 0x18, 0x49, 0x83,
    0xc0, 0x7f, 0xb8, 0x80, 0x00, 0x00, 0x00, 0x49, 0x83, 0xe0, 0x80, 0x49,
];

pub(crate) const FREE_HEAP0OR2_PROLOGUE: &[u8] = &[
    0x56, 0x53, 0x48, 0x83, 0xec, 0x28, 0x89, 0xcb, 0x48, 0x89, 0xd1, 0x48,
    0x89, 0xd6, 0xe8, 0xbd, 0xa7, 0x36, 0x02, 0x84, 0xc0, 0x74, 0x07, 0x48,
];

type HeapAllocFn = unsafe extern "win64" fn(u64, u64) -> *mut u8;
type CheckSpecialFn = unsafe extern "win64" fn(*mut u8) -> u8;
type HeapFreeFn = unsafe extern "win64" fn(*mut u8);

static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);

/// Pure calculation of `(effective_size, effective_align)` matching
/// `vic_AllocResourceMemoryFromHeap0or2` bit-for-bit.
#[inline(always)]
pub(crate) fn effective_size_align(cpu_access: u64, size: u64, align: u64) -> (u64, u64) {
    if (cpu_access & 1) != 0 {
        let eff_size = size.wrapping_add(0x7f) & !0x7fu64;
        let eff_align = if align < 0x81 { 0x80 } else { align };
        (eff_size, eff_align)
    } else {
        (size, align)
    }
}

/// Replacement for `vic_AllocResourceMemoryFromHeap0or2` (`+0x2474690`).
/// Forwards to the title's per-heap allocator and bumps `STATS.mem_allocs`.
unsafe extern "win64" fn recomp_alloc_heap0or2(
    cpu_access: u64,
    heap_bits: u8,
    size: u64,
    align: u64,
) -> *mut u8 {
    if size == 0 {
        return std::ptr::null_mut();
    }
    let (eff_size, eff_align) = effective_size_align(cpu_access, size, align);
    let base = IMAGE_BASE.load(Relaxed);
    // SAFETY: `IMAGE_BASE` is published before detours are installed; targets
    // verified against `game_scarlett_master.exe` 1.0.2.1.
    let ptr = unsafe {
        let alloc_fn: HeapAllocFn = if heap_bits <= 1 {
            std::mem::transmute::<usize, HeapAllocFn>(base + ALLOC_HEAP2_WC_RVA)
        } else {
            std::mem::transmute::<usize, HeapAllocFn>(base + ALLOC_HEAP0_CACHED_RVA)
        };
        alloc_fn(eff_size, eff_align)
    };
    if !ptr.is_null() {
        STATS.mem_allocs.fetch_add(1, Relaxed);
    }
    ptr
}

/// Replacement for `vic_FreeResourceMemoryFromHeap0or2` (`+0x1086b0`).
/// Forwards to the title's per-heap freer and bumps `STATS.mem_frees`.
unsafe extern "win64" fn recomp_free_heap0or2(heap_bits: u8, ptr: *mut u8) {
    let base = IMAGE_BASE.load(Relaxed);
    // SAFETY: verified against `FUN_1401086b0`.
    unsafe {
        let check: CheckSpecialFn = std::mem::transmute(base + CHECK_SPECIAL_POOL_RVA);
        if check(ptr) != 0 {
            return;
        }
        STATS.mem_frees.fetch_add(1, Relaxed);
        let free_fn: HeapFreeFn = if heap_bits <= 1 {
            std::mem::transmute::<usize, HeapFreeFn>(base + FREE_HEAP2_WC_RVA)
        } else {
            std::mem::transmute::<usize, HeapFreeFn>(base + FREE_HEAP0_CACHED_RVA)
        };
        free_fn(ptr);
    }
}

/// Installs both Heap 0/2 resource allocator & deallocator detours atomically.
/// Both prologues are verified and both stubs are pre-allocated before either
/// entry point is patched. If any step fails, neither is modified.
///
/// # Safety
/// The title image of `size` bytes at `base` stays mapped and no thread runs
/// its code yet.
#[cfg(windows)]
pub(crate) unsafe fn install(
    base: usize,
    size: usize,
    pool: &mut super::DetourPool,
) -> bool {
    let targets = [
        FunctionTarget {
            name: "vic_AllocResourceMemoryFromHeap0or2",
            offset: ALLOC_HEAP0OR2_RVA,
            prologue: ALLOC_HEAP0OR2_PROLOGUE,
            replacement: recomp_alloc_heap0or2 as *const () as usize,
        },
        FunctionTarget {
            name: "vic_FreeResourceMemoryFromHeap0or2",
            offset: FREE_HEAP0OR2_RVA,
            prologue: FREE_HEAP0OR2_PROLOGUE,
            replacement: recomp_free_heap0or2 as *const () as usize,
        },
    ];

    // Phase 1: verify ALL prologues before touching any code.
    for target in &targets {
        // SAFETY: delegated to caller.
        let check = unsafe { super::verify_target(base, size, target) };
        if check != RecompStatus::Done {
            tracing::warn!(
                func = target.name,
                offset = format_args!("{:#x}", target.offset),
                ?check,
                "surgical recomp [mem]: target did not verify"
            );
            return false;
        }
    }

    // Phase 2: pre-allocate ALL stubs before patching.
    let mut stubs = Vec::new();
    for target in &targets {
        let Some(stub_addr) = pool.emit_tail_jump(target.replacement) else {
            tracing::warn!(func = target.name, "surgical recomp [mem]: no room in detour pool");
            return false;
        };
        let at = base + target.offset;
        let Some(jump) = super::encode_jmp_rel32(at, stub_addr) else {
            tracing::warn!(func = target.name, "surgical recomp [mem]: stub out of rel32 reach");
            return false;
        };
        stubs.push((at, jump));
    }

    // Phase 3: publish base address, then patch both entries.
    IMAGE_BASE.store(base, Release);

    // Save original bytes for rollback.
    let mut originals: Vec<Vec<u8>> = Vec::new();
    for (at, jump) in &stubs {
        let mut orig = vec![0u8; jump.len()];
        // SAFETY: verified readable in phase 1, no thread running.
        unsafe { std::ptr::copy_nonoverlapping(*at as *const u8, orig.as_mut_ptr(), jump.len()) };
        originals.push(orig);
    }

    // Phase 3b: patch all entries, rolling back on failure.
    for (i, (at, jump)) in stubs.iter().enumerate() {
        // SAFETY: verified in phase 1, stubs allocated in phase 2, no thread running.
        match unsafe { super::write_code_bytes(*at, jump) } {
            Ok(()) => {
                tracing::info!(
                    func = targets[i].name,
                    offset = format_args!("{:#x}", targets[i].offset),
                    "surgical recomp [mem]: replaced"
                );
            }
            Err(e) => {
                let bytes_written = matches!(e, super::WriteError::AfterWrite(_));
                let why = match e { super::WriteError::BeforeWrite(s) | super::WriteError::AfterWrite(s) => s };
                tracing::warn!(func = targets[i].name, why, "surgical recomp [mem]: write_code_bytes failed — rolling back");
                let rollback_end = if bytes_written { i + 1 } else { i };
                for j in 0..rollback_end {
                    let (rollback_at, _) = &stubs[j];
                    // SAFETY: restoring verified original bytes.
                    let _ = unsafe { super::write_code_bytes(*rollback_at, &originals[j]) };
                }
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
#[allow(clippy::unusual_byte_groupings)]
mod tests {
    use super::*;

    #[test]
    fn effective_size_align_matches_title_logic() {
        // cpu_access bit 0 clear (0 = GPU-only, 2 = CPU-read): unchanged.
        assert_eq!(effective_size_align(0, 100, 16), (100, 16));
        assert_eq!(effective_size_align(2, 100, 16), (100, 16));
        assert_eq!(effective_size_align(0, 4096, 4096), (4096, 4096));
        // cpu_access bit 0 set (1 = CPU-write, 3 = CPU-RW): size rounded to 128, align >= 128 if < 129.
        assert_eq!(effective_size_align(1, 1, 16), (128, 128));
        assert_eq!(effective_size_align(1, 128, 128), (128, 128));
        assert_eq!(effective_size_align(1, 129, 256), (256, 256));
        assert_eq!(effective_size_align(3, 500, 64), (512, 128));
    }
}
