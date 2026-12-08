//! Lightweight per-frame CPU breakdown enabled by `LARP_FRAME_PROFILE=1`.
//!
//! Accumulates nanosecond timings in lock-free atomics across threads and
//! logs a per-frame summary every 5 seconds alongside the `fps` line.

use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

#[repr(align(64))]
struct AlignedU64(AtomicU64);

impl AlignedU64 {
    const fn new() -> Self {
        Self(AtomicU64::new(0))
    }
}

#[derive(Copy, Clone)]
pub(crate) enum Bucket {
    Record,
    BvhPrebuild,
    BvhBuild,
    BvhRehydrate,
    BvhCopy,
    Present,
}

static ENABLED: OnceLock<bool> = OnceLock::new();

static RECORD_NS: AlignedU64 = AlignedU64::new();
static RECORD_CALLS: AlignedU64 = AlignedU64::new();

thread_local! {
    static RECORD_TLS: Cell<(u64, u64)> = const { Cell::new((0, 0)) };
}
static BVH_PREBUILD_NS: AtomicU64 = AtomicU64::new(0);
static BVH_PREBUILD_CALLS: AtomicU64 = AtomicU64::new(0);
static BVH_BUILD_NS: AtomicU64 = AtomicU64::new(0);
static BVH_BUILD_CALLS: AtomicU64 = AtomicU64::new(0);
static BVH_REHYDRATE_NS: AtomicU64 = AtomicU64::new(0);
static BVH_REHYDRATE_CALLS: AtomicU64 = AtomicU64::new(0);
static BVH_COPY_NS: AtomicU64 = AtomicU64::new(0);
static BVH_COPY_CALLS: AtomicU64 = AtomicU64::new(0);
static PRESENT_NS: AtomicU64 = AtomicU64::new(0);

pub(crate) const SUBMIT_BUCKETS: usize = 16;
static SUBMIT_NS: [AtomicU64; SUBMIT_BUCKETS] = [const { AtomicU64::new(0) }; SUBMIT_BUCKETS];

const RT_SUB_BUCKETS: usize = 5;
static RT_SUB_NS: [AtomicU64; RT_SUB_BUCKETS] = [const { AtomicU64::new(0) }; RT_SUB_BUCKETS];

#[inline]
pub(crate) fn record_rt_sub(bucket: usize, ns: u64) {
    if enabled() && bucket < RT_SUB_BUCKETS {
        RT_SUB_NS[bucket].fetch_add(ns, Ordering::Relaxed);
    }
}

const COPY_SUB_BUCKETS: usize = 3;
static COPY_SUB_NS: [AtomicU64; COPY_SUB_BUCKETS] = [const { AtomicU64::new(0) }; COPY_SUB_BUCKETS];

#[inline]
pub(crate) fn record_copy_sub(bucket: usize, ns: u64) {
    if enabled() && bucket < COPY_SUB_BUCKETS {
        COPY_SUB_NS[bucket].fetch_add(ns, Ordering::Relaxed);
    }
}

const SMALL_SUB_BUCKETS: usize = 4;
static SMALL_SUB_NS: [AtomicU64; SMALL_SUB_BUCKETS] = [const { AtomicU64::new(0) }; SMALL_SUB_BUCKETS];

#[inline]
pub(crate) fn record_small_sub(bucket: usize, ns: u64) {
    if enabled() && bucket < SMALL_SUB_BUCKETS {
        SMALL_SUB_NS[bucket].fetch_add(ns, Ordering::Relaxed);
    }
}

#[inline]
pub(crate) fn record_submit_phase(bucket: usize, ns: u64) {
    if bucket < SUBMIT_BUCKETS {
        SUBMIT_NS[bucket].fetch_add(ns, Ordering::Relaxed);
    }
}

#[inline]
pub(crate) fn enabled() -> bool {
    *ENABLED.get_or_init(|| {
        std::env::var_os("LARP_FRAME_PROFILE")
            .is_none_or(|v| v != "0")
    })
}

