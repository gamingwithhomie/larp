//! Frame pacing: the title sets a frame interval and waits for each frame
//! to begin. Ours is a clock started by the first interval set, ticking
//! once per interval; the token is the frame number. Each event kind
//! (origin, vblank, flip) happens once per tick, so two waits for the same
//! kind never end on the same tick: the title polls the origin
//! with "token on time-out" (starting its next frame at once) and is paced
//! by a blocking wait for the flip before each present.
//!
//! shortcut: event offsets are ignored (every event is at the tick); tie
//! the clock to presentation if a title paces by them.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::object::{HRESULT, S_FALSE, S_OK, This};

/// What a wait returns when its time is up first.
const TIMEOUT: HRESULT = S_FALSE;
/// The frame-origin event: the one that starts frames and makes tokens.
const ORIGIN: u32 = 0;
/// Make the frame's token even if the wait times out (the title starts the
/// frame early).
const TOKEN_ON_TIMEOUT: u32 = 2;
const SIXTIETH: Duration = Duration::from_micros(16_667);

struct Clock {
    start: Instant,
    interval: Duration,
    /// The tick number at `start` (ticks go on across interval changes).
    first: u64,
}

static CLOCK: Mutex<Option<Clock>> = Mutex::new(None);
static FRAME: AtomicU64 = AtomicU64::new(0);
/// When the last frame began, for even pacing ([`even_pacing`]).
static LAST_BEGIN: Mutex<Option<Instant>> = Mutex::new(None);

/// `LARP_EVEN_PACING=1`: frames begin at least one interval apart, never
/// sooner to catch up (see [`wait`]). Off unless set. (Zelbrad/VIda-LARP 6426a77.)
fn even_pacing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let on = larp_core::switch::on("LARP_EVEN_PACING");
        if on {
            tracing::info!("frame pacing: even (a frame begins at least one interval after the last, never sooner to catch up)");
        }
        on
    })
}

fn clock() -> std::sync::MutexGuard<'static, Option<Clock>> {
    CLOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// The title's frame-rate cap as its settings last had it, in frames a
/// second (0: none seen, or no cap), and the interval the title last asked
/// for. Both are read and written only with the clock locked, so that a
/// change of one is never overwritten by what was computed before it.
static CAP: AtomicU32 = AtomicU32::new(0);
static ASKED_NS: AtomicU64 = AtomicU64::new(SIXTIETH.as_nanos() as u64);

/// The interval to pace by: the cap's where there is one, else `asked`.
/// After a change of the cap in a run, the title goes on asking for the
/// interval it had (#3556).
fn paced(asked: Duration, cap: u32) -> Duration {
    match cap {
        0 => asked,
        fps => Duration::from_nanos(1_000_000_000 / u64::from(fps)),
    }
}

/// [`paced`] with what is kept; the caller holds the clock's lock.
fn current_interval() -> Duration {
    let asked = Duration::from_nanos(ASKED_NS.load(Ordering::Relaxed));
    paced(asked, CAP.load(Ordering::Relaxed))
}

/// The title's settings are about to be applied with this cap.
pub fn set_cap(fps: u32) {
    let mut clock = clock();
    if CAP.swap(fps, Ordering::Relaxed) == fps {
        return;
    }
    if let Some(c) = clock.as_mut() {
        let interval = current_interval();
        tracing::info!(?interval, "frame interval: the title's new cap");
        restart(c, interval);
    }
}

/// A new interval starts from now, after the last tick handed out.
fn restart(c: &mut Clock, interval: Duration) {
    c.first = LAST.iter().map(|t| t.load(Ordering::Relaxed)).max().unwrap_or(0);
    c.start = Instant::now();
    c.interval = interval;
}

/// Device method: a frame every `length` microseconds. The period is how
/// many intervals a frame may take to reach the display (pipeline depth),
/// not part of the rate.
pub(crate) extern "system" fn set_interval(
    _: This,
    _output: This,
    length: u32,
    _period: u32,
    _flags: u32,
) -> HRESULT {
    let interval = match length {
        0 => SIXTIETH,
        us => Duration::from_micros(u64::from(us)),
    };
    tracing::info!(?interval, "frame interval: asked by the title");
    let mut clock = clock();
    ASKED_NS.store(interval.as_nanos() as u64, Ordering::Relaxed);
    let interval = current_interval();
    let c = clock.get_or_insert_with(|| Clock {
        start: Instant::now(),
        interval,
        first: 0,
    });
    restart(c, interval);
    S_OK
}

