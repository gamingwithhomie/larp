use std::cell::RefCell;
use std::fs;

use windows::Win32::Foundation::{E_ABORT, E_INVALIDARG};

use super::*;

const PSO: &str = "0123456789abcdef0123456789abcdef";
const A: WindowsIdentity = WindowsIdentity {
    adapter: [0xA1; 32],
    driver: 10,
    pix: false,
};
const BLOB_A: &[u8] = b"driver blob made by A";
const BLOB_B: &[u8] = b"driver blob made by B";

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        // The clock alone is not enough: tests that start on other threads
        // in the same tick got one folder, and the first to end deleted it
        // under the others (a blob read back as compiled). The count makes
        // each name this process's own.
        static MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../target")
            .join(format!("larp-pso-test-{}-{nonce}-{seq}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Tests run on many threads, and each `Scratch` has to be its own: two
/// tests that start in the same clock tick must not share (and then delete)
/// one folder.
#[test]
fn scratch_folders_made_at_once_on_many_threads_are_all_different() {
    const THREADS: usize = 16;
    for _ in 0..50 {
        let start = std::sync::Barrier::new(THREADS);
        let paths: Vec<PathBuf> = std::thread::scope(|s| {
            let made: Vec<_> = (0..THREADS)
                .map(|_| {
                    s.spawn(|| {
                        start.wait();
                        let scratch = Scratch::new();
                        let path = scratch.0.clone();
                        std::mem::forget(scratch);
                        path
                    })
                })
                .collect();
            made.into_iter().map(|t| t.join().unwrap()).collect()
        });
        let mut unique = paths.clone();
        unique.sort();
        unique.dedup();
        for path in &unique {
            let _ = fs::remove_dir_all(path);
        }
        assert_eq!(unique.len(), paths.len(), "two scratch folders got one name");
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Call<T> {
    Accepted(T),
    Rejected(T),
    Compiled,
}

#[derive(Default)]
struct Driver(RefCell<Vec<Call<Vec<u8>>>>);

impl Driver {
    fn request(&self, store: &Store, own: &[u8], warmup: bool) -> bool {
        let (result, skipped) = unless_on_disk(warmup, || {
            pipeline_in(
                Some(store),
                PSO,
                "graphics",
                |cached| {
                    let mut calls = self.0.borrow_mut();
                    match cached {
                        Some(cached) if cached == own => {
                            calls.push(Call::Accepted(cached.to_vec()))
                        }
                        Some(cached) => {
                            calls.push(Call::Rejected(cached.to_vec()));
                            return Err(E_INVALIDARG.into());
                        }
                        None => calls.push(Call::Compiled),
                    }
                    Ok(Arc::<[u8]>::from(own))
                },
                |pso| Ok(pso.clone()),
            )
        });
        if skipped {
            assert_eq!(result.unwrap_err().code(), E_ABORT);
        } else {
            assert_eq!(&*result.unwrap(), own);
        }
        skipped
    }

    fn assert_calls(&self, expected: &[Call<&[u8]>]) {
        let calls = self.0.take();
        let actual: Vec<_> = calls
            .iter()
            .map(|call| match call {
                Call::Accepted(blob) => Call::Accepted(blob.as_slice()),
                Call::Rejected(blob) => Call::Rejected(blob.as_slice()),
                Call::Compiled => Call::Compiled,
            })
            .collect();
        assert_eq!(actual, expected);
    }
}

/// The in-process retention cap tests give their stores: the default's,
/// whatever `LARP_PIPELINE_BLOBS_MEMORY_MB` says in the environment.
const CAP: u64 = RETAINED_MB_DEFAULT << 20;

fn disk(root: &Path, identity: WindowsIdentity) -> Store {
    Store::new(root, Scope::NativeWindows(Some(identity)), CAP)
}

fn entry(store: &Store) -> PathBuf {
    path_of(store.entries.as_deref().unwrap(), PSO)
}

/// How long the writer may take to finish a store's entries before the
/// test calls it hung. Only a guard against a hang: the writer is one
/// thread below normal priority behind every test's entries, which a
/// loaded runner has taken more than 5 s to reach, so no test asserts how
/// soon an entry is written.
const HANG_GUARD: Duration = Duration::from_secs(120);

/// Waits until the writer has finished with every entry `store` gave it
/// (it takes each off `store.pending` once written, or once its write
/// failed), then asserts that the entry on disk is `blob`.
fn await_persistence(store: &Store, blob: &[u8]) {
    let path = entry(store);
    let began = Instant::now();
    while !store.pending.lock().unwrap().is_empty() {
        assert!(
            began.elapsed() < HANG_GUARD,
            "the writer still had {path:?} after {HANG_GUARD:?}"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let bytes = [header(blob).as_slice(), blob].concat();
    assert!(
        fs::read(&path).is_ok_and(|actual| actual == bytes),
        "entry did not reach disk: {path:?}"
    );
}

#[test]
fn resident_warmup_materializes_a_graphics_blob_that_default_warmup_skips() {
    use super::super::make::Pending;

    let scratch = Scratch::new();
    let driver = Driver::default();
    let first_run = disk(&scratch.0, A);
    assert!(!driver.request(&first_run, BLOB_A, true));
    driver.assert_calls(&[Call::Compiled]);
    await_persistence(&first_run, BLOB_A);
    drop(first_run);

    let store = disk(&scratch.0, A);
    let default = Pending::new(Vec::new(), None);
    assert!(driver.request(&store, BLOB_A, default.needs_blob_only(false)));
    driver.assert_calls(&[]);
    assert!(default.release_if_unasked(false));

    let resident = Pending::new(Vec::new(), None);
    assert!(!driver.request(&store, BLOB_A, resident.needs_blob_only(true)));
    driver.assert_calls(&[Call::Accepted(BLOB_A)]);
    assert!(!resident.release_if_unasked(true));
}

fn a_b_a(identity_b: WindowsIdentity) {
    let scratch = Scratch::new();
    let driver = Driver::default();

    let a = disk(&scratch.0, A);
    assert!(
        !driver.request(&a, BLOB_A, true),
        "A's initial warmup must miss"
    );
    driver.assert_calls(&[Call::Compiled]);
    await_persistence(&a, BLOB_A);
    drop(a);

    let b = disk(&scratch.0, identity_b);
    assert!(
        !b.on_disk(PSO),
        "A's on-disk blob must not be a warmup hit for B"
    );
    assert!(!driver.request(&b, BLOB_B, true));
    driver.assert_calls(&[Call::Compiled]);
    await_persistence(&b, BLOB_B);
    drop(b);

    // Reopen with empty in-memory queues. Both entries must survive on disk.
    let a = disk(&scratch.0, A);
    let b = disk(&scratch.0, identity_b);
    for (store, blob) in [(&a, BLOB_A), (&b, BLOB_B)] {
        assert!(
            driver.request(store, blob, true),
            "warmup must find this configuration's file"
        );
        driver.assert_calls(&[]);
        assert!(!driver.request(store, blob, false));
        driver.assert_calls(&[Call::Accepted(blob)]);
    }
}

#[test]
fn adapter_change_preserves_both_blob_sets() {
    a_b_a(WindowsIdentity {
        adapter: [0xB2; 32],
        ..A
    });
}

#[test]
fn driver_change_preserves_both_blob_sets() {
    a_b_a(WindowsIdentity { driver: 20, ..A });
}

#[test]
fn pix_change_preserves_both_blob_sets() {
    a_b_a(WindowsIdentity { pix: true, ..A });
}

#[test]
fn legacy_windows_blobs_are_ignored_and_incomplete_identity_reuses_only_memory() {
    let scratch = Scratch::new();
    let driver = Driver::default();
    let legacy_blobs = [
        ("blobs", b"legacy default blob".as_slice()),
        ("blobs-pix", b"legacy PIX blob".as_slice()),
    ];
    for (folder, blob) in legacy_blobs {
        write(&scratch.0.join(folder), PSO, blob, false);
    }

    let memory = Store::new(&scratch.0, Scope::NativeWindows(None), CAP);
    assert!(memory.entries.is_none());
    assert!(!driver.request(&memory, BLOB_A, true));
    driver.assert_calls(&[Call::Compiled]);
    assert!(driver.request(&memory, BLOB_A, true));
    assert!(!driver.request(&memory, BLOB_A, false));
    driver.assert_calls(&[Call::Accepted(BLOB_A)]);
    drop(memory);

    let next_process = Store::new(&scratch.0, Scope::NativeWindows(None), CAP);
    assert!(!next_process.on_disk(PSO));
    assert_eq!(
        fs::read_dir(&scratch.0).unwrap().count(),
        legacy_blobs.len()
    );
    assert!(!driver.request(&next_process, BLOB_B, false));
    driver.assert_calls(&[Call::Compiled]);

    for pix in [false, true] {
        let store = disk(&scratch.0, WindowsIdentity { pix, ..A });
        assert!(!driver.request(&store, BLOB_A, true));
        driver.assert_calls(&[Call::Compiled]);
        await_persistence(&store, BLOB_A);
    }
    for (folder, blob) in legacy_blobs {
        assert_eq!(
            fs::read(path_of(&scratch.0.join(folder), PSO)).unwrap(),
            [header(blob).as_slice(), blob].concat()
        );
    }
}

#[test]
fn corrupt_or_refused_blob_is_repaired_once_and_other_scope_stays_warm() {
    let scratch = Scratch::new();
    let driver = Driver::default();
    let identity_b = WindowsIdentity { driver: 20, ..A };
    for (identity, blob) in [(A, BLOB_A), (identity_b, BLOB_B)] {
        let store = disk(&scratch.0, identity);
        driver.request(&store, blob, false);
        driver.assert_calls(&[Call::Compiled]);
        await_persistence(&store, blob);
    }

    let a = disk(&scratch.0, A);
    let path = entry(&a);
    let mut broken = fs::read(&path).unwrap();
    broken[HEADER] ^= 1;
    fs::write(&path, broken).unwrap();
    assert!(
        a.on_disk(PSO),
        "prewarm stat still sees a file of the expected size"
    );
    driver.request(&a, BLOB_A, false);
    driver.assert_calls(&[Call::Compiled]); // The failed checksum stopped the driver call.
    await_persistence(&a, BLOB_A);
    drop(a);

    let a = disk(&scratch.0, A);
    driver.request(&a, BLOB_A, false);
    driver.assert_calls(&[Call::Accepted(BLOB_A)]);

    let incompatible = b"intact blob the test driver will reject";
    write(a.entries.as_deref().unwrap(), PSO, incompatible, true);
    driver.request(&a, BLOB_A, false);
    driver.assert_calls(&[Call::Rejected(incompatible), Call::Compiled]);
    await_persistence(&a, BLOB_A);
    drop(a);

    let a = disk(&scratch.0, A);
    let b = disk(&scratch.0, identity_b);
    driver.request(&a, BLOB_A, false);
    driver.request(&b, BLOB_B, false);
    driver.assert_calls(&[Call::Accepted(BLOB_A), Call::Accepted(BLOB_B)]);
}

#[test]
fn wine_preserves_existing_blob_paths_and_reads() {
    let scratch = Scratch::new();
    let driver = Driver::default();
    let build = "0123456789abcdef";
    for (pix, vkd3d, folder) in [
        (false, None, "blobs"),
        (false, Some(build), "blobs-0123456789abcdef"),
        (true, Some(build), "blobs-pix"),
    ] {
        let legacy = scratch.0.join(folder);
        write(&legacy, PSO, BLOB_A, false);
        let store = Store::new(&scratch.0, Scope::Wine { pix, vkd3d }, CAP);
        assert_eq!(store.entries.as_deref(), Some(legacy.as_path()));
        assert!(driver.request(&store, BLOB_A, true));
        driver.assert_calls(&[]);
        driver.request(&store, BLOB_A, false);
        driver.assert_calls(&[Call::Accepted(BLOB_A)]);
    }
}

fn retained_names(retained: &Retained) -> Vec<&str> {
    retained.order.iter().map(|(name, _)| name.as_str()).collect()
}

/// The ledger matches the map: the same names, and bytes the sum of both.
fn assert_ledger(map: &HashMap<String, Arc<[u8]>>, retained: &Retained) {
    let mut names = retained_names(retained);
    names.sort_unstable();
    let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(names, keys);
    let ledger: u64 = retained.order.iter().map(|(_, len)| *len as u64).sum();
    let held: u64 = map.values().map(|blob| blob.len() as u64).sum();
    assert_eq!(retained.bytes, ledger);
    assert_eq!(retained.bytes, held);
}

fn blob(len: usize) -> Arc<[u8]> {
    vec![0xAB; len].into()
}

#[test]
fn retained_blobs_evict_oldest_first_within_the_cap() {
    let (mut map, mut retained) = (HashMap::new(), Retained::default());
    retain(&mut map, &mut retained, "a", blob(4), 10);
    retain(&mut map, &mut retained, "b", blob(4), 10);
    assert_eq!(retained_names(&retained), ["a", "b"]);
    assert_eq!(retained.bytes, 8);
    retain(&mut map, &mut retained, "c", blob(4), 10);
    assert_eq!(retained_names(&retained), ["b", "c"]);
    assert!(!map.contains_key("a"));
    assert_ledger(&map, &retained);
    // Exactly at the cap stays.
    retain(&mut map, &mut retained, "d", blob(2), 10);
    assert_eq!(retained_names(&retained), ["b", "c", "d"]);
    assert_eq!(retained.bytes, 10);
    // One that needs two evicted.
    retain(&mut map, &mut retained, "e", blob(7), 10);
    assert_eq!(retained_names(&retained), ["d", "e"]);
    assert_eq!(retained.bytes, 9);
    assert_ledger(&map, &retained);
}

#[test]
fn a_retained_blob_replaced_is_counted_once_and_as_the_newest() {
    let (mut map, mut retained) = (HashMap::new(), Retained::default());
    retain(&mut map, &mut retained, "a", blob(4), 10);
    retain(&mut map, &mut retained, "b", blob(4), 10);
    let replacement = blob(3);
    retain(&mut map, &mut retained, "a", replacement.clone(), 10);
    assert_eq!(retained_names(&retained), ["b", "a"]);
    assert_eq!(retained.bytes, 7);
    assert!(Arc::ptr_eq(&map["a"], &replacement));
    assert_ledger(&map, &retained);
    // The oldest is now "b", not the replaced "a".
    retain(&mut map, &mut retained, "c", blob(4), 10);
    assert_eq!(retained_names(&retained), ["a", "c"]);
    assert_ledger(&map, &retained);
    // The same name again and again never drifts.
    for len in [1, 5, 2, 6] {
        retain(&mut map, &mut retained, "c", blob(len), 10);
        assert_ledger(&map, &retained);
    }
    assert_eq!(retained_names(&retained), ["a", "c"]);
    assert_eq!(retained.bytes, 9);
}

#[test]
fn a_blob_over_the_cap_is_not_retained_and_drops_the_one_it_replaces() {
    let (mut map, mut retained) = (HashMap::new(), Retained::default());
    retain(&mut map, &mut retained, "a", blob(4), 10);
    retain(&mut map, &mut retained, "big", blob(11), 10);
    assert_eq!(retained_names(&retained), ["a"]);
    assert!(!map.contains_key("big"));
    // A refused blob's replacement too large: the refused one goes as well.
    retain(&mut map, &mut retained, "a", blob(11), 10);
    assert!(map.is_empty());
    assert_eq!(retained.bytes, 0);
    assert_ledger(&map, &retained);
}

#[test]
fn a_cap_of_zero_retains_nothing() {
    let (mut map, mut retained) = (HashMap::new(), Retained::default());
    retain(&mut map, &mut retained, "a", blob(4), 0);
    retain(&mut map, &mut retained, "empty", blob(0), 0);
    assert!(map.is_empty());
    assert!(retained.order.is_empty());
    assert_eq!(retained.bytes, 0);
}

/// The cap a store is given is the one it keeps to, whatever the
/// environment says (`retained_cap_now` is read only for the run's store):
/// with 0, a store without a folder reuses nothing, and with room, the same
/// store reuses its blob.
#[test]
fn a_process_store_keeps_to_the_cap_it_is_given() {
    let scratch = Scratch::new();
    let driver = Driver::default();
    let none = Store::new(&scratch.0, Scope::NativeWindows(None), 0);
    assert!(none.entries.is_none());
    for _ in 0..2 {
        assert!(!driver.request(&none, BLOB_A, true), "nothing retained to pass over for");
        driver.assert_calls(&[Call::Compiled]);
        assert!(!none.on_disk(PSO));
    }
    assert!(none.pending.lock().unwrap().is_empty());

    let room = Store::new(&scratch.0, Scope::NativeWindows(None), BLOB_A.len() as u64);
    assert!(!driver.request(&room, BLOB_A, true));
    driver.assert_calls(&[Call::Compiled]);
    assert!(room.on_disk(PSO));
    assert!(driver.request(&room, BLOB_A, true), "retained: passed over");
    assert!(!driver.request(&room, BLOB_A, false));
    driver.assert_calls(&[Call::Accepted(BLOB_A)]);
}

#[test]
fn retained_cap_reads_megabytes_with_a_default() {
    assert_eq!(retained_cap(None), RETAINED_MB_DEFAULT << 20);
    assert_eq!(retained_cap(Some("not a number")), RETAINED_MB_DEFAULT << 20);
    assert_eq!(retained_cap(Some(" 16 ")), 16 << 20);
    assert_eq!(retained_cap(Some("0")), 0);
    assert_eq!(retained_cap(Some(&u64::MAX.to_string())), u64::MAX);
}

#[test]
fn pipeline_blobs_switch_turns_off_only_on_zero_or_off() {
    assert!(blobs_switch(None));
    assert!(blobs_switch(Some("1")));
    assert!(blobs_switch(Some("")));
    assert!(!blobs_switch(Some("0")));
    assert!(!blobs_switch(Some(" 0 ")));
    assert!(!blobs_switch(Some("OFF")));
}

/// The only user of [`in_play`] among the tests, so no other test writes
/// these counters.
#[test]
fn in_play_splits_creations_from_their_blob_and_compiled() {
    let scratch = Scratch::new();
    let store = disk(&scratch.0, A);
    let driver = Driver::default();
    let (before_from_blob, before_compiled) = in_play_counts();

    // No entry yet: compiled without one, its blob kept for the next.
    in_play(|| driver.request(&store, BLOB_A, false));
    // The kept blob: created from it.
    in_play(|| driver.request(&store, BLOB_A, false));
    driver.assert_calls(&[Call::Compiled, Call::Accepted(BLOB_A)]);

    let (from_blob, compiled) = in_play_counts();
    assert_eq!(compiled.n, before_compiled.n + 1);
    assert_eq!(from_blob.n, before_from_blob.n + 1);
    assert!(compiled.total_ms >= before_compiled.total_ms);
    assert!(from_blob.total_ms >= before_from_blob.total_ms);

    // Outside `in_play` a creation is not counted.
    driver.request(&store, BLOB_A, false);
    driver.assert_calls(&[Call::Accepted(BLOB_A)]);
    assert_eq!(in_play_counts(), (from_blob, compiled));
}

#[test]
fn disk_index_finds_valid_blobs_ignores_short_and_tmp_and_updates_on_write_and_damage() {
    const PSO_B: &str = "fedcba9876543210fedcba9876543210";
    let scratch = Scratch::new();
    let driver = Driver::default();

    let first = disk(&scratch.0, A);
    driver.request(&first, BLOB_A, false);
    driver.assert_calls(&[Call::Compiled]);
    await_persistence(&first, BLOB_A);

    // Plant a too-short file and a `.tmp` file in the same bucket; neither may enter the index.
    let dir = first.entries.as_deref().unwrap();
    let short_path = path_of(dir, PSO_B);
    fs::create_dir_all(short_path.parent().unwrap()).unwrap();
    fs::write(&short_path, b"short").unwrap();
    let tmp_path = path_of(dir, PSO).with_extension("999.tmp");
    fs::write(&tmp_path, [header(BLOB_A).as_slice(), BLOB_A].concat()).unwrap();
    drop(first);

    let store = disk(&scratch.0, A);
    store.prime_disk_index();
    let pso_key = hex16(PSO).unwrap();
    let pso_b_key = hex16(PSO_B).unwrap();
    assert!(store.on_disk(PSO));
    assert!(store.on_disk_bytes(&pso_key));
    assert!(!store.on_disk(PSO_B), "short file must not be indexed");
    assert!(!store.on_disk_bytes(&pso_b_key));

    // Corrupting the file and reading it through `pipeline_in` removes it from the
    // index and repairs it via the writer, after which the index contains it again.
    let path = entry(&store);
    let mut broken = fs::read(&path).unwrap();
    broken[HEADER] ^= 1;
    fs::write(&path, broken).unwrap();
    driver.request(&store, BLOB_A, false);
    driver.assert_calls(&[Call::Compiled]);
    await_persistence(&store, BLOB_A);
    assert!(store.on_disk(PSO));
    assert!(store.on_disk_bytes(&pso_key));
}

#[test]
fn compile_gate_bounds_concurrent_cold_compiles() {
    use std::sync::atomic::Ordering::SeqCst;

    let gate = CompileGate::new();
    gate.set_limit(2);
    let active = AtomicUsize::new(0);
    let peak = AtomicUsize::new(0);
    let reached_limit = std::sync::Barrier::new(2);

    std::thread::scope(|s| {
        for i in 0..6 {
            let gate = &gate;
            let active = &active;
            let peak = &peak;
            let reached_limit = &reached_limit;
            s.spawn(move || {
                let _permit = gate.acquire();
                let now = active.fetch_add(1, SeqCst) + 1;
                peak.fetch_max(now, SeqCst);
                if i < 2 {
                    reached_limit.wait();
                }
                std::thread::sleep(Duration::from_millis(10));
                active.fetch_sub(1, SeqCst);
            });
        }
    });
    assert_eq!(active.load(SeqCst), 0);
    assert_eq!(peak.load(SeqCst), 2, "concurrent cold compiles must stay within the gate limit");
}

#[test]
fn non_replacing_write_over_short_file_does_not_index_key() {
    let scratch = Scratch::new();
    let store = disk(&scratch.0, A);
    let path = entry(&store);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, b"short").unwrap();

    store.prime_disk_index();
    let pso_key = hex16(PSO).unwrap();
    assert!(!store.on_disk(PSO));
    assert!(!store.on_disk_bytes(&pso_key));

    // Process a `replace = false` write through the real writer thread while
    // the short file is in place: `write()` must not index the truncated file.
    keep(&store, PSO, Arc::from(BLOB_A), false);
    let began = Instant::now();
    while !store.pending.lock().unwrap().is_empty() {
        assert!(began.elapsed() < HANG_GUARD, "writer did not drain");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(fs::read(&path).unwrap(), b"short");
    assert!(!store.on_disk(PSO), "short file must not be indexed after replace=false write");
    assert!(!store.on_disk_bytes(&pso_key));

    // A replacing write repairs the file and indexes the key.
    keep(&store, PSO, Arc::from(BLOB_A), true);
    await_persistence(&store, BLOB_A);
    assert!(store.on_disk(PSO));
    assert!(store.on_disk_bytes(&pso_key));
}

#[test]
fn concurrent_reader_cannot_miss_pending_blob_during_keep_publication() {
    struct Handshake {
        in_keep_after_insert: bool,
        reader_observed: Option<usize>,
    }

    for disk_backed in [true, false] {
        let scratch = Scratch::new();
        let store = if disk_backed {
            disk(&scratch.0, A)
        } else {
            Store::new(&scratch.0, Scope::NativeWindows(None), CAP)
        };
        let gate = Arc::new((
            Mutex::new(Handshake {
                in_keep_after_insert: false,
                reader_observed: None,
            }),
            Condvar::new(),
        ));

        let writer_gate = Arc::clone(&gate);
        *store.keep_after_insert_hook.lock().unwrap() = Some(Arc::new(move || {
            let (lock, cv) = &*writer_gate;
            let mut st = lock.lock().unwrap();
            st.in_keep_after_insert = true;
            cv.notify_all();
            let deadline = Instant::now() + Duration::from_secs(5);
            while st.reader_observed.is_none() {
                let rest = deadline.saturating_duration_since(Instant::now());
                if rest.is_zero() {
                    break;
                }
                let (guard, _) = cv.wait_timeout(st, rest).unwrap();
                st = guard;
            }
            assert!(
                st.reader_observed.is_some(),
                "timed out waiting for concurrent reader to inspect pending_count (disk_backed={disk_backed})"
            );
        }));

        let reader_gate = Arc::clone(&gate);
        *store.read_count_hook.lock().unwrap() = Some(Arc::new(move |count| {
            let (lock, cv) = &*reader_gate;
            let mut st = lock.lock().unwrap();
            st.reader_observed = Some(count);
            cv.notify_all();
        }));

        let found = std::thread::scope(|s| {
            let reader_store = &store;
            let wait_gate = Arc::clone(&gate);
            let reader = s.spawn(move || {
                let (lock, cv) = &*wait_gate;
                let mut st = lock.lock().unwrap();
                while !st.in_keep_after_insert {
                    st = cv.wait(st).unwrap();
                }
                drop(st);
                read(reader_store, PSO)
            });

            keep(&store, PSO, Arc::from(BLOB_A), false);
            reader.join().unwrap()
        });

        *store.keep_after_insert_hook.lock().unwrap() = None;
        *store.read_count_hook.lock().unwrap() = None;

        let observed = gate.0.lock().unwrap().reader_observed;
        assert_eq!(
            observed,
            Some(1),
            "reader must observe positive pending_count before map lock (disk_backed={disk_backed})"
        );
        assert_eq!(
            found.as_slice(),
            Some(BLOB_A),
            "concurrent reader must not miss pending blob (disk_backed={disk_backed})"
        );
        if disk_backed {
            await_persistence(&store, BLOB_A);
        }
    }
}

#[test]
fn requested_worker_compile_bypasses_held_compile_gate_and_urgent_wake_unblocks_waiter() {
    static URGENT: AtomicBool = AtomicBool::new(false);
    URGENT.store(false, Ordering::SeqCst);

    let gate = CompileGate::new();
    gate.set_limit(1);
    let (held_tx, held_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();

    std::thread::scope(|s| {
        // Worker 1 holds the single background compile permit.
        let bg_gate = &gate;
        let bg = s.spawn(move || {
            let _permit = bg_gate.acquire();
            held_tx.send(()).unwrap();
            release_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        });
        held_rx.recv_timeout(Duration::from_secs(5)).unwrap();

        // Worker 2 pops an already-asked (`REQUESTED`) pipeline and must
        // bypass the held permit immediately without waiting.
        let req_gate = &gate;
        let requested_done = s.spawn(move || {
            with_compile_gate_bypass(true, None, || {
                let permit = req_gate.acquire_unless(compile_gate_bypassed);
                assert!(permit.is_none(), "bypassed acquire must not consume a permit");
            });
        });
        requested_done.join().unwrap();

        // Worker 3 started as a background compile and blocked on the gate;
        // once a draw marks its urgent flag and notifies the gate, it must
        // wake and bypass immediately while Worker 1 still holds the permit.
        let (waiting_tx, waiting_rx) = std::sync::mpsc::channel();
        let (unblocked_tx, unblocked_rx) = std::sync::mpsc::channel();
        let boosted_gate = &gate;
        let boosted = s.spawn(move || {
            with_compile_gate_bypass(false, Some(&URGENT), || {
                waiting_tx.send(()).unwrap();
                let permit = boosted_gate.acquire_unless(compile_gate_bypassed);
                assert!(permit.is_none(), "urgent waiter must bypass without consuming a permit");
                unblocked_tx.send(()).unwrap();
            });
        });
        waiting_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        // Wait until Worker 3 is waiting on the gate (cannot finish while urgent==false).
        assert!(unblocked_rx.recv_timeout(Duration::from_millis(20)).is_err());

        URGENT.store(true, Ordering::Release);
        gate.notify_all();
        unblocked_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("urgent worker must unblock while background permit is still held");
        boosted.join().unwrap();

        release_tx.send(()).unwrap();
        bg.join().unwrap();
    });
    URGENT.store(false, Ordering::SeqCst);
    assert_eq!(gate.state.lock().unwrap().0, 0, "all permits released");
}

#[test]
fn verified_disk_read_self_heals_missing_disk_index_entry() {
    let scratch = Scratch::new();
    let store = disk(&scratch.0, A);
    // Prime while empty (simulating a write that raced the initial scan).
    store.prime_disk_index();
    let pso_key = hex16(PSO).unwrap();
    assert!(!store.on_disk(PSO));
    assert!(!store.on_disk_bytes(&pso_key));

    // Plant a valid blob file directly on disk behind the primed index.
    assert!(write(store.entries.as_deref().unwrap(), PSO, BLOB_A, false));
    assert!(!store.on_disk(PSO), "blind snapshot does not see the file yet");

    // A verified disk read self-heals the index entry.
    let found = read(&store, PSO);
    assert_eq!(found.as_slice(), Some(BLOB_A));
    assert!(store.on_disk(PSO));
    assert!(store.on_disk_bytes(&pso_key));
}

#[test]
fn release_disk_index_frees_index_and_falls_back_to_metadata() {
    let scratch = Scratch::new();
    let store = disk(&scratch.0, A);
    assert!(write(store.entries.as_deref().unwrap(), PSO, BLOB_A, false));

    store.prime_disk_index();
    let pso_key = hex16(PSO).unwrap();
    assert!(store.disk_index.is_active());
    assert!(store.on_disk(PSO));
    assert!(store.on_disk_bytes(&pso_key));

    // Releasing drops the HashSet completely; subsequent lookups fall back to
    // filesystem metadata and still observe files accurately.
    store.release_disk_index();
    assert!(!store.disk_index.is_active());
    assert!(matches!(*store.disk_index.entries.read().unwrap(), DiskIndexState::Inactive));
    assert!(store.on_disk(PSO));
    assert!(store.on_disk_bytes(&pso_key));

    // Removing the file on disk is observed immediately via the metadata fallback.
    fs::remove_file(entry(&store)).unwrap();
    assert!(!store.on_disk(PSO));
    assert!(!store.on_disk_bytes(&pso_key));
}

#[test]
fn with_compile_gate_bypass_and_predicate_honor_bypass_now_and_urgent_flag() {
    static URGENT: AtomicBool = AtomicBool::new(false);
    assert!(!compile_gate_bypassed());

    // `bypass_now = true` bypasses immediately without needing the urgent flag.
    with_compile_gate_bypass(true, None, || {
        assert!(compile_gate_bypassed());
    });
    assert!(!compile_gate_bypassed(), "bypass_now must be restored on scope exit");

    // `bypass_now = false` with an urgent flag transitions dynamically when raised.
    URGENT.store(false, Ordering::SeqCst);
    with_compile_gate_bypass(false, Some(&URGENT), || {
        assert!(!compile_gate_bypassed());
        URGENT.store(true, Ordering::SeqCst);
        assert!(compile_gate_bypassed());
    });
    URGENT.store(false, Ordering::SeqCst);
    assert!(!compile_gate_bypassed(), "urgent_flag must be restored on scope exit");
}

#[test]
fn write_completed_during_disk_index_priming_is_retained_after_publication() {
    const PSO_WRITTEN_MID_SCAN: &str = "0123456789abcdef0123456789abcdef";
    const PSO_REMOVED_MID_SCAN: &str = "01ffffffffffffffffffffffffffffff";

    let scratch = Scratch::new();
    let store = disk(&scratch.0, A);
    let dir = store.entries.as_deref().unwrap();

    // Seed one pre-existing blob in bucket `01` so bucket `01` already exists
    // and is scanned, while `PSO_WRITTEN_MID_SCAN` (also in bucket `01`) does
    // not exist yet during the directory walk.
    assert!(write(dir, PSO_REMOVED_MID_SCAN, BLOB_B, false));

    let gate = Arc::new((Mutex::new((false, false)), Condvar::new()));
    let hook_gate = Arc::clone(&gate);
    *store.prime_after_scan_hook.lock().unwrap() = Some(Arc::new(move || {
        let (lock, cv) = &*hook_gate;
        let mut st = lock.lock().unwrap();
        st.0 = true; // bucket scan finished, publication not yet run
        cv.notify_all();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !st.1 {
            let rest = deadline.saturating_duration_since(Instant::now());
            if rest.is_zero() {
                break;
            }
            let (guard, _) = cv.wait_timeout(st, rest).unwrap();
            st = guard;
        }
        assert!(st.1, "timed out waiting for concurrent write during priming");
    }));

    std::thread::scope(|s| {
        let prime_store = &store;
        let primer = s.spawn(move || prime_store.prime_disk_index());

        // Wait until `prime_disk_index` has finished scanning bucket `01` and is
        // paused right before publishing the scanned snapshot.
        {
            let (lock, cv) = &*gate;
            let mut st = lock.lock().unwrap();
            while !st.0 {
                st = cv.wait(st).unwrap();
            }
        }

        // Write `PSO_WRITTEN_MID_SCAN` through the real writer thread (`keep` ->
        // `write` -> `insert_if_active` -> `forget`) and wait until `pending` is
        // completely drained BEFORE the primed index is published.
        assert!(!store.disk_index.is_active(), "index must not be active during priming");
        keep(&store, PSO_WRITTEN_MID_SCAN, Arc::from(BLOB_A), false);
        await_persistence(&store, BLOB_A);
        assert!(store.pending.lock().unwrap().is_empty(), "pending entry already forgotten before publication");

        // Also exercise an invalidation landing during the priming window.
        store.unindex(PSO_REMOVED_MID_SCAN);

        // Resume publication.
        {
            let (lock, cv) = &*gate;
            let mut st = lock.lock().unwrap();
            st.1 = true;
            cv.notify_all();
        }
        primer.join().unwrap();
    });

    *store.prime_after_scan_hook.lock().unwrap() = None;

    let written_key = hex16(PSO_WRITTEN_MID_SCAN).unwrap();
    let removed_key = hex16(PSO_REMOVED_MID_SCAN).unwrap();
    assert!(store.disk_index.is_active());
    assert_eq!(
        store.disk_index.contains(&written_key),
        Some(true),
        "blob written after its bucket was scanned must be replayed from priming journal before publication"
    );
    assert!(store.on_disk(PSO_WRITTEN_MID_SCAN));
    assert!(store.on_disk_bytes(&written_key));
    assert_eq!(
        store.disk_index.contains(&removed_key),
        Some(false),
        "blob invalidated during priming must not be resurrected by stale scan snapshot"
    );
}
