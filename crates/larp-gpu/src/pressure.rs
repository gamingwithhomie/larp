//! Reactive VRAM pressure governor (`LARP_VRAM_GOVERNOR=1`, off by default).
//!
//! The placement checks (`crate::cardmem`) and the streaming pressure
//! (`crate::cardmem` `Pressure`, `crate::mips`) decide what is made next;
//! nothing reacts to what is already resident when other applications shrink
//! the process's DXGI local budget mid-session on an 8 GiB card, so WDDM may
//! evict hot frame resources to shared memory first. When enabled, this
//! module samples the live DXGI budget, local use and shared use once a
//! second with a hysteresis state machine (`Normal -> Tight -> Over ->
//! Recover`) and, while pressed, acts on a strict allow-list:
//!
//! - cold streamed-texture D3D12MA heaps of textures that are no targets
//!   (`crate::texheap::govern`): residency `LOW`, `NORMAL` again on reuse or
//!   once the pressure is gone;
//! - empty on-card placed-buffer heaps (`crate::heaps::release_empty`) and
//!   spare on-card list-scratch chunks (`crate::host::release_spare_scratch`),
//!   at most once per [`COOLDOWN_MS`].
//!
//! Render targets, depth, the alias pool, frame generation, ray tracing,
//! title copies, kept mip textures and the PC's memory are never touched.
//! Nothing here holds the title's pager lock or changes its budgets.

use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

const MIB: u64 = 1 << 20;
/// Samples over the target in a row that make `Tight`.
const TIGHT_SAMPLES: u32 = 2;
/// A fall of the budget between two samples that makes `Tight`.
const BUDGET_FALL: u64 = 256 * MIB;
/// A rise of the shared use over its calm baseline that, near the budget,
/// makes `Over`.
const SHARED_RISE: u64 = 256 * MIB;
const NEAR_BUDGET: u64 = 128 * MIB;
/// Room under the budget for a sample to set the shared baseline.
const BASELINE_ROOM: u64 = 512 * MIB;
/// Room under the target for a sample to be calm.
const CALM_MARGIN: u64 = 256 * MIB;
/// How long `Recover` stays calm before `Normal`.
const CALM_FOR_MS: u64 = 5_000;
/// The least time between two level changes, and between two releases.
const COOLDOWN_MS: u64 = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub(crate) enum Level {
    #[default]
    Normal = 0,
    Tight = 1,
    Over = 2,
    Recover = 3,
}

impl Level {
    fn from_u8(v: u8) -> Level {
        match v {
            1 => Level::Tight,
            2 => Level::Over,
            3 => Level::Recover,
            _ => Level::Normal,
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Level::Normal => "normal",
            Level::Tight => "tight",
            Level::Over => "over",
            Level::Recover => "recover",
        }
    }

    /// Whether the governor acts at this level.
    fn pressed(self) -> bool {
        matches!(self, Level::Tight | Level::Over)
    }
}

/// One second's figures, in bytes, and when, in ms since the first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Sample {
    pub(crate) budget: u64,
    pub(crate) used: u64,
    pub(crate) shared: u64,
    pub(crate) target: u64,
    pub(crate) ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct History {
    pub(crate) level: Level,
    over_target: u32,
    last_budget: u64,
    baseline_shared: Option<u64>,
    changed_ms: Option<u64>,
    calm_since_ms: Option<u64>,
}

impl History {
    const fn new() -> History {
        History {
            level: Level::Normal,
            over_target: 0,
            last_budget: 0,
            baseline_shared: None,
            changed_ms: None,
            calm_since_ms: None,
        }
    }

    pub(crate) fn advance(&mut self, s: Sample, level: Level) {
        self.over_target = if s.used > s.target { self.over_target.saturating_add(1) } else { 0 };
        self.last_budget = s.budget;
        self.calm_since_ms = calm(s).then(|| self.calm_since_ms.unwrap_or(s.ms));
        if level != self.level {
            self.changed_ms = Some(s.ms);
        }
        if level == Level::Normal && s.used.saturating_add(BASELINE_ROOM) < s.budget {
            self.baseline_shared = Some(s.shared);
        }
        self.level = level;
    }
}