/// The clock's interval now (a sixtieth before the title set one).
fn clock_interval() -> Duration {
    clock().as_ref().map_or(SIXTIETH, |c| c.interval)
}

/// Device method: events are scheduled at every tick.
pub(crate) extern "system" fn schedule(
    _: This,
    _kind: u32,
    _offset: u32,
    _list: *const u8,
    _flags: u32,
) -> HRESULT {
    S_OK
}

/// Frames begun so far (frame waits that ended).
pub fn current() -> u64 {
    FRAME.load(Ordering::Relaxed)
}

/// Per event kind (origin, vblank, flip and later kinds): the last tick a
/// wait for it ended on.
static LAST: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];

fn last(kind: u32) -> &'static AtomicU64 {
    &LAST[(kind as usize).min(LAST.len() - 1)]
}

/// The next tick after now and after the last one a wait for `kind` ended
/// on (an event happens once per tick: a wait woken a little early must not
/// let the next one end on the same tick), and how long until it.
fn next_tick(kind: u32) -> (u64, Duration, Duration) {
    let mut clock = clock();
    let c = clock.get_or_insert_with(|| Clock {
        start: Instant::now(),
        interval: current_interval(),
        first: 0,
    });
    let elapsed = c.start.elapsed().as_nanos();
    let interval = c.interval;
    let interval_ns = interval.as_nanos().max(1);
    let tick =
        (c.first + (elapsed / interval_ns + 1) as u64).max(last(kind).load(Ordering::Relaxed) + 1);
    let at = u128::from(tick - c.first) * interval_ns;
    (
        tick,
        Duration::from_nanos(at.saturating_sub(elapsed) as u64),
        interval,
    )
}
/// Device method: blocks until the next tick (or the time-out); an origin
/// wait then hands out the new frame's token. Other events keep the token
/// the title passes. Ticks are absolute (start plus whole intervals), so
/// lateness never accumulates.
pub(crate) extern "system" fn wait(
    _: This,
    kind: u32,
    timeout_ms: u32,
    _list: *const u8,
    flags: u32,
    token: *mut u64,
) -> HRESULT {
    larp_tracy::title_thread_name("title: waits for frame events");
    let _zones = crate::submitzones::enter(crate::submitzones::Place::FrameWait);
    let origin = kind == ORIGIN;
    let (mut tick, mut wait, interval) = next_tick(kind);
    let limit = Duration::from_millis(u64::from(timeout_ms));
    // A poll: its time is up before the clock's next tick can come.
    let _timed = crate::framewaits::call(if limit < interval {
        crate::framewaits::Call::EventPoll
    } else {
        crate::framewaits::Call::EventWait
    });
    // A blocking wait for an event that has happened since the last wait
    // for it ended (a frame took longer than a tick) ends at once, on the
    // tick that passed: sleeping on to the next one cost 17 ms of every
    // 730 ms frame (one run: "2.0 frame waits sleeping 16.8 ms"). Polls (a
    // time-out shorter than a tick) answer as before.
    let even = origin && even_pacing() && limit >= clock_interval();
    if even {
        // Even pacing (`LARP_EVEN_PACING=1`): a frame begins one interval after the last one
        // began, or at once if it is late, but never sooner. On the grid a late frame is
        // followed by one begun at once to catch up (presents 14 ms apart after 45 ms ones at a
        // 33 ms cap), which frame generation shows as a judder.
        let begun = *LAST_BEGIN.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        wait = begun.map_or(Duration::ZERO, |b| (b + clock_interval()).saturating_duration_since(now));
    } else if limit >= wait
        && tick > last(kind).load(Ordering::Relaxed) + 1
    {
        tick -= 1;
        wait = Duration::ZERO;
    }
    crate::framewaits::slept(wait.min(limit).as_micros() as u64);
    let hr = if wait > limit {
        std::thread::sleep(limit);
        TIMEOUT
    } else {
        std::thread::sleep(wait);
        last(kind).fetch_max(tick, Ordering::Relaxed);
        if even {
            // The begin kept on the even schedule when on time (the sleep's few hundred
            // microseconds over do not add up), moved to now when late.
            let now = Instant::now();
            let mut begun = LAST_BEGIN.lock().unwrap_or_else(|e| e.into_inner());
            let target = begun.map_or(now, |b| b + clock_interval());
            *begun = Some(if now.saturating_duration_since(target) < Duration::from_millis(2) { target } else { now });
        }
        S_OK
    };
    #[cfg(feature = "diagnostics")]
    {
        use crate::copystat::{C, add};
        add(C::PaceWaits, 1);
        add(C::PaceUs, wait.min(limit).as_micros() as u64);
    }
    // A frame begun on a time-out takes no tick: its flip still does.
    if origin && (hr == S_OK || flags & TOKEN_ON_TIMEOUT != 0) {
        // Tokens count frames (consecutive), not ticks.
        let frame = FRAME.fetch_add(1, Ordering::Relaxed) + 1;
        // The title's frame as it begins one: the origin event's new token.
        larp_tracy::frame_mark_named!("title frame (origin event)");
        crate::host::tick();
        crate::cardmem::pressure_tick(frame);
        crate::stall::start();
        crate::reflex::submit_begin();
        if !token.is_null() {
            // SAFETY: checked non-null; the title passes its token.
            unsafe { token.write(frame) };
        }
    }
    #[cfg(feature = "diagnostics")]
    tracing::trace!(
        kind,
        timeout_ms,
        flags,
        hr,
        tick,
        wait_us = wait.as_micros() as u64,
        frame = current(),
        "frame wait: returned"
    );
    hr
}

