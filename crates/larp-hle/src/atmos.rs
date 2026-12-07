//! Native Dolby Atmos 7.1.4 spatial audio unlock for Windows Spatial Sound.
//!
//! The title natively renders through Windows `ISpatialAudioClient` /
//! `ISpatialAudioObjectRenderStream`, with built-in speaker modes up to
//! 7.1.4 (`mode = 10`, `StaticObjectTypeMask = 0x01FFE`, 12 channels with
//! LFE and 4 overhead height channels).
//!
//! However, inside its spatial-audio initializer (`0x1e7f580`), the title
//! queries `IAudioClient::GetMixFormat()` first and reads `wfx->nChannels`
//! (`0x1e7f63a: movzx r15d, word ptr [rcx + 2]`). On console with Dolby Atmos
//! enabled, `GetMixFormat()` reports 12 channels; on Windows with Dolby Atmos
//! for Headphones (or DTS:X / Windows Sonic), physical headphone endpoints
//! still report `nChannels = 2`, causing the title to clamp its spatial
//! stream down to stereo (`0x00006`: FL, FR only).
//!
//! This hook detours `0x1e7f580` (build 1.0.2.1), queries the passed
//! `IMMDevice`'s `ISpatialAudioClient` directly, and when Windows Spatial
//! Sound supports a full 7.1.4 bed (`0x01FFE`), suppresses the 2-channel
//! overwrite at `0x1e7f63a` (preserving the title's own `r15d = 12` default)
//! and pre-seeds speaker mode 10 if the audio settings object is not yet live.
//! If activating 7.1.4 ever fails, it restores the original bytes and
//! retries automatically so playback never breaks.

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

const SPATIAL_INIT_RVA: usize = 0x1e7_f580;
const SPATIAL_INIT_PROLOGUE: [u8; 12] = [
    0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53,
];
const CHANNEL_READ_RVA: usize = 0x1e7_f63a;
const CHANNEL_READ_ORIG: [u8; 5] = [0x44, 0x0F, 0xB7, 0x79, 0x02];
const CHANNEL_READ_NOP: [u8; 5] = [0x90, 0x90, 0x90, 0x90, 0x90];

const SPEAKER_MODE_RVA: usize = 0x9ab_3c78;
const ACTIVE_CHANNELS_RVA: usize = 0x6ce_e0a8;
const FORCE_STEREO_RVA: usize = 0x9ae_a534;

/// 7.1.4 bed: FL, FR, FC, LFE, SL, SR, BL, BR, TFL, TFR, TBL, TBR (12 channels).
const MASK_7_1_4: u32 = 0x01FFE;
const MODE_7_1_4: u32 = 10;

/// User preference: 0 = auto, 1 = on (force 7.1.4 when 0x01FFE supported), 2 = off.
const PREF_AUTO: u8 = 0;
const PREF_ON: u8 = 1;
const PREF_OFF: u8 = 2;

/// Tracks whether this module seeded `SPEAKER_MODE_RVA` with `MODE_7_1_4` so it
/// can restore the prior value on activation failure or on a subsequent
/// non-7.1.4 reinitialization (e.g. switching to a stereo-only device or when
/// `force_stereo` is set), without clobbering a mode the title itself wrote.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct SeededMode {
    previous: Option<u32>,
}

impl SeededMode {
    const fn new() -> Self {
        Self { previous: None }
    }

    fn restore_if_owned<R, W>(&mut self, mut read_mode: R, mut write_mode: W)
    where
        R: FnMut() -> u32,
        W: FnMut(u32),
    {
        if let Some(prev) = self.previous.take()
            && read_mode() == MODE_7_1_4
        {
            write_mode(prev);
        }
    }
}

static PREF: AtomicU8 = AtomicU8::new(PREF_AUTO);
static IMAGE_BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static INIT_STATE: Mutex<SeededMode> = Mutex::new(SeededMode::new());
static STATUS: Mutex<String> = Mutex::new(String::new());

