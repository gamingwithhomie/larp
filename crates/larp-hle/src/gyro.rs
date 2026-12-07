//! SDL3 gyroscope aiming state, player-space orientation math, and lock-free
//! radian accumulation.
//!
//! The SDL3 gamepad thread (`modules::gameinput::sdl`) reads `SDL_SENSOR_GYRO`
//! (rad/s) and `SDL_SENSOR_ACCEL` (m/s^2) at 1 ms cadence when [`enabled`] is
//! true, feeds each sample through [`GyroProcessor`], and accumulates radian
//! deltas here. The camera hook (`mousehook::look_returned`) drains those
//! deltas into the title's `LookInputBlock` whenever an aiming reticle / aiming
//! state is active on screen.
//!
//! Sign convention (SDL3 right-handed gamepad frame vs. GTA VI `LookInputBlock`):
//! - SDL3 `+X` is right -> rotation around `+X` pitches UP (`+dPitch`).
//! - SDL3 `+Y` is up -> rotation around `+Y` yaws LEFT (`+dHeading`, CCW).
//! - SDL3 `+Z` is out toward the player -> roll CCW (left side down).
//! - Proper acceleration (`SDL_SENSOR_ACCEL`) points UP (anti-gravity) when
//!   stationary, so projecting the angular velocity onto the smoothed unit
//!   gravity direction `dot(gyro, g_hat)` yields player-space yaw (`+dHeading`
//!   = turn left) at any controller tilt angle, from upright to flat on a lap.

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex};

/// Fixed-point scale for atomic radian accumulation (1 unit = 1 micro-radian).
const RAD_SCALE: f64 = 1_000_000.0;
/// Maximum single-sample integration step (50 ms) to prevent huge jumps after stalls.
const MAX_DT_S: f32 = 0.05;
/// Maximum radian delta accepted from a single sensor step (~43 deg).
const MAX_STEP_RAD: f32 = 0.75;
/// Maximum buffered radians per axis (~86 deg) to clamp stale accumulation.
const MAX_ACCUM_URAD: i64 = 1_500_000;
/// Stillness angular speed deadband (rad/s, ~0.86 deg/s) to suppress sensor noise drift.
const NOISE_FLOOR_RAD_S: f32 = 0.015;
/// Gravity low-pass filter time constant (seconds).
const GRAVITY_TAU_S: f32 = 0.20;
/// Nominal Earth gravity (m/s^2).
const EARTH_G: f32 = 9.80665;
/// Valid accelerometer magnitude band (0.5 g .. 1.5 g) for updating the gravity estimate.
const MIN_GRAVITY_MAG: f32 = 0.5 * EARTH_G;
const MAX_GRAVITY_MAG: f32 = 1.5 * EARTH_G;

/// Default gyro sensitivity multiplier (1.0 = natural 1:1 radian scale, 2.0 = comfortable aiming default).
pub const DEFAULT_SENSITIVITY: f32 = 2.0;
/// Allowed sensitivity multiplier bounds.
pub const MIN_SENSITIVITY: f32 = 0.25;
pub const MAX_SENSITIVITY: f32 = 5.0;

static ENABLED: AtomicBool = AtomicBool::new(false);
static SENS_BITS: AtomicU32 = AtomicU32::new(DEFAULT_SENSITIVITY.to_bits());
static FREE_AIM: AtomicBool = AtomicBool::new(true);
static INVERT_Y_ENV: LazyLock<bool> = LazyLock::new(|| {
    std::env::var("LARP_GYRO_INVERT_Y").is_ok_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "on" | "true" | "yes"
        )
    })
});

/// Accumulated heading and pitch deltas in micro-radians.
static ACCUM_HEADING: AtomicI64 = AtomicI64::new(0);
static ACCUM_PITCH: AtomicI64 = AtomicI64::new(0);

#[derive(Default)]
struct SensorStatus {
    sdl_available: bool,
    has_sensor_api: bool,
    pad_name: Option<String>,
    has_accel: bool,
    sensors_active: bool,
    /// SDL refused to turn the pad's gyro on.
    refused: bool,
}