fn calm(s: Sample) -> bool {
    s.used.saturating_add(CALM_MARGIN) < s.target
}

/// The level after sample `s`, given the history `h`.
pub(crate) fn decide(s: Sample, h: &History) -> Level {
    let tight = (s.used > s.target && h.over_target.saturating_add(1) >= TIGHT_SAMPLES)
        || (h.last_budget != 0 && h.last_budget >= s.budget.saturating_add(BUDGET_FALL));
    let over = s.used > s.budget
        || (h.baseline_shared.is_some_and(|b| s.shared.saturating_sub(b) >= SHARED_RISE)
            && s.used.saturating_add(NEAR_BUDGET) >= s.budget);
    let cooled = h.changed_ms.is_none_or(|at| s.ms.saturating_sub(at) >= COOLDOWN_MS);
    let calm_long = calm(s) && h.calm_since_ms.is_some_and(|at| s.ms.saturating_sub(at) >= CALM_FOR_MS);
    match h.level {
        _ if !cooled => h.level,
        Level::Normal if over => Level::Over,
        Level::Normal if tight => Level::Tight,
        Level::Tight if over => Level::Over,
        Level::Tight | Level::Over if calm(s) => Level::Recover,
        Level::Recover if over => Level::Over,
        Level::Recover if tight => Level::Tight,
        Level::Recover if calm_long => Level::Normal,
        level => level,
    }
}

/// Of followed heaps `(last frame used, lowered)`: up to `most` of the
/// coldest not lowered and unused for `cold_frames` (to lower), and the
/// lowered ones used again since (to raise).
pub(crate) fn victims(heats: &[(u64, bool)], frame: u64, cold_frames: u64, most: usize) -> (Vec<usize>, Vec<usize>) {
    let cold = |last: u64| frame.saturating_sub(last) >= cold_frames;
    let mut lower: Vec<usize> = (0..heats.len()).filter(|&i| !heats[i].1 && cold(heats[i].0)).collect();
    lower.sort_by_key(|&i| (heats[i].0, i));
    lower.truncate(most);
    let raise = (0..heats.len()).filter(|&i| heats[i].1 && !cold(heats[i].0)).collect();
    (lower, raise)
}

fn release_due(ms: u64, last: Option<u64>) -> bool {
    last.is_none_or(|at| ms.saturating_sub(at) >= COOLDOWN_MS)
}

/// `LARP_VRAM_GOVERNOR` read as an opt-in: on only for an on word.
fn asked_on(value: Option<&std::ffi::OsStr>) -> bool {
    larp_core::switch::asked_in("LARP_VRAM_GOVERNOR", value) == Some(true)
}

/// `LARP_VRAM_GOVERNOR=1`: the opt-in governor (off by default).
#[inline]
pub(crate) fn governor() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = asked_on(std::env::var_os("LARP_VRAM_GOVERNOR").as_deref());
        if on {
            tracing::info!("card memory: reactive VRAM pressure governor on (LARP_VRAM_GOVERNOR)");
        }
        on
    })
}

pub(crate) fn level() -> Level {
    Level::from_u8(LEVEL.load(Relaxed))
}

static LEVEL: AtomicU8 = AtomicU8::new(Level::Normal as u8);
static RELEASED_AT: AtomicU64 = AtomicU64::new(0);
/// Released heaps and their bytes, released scratch chunks and their
/// bytes, lowered texture heaps and their bytes, samples, level changes.
static COUNTS: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
static HISTORY: Mutex<History> = Mutex::new(History::new());
static START: OnceLock<Instant> = OnceLock::new();