/// Sets the Dolby Atmos preference from settings (`None` -> auto, `0` -> off, `1` -> auto, `2` -> force).
pub fn set_mode(value: Option<f64>) {
    let pref = match value.map(|v| v as i32) {
        Some(0) => PREF_OFF,
        Some(2) => PREF_ON,
        _ => PREF_AUTO,
    };
    PREF.store(pref, Ordering::Release);
}

/// Live status line for the settings overlay.
pub fn status() -> String {
    let s = STATUS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if !s.is_empty() {
        return s;
    }
    match effective_pref() {
        PREF_OFF => "off (title default)".to_owned(),
        PREF_ON => "on (7.1.4 forced when supported)".to_owned(),
        _ => "auto (7.1.4 when Windows Spatial Sound is active)".to_owned(),
    }
}

fn parse_pref(raw: &str) -> Option<u8> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "0" | "off" | "false" => Some(PREF_OFF),
        "2" | "on" | "force" | "7.1.4" | "true" => Some(PREF_ON),
        "1" | "auto" => Some(PREF_AUTO),
        _ => None,
    }
}

fn effective_pref() -> u8 {
    if let Ok(v) = std::env::var("LARP_DOLBY_ATMOS")
        && let Some(pref) = parse_pref(&v)
    {
        return pref;
    }
    PREF.load(Ordering::Acquire)
}

fn should_unlock_714(
    pref: u8,
    host_static_mask: u32,
    host_max_dynamic: u32,
    force_stereo: bool,
) -> bool {
    if force_stereo {
        return false;
    }
    let supports_714 = (host_static_mask & MASK_7_1_4) == MASK_7_1_4;
    match pref {
        PREF_OFF => false,
        PREF_ON => supports_714,
        _ => supports_714 && host_max_dynamic > 0,
    }
}

/// Core spatial-audio init orchestration (shared by the live hook and unit tests).
///
/// Returns `(result, used_714)` where `used_714` is `true` only when the
/// channel-count override remained active for the succeeding call.
fn run_spatial_init<S, R, W, F>(
    seeded: &mut SeededMode,
    want_714: bool,
    mut set_override: S,
    mut read_mode: R,
    mut write_mode: W,
    mut invoke_original: F,
) -> (u8, bool)
where
    S: FnMut(bool) -> bool,
    R: FnMut() -> u32,
    W: FnMut(u32),
    F: FnMut() -> u8,
{
    let patched = if want_714 {
        if set_override(true) {
            let cur = read_mode();
            if cur == 0 {
                write_mode(MODE_7_1_4);
                seeded.previous = Some(0);
            } else if cur != MODE_7_1_4 {
                // Title wrote a non-default speaker mode of its own: release ownership.
                seeded.previous = None;
            }
            true
        } else {
            seeded.restore_if_owned(&mut read_mode, &mut write_mode);
            false
        }
    } else {
        set_override(false);
        seeded.restore_if_owned(&mut read_mode, &mut write_mode);
        false
    };

    let result = invoke_original();
    if result == 0 && patched {
        set_override(false);
        seeded.restore_if_owned(&mut read_mode, &mut write_mode);
        return (invoke_original(), false);
    }

    (result, patched && result != 0)
}

fn format_summary(ok: bool, active_mode: u32, active_ch: u32, max_dyn: u32) -> String {
    if ok && active_mode == MODE_7_1_4 && active_ch >= 12 {
        format!("active: Dolby Atmos 7.1.4 ({active_ch} ch, dyn={max_dyn})")
    } else if ok {
        format!("active: mode {active_mode} ({active_ch} ch)")
    } else {
        "inactive (stream init failed)".to_owned()
    }
}

#[repr(C)]
struct Guid {
    d1: u32,
    d2: u16,
    d3: u16,
    d4: [u8; 8],
}