#[inline]
pub(crate) fn record_enabled() -> bool {
    static RECORD_ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *RECORD_ENABLED.get_or_init(|| {
        std::env::var_os("LARP_FRAME_PROFILE_RECORD")
            .is_some_and(|v| v == "1")
    })
}

pub(crate) struct Scope {
    start: Option<Instant>,
    bucket: Bucket,
}

impl Scope {
    #[inline]
    pub(crate) fn enter(bucket: Bucket) -> Self {
        let active = match bucket {
            Bucket::Record => enabled() && record_enabled(),
            _ => enabled(),
        };
        let start = active.then(Instant::now);
        Self { start, bucket }
    }
}

impl Drop for Scope {
    #[inline]
    fn drop(&mut self) {
        let Some(start) = self.start else { return };
        let ns = start.elapsed().as_nanos().min(u128::from(u64::MAX)) as u64;
        match self.bucket {
            Bucket::Record => {
                RECORD_TLS.with(|cell| {
                    let (tns, tcalls) = cell.get();
                    let next_ns = tns + ns;
                    let next_calls = tcalls + 1;
                    if next_calls >= 256 {
                        RECORD_NS.0.fetch_add(next_ns, Ordering::Relaxed);
                        RECORD_CALLS.0.fetch_add(next_calls, Ordering::Relaxed);
                        cell.set((0, 0));
                    } else {
                        cell.set((next_ns, next_calls));
                    }
                });
            }
            Bucket::BvhPrebuild => {
                BVH_PREBUILD_NS.fetch_add(ns, Ordering::Relaxed);
                BVH_PREBUILD_CALLS.fetch_add(1, Ordering::Relaxed);
            }
            Bucket::BvhBuild => {
                BVH_BUILD_NS.fetch_add(ns, Ordering::Relaxed);
                BVH_BUILD_CALLS.fetch_add(1, Ordering::Relaxed);
            }
            Bucket::BvhRehydrate => {
                BVH_REHYDRATE_NS.fetch_add(ns, Ordering::Relaxed);
                BVH_REHYDRATE_CALLS.fetch_add(1, Ordering::Relaxed);
            }
            Bucket::BvhCopy => {
                BVH_COPY_NS.fetch_add(ns, Ordering::Relaxed);
                BVH_COPY_CALLS.fetch_add(1, Ordering::Relaxed);
            }
            Bucket::Present => {
                PRESENT_NS.fetch_add(ns, Ordering::Relaxed);
            }
        }
    }
}

