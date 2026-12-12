//! Temporary worker placement for native NVIDIA preload on two unequal L3s.
//! An empty plan leaves all slots to the scheduler.

use std::ptr::null_mut;
use std::sync::OnceLock;
use windows_sys::Win32::System::Threading::{
    GetActiveProcessorGroupCount, GetCurrentProcess, GetCurrentThread, GetProcessAffinityMask,
    GetProcessDefaultCpuSets, GetThreadSelectedCpuSets, SetThreadAffinityMask,
};

struct SpareCores {
    system: usize,
    cpus: usize,
}

static SPARE: OnceLock<SpareCores> = OnceLock::new();

/// Records one logical processor per spare physical core from title placement.
/// Called once before any workers start. A changed process mask cancels placement.
pub fn set_preload_cores(system: usize, cpus: usize) {
    let _ = SPARE.set(SpareCores { system, cpus });
}

fn placement(mut cpus: usize, workers: usize) -> Vec<usize> {
    if workers > cpus.count_ones() as usize {
        return Vec::new();
    }
    (0..workers)
        .map(|_| {
            let cpu = cpus & cpus.wrapping_neg();
            cpus ^= cpu;
            cpu
        })
        .collect()
}

fn unrestricted_process(system_at_start: usize) -> bool {
    let (mut process, mut system, mut sets) = (0, 0, 0);
    // SAFETY: the current-process pseudo handle needs no close. Both masks
    // and the required ID count are writable, the zero-capacity query reads no IDs.
    unsafe {
        let handle = GetCurrentProcess();
        if GetActiveProcessorGroupCount() != 1
            || GetProcessAffinityMask(handle, &mut process, &mut system) == 0
            || process != system
            || system != system_at_start
            || GetProcessDefaultCpuSets(handle, null_mut(), 0, &mut sets) == 0
            || sets != 0
        {
            return false;
        }
    }
    true
}

/// Computes placement once for the startup pool, before spawning any workers.
pub(super) fn plan(workers: usize) -> Vec<usize> {
    let Some(spare) = SPARE.get() else { return Vec::new() };
    if crate::host::on_wine()
        || !crate::host::host().is_some_and(|h| h.is_discrete_nvidia())
        || !unrestricted_process(spare.system)
    {
        return Vec::new();
    }
    placement(spare.cpus, workers)
}

/// Checks the newly spawned worker's own CPU sets before taking work.
pub(super) fn unrestricted_thread() -> bool {
    let mut sets = 0;
    // SAFETY: current-thread pseudo handle and a writable count for a zero-capacity query.
    unsafe {
        GetThreadSelectedCpuSets(GetCurrentThread(), null_mut(), 0, &mut sets) != 0 && sets == 0
    }
}

struct AffinityGuard<F: Fn(usize) -> usize> {
    set: F,
    previous: usize,
    process_mask: fn() -> usize,
}

impl<F: Fn(usize) -> usize> Drop for AffinityGuard<F> {
    fn drop(&mut self) {
        if (self.set)(self.previous) == 0 {
            // A narrower process mask may have invalidated the previous mask.
            // Keep any still-allowed part of the original thread restriction.
            let allowed = (self.process_mask)();
            if allowed != 0 {
                let overlap = self.previous & allowed;
                (self.set)(if overlap == 0 { allowed } else { overlap });
            }
        }
    }
}

fn process_mask() -> usize {
    let (mut allowed, mut system) = (0, 0);
    // SAFETY: current process pseudo handle and two writable masks.
    if unsafe { GetProcessAffinityMask(GetCurrentProcess(), &mut allowed, &mut system) } == 0 {
        return 0;
    }
    allowed
}

fn enter(
    cpu: usize,
    warming: bool,
    asked: u64,
    process_mask: fn() -> usize,
    set: impl Fn(usize) -> usize,
) -> Option<impl Drop> {
    if !warming || asked != u64::MAX {
        return None;
    }
    let previous = set(cpu);
    if previous == 0 {
        return None;
    }
    Some(AffinityGuard { set, previous, process_mask })
}

/// Pins just the current background compile. Capturing the raw pseudo handle
/// keeps the guard on this thread, including when the compile unwinds.
pub(super) fn pin(cpu: usize, warming: bool, asked: u64) -> Option<impl Drop> {
    // SAFETY: this pseudo handle is valid on the calling thread and needs no close.
    let thread = unsafe { GetCurrentThread() };
    enter(cpu, warming, asked, process_mask, move |mask| {
        // SAFETY: thread is the calling worker and no pointers are passed for the mask.
        unsafe { SetThreadAffinityMask(thread, mask) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn only_a_pool_that_fits_gets_spare_processors() {
        let spare = 0x5555_0000;
        assert_eq!(
            placement(spare, 8),
            [1, 4, 16, 64, 256, 1024, 4096, 16384].map(|cpu| cpu << 16)
        );
        assert_eq!(placement(spare, 3), [1 << 16, 1 << 18, 1 << 20]);
        for workers in [9, 12, 16, 24] {
            assert!(placement(spare, workers).is_empty());
        }
        assert!(placement(0, 1).is_empty());
    }

    #[test]
    fn restore_retries_with_the_current_process_mask_after_a_restriction() {
        let current = Cell::new(0xff);
        let set = |mask| {
            if mask == 0xff { 0 } else { current.replace(mask) }
        };
        drop(enter(4, true, u64::MAX, || 0x0f, set).unwrap());
        assert_eq!(current.get(), 0x0f);
    }

    #[test]
    fn restored_after_normal_exit_early_return_and_unwind() {
        let current = Cell::new(0x55);
        let work = |fail| -> Result<(), ()> {
            let _guard = enter(4, true, u64::MAX, || unreachable!(), |m| current.replace(m)).unwrap();
            assert_eq!(current.get(), 4);
            if fail {
                return Err(());
            }
            Ok(())
        };
        assert_eq!(work(false), Ok(()));
        assert_eq!(current.get(), 0x55);
        assert_eq!(work(true), Err(()));
        assert_eq!(current.get(), 0x55);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = enter(4, true, u64::MAX, || unreachable!(), |m| current.replace(m)).unwrap();
            panic!("compile unwound");
        }));
        assert!(result.is_err());
        assert_eq!(current.get(), 0x55);
    }

    #[test]
    fn no_calls_for_draws_or_after_warmup_and_no_restore_on_failure() {
        let calls = Cell::new(0);
        let fail = |mask| {
            assert_eq!(mask, 4);
            calls.set(calls.get() + 1);
            0
        };
        assert!(enter(4, true, 0, || unreachable!(), fail).is_none());
        assert!(enter(4, false, u64::MAX, || unreachable!(), fail).is_none());
        assert_eq!(calls.get(), 0);
        assert!(enter(4, true, u64::MAX, || unreachable!(), fail).is_none());
        assert_eq!(calls.get(), 1);
    }
}