/// `IID_ISpatialAudioClient` (`{BBF8E066-AAAA-49BE-9A4D-FD2A858EA27F}`).
const IID_ISPATIAL_AUDIO_CLIENT: Guid = Guid {
    d1: 0xBBF8_E066,
    d2: 0xAAAA,
    d3: 0x49BE,
    d4: [0x9A, 0x4D, 0xFD, 0x2A, 0x85, 0x8E, 0xA2, 0x7F],
};

const CLSCTX_ALL: u32 = 23;

/// Queries the host `IMMDevice`'s `ISpatialAudioClient` for its native static
/// channel mask and maximum dynamic object count, then releases the probe client.
unsafe fn probe_spatial_caps(device: *mut c_void) -> (u32, u32) {
    if device.is_null() {
        return (0, 0);
    }
    type ActivateFn = unsafe extern "system" fn(
        *mut c_void,
        *const Guid,
        u32,
        *mut c_void,
        *mut *mut c_void,
    ) -> i32;
    type ReleaseFn = unsafe extern "system" fn(*mut c_void) -> u32;
    type GetMaskFn = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
    type GetMaxDynFn = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;

    // SAFETY: `device` is the live COM `IMMDevice*` passed by the title's audio driver.
    unsafe {
        let vtable = *(device as *const *const *const c_void);
        if vtable.is_null() {
            return (0, 0);
        }
        let activate: ActivateFn = std::mem::transmute(*vtable.add(3));
        let mut client: *mut c_void = std::ptr::null_mut();
        let hr = activate(
            device,
            &IID_ISPATIAL_AUDIO_CLIENT,
            CLSCTX_ALL,
            std::ptr::null_mut(),
            &mut client,
        );
        if hr < 0 || client.is_null() {
            return (0, 0);
        }
        let sa_vtable = *(client as *const *const *const c_void);
        let mut mask: u32 = 0;
        let mut max_dyn: u32 = 0;
        if !sa_vtable.is_null() {
            let get_mask: GetMaskFn = std::mem::transmute(*sa_vtable.add(4));
            let get_max_dyn: GetMaxDynFn = std::mem::transmute(*sa_vtable.add(5));
            let _ = get_mask(client, &mut mask);
            let _ = get_max_dyn(client, &mut max_dyn);
            let release: ReleaseFn = std::mem::transmute(*sa_vtable.add(2));
            release(client);
        }
        (mask, max_dyn)
    }
}

/// Switches the 5-byte `movzx r15d, word ptr [rcx + 2]` instruction at
/// `0x1e7f63a` between NOPs (keep `r15d = 12`) and its original bytes.
unsafe fn set_channel_override(base: usize, enable: bool) -> bool {
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    let addr = (base + CHANNEL_READ_RVA) as *mut u8;
    let want = if enable { &CHANNEL_READ_NOP } else { &CHANNEL_READ_ORIG };
    // SAFETY: `base + CHANNEL_READ_RVA` was verified in `install` before hooking.
    unsafe {
        let cur = std::slice::from_raw_parts(addr, 5);
        if cur == want {
            return true;
        }
        if cur != CHANNEL_READ_ORIG && cur != CHANNEL_READ_NOP {
            return false;
        }
        let mut old = 0u32;
        if VirtualProtect(addr.cast(), 5, PAGE_EXECUTE_READWRITE, &mut old) == 0 {
            return false;
        }
        std::ptr::copy_nonoverlapping(want.as_ptr(), addr, 5);
        let mut _ignored = 0u32;
        let _ = VirtualProtect(addr.cast(), 5, old, &mut _ignored);
        let _ = FlushInstructionCache(GetCurrentProcess(), addr.cast(), 5);
        true
    }
}

type SpatialInitFn = unsafe extern "system" fn(
    *mut c_void,
    *mut c_void,
    u8,
    u32,
    *const c_void,
) -> u8;