static SENSOR_STATUS: Mutex<SensorStatus> = Mutex::new(SensorStatus {
    sdl_available: false,
    has_sensor_api: false,
    pad_name: None,
    has_accel: false,
    sensors_active: false,
    refused: false,
});

/// Whether gyro aiming is currently enabled.
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Enables or disables gyro aiming at runtime.
pub fn set_enabled(on: bool) {
    let was = ENABLED.swap(on, Ordering::Relaxed);
    if !on {
        clear_motion();
    }
    if was != on {
        tracing::info!(enabled = on, "gyro aim: {}", if on { "on" } else { "off" });
    }
}

/// Current gyro sensitivity multiplier.
pub fn sensitivity() -> f32 {
    f32::from_bits(SENS_BITS.load(Ordering::Relaxed)).clamp(MIN_SENSITIVITY, MAX_SENSITIVITY)
}

/// Sets the gyro sensitivity multiplier at runtime.
pub fn set_sensitivity(sens: f32) {
    let clamped = if sens.is_finite() {
        sens.clamp(MIN_SENSITIVITY, MAX_SENSITIVITY)
    } else {
        DEFAULT_SENSITIVITY
    };
    SENS_BITS.store(clamped.to_bits(), Ordering::Relaxed);
}

/// Whether console auto-aim / lock-on should be disabled (Free Aim forced) while gyro aim is on.
pub fn free_aim() -> bool {
    FREE_AIM.load(Ordering::Relaxed)
}

/// Sets whether Free Aim is forced while gyro aim is enabled.
pub fn set_free_aim(on: bool) {
    FREE_AIM.store(on, Ordering::Relaxed);
}

/// A gyro pad's sensors are on (gyro aiming enabled and a pad with a gyro
/// found): mirrored from [`SENSOR_STATUS`] for the settings thread.
static SENSORS_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether the Free Aim / auto-aim-off override should currently be active in
/// the title: gyro aiming on, Free Aim asked for, and a gyro pad actually
/// aiming. Without one the player keeps their own targeting and aim assist.
pub fn free_aim_override_active() -> bool {
    enabled() && free_aim() && SENSORS_ACTIVE.load(Ordering::Acquire)
}

/// Mirrors whether a pad's sensors are on; when that changes the override,
/// asks the settings hook to apply it (or restore the player's targeting).
fn note_sensors_active(active: bool) {
    if SENSORS_ACTIVE.swap(active, Ordering::AcqRel) != active && enabled() && free_aim() {
        crate::settings::queue_reask();
    }
}

/// Whether gyro vertical pitch is inverted (`LARP_GYRO_INVERT_Y=1`).
pub fn invert_y() -> bool {
    *INVERT_Y_ENV
}

/// Records whether the SDL3 gamepad thread started and exported sensor functions.
pub fn set_sdl_available(available: bool, has_sensor_api: bool) {
    let mut s = SENSOR_STATUS.lock().unwrap_or_else(|e| e.into_inner());
    s.sdl_available = available;
    s.has_sensor_api = has_sensor_api;
    if !available {
        s.pad_name = None;
        s.has_accel = false;
        s.sensors_active = false;
        s.refused = false;
    }
    drop(s);
    if !available {
        note_sensors_active(false);
    }
}

/// Updates the active gyro-capable controller status reported by SDL3.
pub fn set_sensor_state(pad_name: Option<String>, has_accel: bool, sensors_active: bool, refused: bool) {
    let mut s = SENSOR_STATUS.lock().unwrap_or_else(|e| e.into_inner());
    s.pad_name = pad_name;
    s.has_accel = has_accel;
    s.sensors_active = sensors_active;
    s.refused = refused;
    drop(s);
    note_sensors_active(sensors_active);
}