/// Once a second (`crate::host` `Meter`): a sample and what it asks for.
pub(crate) fn second() {
    if !governor() {
        return;
    }
    let Some(host) = crate::host::host_if_initialized() else { return };
    let Some(f) = crate::cardmem::figures() else { return };
    let Some([_, _, _, shared]) = host.video_memory() else { return };
    let ms = START.get_or_init(Instant::now).elapsed().as_millis() as u64;
    let s = Sample { budget: f.budget, used: f.used, shared, target: f.target(), ms };
    let (was, level) = {
        let mut h = HISTORY.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        let was = h.level;
        let level = decide(s, &h);
        h.advance(s, level);
        (was, level)
    };
    COUNTS[6].fetch_add(1, Relaxed);
    LEVEL.store(level as u8, Relaxed);
    apply(ms, level.pressed());
    if level != was {
        COUNTS[7].fetch_add(1, Relaxed);
        tracing::info!(
            "card memory pressure: {} -> {}; budget {} MB, target {} MB, in use {} MB, shared {} MB",
            was.name(),
            level.name(),
            s.budget >> 20,
            s.target >> 20,
            s.used >> 20,
            s.shared >> 20,
        );
    }
}

fn apply(ms: u64, pressed: bool) {
    if pressed {
        let last = RELEASED_AT.load(Relaxed);
        if release_due(ms, (last != 0).then_some(last)) {
            RELEASED_AT.store(ms.max(1), Relaxed);
            let (heaps, heap_b) = crate::heaps::release_empty();
            let (chunks, chunk_b) = crate::host::release_spare_scratch();
            for (i, n) in [heaps, heap_b, chunks, chunk_b].into_iter().enumerate() {
                COUNTS[i].fetch_add(n, Relaxed);
            }
            tracing::debug!(
                "card memory pressure: released {heaps} empty card heaps ({} MB) and {chunks} spare card scratch \
                 chunks ({} MB)",
                heap_b >> 20,
                chunk_b >> 20
            );
        }
    }
    let (lo, lo_b) = crate::texheap::govern(pressed);
    COUNTS[4].store(lo, Relaxed);
    COUNTS[5].store(lo_b, Relaxed);
}