unsafe extern "system" fn hook_spatial_init(
    this: *mut c_void,
    device: *mut c_void,
    headphones: u8,
    device_changed: u32,
    config: *const c_void,
) -> u8 {
    let mut seeded = INIT_STATE.lock().unwrap_or_else(|e| e.into_inner());
    let base = IMAGE_BASE.load(Ordering::Acquire);
    let orig_addr = ORIGINAL.load(Ordering::Acquire);
    // SAFETY: `orig_addr` was written by `detour::detour` before the hook was reachable.
    let original: SpatialInitFn = unsafe { std::mem::transmute(orig_addr) };

    let pref = effective_pref();
    let (mask, max_dyn) = unsafe { probe_spatial_caps(device) };
    // SAFETY: title global inside the mapped image.
    let force_stereo = unsafe { std::ptr::read_volatile((base + FORCE_STEREO_RVA) as *const u8) != 0 };
    let want_714 = should_unlock_714(pref, mask, max_dyn, force_stereo);

    let mode_ptr = (base + SPEAKER_MODE_RVA) as *mut u32;
    let mut attempts = 0u32;
    let (result, atmos_7_1_4) = run_spatial_init(
        &mut seeded,
        want_714,
        |enable| unsafe { set_channel_override(base, enable) },
        || unsafe { std::ptr::read_volatile(mode_ptr) },
        |mode| unsafe { std::ptr::write_volatile(mode_ptr, mode) },
        || {
            attempts += 1;
            if attempts == 2 {
                tracing::warn!(
                    mask = format_args!("{mask:#x}"),
                    max_dyn,
                    "spatial audio: 7.1.4 stream init failed, falling back to title default"
                );
            }
            unsafe { original(this, device, headphones, device_changed, config) }
        },
    );

    let (active_mode, active_ch) = unsafe {
        (
            std::ptr::read_volatile((base + SPEAKER_MODE_RVA) as *const u32),
            std::ptr::read_volatile((base + ACTIVE_CHANNELS_RVA) as *const u32),
        )
    };

    let summary = format_summary(result != 0, active_mode, active_ch, max_dyn);
    *STATUS.lock().unwrap_or_else(|e| e.into_inner()) = summary.clone();

    tracing::info!(
        ok = result != 0,
        mode = active_mode,
        channels = active_ch,
        host_static_mask = format_args!("{mask:#x}"),
        host_max_dynamic = max_dyn,
        force_stereo,
        atmos_7_1_4,
        "spatial audio: {summary}"
    );
    result
}