/// Logs the per-frame CPU breakdown for the last reporting window when
/// `LARP_FRAME_PROFILE=1` is set.
pub(crate) fn report(frames: f64, frame_ms: f64, submit_ms: f64, gpu_wait_ms: f64, back_ms: f64) {
    if !enabled() || frames <= 0.0 {
        return;
    }
    let record_ms = RECORD_NS.0.swap(0, Ordering::Relaxed) as f64 / 1e6 / frames;
    let record_calls = RECORD_CALLS.0.swap(0, Ordering::Relaxed) as f64 / frames;
    let bvh_pre_ms = BVH_PREBUILD_NS.swap(0, Ordering::Relaxed) as f64 / 1e6 / frames;
    let bvh_pre_calls = BVH_PREBUILD_CALLS.swap(0, Ordering::Relaxed) as f64 / frames;
    let bvh_bld_ms = BVH_BUILD_NS.swap(0, Ordering::Relaxed) as f64 / 1e6 / frames;
    let bvh_bld_calls = BVH_BUILD_CALLS.swap(0, Ordering::Relaxed) as f64 / frames;
    let bvh_reh_ms = BVH_REHYDRATE_NS.swap(0, Ordering::Relaxed) as f64 / 1e6 / frames;
    let bvh_reh_calls = BVH_REHYDRATE_CALLS.swap(0, Ordering::Relaxed) as f64 / frames;
    let bvh_cpy_ms = BVH_COPY_NS.swap(0, Ordering::Relaxed) as f64 / 1e6 / frames;
    let bvh_cpy_calls = BVH_COPY_CALLS.swap(0, Ordering::Relaxed) as f64 / frames;
    let bvh_ms = bvh_pre_ms + bvh_bld_ms + bvh_reh_ms + bvh_cpy_ms;
    let present_ms = PRESENT_NS.swap(0, Ordering::Relaxed) as f64 / 1e6 / frames;
    let accounted_wall = (submit_ms + gpu_wait_ms + back_ms + present_ms + bvh_ms).min(frame_ms);
    let outside_larp_gpu = (frame_ms - accounted_wall).max(0.0);
    tracing::info!(
        "frame profile ({frame_ms:.1} ms/frame): submit {submit_ms:.1} ms, gpu_wait {gpu_wait_ms:.1} ms, \
         present {present_ms:.1} ms, copy_back {back_ms:.1} ms, \
         bvh {bvh_ms:.2} ms (prebuild {bvh_pre_ms:.2}/{bvh_pre_calls:.0}, build {bvh_bld_ms:.2}/{bvh_bld_calls:.0}, \
         rehydrate {bvh_reh_ms:.2}/{bvh_reh_calls:.0}, copy {bvh_cpy_ms:.2}/{bvh_cpy_calls:.0}), \
         cmd_record_cpu_sum {record_ms:.1} ms across worker threads ({record_calls:.0} calls); \
         title_cpu+hle+parallel_record_wall ~{outside_larp_gpu:.1} ms"
    );
    let s: [f64; SUBMIT_BUCKETS] = std::array::from_fn(|i| SUBMIT_NS[i].swap(0, Ordering::Relaxed) as f64 / 1e6 / frames);
    let s_total: f64 = s.iter().sum();
    let sends_total: f64 = s[5..=12].iter().sum();
    tracing::info!(
        "submit profile ({s_total:.2} ms/frame): ask_once {:.2}, steps {:.2}, preludes {:.2}, flush {:.2}, \
         snapshots {:.2}, sends {sends_total:.2} (pieces {:.2}, mips {:.2}, tex_take {:.2}, tex_drain {:.2}, \
         mirrors {:.2}, small {:.2}, heapfeed {:.2}, sparse {:.2}), card_before {:.2}, execute {:.2}, other {:.2}",
        s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7], s[8], s[9], s[10], s[11], s[12], s[13], s[14], s[15]
    );
    let copy_sub: [f64; COPY_SUB_BUCKETS] = std::array::from_fn(|i| COPY_SUB_NS[i].swap(0, Ordering::Relaxed) as f64 / 1e6 / frames);
    let copy_total: f64 = copy_sub.iter().sum();
    if copy_total > 0.0 {
        tracing::info!(
            "copy_send sub-profile ({copy_total:.2} ms/frame): prep {:.2}, list_wait {:.2}, exec {:.2}",
            copy_sub[0],
            copy_sub[1],
            copy_sub[2]
        );
    }
    let small_sub: [f64; SMALL_SUB_BUCKETS] =
        std::array::from_fn(|i| SMALL_SUB_NS[i].swap(0, Ordering::Relaxed) as f64 / 1e6 / frames);
    let small_total: f64 = small_sub.iter().sum();
    if small_total > 0.0 {
        tracing::info!(
            "small_send sub-profile ({small_total:.2} ms/frame): owned_sends {:.2}, heapfeed_drain {:.2}, copy_send_refs {:.2}, small_list {:.2}",
            small_sub[0],
            small_sub[1],
            small_sub[2],
            small_sub[3]
        );
    }
    let rt_sub: [f64; RT_SUB_BUCKETS] = std::array::from_fn(|i| RT_SUB_NS[i].swap(0, Ordering::Relaxed) as f64 / 1e6 / frames);
    if bvh_bld_ms > 0.0 {
        tracing::info!(
            "rt::built sub-profile ({:.2} ms/frame): job_prep {:.2}, map_wait {:.2}, decode {:.2}, dxr_build {:.2}, post_build {:.2}",
            rt_sub.iter().sum::<f64>(),
            rt_sub[0],
            rt_sub[1],
            rt_sub[2],
            rt_sub[3],
            rt_sub[4]
        );
    }
}