/// Live status line shown in the F10 settings menu for `gyro_aim`.
pub fn status() -> String {
    let s = SENSOR_STATUS.lock().unwrap_or_else(|e| e.into_inner());
    if !enabled() {
        return match &s.pad_name {
            Some(name) => format!("off — gyro ready on {name}"),
            None => String::new(),
        };
    }
    if !crate::mousehook::look_hook_installed() {
        return "unavailable: this game build's camera is not supported (1.0.2.1 only)".to_owned();
    }
    if !s.sdl_available {
        return "no SDL3 gamepad backend active (SDL3.dll required for gyro)".to_owned();
    }
    if !s.has_sensor_api {
        return "SDL3.dll does not export gamepad sensor functions".to_owned();
    }
    match &s.pad_name {
        Some(name) if s.sensors_active => {
            let mode = if s.has_accel {
                "player-space yaw"
            } else {
                "local yaw"
            };
            format!("active on {name} ({mode})")
        }
        Some(name) if s.refused => {
            format!("SDL refused to turn on the gyro of {name} (see the log); switch gyro off and on to retry")
        }
        Some(name) => format!("detected {name}, enabling gyro sensor..."),
        None => "no SDL3 gyro sensor detected".to_owned(),
    }
}

/// Live status line shown in the F10 settings menu for `gyro_free_aim`.
pub fn free_aim_status() -> String {
    if !free_aim() {
        "keeping the title's targeting mode and aim assist".to_owned()
    } else if enabled() && SENSORS_ACTIVE.load(Ordering::Acquire) {
        "active: Free Aim forced and aim assist disabled".to_owned()
    } else if enabled() {
        "standby: activates when a controller with a gyroscope is aiming".to_owned()
    } else {
        "standby: activates automatically when Gyro aim is turned on".to_owned()
    }
}

/// Adds integrated `(d_heading, d_pitch)` radians into the lock-free accumulator,
/// clamping both the incoming step and the total buffered magnitude.
pub fn add_radians(d_heading: f32, d_pitch: f32) {
    if !d_heading.is_finite() || !d_pitch.is_finite() {
        return;
    }
    let dh = (f64::from(d_heading.clamp(-MAX_STEP_RAD, MAX_STEP_RAD)) * RAD_SCALE).round() as i64;
    let dp = (f64::from(d_pitch.clamp(-MAX_STEP_RAD, MAX_STEP_RAD)) * RAD_SCALE).round() as i64;
    if dh != 0 {
        accum_clamped(&ACCUM_HEADING, dh);
    }
    if dp != 0 {
        accum_clamped(&ACCUM_PITCH, dp);
    }
}

fn accum_clamped(slot: &AtomicI64, delta: i64) {
    let _ = slot.fetch_update(Ordering::AcqRel, Ordering::Acquire, |cur| {
        Some(cur.saturating_add(delta).clamp(-MAX_ACCUM_URAD, MAX_ACCUM_URAD))
    });
}

/// Drains and returns the accumulated `(d_heading, d_pitch)` radians.
pub fn take_radians() -> (f32, f32) {
    let dh = ACCUM_HEADING.swap(0, Ordering::AcqRel);
    let dp = ACCUM_PITCH.swap(0, Ordering::AcqRel);
    (
        (dh as f64 / RAD_SCALE) as f32,
        (dp as f64 / RAD_SCALE) as f32,
    )
}

/// Discards any buffered gyro motion so idle movement never snaps the camera
/// when aiming starts or resumes.
pub fn clear_motion() {
    ACCUM_HEADING.store(0, Ordering::Relaxed);
    ACCUM_PITCH.store(0, Ordering::Relaxed);
}

/// Per-pad gyroscope processor that tracks the gravity vector for player-space
/// yaw projection, applies a stillness noise floor, and integrates angular rates
/// into camera radian deltas.
#[derive(Debug, Default, Clone)]
pub struct GyroProcessor {
    /// Low-pass filtered unit up-vector (proper acceleration direction) in pad space.
    up: Option<[f32; 3]>,
}

impl GyroProcessor {
    pub fn new() -> Self {
        Self { up: None }
    }

    /// Resets the gravity filter (called when sensors are re-enabled).
    pub fn reset(&mut self) {
        self.up = None;
    }

