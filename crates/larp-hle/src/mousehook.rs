//! Direct 1:1 camera injection (`look_pull`, build 1.0.2.1, RVAs from preferred
//! base `0x140000000`) shared by direct mouse camera (`LARP_MOUSE_CAMERA=direct`,
//! default on when MnK is active; set `LARP_MOUSE_CAMERA=stick|0|off` to restore
//! emulated right-stick camera) and SDL3 gyroscope aiming (`gyro_aim` /
//! `LARP_GYRO_AIM`).
//!
//! Ported from Darner (`crates/darner-hle/src/mousehook.rs`, GPL-3.0,
//! TrustNo1, git.gtahub.st/trustno1/Darner): the look hook and the radial
//! wheel check.
//!
//! Hooks `look_pull` (`0x140e4e3d0`), the one consumer that fills the
//! `LookInputBlock` `(dHeading, dPitch)` radian deltas for both of the
//! title's look cameras. When it returns:
//! - If `LARP_MOUSE_CAMERA=direct` is active and the mouse is captured, raw
//!   mouse counts scaled by sensitivity and the title's zoom (`[block+0x30]`,
//!   `[block+0x34]`) are added to `[block+0x00]` (heading) and `[block+0x04]`
//!   (pitch). `active()` / `camera_live()` report the direct mouse camera
//!   only; the hook is also placed for gyro aiming when it is not on.
//! - Independently, if gyro aiming is enabled (`crate::gyro::enabled()`),
//!   accumulated SDL3 gyro radians are injected whenever an aiming reticle /
//!   aiming state is active on screen (verified from `ReticleDataModel` at
//!   `+0x074f_8aa8`, HUD visibility at `+0x0a02_d008`, and `LookInputBlock`
//!   zoom), composing cleanly with right-stick input while suppressing gyro in
//!   menus, pause, map, and radial wheels.
//!
//! Nothing is hooked unless the hook's prologue matches build 1.0.2.1's bytes.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use larp_loader::callhook::{self, Regs};

use crate::modules::gameinput::mouse;

const PREFERRED: usize = 0x1_4000_0000;
const LOOK_PULL: usize = 0x00e4_e3d0;
const LOOK_PULL_PROLOGUE: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53];

const ENGINE_TIME_MS: usize = 0x0abb_ef40;
const UI_FRONTEND_ACTIVE: usize = 0x0984_8c01;
const USER_PAUSE: usize = 0x0abb_e2e0;
const MENU_PAUSE: usize = 0x0abb_e2e1;
const SYS_PAUSE: usize = 0x0744_6278;
const LOCAL_PLAYER: usize = 0x0ab5_6e38;
const UI_HUD_MGR: usize = 0x0999_abd8;
const HUD_STD_STATE_VFN: usize = 0x04df_8430;

/// Verified build 1.0.2.1 reticle & aiming state globals (`ReticleDataModel::Update` at `0x140bbb140`).
const RETICLE_DATA_MODEL: usize = 0x074f_8aa8;
const HUD_VISIBILITY_MGR: usize = 0x0a02_d008;
const RETICLE_IS_AIMING_AT: usize = 0x71;
const RETICLE_TYPE_HASH_AT: usize = 0x38;
const RETICLE_HUD_SLOT_AT: usize = 0x19c;
const SNIPER_RETICLE_HASH: u32 = 0x9463_8209; // joaat("sniper")

const HUD_QUICK_SELECT: u32 = 0x2c79_0e9c; // joaat("hud_quick_select"): weapon / equipment / radio wheel
const HUD_PAUSE_MENU: u32 = 0x01c4_6ad2; // joaat("pause_menu")
const HUD_SHOP_MENU: u32 = 0x4ce0_2008; // joaat("shop_menu")

/// Radians per mouse count at `sensitivity = 1.0` (Darner's default).
const DEFAULT_CAMERA_SENS: f32 = 0.0015;
/// The camera counts as live while the title asked for it this recently.
const LIVE_US: u64 = 100_000;
/// A second look camera that asks within this time gets the same motion.
const BLEND_US: u64 = 1_500;
/// Maximum age of the cached radial-wheel hint before falling back to a live HUD check.
const RADIAL_HINT_MAX_AGE_US: u64 = 50_000;