/// Device method: no statistics are kept. The GDK reports unavailable records with S_FALSE.
pub(crate) extern "system" fn statistics(
    _: This,
    _token: u64,
    _kinds: u32,
    count: *mut u32,
    _out: *mut u8,
) -> HRESULT {
    if !count.is_null() {
        // SAFETY: checked non-null.
        unsafe { count.write(0) };
    }
    S_FALSE
}

/// Pause-menu idle power-saver: throttles frame presentation after sustained
/// inactivity while the title is on a pause menu, map, or the F10 overlay.
///
/// Configured via `LARP_PAUSE_IDLE_SECS` (unset or `0` = disabled) and
/// `LARP_PAUSE_IDLE_FPS` (default `5`, clamped to `1..=30` so frames keep
/// advancing and neither `larp-stall` nor the title's 30 s hang watchdog fires).
/// Any keyboard, mouse, or gamepad input wakes the pacer immediately.
mod pause_idle {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Condvar, Mutex, OnceLock};
    use std::time::{Duration, Instant};

    static PROBE: OnceLock<fn() -> bool> = OnceLock::new();
    static PAUSED: AtomicBool = AtomicBool::new(false);
    static ACTIVE: AtomicBool = AtomicBool::new(false);

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) struct Config {
        pub(super) after: Duration,
        pub(super) interval: Duration,
        pub(super) fps: u32,
    }

    pub(super) fn parse_config(secs: Option<&str>, fps: Option<&str>) -> Option<Config> {
        let secs = secs?.trim().parse::<u64>().ok()?;
        if secs == 0 {
            return None;
        }
        let fps = fps
            .and_then(|v| v.trim().parse::<u32>().ok())
            .unwrap_or(5)
            .clamp(1, 30);
        Some(Config {
            after: Duration::from_secs(secs),
            interval: Duration::from_micros(1_000_000 / u64::from(fps)),
            fps,
        })
    }

    fn config() -> Option<Config> {
        static CFG: OnceLock<Option<Config>> = OnceLock::new();
        *CFG.get_or_init(|| {
            let secs = std::env::var("LARP_PAUSE_IDLE_SECS").ok();
            let fps = std::env::var("LARP_PAUSE_IDLE_FPS").ok();
            let cfg = parse_config(secs.as_deref(), fps.as_deref());
            if let Some(cfg) = cfg {
                tracing::info!(
                    after_secs = cfg.after.as_secs(),
                    target_fps = cfg.fps,
                    "pause-menu idle power-saver enabled (LARP_PAUSE_IDLE_SECS=0 disables)"
                );
            }
            cfg
        })
    }

    #[derive(Default)]
    pub(super) struct State {
        paused_since: Option<Instant>,
        last_input: Option<Instant>,
        last_present: Option<Instant>,
        active: bool,
        entered_at: Option<Instant>,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub(super) enum Step {
        Normal,
        Resumed(&'static str, Duration),
        Throttle { entered: bool, deadline: Instant },
    }

    impl State {
        pub(super) fn note_input(&mut self, now: Instant) -> Option<Duration> {
            self.last_input = Some(now);
            self.last_present = None;
            if self.active {
                self.active = false;
                Some(
                    self.entered_at
                        .take()
                        .map_or(Duration::ZERO, |t| now.saturating_duration_since(t)),
                )
            } else {
                None
            }
        }

        pub(super) fn evaluate(&mut self, paused: bool, now: Instant, cfg: Config) -> Step {
            if !paused {
                self.paused_since = None;
                self.last_present = None;
                if self.active {
                    self.active = false;
                    let slept = self
                        .entered_at
                        .take()
                        .map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
                    return Step::Resumed("unpaused", slept);
                }
                return Step::Normal;
            }
            let since = *self.paused_since.get_or_insert(now);
            let idle_from = self.last_input.map_or(since, |inp| inp.max(since));
            if now.saturating_duration_since(idle_from) < cfg.after {
                self.last_present = None;
                if self.active {
                    self.active = false;
                    let slept = self
                        .entered_at
                        .take()
                        .map_or(Duration::ZERO, |t| now.saturating_duration_since(t));
                    return Step::Resumed("input", slept);
                }
                return Step::Normal;
            }
            let entered = !self.active;
            if entered {
                self.active = true;
                self.entered_at = Some(now);
            }
            let base = self.last_present.unwrap_or(now);
            Step::Throttle {
                entered,
                deadline: base + cfg.interval,
            }
        }
    }

    pub(super) struct Gate {
        pub(super) state: Mutex<State>,
        wake: Condvar,
    }

    impl Gate {
        pub(super) fn new() -> Self {
            Self {
                state: Mutex::new(State::default()),
                wake: Condvar::new(),
            }
        }

        pub(super) fn note_input(&self, active_flag: &AtomicBool, now: Instant) -> Option<Duration> {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let slept = s.note_input(now)?;
            active_flag.store(false, Ordering::Release);
            drop(s);
            self.wake.notify_all();
            Some(slept)
        }

        pub(super) fn pace_with(
            &self,
            paused_flag: &AtomicBool,
            active_flag: &AtomicBool,
            cfg: Config,
            probe: impl Fn() -> bool,
        ) {
            let paused = probe();
            if !paused && !paused_flag.load(Ordering::Acquire) && !active_flag.load(Ordering::Acquire) {
                return;
            }
            paused_flag.store(paused, Ordering::Release);
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            let now = Instant::now();
            match s.evaluate(paused, now, cfg) {
                Step::Normal => {
                    active_flag.store(false, Ordering::Release);
                }
                Step::Resumed(reason, slept) => {
                    active_flag.store(false, Ordering::Release);
                    drop(s);
                    tracing::info!(
                        slept_s = slept.as_secs(),
                        reason,
                        "pause-menu idle power-saver resumed"
                    );
                }
                Step::Throttle { entered, deadline } => {
                    active_flag.store(true, Ordering::Release);
                    if entered {
                        tracing::info!(
                            after_secs = cfg.after.as_secs(),
                            target_fps = cfg.fps,
                            "pause-menu idle power-saver engaged (LARP_PAUSE_IDLE_SECS=0 disables)"
                        );
                    }
                    while s.active {
                        let now = Instant::now();
                        if now >= deadline {
                            break;
                        }
                        let slice = (deadline - now).min(Duration::from_millis(50));
                        let (guard, _) = self.wake.wait_timeout(s, slice).unwrap_or_else(|e| e.into_inner());
                        s = guard;
                        if !s.active {
                            return;
                        }
                        if !probe() {
                            s.active = false;
                            s.paused_since = None;
                            s.last_present = None;
                            active_flag.store(false, Ordering::Release);
                            paused_flag.store(false, Ordering::Release);
                            let slept = s.entered_at.take().map_or(Duration::ZERO, |t| t.elapsed());
                            drop(s);
                            tracing::info!(
                                slept_s = slept.as_secs(),
                                reason = "unpaused",
                                "pause-menu idle power-saver resumed"
                            );
                            return;
                        }
                    }
                    if s.active {
                        s.last_present = Some(Instant::now());
                    }
                }
            }
        }
    }

    fn gate() -> &'static Gate {
        static GATE: OnceLock<Gate> = OnceLock::new();
        GATE.get_or_init(Gate::new)
    }

    pub(super) fn set_probe(probe: fn() -> bool) {
        let _ = PROBE.set(probe);
    }

    pub(super) fn active() -> bool {
        ACTIVE.load(Ordering::Acquire)
    }

    pub(super) fn note_input() {
        if config().is_none() || (!PAUSED.load(Ordering::Acquire) && !ACTIVE.load(Ordering::Acquire)) {
            return;
        }
        if let Some(slept) = gate().note_input(&ACTIVE, Instant::now()) {
            tracing::info!(
                slept_s = slept.as_secs(),
                reason = "input",
                "pause-menu idle power-saver resumed"
            );
        }
    }

    pub(super) fn pace() {
        let Some(cfg) = config() else { return };
        let Some(&probe) = PROBE.get() else { return };
        gate().pace_with(&PAUSED, &ACTIVE, cfg, probe);
    }
}