    /// Updates the gravity estimate and converts a raw SDL3 gyro sample `(rad/s)`
    /// over `dt_s` seconds into `(d_heading, d_pitch)` camera radians.
    pub fn process(
        &mut self,
        gyro_rad_s: [f32; 3],
        accel_m_s2: Option<[f32; 3]>,
        dt_s: f32,
        invert_y: bool,
    ) -> (f32, f32) {
        if !dt_s.is_finite() || dt_s <= 0.0 {
            return (0.0, 0.0);
        }
        if !gyro_rad_s.iter().all(|v| v.is_finite()) {
            return (0.0, 0.0);
        }
        let dt = dt_s.min(MAX_DT_S);

        if let Some(accel) = accel_m_s2 {
            self.update_gravity(accel, dt);
        }

        // Player-space yaw: project angular velocity onto the smoothed proper-up
        // vector so turning left around world-up always produces +heading
        // regardless of whether the controller is upright or laid flat.
        let yaw_rate = match self.up {
            Some(u) => gyro_rad_s[0] * u[0] + gyro_rad_s[1] * u[1] + gyro_rad_s[2] * u[2],
            None => gyro_rad_s[1],
        };
        let pitch_rate = if invert_y {
            -gyro_rad_s[0]
        } else {
            gyro_rad_s[0]
        };

        // Smooth stillness noise floor: suppress micro-jitter without a step jump.
        let speed = yaw_rate.hypot(pitch_rate);
        if speed <= NOISE_FLOOR_RAD_S {
            return (0.0, 0.0);
        }
        let scale = (speed - NOISE_FLOOR_RAD_S) / speed;
        let d_heading = (yaw_rate * scale * dt).clamp(-MAX_STEP_RAD, MAX_STEP_RAD);
        let d_pitch = (pitch_rate * scale * dt).clamp(-MAX_STEP_RAD, MAX_STEP_RAD);
        (d_heading, d_pitch)
    }