/// The image, once the look hook is in (0: not hooked).
static BASE: AtomicUsize = AtomicUsize::new(0);
/// Whether direct 1:1 mouse camera injection is active (`*WANTED` and `look_pull` hooked).
static DIRECT_MOUSE_ACTIVE: AtomicBool = AtomicBool::new(false);
static AFTER: AtomicUsize = AtomicUsize::new(0);
/// Cached radial-wheel flag refreshed on the 8 ms poll so `look_returned` avoids
/// walking the HUD table on the camera thread.
static RADIAL_WHEEL_CACHED: AtomicBool = AtomicBool::new(false);
static RADIAL_WHEEL_CACHED_US: AtomicU64 = AtomicU64::new(0);
/// Mouse counts not yet given to the camera.
static CAM_DX: AtomicI32 = AtomicI32::new(0);
static CAM_DY: AtomicI32 = AtomicI32::new(0);
/// When the title last asked for the camera (µs since [`START`]; 0: never).
static LAST_LOOK_US: AtomicU64 = AtomicU64::new(0);
/// `(block, when, dx, dy)` of the last hand-out, for the second camera.
static BLEND_LATCH: Mutex<(usize, u64, i32, i32)> = Mutex::new((0, 0, 0, 0));
/// When gyro last injected into a look camera (µs since [`START`]; 0: never).
static LAST_GYRO_LOOK_US: AtomicU64 = AtomicU64::new(0);
/// `(block, when, d_heading, d_pitch)` of the last gyro hand-out, for dual look cameras.
static GYRO_BLEND_LATCH: Mutex<(usize, u64, f32, f32)> = Mutex::new((0, 0, 0.0, 0.0));
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

fn parse_direct_camera(value: Option<&str>) -> bool {
    match value.map(|v| v.trim().to_ascii_lowercase()) {
        None => true,
        Some(v) if v.is_empty() => true,
        Some(v) => !matches!(v.as_str(), "0" | "off" | "false" | "no" | "stick" | "emulated"),
    }
}

/// Direct 1:1 mouse camera is on by default when mouse and keyboard are active,
/// unless opted out via `LARP_MOUSE_CAMERA=stick|0|off|false|emulated`.
static WANTED: LazyLock<bool> = LazyLock::new(|| {
    mouse::mnk_enabled() && parse_direct_camera(std::env::var("LARP_MOUSE_CAMERA").ok().as_deref())
});
/// Radians per count at `sensitivity = 1.0` (`LARP_MOUSE_CAMERA_SENS`).
static CAMERA_SENS: LazyLock<f32> = LazyLock::new(|| {
    std::env::var("LARP_MOUSE_CAMERA_SENS")
        .ok()
        .and_then(|v| v.trim().parse::<f32>().ok())
        .filter(|v| v.is_finite() && (0.00005..=0.05).contains(v))
        .unwrap_or(DEFAULT_CAMERA_SENS)
});

thread_local! {
    /// Calls of `look_pull` under way on this thread: `(real_ret, block)`.
    static LOOK_CALLS: RefCell<Vec<(u64, u64)>> = const { RefCell::new(Vec::new()) };
}

fn now_us() -> u64 {
    START.elapsed().as_micros() as u64 + 1
}

fn ptr_ok(at: u64) -> bool {
    at >= 0x1_0000 && (at >> 47) == 0 && (at & 3) == 0
}

/// The mapped image's size, from its headers.
fn image_size(base: usize) -> usize {
    // SAFETY: a mapped image keeps its headers: `e_lfanew` at 0x3c, and the
    // 64-bit optional header's `SizeOfImage` at NT headers + 0x50.
    unsafe {
        let nt = base + ((base + 0x3c) as *const u32).read_unaligned() as usize;
        ((nt + 0x50) as *const u32).read_unaligned() as usize
    }
}

fn bytes(base: usize, rva: usize, n: usize) -> Vec<u8> {
    if rva.saturating_add(n) > image_size(base) {
        return Vec::new();
    }
    // SAFETY: inside the mapped image, whose headers gave its size.
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, n) }.to_vec()
}

/// Whether the direct 1:1 mouse camera hook is installed (`LARP_MOUSE_CAMERA=direct`).
pub fn active() -> bool {
    DIRECT_MOUSE_ACTIVE.load(Ordering::Acquire)
}