/// Registers the title pause-menu probe used by the pause-idle power-saver.
pub fn set_pause_probe(probe: fn() -> bool) {
    pause_idle::set_probe(probe);
}

/// Marks fresh user input (controller, keyboard, or mouse), resetting the
/// pause-idle timer and waking any active idle sleep immediately.
pub fn note_input_activity() {
    pause_idle::note_input();
}

/// Whether the pause-menu idle power-saver is currently throttling frames.
pub(crate) fn pause_idle_active() -> bool {
    pause_idle::active()
}

/// Enforces the low-FPS pause-idle pace after a present when idle in the pause menu.
pub(crate) fn pace_pause_idle() {
    pause_idle::pace();
}

#[cfg(test)]
mod pause_idle_tests {
    use super::*;

    #[test]
    fn pause_idle_parses_config_and_throttles_only_after_idle_seconds() {
        assert_eq!(pause_idle::parse_config(None, None), None);
        assert_eq!(pause_idle::parse_config(Some("0"), Some("5")), None);
        assert_eq!(pause_idle::parse_config(Some("bad"), Some("5")), None);
        let cfg = pause_idle::parse_config(Some("15"), None).unwrap();
        assert_eq!(cfg.after, Duration::from_secs(15));
        assert_eq!(cfg.fps, 5);
        assert_eq!(cfg.interval, Duration::from_millis(200));
        // FPS clamps to 1..=30.
        assert_eq!(pause_idle::parse_config(Some("10"), Some("0")).unwrap().fps, 1);
        assert_eq!(pause_idle::parse_config(Some("10"), Some("120")).unwrap().fps, 30);

        let mut s = pause_idle::State::default();
        let t0 = Instant::now();
        // Not paused: never throttles.
        assert_eq!(s.evaluate(false, t0, cfg), pause_idle::Step::Normal);
        // Enter pause at t0 + 1s: stays Normal until 15s elapsed.
        let t_pause = t0 + Duration::from_secs(1);
        assert_eq!(s.evaluate(true, t_pause, cfg), pause_idle::Step::Normal);
        assert_eq!(
            s.evaluate(true, t_pause + Duration::from_secs(14), cfg),
            pause_idle::Step::Normal
        );
        // Input at +10s resets the idle timer inside pause menu.
        assert_eq!(s.note_input(t_pause + Duration::from_secs(10)), None);
        assert_eq!(
            s.evaluate(true, t_pause + Duration::from_secs(24), cfg),
            pause_idle::Step::Normal
        );
        // 15s after last input (+25s): enters throttle mode.
        let t_engage = t_pause + Duration::from_secs(25);
        assert_eq!(
            s.evaluate(true, t_engage, cfg),
            pause_idle::Step::Throttle {
                entered: true,
                deadline: t_engage + cfg.interval,
            }
        );
        // Subsequent tick while still idle stays throttled (`entered: false`).
        assert!(matches!(
            s.evaluate(true, t_engage + Duration::from_millis(200), cfg),
            pause_idle::Step::Throttle { entered: false, .. }
        ));
        // Input while throttled wakes immediately and reports slept duration.
        let slept = s.note_input(t_engage + Duration::from_secs(30));
        assert_eq!(slept, Some(Duration::from_secs(30)));
        assert_eq!(
            s.evaluate(true, t_engage + Duration::from_secs(31), cfg),
            pause_idle::Step::Normal
        );
        // Re-engage, then unpause: resumes immediately with "unpaused".
        let t_re = t_engage + Duration::from_secs(50);
        assert!(matches!(
            s.evaluate(true, t_re, cfg),
            pause_idle::Step::Throttle { entered: true, .. }
        ));
        assert_eq!(
            s.evaluate(false, t_re + Duration::from_secs(12), cfg),
            pause_idle::Step::Resumed("unpaused", Duration::from_secs(12))
        );
    }