    fn update_gravity(&mut self, accel: [f32; 3], dt: f32) {
        if !accel.iter().all(|v| v.is_finite()) {
            return;
        }
        let mag = (accel[0] * accel[0] + accel[1] * accel[1] + accel[2] * accel[2]).sqrt();
        if !(MIN_GRAVITY_MAG..=MAX_GRAVITY_MAG).contains(&mag) {
            return;
        }
        let sample = [accel[0] / mag, accel[1] / mag, accel[2] / mag];
        match self.up {
            None => self.up = Some(sample),
            Some(prev) => {
                let alpha = 1.0 - (-dt / GRAVITY_TAU_S).exp();
                let blended = [
                    prev[0] + (sample[0] - prev[0]) * alpha,
                    prev[1] + (sample[1] - prev[1]) * alpha,
                    prev[2] + (sample[2] - prev[2]) * alpha,
                ];
                let bmag =
                    (blended[0] * blended[0] + blended[1] * blended[1] + blended[2] * blended[2])
                        .sqrt();
                if bmag > 1e-4 {
                    self.up = Some([blended[0] / bmag, blended[1] / bmag, blended[2] / bmag]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn player_space_yaw_upright_and_flat() {
        // Upright controller: proper acceleration points along +Y.
        let mut proc = GyroProcessor::new();
        let (dh, dp) = proc.process([0.0, 1.0, 0.0], Some([0.0, EARTH_G, 0.0]), 0.01, false);
        assert!(dh > 0.009 && dh < 0.010, "upright +Y gyro -> +heading, got {dh}");
        assert!(dp.abs() < 1e-6);

        // Controller laid flat on lap: proper acceleration points along +Z.
        // Turning left around world-up now spins around pad +Z.
        let mut flat = GyroProcessor::new();
        let (dh, dp) = flat.process([0.0, 0.0, 1.0], Some([0.0, 0.0, EARTH_G]), 0.01, false);
        assert!(dh > 0.009 && dh < 0.010, "flat +Z gyro -> +heading, got {dh}");
        assert!(dp.abs() < 1e-6);

        // Tilted 45 deg between upright (+Y) and flat (+Z): world-up turn has equal Y and Z.
        let mut tilted = GyroProcessor::new();
        let s = std::f32::consts::FRAC_1_SQRT_2;
        let (dh, dp) = tilted.process(
            [0.0, s, s],
            Some([0.0, EARTH_G * s, EARTH_G * s]),
            0.01,
            false,
        );
        assert!(dh > 0.009 && dh < 0.010, "tilted 45 deg -> +heading, got {dh}");
        assert!(dp.abs() < 1e-6);
    }

    #[test]
    fn fallback_local_yaw_without_accel() {
        let mut proc = GyroProcessor::new();
        let (dh, dp) = proc.process([0.0, -1.0, 0.5], None, 0.01, false);
        // Without accel, yaw comes solely from local Y (-1.0), ignoring Z roll.
        assert!(dh < -0.009 && dh > -0.010, "expected negative heading, got {dh}");
        assert!(dp.abs() < 1e-6);
    }

    #[test]
    fn pitch_sign_and_y_invert() {
        let mut proc = GyroProcessor::new();
        let (_, dp_normal) = proc.process([1.0, 0.0, 0.0], Some([0.0, EARTH_G, 0.0]), 0.01, false);
        let (_, dp_invert) = proc.process([1.0, 0.0, 0.0], Some([0.0, EARTH_G, 0.0]), 0.01, true);
        assert!(dp_normal > 0.009, "positive X gyro pitches up (+pitch), got {dp_normal}");
        assert!((dp_normal + dp_invert).abs() < 1e-6, "invert_y negates pitch");
    }

    #[test]
    fn stillness_noise_floor_suppresses_micro_drift() {
        let mut proc = GyroProcessor::new();
        let (dh, dp) = proc.process([0.008, -0.008, 0.0], Some([0.0, EARTH_G, 0.0]), 0.01, false);
        assert_eq!((dh, dp), (0.0, 0.0));

        // Just above the floor should produce a tiny smooth delta (no step jump).
        let (dh2, dp2) = proc.process(
            [NOISE_FLOOR_RAD_S + 0.002, 0.0, 0.0],
            Some([0.0, EARTH_G, 0.0]),
            0.01,
            false,
        );
        assert_eq!(dh2, 0.0);
        assert!(dp2 > 0.0 && dp2 < 0.0001, "smooth exit from noise floor, got {dp2}");
    }

    #[test]
    fn rejects_high_g_shakes_from_gravity_filter() {
        let mut proc = GyroProcessor::new();
        // Establish upright gravity first.
        let _ = proc.process([0.0, 0.0, 0.0], Some([0.0, EARTH_G, 0.0]), 0.01, false);
        // Feed a 4g sideways shake — should be ignored by the gravity filter.
        let (dh, _) = proc.process([0.0, 1.0, 0.0], Some([4.0 * EARTH_G, 0.0, 0.0]), 0.01, false);
        assert!(dh > 0.009, "upright gravity preserved across shake, got {dh}");
    }

    #[test]
    fn accumulator_clamps_and_clears() {
        clear_motion();
        add_radians(0.1, -0.2);
        add_radians(0.05, 0.05);
        let (dh, dp) = take_radians();
        assert!((dh - 0.15).abs() < 1e-5);
        assert!((dp + 0.15).abs() < 1e-5);
        assert_eq!(take_radians(), (0.0, 0.0));

        // Repeated extreme inputs clamp at MAX_ACCUM_URAD / RAD_SCALE (1.5 rad).
        for _ in 0..10 {
            add_radians(10.0, -10.0);
        }
        let (dh, dp) = take_radians();
        assert!((dh - 1.5).abs() < 1e-4, "heading clamped to 1.5 rad, got {dh}");
        assert!((dp + 1.5).abs() < 1e-4, "pitch clamped to -1.5 rad, got {dp}");

        // Non-finite inputs are ignored.
        add_radians(f32::NAN, f32::INFINITY);
        assert_eq!(take_radians(), (0.0, 0.0));

        add_radians(0.25, 0.25);
        clear_motion();
        assert_eq!(take_radians(), (0.0, 0.0));
    }
}