/// Whether the underlying `look_pull` camera hook is installed (for direct mouse or gyro).
pub fn look_hook_installed() -> bool {
    BASE.load(Ordering::Acquire) != 0
}

/// Refreshes the cached radial-wheel state from the 8 ms input poll thread.
pub fn refresh_radial_wheel_cache() -> bool {
    let open = is_radial_wheel_active();
    RADIAL_WHEEL_CACHED.store(open, Ordering::Relaxed);
    RADIAL_WHEEL_CACHED_US.store(now_us(), Ordering::Release);
    open
}

fn cached_radial_wheel_active() -> bool {
    let last = RADIAL_WHEEL_CACHED_US.load(Ordering::Acquire);
    if last != 0 && now_us().saturating_sub(last) <= RADIAL_HINT_MAX_AGE_US {
        RADIAL_WHEEL_CACHED.load(Ordering::Relaxed)
    } else {
        is_radial_wheel_active()
    }
}

/// Raw mouse motion (counts), from `WM_INPUT` while the mouse is captured.
pub fn add_motion(dx: i32, dy: i32) {
    if DIRECT_MOUSE_ACTIVE.load(Ordering::Relaxed) {
        CAM_DX.fetch_add(dx, Ordering::Relaxed);
        CAM_DY.fetch_add(dy, Ordering::Relaxed);
    }
}

/// Drops motion not yet given to the camera (the mouse was let go).
pub fn clear_motion() {
    CAM_DX.store(0, Ordering::Relaxed);
    CAM_DY.store(0, Ordering::Relaxed);
}

/// Whether the mouse turns the camera directly now: the hook is in, the
/// title asked for the camera lately, and no weapon / radio wheel is open.
/// Otherwise the mouse goes to the right stick.
pub fn camera_live() -> bool {
    if !DIRECT_MOUSE_ACTIVE.load(Ordering::Relaxed) || mouse::right_stick_mouse_active() {
        return false;
    }
    let last = LAST_LOOK_US.load(Ordering::Relaxed);
    last != 0 && now_us().saturating_sub(last) < LIVE_US && !cached_radial_wheel_active()
}

/// The motion since the last hand-out; repeated for the second camera that
/// asks within [`BLEND_US`]. Motion gathered while the camera was not asked
/// for (menus, the map) is dropped, so the view does not jump afterwards.
fn take_motion(block: usize) -> (i32, i32) {
    let now = now_us();
    let last = LAST_LOOK_US.swap(now, Ordering::Relaxed);
    let mut latch = BLEND_LATCH.lock().unwrap_or_else(|e| e.into_inner());
    let (last_block, last_us, last_dx, last_dy) = *latch;
    if block != last_block && last_block != 0 && now.saturating_sub(last_us) < BLEND_US {
        return (last_dx, last_dy);
    }
    let dx = CAM_DX.swap(0, Ordering::AcqRel);
    let dy = CAM_DY.swap(0, Ordering::AcqRel);
    let (dx, dy) = if last == 0 || now.saturating_sub(last) >= LIVE_US { (0, 0) } else { (dx, dy) };
    *latch = (block, now, dx, dy);
    (dx, dy)
}

/// Drains buffered gyro radians for `block`, repeating the same delta to a
/// second look camera blending within [`BLEND_US`], and dropping stale motion
/// accumulated before aiming started.
fn take_gyro_motion(block: usize) -> (f32, f32) {
    let now = now_us();
    let last = LAST_GYRO_LOOK_US.swap(now, Ordering::Relaxed);
    let mut latch = GYRO_BLEND_LATCH.lock().unwrap_or_else(|e| e.into_inner());
    let (last_block, last_us, last_dh, last_dp) = *latch;
    if block != last_block && last_block != 0 && now.saturating_sub(last_us) < BLEND_US {
        return (last_dh, last_dp);
    }
    let (dh, dp) = crate::gyro::take_radians();
    let (dh, dp) = if last == 0 || now.saturating_sub(last) >= LIVE_US {
        (0.0, 0.0)
    } else {
        (dh, dp)
    };
    *latch = (block, now, dh, dp);
    (dh, dp)
}

