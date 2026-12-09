//! The warm pass's exclusion set must not hold the shader file whole: on a PC
//! with a large PSO cache that read is a commit spike of the file's size
//! (`crate::shader_warm` starts on low-RAM PCs too).
use super::registration_tests::TestDir;
use super::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::io::Write;

/// The test binary's allocator: the system's, with the bytes live and their
/// peak counted on a thread that asks for it ([`peak_of`]) and on no other.
struct PeakOnThisThread;

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static LIVE: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
}

fn count(bytes: isize) {
    // `try_with`: a thread's locals may already be gone while it ends.
    let _ = COUNTING.try_with(|on| {
        if on.get() {
            let live = LIVE.with(|l| {
                l.set(l.get() + bytes);
                l.get()
            });
            PEAK.with(|p| p.set(p.get().max(live)));
        }
    });
}

// SAFETY: every call goes to `System` unchanged; only thread-local counters
// are kept beside it, and they never allocate.
unsafe impl GlobalAlloc for PeakOnThisThread {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let at = unsafe { System.alloc(layout) };
        if !at.is_null() {
            count(layout.size() as isize);
        }
        at
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let at = unsafe { System.alloc_zeroed(layout) };
        if !at.is_null() {
            count(layout.size() as isize);
        }
        at
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        count(-(layout.size() as isize));
        // SAFETY: the caller's contract, passed on.
        unsafe { System.dealloc(at, layout) };
    }

    unsafe fn realloc(&self, at: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // SAFETY: the caller's contract, passed on.
        let moved = unsafe { System.realloc(at, layout, new_size) };
        if !moved.is_null() {
            count(new_size as isize - layout.size() as isize);
        }
        moved
    }
}

#[global_allocator]
static HEAP: PeakOnThisThread = PeakOnThisThread;

/// The most bytes `run` held allocated at once on this thread, beyond what
/// was live when it began; and its result.
fn peak_of<T>(run: impl FnOnce() -> T) -> (usize, T) {
    LIVE.with(|l| l.set(0));
    PEAK.with(|p| p.set(0));
    COUNTING.with(|on| on.set(true));
    let out = run();
    COUNTING.with(|on| on.set(false));
    (PEAK.with(Cell::get).max(0) as usize, out)
}

/// A shader file of `count` containers of `size` bytes, each its own, and a
/// torn last record as an interrupted append leaves it (not listed).
fn write_shader_file(path: &Path, count: usize, size: usize) {
    let mut file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    file.write_all(SHADERS_TAG).unwrap();
    let mut container = vec![0xA5u8; size];
    for i in 0..count {
        container[..8].copy_from_slice(&(i as u64).to_le_bytes());
        file.write_all(&(size as u32).to_le_bytes()).unwrap();
        file.write_all(&container).unwrap();
    }
    file.write_all(&(size as u32).to_le_bytes()).unwrap();
    file.write_all(&container[..size / 2]).unwrap();
}

#[test]
fn the_listed_containers_are_streamed_not_read_whole() {
    const COUNT: usize = 1024;
    let mut peaks = Vec::new();
    // The same number of containers, 8 times the bytes: what the listing
    // keeps is the same, so its peak must not follow the file's size.
    for size in [8 * 1024, 64 * 1024] {
        let dir = TestDir::new();
        let path = dir.0.join(SHADERS_FILE);
        write_shader_file(&path, COUNT, size);
        let file_len = std::fs::metadata(&path).unwrap().len() as usize;

        let (peak, listed) = peak_of(|| listed_containers_in(&path));

        // The read buffer and the set of hashes: a small part of the file.
        assert!(
            peak < 2 << 20,
            "peak {peak} bytes for a {file_len}-byte file"
        );
        let mut whole = HashSet::new();
        let complete = visit_shaders(&std::fs::read(&path).unwrap(), |full, _| {
            whole.insert(full);
        });
        assert_eq!(complete as usize, SHADERS_TAG.len() + COUNT * (4 + size));
        assert_eq!(listed.len(), COUNT);
        assert_eq!(
            listed, whole,
            "the streamed hashes match a whole-file read's"
        );
        peaks.push((file_len, peak));
    }
    let [(small_len, small), (big_len, big)] = peaks[..] else {
        unreachable!()
    };
    assert!(big_len > 64 << 20 && big_len > 7 * small_len);
    assert!(
        big <= small + (64 << 10),
        "peak {small} bytes for {small_len}, {big} for {big_len}: it grows with the file"
    );
}

#[test]
fn a_missing_shader_file_lists_nothing() {
    let dir = TestDir::new();
    assert!(listed_containers_in(&dir.0.join(SHADERS_FILE)).is_empty());
}