    #[test]
    fn pause_idle_background_input_wakes_one_fps_sleep_before_deadline() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};

        let mut cfg = pause_idle::parse_config(Some("15"), Some("1")).unwrap();
        assert_eq!(cfg.interval, Duration::from_secs(1));
        cfg.after = Duration::from_millis(1);

        let gate = Arc::new(pause_idle::Gate::new());
        let paused_flag = Arc::new(AtomicBool::new(true));
        let active_flag = Arc::new(AtomicBool::new(false));

        // Seed state as paused and wait past `cfg.after` so `pace_with` enters
        // the 1-second throttle sleep immediately (without subtracting from `Instant::now()`).
        {
            let mut s = gate.state.lock().unwrap();
            let _ = s.evaluate(true, Instant::now(), cfg);
        }
        std::thread::sleep(Duration::from_millis(5));

        // Simulate the independent background `"gameinput: poll"` thread waking
        // the blocked Present thread mid-sleep via `note_input`.
        let bg_gate = Arc::clone(&gate);
        let bg_active = Arc::clone(&active_flag);
        let waker = std::thread::spawn(move || {
            let start = Instant::now();
            while !bg_active.load(Ordering::Acquire) {
                assert!(start.elapsed() < Duration::from_secs(1), "pace_with never entered sleep");
                std::thread::sleep(Duration::from_millis(2));
            }
            std::thread::sleep(Duration::from_millis(20));
            bg_gate.note_input(&bg_active, Instant::now())
        });

        let began = Instant::now();
        gate.pace_with(&paused_flag, &active_flag, cfg, || true);
        let elapsed = began.elapsed();

        let woke = waker.join().unwrap();
        assert!(woke.is_some(), "background input should wake an active throttle sleep");
        assert!(
            elapsed < Duration::from_millis(500),
            "background input must wake 1 FPS (1000 ms) sleep early, took {elapsed:?}"
        );
        assert!(!active_flag.load(Ordering::Acquire));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_frame_statistics_are_unavailable_and_leave_output_untouched() {
        let mut count = 1;
        let mut out = [0xa5; 64];
        let status = statistics(std::ptr::null(), 1, 0x11100, &mut count, out.as_mut_ptr());
        assert_eq!(status, S_FALSE);
        assert_eq!(count, 0);
        assert_eq!(out, [0xa5; 64]);
    }

    #[test]
    fn the_cap_paces_in_place_of_a_stale_interval() {
        let sixtieth = SIXTIETH;
        assert_eq!(paced(sixtieth, 30), Duration::from_nanos(33_333_333));
        assert_eq!(paced(sixtieth, 40), Duration::from_millis(25));
        // No cap seen: the title's own.
        assert_eq!(paced(sixtieth, 0), sixtieth);
    }

    #[test]
    fn the_clock_keeps_to_the_cap_and_to_the_title_without_one() {
        let interval = || clock().as_ref().map(|c| c.interval);
        // A cap seen before the clock is made by a wait.
        set_cap(40);
        next_tick(ORIGIN);
        assert_eq!(interval(), Some(Duration::from_millis(25)));
        // The title asking for another interval does not undo it.
        set_interval(std::ptr::null_mut(), std::ptr::null_mut(), 33_333, 0, 0);
        assert_eq!(interval(), Some(Duration::from_millis(25)));
        // The cap taken away: the title's last interval again.
        set_cap(0);
        assert_eq!(interval(), Some(Duration::from_micros(33_333)));
        *clock() = None;
    }
}