fn clear_gyro_latch() {
    crate::gyro::clear_motion();
    LAST_GYRO_LOOK_US.store(0, Ordering::Relaxed);
    let mut latch = GYRO_BLEND_LATCH.lock().unwrap_or_else(|e| e.into_inner());
    *latch = (0, 0, 0.0, 0.0);
}

unsafe extern "C" fn look_entered(regs: *mut Regs) {
    // SAFETY: `callhook`'s saved volatile registers and stack return slot.
    let regs = unsafe { &mut *regs };
    let block = regs.rcx;
    if !ptr_ok(block) {
        return;
    }
    LOOK_CALLS.with(|c| c.borrow_mut().push((regs.ret, block)));
    regs.ret = AFTER.load(Ordering::Relaxed) as u64;
}

/// Adds `(dh, dp)` radians to `LookInputBlock` and updates its "looked lately" fields.
///
/// # Safety
/// `block` is a live `LookInputBlock` whose callee just filled `+0x00..+0x98`,
/// and `base + ENGINE_TIME_MS` lies inside mapped `.data`.
unsafe fn inject_look_delta(base: usize, block: u64, dh: f32, dp: f32) {
    if !dh.is_finite() || !dp.is_finite() || (dh == 0.0 && dp == 0.0) {
        return;
    }
    // SAFETY: caller guarantees `block` and `base + ENGINE_TIME_MS` are valid.
    unsafe {
        let heading_ptr = (block as *mut u8).cast::<f32>();
        let pitch_ptr = (block as *mut u8).add(0x04).cast::<f32>();
        let cur_h = heading_ptr.read_unaligned();
        let cur_p = pitch_ptr.read_unaligned();
        heading_ptr.write_unaligned(if cur_h.is_finite() { cur_h + dh } else { dh });
        pitch_ptr.write_unaligned(if cur_p.is_finite() { cur_p + dp } else { dp });
        // The block's "looked lately" fields, as a stick that moved.
        let now_ms = ((base + ENGINE_TIME_MS) as *const u32).read_unaligned();
        (block as *mut u8).add(0x8c).cast::<f32>().write_unaligned(1.0);
        (block as *mut u8).add(0x90).cast::<u32>().write_unaligned(now_ms);
        (block as *mut u8).add(0x94).write(1);
    }
}

unsafe extern "C" fn look_returned(_rax: u64, slot: *mut u64) {
    let Some((ret, block)) = LOOK_CALLS.with(|c| c.borrow_mut().pop()) else {
        crate::hook_return_lost("the mouse look hook (mousehook)");
    };
    // SAFETY: `after_code`'s return-address slot on the stack.
    unsafe { *slot = ret };

    let base = BASE.load(Ordering::Relaxed);
    if base == 0 {
        return;
    }

    let _ = std::panic::catch_unwind(|| {
        // SAFETY: `block` is the live `LookInputBlock` whose callee just filled `+0x00..+0x38`.
        let (zoom_x, zoom_y) = unsafe {
            (
                (block as *const u8).add(0x30).cast::<f32>().read_unaligned(),
                (block as *const u8).add(0x34).cast::<f32>().read_unaligned(),
            )
        };
        let sx = if zoom_x.is_finite() && (0.02..=2.0).contains(&zoom_x) { zoom_x } else { 1.0 };
        let sy = if zoom_y.is_finite() && (0.02..=2.0).contains(&zoom_y) { zoom_y } else { 1.0 };

        let mut total_dh = 0.0f32;
        let mut total_dp = 0.0f32;

        // Direct 1:1 mouse camera (`LARP_MOUSE_CAMERA=direct`), unchanged behavior for M&K.
        if DIRECT_MOUSE_ACTIVE.load(Ordering::Relaxed) {
            if !mouse::mouse_captured() {
                clear_motion();
                LAST_LOOK_US.store(now_us(), Ordering::Relaxed);
            } else if cached_radial_wheel_active() || mouse::right_stick_mouse_active() {
                clear_motion();
            } else {
                let (dx, dy) = take_motion(block as usize);
                if dx != 0 || dy != 0 {
                    let sens = *CAMERA_SENS * mouse::camera_look_sensitivity();
                    let invert_y = mouse::look_invert_y();
                    // Z up, right handed: mouse right (+dx) turns clockwise (-heading),
                    // mouse up (-dy) raises pitch.
                    total_dh += -(dx as f32) * sens * sx;
                    total_dp += if invert_y { dy as f32 } else { -(dy as f32) } * sens * sy;
                }
            }
        }

        // SDL3 gyro aiming: active whenever an aiming reticle / aiming state is on screen.
        if crate::gyro::enabled() {
            if is_aiming_reticle_active(base, zoom_x, zoom_y) {
                let (gh, gp) = take_gyro_motion(block as usize);
                if gh != 0.0 || gp != 0.0 {
                    let sens = crate::gyro::sensitivity();
                    total_dh += gh * sens * sx;
                    total_dp += gp * sens * sy;
                }
            } else {
                clear_gyro_latch();
            }
        }

        if total_dh != 0.0 || total_dp != 0.0 {
            // SAFETY: `block` and `base + ENGINE_TIME_MS` are valid for this live call.
            unsafe { inject_look_delta(base, block, total_dh, total_dp) };
        }
    });
}