/// Appended to the `hostmem` account line; empty when the governor is off.
pub(crate) fn line() -> String {
    if !governor() {
        return String::new();
    }
    let c = COUNTS.each_ref().map(|n| n.load(Relaxed));
    format!(
        "; pressure governor: {}, {} samples, {} changes; low-priority texture heaps {} ({} MB); released {} empty \
         card buffer heaps ({} MB) and {} spare card scratch chunks ({} MB)",
        level().name(),
        c[6],
        c[7],
        c[4],
        c[5] >> 20,
        c[0],
        c[1] >> 20,
        c[2],
        c[3] >> 20,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    fn sample(budget_mb: u64, used_mb: u64, shared_mb: u64, ms: u64) -> Sample {
        let budget = budget_mb * MIB;
        let f = crate::cardmem::Figures { budget, system: budget, used: used_mb * MIB };
        Sample { budget, used: f.used, shared: shared_mb * MIB, target: f.target(), ms }
    }

    fn run(samples: &[Sample]) -> Vec<Level> {
        let mut h = History::new();
        samples
            .iter()
            .map(|&s| {
                let l = decide(s, &h);
                h.advance(s, l);
                l
            })
            .collect()
    }

    fn steady(b: u64, u: u64, sh: u64, from: u64, secs: u64) -> Vec<Sample> {
        (0..secs).map(|i| sample(b, u, sh, from + i * 1000)).collect()
    }

    #[test]
    fn off_by_default_and_on_only_for_an_on_word() {
        assert!(!asked_on(None));
        for off in ["", "0", "off", "false", "no", "2", "maybe"] {
            assert!(!asked_on(Some(OsStr::new(off))), "{off:?}");
        }
        for on in ["1", "on", "ON", "true", "yes", " 1 ", "on\r\n"] {
            assert!(asked_on(Some(OsStr::new(on))), "{on:?}");
        }
        if std::env::var_os("LARP_VRAM_GOVERNOR").is_none() {
            assert!(!governor() && level() == Level::Normal && line().is_empty());
        }
    }

    #[test]
    fn state_machine_hysteresis_cooldown_and_recovery() {
        // Room: stays normal.
        assert!(run(&steady(7128, 3000, 400, 0, 30)).iter().all(|&l| l == Level::Normal));
        // Over the target twice in a row: tight; once, then under, then once: not.
        assert_eq!(run(&[sample(6000, 5900, 300, 0), sample(6000, 5900, 300, 1000)]), [Level::Normal, Level::Tight]);
        assert!(
            run(&[sample(6000, 5900, 300, 0), sample(6000, 5000, 300, 1000), sample(6000, 5900, 300, 2000)])
                .iter()
                .all(|&l| l == Level::Normal)
        );
        // A budget fall of 256 MB in a second: tight; 255 MB: not.
        assert_eq!(run(&[sample(7128, 3000, 300, 0), sample(7128 - 256, 3000, 300, 1000)])[1], Level::Tight);
        assert_eq!(run(&[sample(7128, 3000, 300, 0), sample(7128 - 255, 3000, 300, 1000)])[1], Level::Normal);
        // Use past the budget: over.
        assert_eq!(run(&[sample(6000, 3000, 300, 0), sample(6000, 6100, 300, 1000)])[1], Level::Over);

        // A shared rise makes over only near the budget.
        let mut roomy = steady(7128, 3000, 500, 0, 5);
        roomy.extend(steady(7128, 5000, 1500, 5000, 5));
        assert!(run(&roomy).iter().all(|&l| l == Level::Normal));
        // The budget shrinks under background apps, shared spills: over,
        // held while pressed; calm again: recover, then normal after the
        // cooldown and the calm window.
        let mut s = steady(7128, 3021, 587, 0, 10);
        s.extend(steady(5296, 5200, 1850, 10_000, 30));
        s.extend(steady(7128, 3000, 1000, 40_000, 40));
        let lv = run(&s);
        assert_eq!(
            (lv[9], lv[10], lv[39], lv[40], lv[49], lv[50], lv[79]),
            (Level::Normal, Level::Over, Level::Over, Level::Recover, Level::Recover, Level::Normal, Level::Normal)
        );

        // A budget that flaps by less than BUDGET_FALL never leaves normal.
        let osc: Vec<Sample> = (0..120).map(|i| sample(if i % 2 == 0 { 7000 } else { 6800 }, 5000, 900, i * 1000)).collect();
        assert!(run(&osc).iter().all(|&l| l == Level::Normal));
        // Changes are at least COOLDOWN_MS apart, however the figures move.
        let (mut h, mut last, mut ms) = (History::new(), None::<u64>, 0u64);
        for (b, u, sh) in [(7128, 3000, 400), (5296, 5200, 1850), (6047, 5750, 1000), (7128, 2000, 400)].into_iter().cycle().take(60) {
            let x = sample(b, u, sh, ms);
            let l = decide(x, &h);
            if l != h.level {
                if let Some(at) = last {
                    assert!(ms - at >= COOLDOWN_MS);
                }
                last = Some(ms);
            }
            h.advance(x, l);
            ms += 1000;
        }
        // Recover needs a calm window before normal.
        let h_rec = History { level: Level::Recover, calm_since_ms: None, changed_ms: Some(0), ..History::new() };
        assert_eq!(decide(sample(6000, 3000, 300, 60_000), &h_rec), Level::Recover);
        // Only tight and over act.
        assert!(!Level::Normal.pressed() && Level::Tight.pressed() && Level::Over.pressed() && !Level::Recover.pressed());
    }

    #[test]
    fn victims_are_the_coldest_first_and_releases_are_spaced() {
        for l in [Level::Normal, Level::Tight, Level::Over, Level::Recover] {
            assert_eq!(Level::from_u8(l as u8), l);
        }
        let heats = [(990, false), (100, false), (500, false), (995, true), (10, true), (300, false)];
        assert_eq!(victims(&heats, 1000, 60, 8), (vec![1, 5, 2], vec![3]));
        assert_eq!(victims(&heats, 1000, 60, 2).0, [1, 5]);
        assert_eq!(victims(&[(0, false)], 0, 60, 8).0, Vec::<usize>::new());
        assert_eq!(victims(&[(10, true)], 1000, 60, 8), (Vec::new(), Vec::new()));
        assert!(release_due(0, None) && !release_due(15_000, Some(10_000)) && release_due(20_000, Some(10_000)));
    }
}