/// Installs the Dolby Atmos 7.1.4 spatial-audio detour if the mapped title
/// matches the known 1.0.2.1 build and expected machine code.
pub fn install(blake3_hex: &str, base: usize) {
    if base == 0 || ORIGINAL.load(Ordering::Acquire) != 0 {
        return;
    }
    if larp_game::hooks::hooks(blake3_hex).is_none() {
        tracing::debug!("spatial audio: no Dolby Atmos hook table for this build, skipped");
        return;
    }
    // Verify the 5-byte channel read site before installing the detour.
    // SAFETY: mapped title image; called before title threads start.
    let ch_bytes = unsafe { std::slice::from_raw_parts((base + CHANNEL_READ_RVA) as *const u8, 5) };
    if ch_bytes != CHANNEL_READ_ORIG && ch_bytes != CHANNEL_READ_NOP {
        tracing::warn!("spatial audio: channel-read site does not match 1.0.2.1 build, skipped");
        return;
    }
    IMAGE_BASE.store(base, Ordering::Release);
    // SAFETY: `SPATIAL_INIT_PROLOGUE` is 12 whole push instructions with zero RIP-relative operands.
    match unsafe {
        larp_loader::detour(
            base + SPATIAL_INIT_RVA,
            &SPATIAL_INIT_PROLOGUE,
            &[],
            hook_spatial_init as *const () as usize,
            &ORIGINAL,
        )
    } {
        Ok(()) => {
            let mode = match effective_pref() {
                PREF_OFF => "off",
                PREF_ON => "on (7.1.4)",
                _ => "auto (7.1.4)",
            };
            tracing::info!(mode, "spatial audio: Dolby Atmos 7.1.4 hook installed");
        }
        Err(e) => {
            tracing::warn!("spatial audio: Dolby Atmos hook not installed: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::{
        MASK_7_1_4, MODE_7_1_4, PREF_AUTO, PREF_OFF, PREF_ON, SeededMode, format_summary,
        parse_pref, run_spatial_init, should_unlock_714,
    };

    #[test]
    fn parses_dolby_atmos_env_values() {
        assert_eq!(parse_pref("0"), Some(PREF_OFF));
        assert_eq!(parse_pref(" off "), Some(PREF_OFF));
        assert_eq!(parse_pref("FALSE"), Some(PREF_OFF));

        assert_eq!(parse_pref("1"), Some(PREF_AUTO));
        assert_eq!(parse_pref("auto"), Some(PREF_AUTO));

        assert_eq!(parse_pref("2"), Some(PREF_ON));
        assert_eq!(parse_pref("on"), Some(PREF_ON));
        assert_eq!(parse_pref("force"), Some(PREF_ON));
        assert_eq!(parse_pref("7.1.4"), Some(PREF_ON));
        assert_eq!(parse_pref("true"), Some(PREF_ON));

        assert_eq!(parse_pref(""), None);
        assert_eq!(parse_pref("stereo"), None);
    }

    #[test]
    fn unlocks_714_only_when_policy_host_caps_and_force_stereo_allow() {
        let stereo_only = 0x00006;
        let atmos_mask = 0xFFFFE; // superset of 0x01FFE

        // Off never unlocks, even when host supports 7.1.4 + dynamic objects.
        assert!(!should_unlock_714(PREF_OFF, atmos_mask, 128, false));

        // Force-stereo always blocks 7.1.4 regardless of preference or host caps.
        assert!(!should_unlock_714(PREF_AUTO, atmos_mask, 128, true));
        assert!(!should_unlock_714(PREF_ON, atmos_mask, 128, true));

        // Auto requires both full 7.1.4 static bed and dynamic object support (> 0).
        assert!(should_unlock_714(PREF_AUTO, MASK_7_1_4, 128, false));
        assert!(should_unlock_714(PREF_AUTO, atmos_mask, 128, false));
        assert!(!should_unlock_714(PREF_AUTO, MASK_7_1_4, 0, false));
        assert!(!should_unlock_714(PREF_AUTO, stereo_only, 128, false));

        // On (force) unlocks whenever the endpoint advertises the 7.1.4 bed.
        assert!(should_unlock_714(PREF_ON, MASK_7_1_4, 0, false));
        assert!(should_unlock_714(PREF_ON, atmos_mask, 128, false));
        assert!(!should_unlock_714(PREF_ON, stereo_only, 128, false));
    }

    #[test]
    fn force_stereo_leaves_channel_read_instruction_and_mode_intact() {
        let mut seeded = SeededMode::new();
        let override_enabled = Cell::new(false);
        let speaker_mode = Cell::new(0u32);
        let mut seen_during_init = None;

        let want = should_unlock_714(PREF_ON, 0xFFFFE, 128, true);
        let (res, used_714) = run_spatial_init(
            &mut seeded,
            want,
            |enable| {
                override_enabled.set(enable);
                true
            },
            || speaker_mode.get(),
            |m| speaker_mode.set(m),
            || {
                seen_during_init = Some((override_enabled.get(), speaker_mode.get()));
                1
            },
        );

        assert_eq!(res, 1);
        assert!(!used_714);
        assert_eq!(seen_during_init, Some((false, 0)));
        assert!(!override_enabled.get());
        assert_eq!(speaker_mode.get(), 0);
        assert_eq!(seeded.previous, None);
    }

    #[test]
    fn switching_from_supported_to_unsupported_device_restores_seeded_mode() {
        let mut seeded = SeededMode::new();
        let override_enabled = Cell::new(false);
        let speaker_mode = Cell::new(0u32);

        // 1. First init on a 7.1.4-capable device: NOPs channel read and seeds mode 10.
        let want1 = should_unlock_714(PREF_AUTO, 0xFFFFE, 128, false);
        let (res1, used1) = run_spatial_init(
            &mut seeded,
            want1,
            |enable| {
                override_enabled.set(enable);
                true
            },
            || speaker_mode.get(),
            |m| speaker_mode.set(m),
            || {
                assert!(override_enabled.get());
                assert_eq!(speaker_mode.get(), MODE_7_1_4);
                1
            },
        );
        assert_eq!((res1, used1), (1, true));
        assert_eq!(seeded.previous, Some(0));

        // 2. Subsequent device-change init on a stereo-only endpoint: must restore
        //    both the 5-byte channel-read instruction and the seeded mode back to 0.
        let want2 = should_unlock_714(PREF_AUTO, 0x00006, 0, false);
        let (res2, used2) = run_spatial_init(
            &mut seeded,
            want2,
            |enable| {
                override_enabled.set(enable);
                true
            },
            || speaker_mode.get(),
            |m| speaker_mode.set(m),
            || {
                assert!(!override_enabled.get());
                assert_eq!(speaker_mode.get(), 0);
                1
            },
        );
        assert_eq!((res2, used2), (1, false));
        assert!(!override_enabled.get());
        assert_eq!(speaker_mode.get(), 0);
        assert_eq!(seeded.previous, None);
    }

    #[test]
    fn unsupported_reinit_preserves_title_owned_speaker_mode() {
        let mut seeded = SeededMode::new();
        let override_enabled = Cell::new(false);
        let speaker_mode = Cell::new(0u32);

        // First init seeds mode 10, then the title later changes the global to mode 5.
        let _ = run_spatial_init(
            &mut seeded,
            true,
            |enable| {
                override_enabled.set(enable);
                true
            },
            || speaker_mode.get(),
            |m| speaker_mode.set(m),
            || 1,
        );
        assert_eq!(speaker_mode.get(), MODE_7_1_4);
        speaker_mode.set(5);

        // Switching to a non-7.1.4 device restores the instruction but keeps mode 5.
        let (res, used) = run_spatial_init(
            &mut seeded,
            false,
            |enable| {
                override_enabled.set(enable);
                true
            },
            || speaker_mode.get(),
            |m| speaker_mode.set(m),
            || 1,
        );
        assert_eq!((res, used), (1, false));
        assert!(!override_enabled.get());
        assert_eq!(speaker_mode.get(), 5);
        assert_eq!(seeded.previous, None);
    }

    #[test]
    fn failed_714_init_restores_instruction_and_mode_before_retry() {
        let mut seeded = SeededMode::new();
        let override_enabled = Cell::new(false);
        let speaker_mode = Cell::new(0u32);
        let mut calls = Vec::new();

        let (res, used) = run_spatial_init(
            &mut seeded,
            true,
            |enable| {
                override_enabled.set(enable);
                true
            },
            || speaker_mode.get(),
            |m| speaker_mode.set(m),
            || {
                calls.push((override_enabled.get(), speaker_mode.get()));
                if calls.len() == 1 { 0 } else { 1 }
            },
        );

        assert_eq!((res, used), (1, false));
        assert_eq!(calls, vec![(true, MODE_7_1_4), (false, 0)]);
        assert!(!override_enabled.get());
        assert_eq!(speaker_mode.get(), 0);
        assert_eq!(seeded.previous, None);
    }

    #[test]
    fn formats_spatial_audio_status_summary() {
        assert_eq!(
            format_summary(true, MODE_7_1_4, 12, 128),
            "active: Dolby Atmos 7.1.4 (12 ch, dyn=128)"
        );
        assert_eq!(format_summary(true, 0, 2, 0), "active: mode 0 (2 ch)");
        assert_eq!(format_summary(false, 0, 0, 0), "inactive (stream init failed)");
    }
}