/// Whether the HUD component `hash` is shown, from the HUD manager's sorted
/// table (`count` entries at `entries`).
unsafe fn hud_comp_visible(base: usize, entries: u64, count: usize, hash: u32) -> bool {
    let (mut lo, mut hi) = (0usize, count);
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let entry = entries + (mid * 16) as u64;
        // SAFETY: the caller checked `entries` points at a table of `count` entries.
        let entry_hash = unsafe { (entry as *const u32).read_unaligned() };
        match entry_hash.cmp(&hash) {
            std::cmp::Ordering::Less => lo = mid + 1,
            std::cmp::Ordering::Greater => hi = mid,
            std::cmp::Ordering::Equal => {
                // SAFETY: each pointer is checked before it is read through.
                unsafe {
                    let comp = ((entry + 8) as *const u64).read_unaligned();
                    if !ptr_ok(comp) {
                        return false;
                    }
                    let vtbl = (comp as *const u64).read_unaligned();
                    if !ptr_ok(vtbl)
                        || ((vtbl + 0x28) as *const u64).read_unaligned()
                            != (base + HUD_STD_STATE_VFN) as u64
                    {
                        return false;
                    }
                    if ((comp + 0x3a) as *const u8).read() != 2
                        || ((comp + 0x38) as *const u16).read_unaligned() != 0
                    {
                        return false;
                    }
                    let vis = ((comp + 0x34) as *const u32).read_unaligned();
                    return (vis & 2) != 0 || (vis & 1) == 0;
                }
            }
        }
    }
    false
}

/// The HUD table, when it is there: `(entries, count)`.
unsafe fn hud_table(base: usize) -> Option<(u64, usize)> {
    // SAFETY: `base + UI_HUD_MGR` lies in the known build's `.data`; the
    // manager is checked before it is read through.
    unsafe {
        let mgr = ((base + UI_HUD_MGR) as *const u64).read_unaligned();
        if !ptr_ok(mgr) {
            return None;
        }
        let entries = ((mgr + 0x20) as *const u64).read_unaligned();
        let count = ((mgr + 0x28) as *const u16).read_unaligned() as usize;
        ((1..=4096).contains(&count) && ptr_ok(entries)).then_some((entries, count))
    }
}

/// Whether the title shows its weapon / equipment / radio wheel
/// (`hud_quick_select`), and no pause or shop menu. Only with the direct
/// mouse camera, as before the look hook was also placed for gyro aiming:
/// for everyone else the mouse input path sees no wheel, as it did.
pub fn is_radial_wheel_active() -> bool {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 || !DIRECT_MOUSE_ACTIVE.load(Ordering::Acquire) {
        return false;
    }
    // SAFETY: `BASE` is set only for the known build; the RVAs lie in its `.data`.
    unsafe {
        if *((base + UI_FRONTEND_ACTIVE) as *const u8) != 0
            || *((base + USER_PAUSE) as *const u8) != 0
            || *((base + MENU_PAUSE) as *const u8) != 0
            || *((base + SYS_PAUSE) as *const u8) != 0
            || ((base + LOCAL_PLAYER) as *const u64).read_unaligned() == 0
        {
            return false;
        }
        if let Some((entries, count)) = hud_table(base) {
            if hud_comp_visible(base, entries, count, HUD_PAUSE_MENU)
                || hud_comp_visible(base, entries, count, HUD_SHOP_MENU)
            {
                return false;
            }
            return hud_comp_visible(base, entries, count, HUD_QUICK_SELECT);
        }
    }
    false
}

/// Whether `len` bytes at `at` are committed, readable memory (`VirtualQuery`):
/// for the one read indexed by the title's own data, whose table bound is
/// unknown.
fn readable(at: u64, len: u64) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
    };
    if !ptr_ok(at) {
        return false;
    }
    // SAFETY: a plain C struct, all-zero valid.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: a query of our own address space into a local of the right size.
    let got = unsafe {
        VirtualQuery(
            at as *const std::ffi::c_void,
            &mut info,
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };
    let end = info.BaseAddress as u64 + info.RegionSize as u64;
    got != 0
        && info.State == MEM_COMMIT
        && info.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0
        && info.Protect != PAGE_EXECUTE
        && at.checked_add(len).is_some_and(|e| e <= end)
}

/// Validates and reads the title's reticle / aiming state from `ReticleDataModel*`,
/// HUD visibility table (`HUD_VISIBILITY_MGR`), and camera zoom scale.
///
/// # Safety
/// Every non-zero pointer passed in must either fail [`ptr_ok`] or point to valid
/// memory with the title's build 1.0.2.1 `ReticleDataModel` / HUD visibility layout.
unsafe fn reticle_aiming_from_ptrs(
    reticle_model: u64,
    hud_vis_mgr: u64,
    zoom_x: f32,
    zoom_y: f32,
) -> bool {
    // Any zoomed camera (sniper scope, binoculars, camera viewfinder, zoomed ADS)
    // activates gyro even if the standard weapon reticle HUD slot is hidden.
    let zoomed = (zoom_x.is_finite() && zoom_x > 0.02 && zoom_x < 0.99)
        || (zoom_y.is_finite() && zoom_y > 0.02 && zoom_y < 0.99);
    if zoomed {
        return true;
    }

    if !ptr_ok(reticle_model) {
        return false;
    }

    // SAFETY: `reticle_model` passed `ptr_ok` and points to the title's
    // `ReticleDataModel` (updated every frame by `0x140bbb140`).
    unsafe {
        // Check the HUD visibility hide-flag array (`*(base + 0x0a02_d008)` -> `+0x08`,
        // indexed by `ReticleDataModel+0x19c` as `0x140bbb2ac..0x140bbb2d4` reads it).
        // Non-zero means the reticle HUD slot is suppressed (cutscene / hidden HUD).
        // The index is the title's; the table's bound is not known, so the flag is
        // read only from committed memory ([`readable`]).
        if ptr_ok(hud_vis_mgr) {
            let slots = ((hud_vis_mgr + 0x08) as *const u64).read_unaligned();
            let slot_idx =
                ((reticle_model + RETICLE_HUD_SLOT_AT as u64) as *const u32).read_unaligned()
                    as u64;
            let flag = slots.wrapping_add(slot_idx * 8 + 4);
            if ptr_ok(slots)
                && slot_idx < 4096
                && readable(flag, 4)
                && (flag as *const u32).read_unaligned() != 0
            {
                return false;
            }
        }

        // `+0x71` (`sfIsAiming`): combines ped targeting (`0x14520f7a0`),
        // `CPed::IsAiming` (`0x144edd090`: ADS hold & toggle, hipfire aim, drive-by,
        // cover aim, throwables), and vehicle/mounted weapon aim (`0x140c92020`)
        // (by static analysis). In play, gyro does not move the camera when
        // aiming from a vehicle yet; on foot it does.
        let sf_is_aiming = ((reticle_model + RETICLE_IS_AIMING_AT as u64) as *const u8).read() != 0;
        if sf_is_aiming {
            return true;
        }

        // `+0x38` (`sfSetReticleType`): catch sniper scope reticle (`0x94638209`)
        // even if `sfIsAiming` is momentarily cleared during bolt/reload.
        let reticle_hash =
            ((reticle_model + RETICLE_TYPE_HASH_AT as u64) as *const u32).read_unaligned();
        reticle_hash == SNIPER_RETICLE_HASH
    }
}

/// Whether an aiming reticle / aiming state is currently active in gameplay
/// (and no pause, frontend, shop, map, radial wheel, or F10 menu is open).
fn is_aiming_reticle_active(base: usize, zoom_x: f32, zoom_y: f32) -> bool {
    if base == 0
        || crate::settings::is_open()
        || larp_gpu::pipeline::holding_input()
        || crate::mapmouse::is_map_active()
    {
        return false;
    }
    // SAFETY: `base` is set only for build 1.0.2.1; RVAs lie in its mapped `.data`.
    unsafe {
        if *((base + UI_FRONTEND_ACTIVE) as *const u8) != 0
            || *((base + USER_PAUSE) as *const u8) != 0
            || *((base + MENU_PAUSE) as *const u8) != 0
            || *((base + SYS_PAUSE) as *const u8) != 0
            || ((base + LOCAL_PLAYER) as *const u64).read_unaligned() == 0
        {
            return false;
        }
        if let Some((entries, count)) = hud_table(base)
            && (hud_comp_visible(base, entries, count, HUD_PAUSE_MENU)
                || hud_comp_visible(base, entries, count, HUD_SHOP_MENU)
                || hud_comp_visible(base, entries, count, HUD_QUICK_SELECT))
        {
            return false;
        }
        let reticle_model = ((base + RETICLE_DATA_MODEL) as *const u64).read_unaligned();
        let hud_vis_mgr = ((base + HUD_VISIBILITY_MGR) as *const u64).read_unaligned();
        reticle_aiming_from_ptrs(reticle_model, hud_vis_mgr, zoom_x, zoom_y)
    }
}

/// Places the `look_pull` hook on build 1.0.2.1 (when its prologue matches) so
/// direct mouse (`LARP_MOUSE_CAMERA=direct`) and live-toggleable SDL3 gyro
/// aiming both work without requiring a restart.
///
/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub unsafe fn install(base: usize) {
    let want_mouse = *WANTED;
    let found = bytes(base, LOOK_PULL, LOOK_PULL_PROLOGUE.len());
    if found != LOOK_PULL_PROLOGUE {
        if want_mouse {
            tracing::warn!(
                ?found,
                "mouse camera: the title's look function differs (another build?): the mouse stays on the right stick"
            );
        } else {
            tracing::debug!(
                ?found,
                "look hook: the title's look function differs (another build?); gyro camera injection unavailable"
            );
        }
        return;
    }
    let stub = match callhook::after_stub(look_returned) {
        Ok(stub) => stub,
        Err(e) => {
            tracing::warn!(error = %e, "look hook: after_stub failed; direct mouse / gyro camera unavailable");
            return;
        }
    };
    AFTER.store(stub, Ordering::Relaxed);
    BASE.store(base, Ordering::Release);
    // SAFETY: the caller's promise; `hook_entry` checks the 8-byte prologue again.
    match unsafe { callhook::hook_entry(base + LOOK_PULL, &LOOK_PULL_PROLOGUE, look_entered) } {
        Ok(()) => {
            if want_mouse {
                DIRECT_MOUSE_ACTIVE.store(true, Ordering::Release);
                tracing::info!(
                    at = format_args!("{:#x}", PREFERRED + LOOK_PULL),
                    radians_per_count = *CAMERA_SENS,
                    "mouse camera: direct 1:1 camera hook installed (LARP_MOUSE_CAMERA=direct)"
                );
            } else {
                tracing::info!(
                    at = format_args!("{:#x}", PREFERRED + LOOK_PULL),
                    "look hook: installed for live gyro aiming (mouse camera unchanged)"
                );
            }
        }
        Err(e) => {
            BASE.store(0, Ordering::Release);
            DIRECT_MOUSE_ACTIVE.store(false, Ordering::Release);
            tracing::warn!(error = %e, "look hook: hook not placed; direct mouse / gyro camera unavailable");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_camera_defaults_on_with_stick_opt_out() {
        assert!(parse_direct_camera(None));
        assert!(parse_direct_camera(Some("")));
        assert!(parse_direct_camera(Some("direct")));
        assert!(parse_direct_camera(Some("1")));
        assert!(parse_direct_camera(Some("native")));
        assert!(!parse_direct_camera(Some("stick")));
        assert!(!parse_direct_camera(Some("emulated")));
        assert!(!parse_direct_camera(Some("0")));
        assert!(!parse_direct_camera(Some("off")));
        assert!(!parse_direct_camera(Some("false")));
        assert!(!parse_direct_camera(Some(" OFF ")));
    }

    #[test]
    fn reticle_memory_validation_and_gating() {
        // Synthetic ReticleDataModel (0x200 bytes) and HUD visibility manager
        // (+0x08 -> 8 slots of (id, suppressed)), written only through raw pointers.
        let model: *mut u8 = Box::into_raw(Box::new([0u64; 0x200 / 8])).cast();
        let slots: *mut u32 = Box::into_raw(Box::new([0u32; 16])).cast();
        let vis: *mut u64 = Box::into_raw(Box::new([0u64; 4])).cast();
        let (model_ptr, vis_ptr) = (model as u64, vis as u64);
        // SAFETY: our own boxed buffers, in bounds; freed at the end.
        unsafe {
            vis.add(1).write(slots as u64);
            model.add(RETICLE_HUD_SLOT_AT).cast::<u32>().write_unaligned(3);
            let aiming = |on: bool| model.add(RETICLE_IS_AIMING_AT).write(u8::from(on));
            let suppressed = |on: bool| slots.add(3 * 2 + 1).write(u32::from(on));

            // 1. Idle (not aiming, zoom 1.0) -> false.
            assert!(!reticle_aiming_from_ptrs(model_ptr, vis_ptr, 1.0, 1.0));
            // 2. Aiming (sfIsAiming=1, not suppressed) -> true.
            aiming(true);
            assert!(reticle_aiming_from_ptrs(model_ptr, vis_ptr, 1.0, 1.0));
            // 3. Reticle HUD slot suppressed (cutscene / hidden HUD) blocks an
            //    unzoomed reticle -> false.
            suppressed(true);
            assert!(!reticle_aiming_from_ptrs(model_ptr, vis_ptr, 1.0, 1.0));
            // 4. A zoomed camera (scope / binoculars / viewfinder) aims even when
            //    the reticle HUD slot is hidden.
            assert!(reticle_aiming_from_ptrs(model_ptr, vis_ptr, 0.35, 0.35));
            assert!(reticle_aiming_from_ptrs(0, 0, 0.50, 0.50));
            // 5. The sniper reticle keeps gyro on while `sfIsAiming` clears
            //    (bolt / reload), when the HUD is not suppressed.
            suppressed(false);
            aiming(false);
            model.add(RETICLE_TYPE_HASH_AT).cast::<u32>().write_unaligned(SNIPER_RETICLE_HASH);
            assert!(reticle_aiming_from_ptrs(model_ptr, vis_ptr, 1.0, 1.0));
            // 6. Not aiming, no sniper reticle, not zoomed -> false.
            model.add(RETICLE_TYPE_HASH_AT).cast::<u32>().write_unaligned(0);
            assert!(!reticle_aiming_from_ptrs(model_ptr, vis_ptr, 1.0, 1.0));
            // The suppression flag is read only from committed memory.
            assert!(readable(slots as u64 + 3 * 8 + 4, 4));
            // 7. Null / unaligned / kernel-space pointers are rejected without dereferencing.
            assert!(!reticle_aiming_from_ptrs(0, vis_ptr, 1.0, 1.0));
            assert!(!reticle_aiming_from_ptrs(0x123, vis_ptr, 1.0, 1.0));
            assert!(!reticle_aiming_from_ptrs(model_ptr + 1, vis_ptr, 1.0, 1.0));
            assert!(!reticle_aiming_from_ptrs(u64::MAX, u64::MAX, 1.0, 1.0));
            assert!(!readable(0, 4) && !readable(u64::MAX - 2, 4));

            drop(Box::from_raw(model.cast::<[u64; 0x200 / 8]>()));
            drop(Box::from_raw(slots.cast::<[u32; 16]>()));
            drop(Box::from_raw(vis.cast::<[u64; 4]>()));
        }
    }
}
