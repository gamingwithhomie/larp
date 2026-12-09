//! How the performance panels look, from the settings menu (live) or the
//! start (`LARP_PANEL_*`, set by `larp run` from the menu's file): the corner
//! the small and medium panels sit in, how dark the shade behind the panels
//! is, and which of their parts show.

use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

/// A part of the panels that can be hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The frame time and the 1 % low after the rate (small).
    SmallDetail = 0,
}

/// Each part's start variable and key in the menu's file.
pub const PARTS: [(Part, &str); 1] = [(Part::SmallDetail, "panel_small_detail")];

const UNREAD: u32 = u32::MAX;
/// The hidden parts, a bit each ([`UNREAD`] until the start was read).
static HIDDEN: AtomicU32 = AtomicU32::new(UNREAD);
/// The horizontal and vertical placement flags (`u8::MAX` unread).
static CORNER: AtomicU8 = AtomicU8::new(u8::MAX);
const RIGHT: u8 = 1;
const BOTTOM: u8 = 2;
const CENTER: u8 = 4;
/// The shade's strength in percent (`u8::MAX` unread).
static OPACITY: AtomicU8 = AtomicU8::new(u8::MAX);
/// The background's colour, an index into [`COLOURS`] (`u8::MAX` unread).
static COLOUR: AtomicU8 = AtomicU8::new(u8::MAX);

/// The background's colours by their keys in the menu's file, black first (the default); each at
/// its corners (top left, top right, bottom left, bottom right): a little lighter at the top right.
pub const COLOURS: [(&str, [[f32; 3]; 4]); 10] = [
    ("black", [[0.0, 0.0, 0.0], [22.0, 22.0, 26.0], [0.0, 0.0, 0.0], [8.0, 8.0, 10.0]]),
    ("plum", [[90.0, 46.0, 99.0], [146.0, 77.0, 138.0], [69.0, 36.0, 86.0], [91.0, 37.0, 101.0]]),
    ("graphite", [[38.0, 40.0, 44.0], [62.0, 65.0, 70.0], [30.0, 32.0, 35.0], [44.0, 46.0, 50.0]]),
    ("navy", [[14.0, 24.0, 58.0], [32.0, 52.0, 104.0], [10.0, 18.0, 44.0], [18.0, 30.0, 70.0]]),
    ("petrol", [[8.0, 50.0, 60.0], [18.0, 88.0, 100.0], [6.0, 38.0, 46.0], [10.0, 58.0, 68.0]]),
    ("forest", [[16.0, 52.0, 30.0], [34.0, 90.0, 52.0], [12.0, 40.0, 22.0], [20.0, 58.0, 34.0]]),
    ("wine", [[76.0, 14.0, 30.0], [124.0, 30.0, 52.0], [58.0, 10.0, 22.0], [86.0, 18.0, 34.0]]),
    ("violet", [[52.0, 26.0, 96.0], [90.0, 52.0, 150.0], [40.0, 18.0, 76.0], [60.0, 30.0, 106.0]]),
    ("brown", [[64.0, 40.0, 22.0], [104.0, 70.0, 42.0], [50.0, 30.0, 16.0], [72.0, 46.0, 26.0]]),
    ("midnight", [[10.0, 12.0, 30.0], [26.0, 30.0, 64.0], [6.0, 8.0, 22.0], [14.0, 16.0, 38.0]]),
];

/// The background's colour at its corners.
pub fn background() -> [[f32; 3]; 4] {
    let mut i = COLOUR.load(Ordering::Relaxed);
    if i == u8::MAX {
        let wanted = var("panel_color").unwrap_or_default();
        i = COLOURS.iter().position(|c| c.0 == wanted.trim()).unwrap_or(0) as u8;
        COLOUR.store(i, Ordering::Relaxed);
    }
    COLOURS[usize::from(i).min(COLOURS.len() - 1)].1
}


fn var(key: &str) -> Option<String> {
    std::env::var(format!("LARP_{}", key.to_ascii_uppercase())).ok().filter(|v| !v.trim().is_empty())
}

fn corner_of(value: &str) -> u8 {
    match value.trim().to_ascii_lowercase().as_str() {
        "top-right" | "right" => RIGHT,
        "top-center" | "top-centre" | "center" | "centre" => CENTER,
        "bottom-left" => BOTTOM,
        "bottom-right" => BOTTOM | RIGHT,
        "bottom-center" | "bottom-centre" => BOTTOM | CENTER,
        _ => 0,
    }
}

fn opacity_of(value: &str) -> u8 {
    value.trim().parse::<u32>().map_or(50, |p| p.min(100) as u8)
}

fn off(value: &str) -> bool {
    matches!(value.trim(), "0" | "off" | "false")
}

fn hidden() -> u32 {
    let h = HIDDEN.load(Ordering::Acquire);
    if h != UNREAD {
        return h;
    }
    let read = PARTS.iter().fold(0, |acc, (part, key)| match var(key) {
        Some(v) if off(&v) => acc | 1 << *part as u32,
        _ => acc,
    });
    let _ = HIDDEN.compare_exchange(UNREAD, read, Ordering::AcqRel, Ordering::Acquire);
    HIDDEN.load(Ordering::Acquire)
}

/// Whether `part` shows.
pub fn shows(part: Part) -> bool {
    hidden() & 1 << part as u32 == 0
}

fn anchor() -> u8 {
    let mut c = CORNER.load(Ordering::Relaxed);
    if c == u8::MAX {
        c = corner_of(&var("panel_corner").unwrap_or_default());
        CORNER.store(c, Ordering::Relaxed);
    }
    c
}

/// The corner: whether it is on the right, and whether at the bottom.
pub fn sides() -> (bool, bool) {
    let c = anchor();
    (c & RIGHT != 0, c & BOTTOM != 0)
}

/// The shade's strength behind the panels, 0 to 1.
pub fn opacity() -> f32 {
    let mut p = OPACITY.load(Ordering::Relaxed);
    if p == u8::MAX {
        p = var("panel_opacity").map_or(50, |v| opacity_of(&v));
        OPACITY.store(p, Ordering::Relaxed);
    }
    f32::from(p) / 100.0
}

/// The panels' size and their letters' size, in percent (`u8::MAX` unread).
static SCALE: AtomicU8 = AtomicU8::new(u8::MAX);

fn percent(at: &AtomicU8, key: &str) -> f32 {
    let mut p = at.load(Ordering::Relaxed);
    if p == u8::MAX {
        p = var(key).and_then(|v| v.trim().parse::<u32>().ok()).map_or(100, |v| v.clamp(50, 200) as u8);
        at.store(p, Ordering::Relaxed);
    }
    f32::from(p) / 100.0
}

/// How much larger (or smaller) the panels are drawn than their own size.
pub fn scale() -> f32 {
    percent(&SCALE, "panel_scale")
}

/// Sets an option of the panels by its key in the menu's file, at once.
/// False if the key is not one of theirs.
pub fn set(key: &str, value: &str) -> bool {
    match key {
        "panel_corner" => CORNER.store(corner_of(value), Ordering::Relaxed),
        "panel_opacity" => OPACITY.store(opacity_of(value), Ordering::Relaxed),
        "panel_scale" => SCALE.store(value.trim().parse::<u32>().map_or(100, |v| v.clamp(50, 200)) as u8, Ordering::Relaxed),
        "panel_color" => COLOUR.store(COLOURS.iter().position(|c| c.0 == value.trim()).unwrap_or(0) as u8, Ordering::Relaxed),
        _ => {
            let Some(&(part, _)) = PARTS.iter().find(|(_, k)| *k == key) else { return false };
            let bit = 1 << part as u32;
            let now = hidden();
            let _ = HIDDEN.compare_exchange(now, if off(value) { now | bit } else { now & !bit }, Ordering::AcqRel, Ordering::Acquire);
        }
    }
    true
}

fn place_at(anchor: u8, (w, h): (u32, u32), (width, height): (u32, u32), margin: u32) -> (u32, u32) {
    let (room_x, room_y) = (width.saturating_sub(w), height.saturating_sub(h));
    let x = if anchor & CENTER != 0 {
        room_x / 2
    } else if anchor & RIGHT != 0 {
        room_x.saturating_sub(margin)
    } else {
        margin.min(room_x)
    };
    let y = if anchor & BOTTOM != 0 { room_y.saturating_sub(margin) } else { margin.min(room_y) };
    (x, y)
}

/// Where a box `(w, h)` goes in an output `(width, height)`: in the chosen
/// corner or horizontal center, `margin` from the top or bottom edge (clamped
/// where it does not fit).
pub(crate) fn place((w, h): (u32, u32), (width, height): (u32, u32), margin: u32) -> (u32, u32) {
    place_at(anchor(), (w, h), (width, height), margin)
}

#[cfg(test)]
mod tests {
    use super::{BOTTOM, CENTER, RIGHT, corner_of, place, place_at, set};

    #[test]
    fn corner_of_parses_all_six_positions_and_aliases() {
        assert_eq!(corner_of("top-left"), 0);
        assert_eq!(corner_of(""), 0);
        assert_eq!(corner_of("unknown"), 0);
        assert_eq!(corner_of("top-center"), CENTER);
        assert_eq!(corner_of(" TOP-CENTRE "), CENTER);
        assert_eq!(corner_of("center"), CENTER);
        assert_eq!(corner_of("top-right"), RIGHT);
        assert_eq!(corner_of("right"), RIGHT);
        assert_eq!(corner_of("bottom-left"), BOTTOM);
        assert_eq!(corner_of("bottom-center"), BOTTOM | CENTER);
        assert_eq!(corner_of("bottom-centre"), BOTTOM | CENTER);
        assert_eq!(corner_of("bottom-right"), BOTTOM | RIGHT);
    }

    #[test]
    fn place_at_positions_all_six_anchors_within_even_and_odd_outputs() {
        // Even 2560x1440 output, 300x40 panel, 22 px margin.
        let out = (2560, 1440);
        let box_sz = (300, 40);
        assert_eq!(place_at(0, box_sz, out, 22), (22, 22));
        assert_eq!(place_at(CENTER, box_sz, out, 22), ((2560 - 300) / 2, 22));
        assert_eq!(place_at(RIGHT, box_sz, out, 22), (2560 - 300 - 22, 22));
        assert_eq!(place_at(BOTTOM, box_sz, out, 22), (22, 1440 - 40 - 22));
        assert_eq!(place_at(BOTTOM | CENTER, box_sz, out, 22), ((2560 - 300) / 2, 1440 - 40 - 22));
        assert_eq!(place_at(BOTTOM | RIGHT, box_sz, out, 22), (2560 - 300 - 22, 1440 - 40 - 22));

        // Odd dimensions: panel footprint never overflows the output bounds.
        let odd_out = (2561, 1601);
        let odd_box = (317, 39);
        for name in ["top-left", "top-center", "top-right", "bottom-left", "bottom-center", "bottom-right"] {
            let (x, y) = place_at(corner_of(name), odd_box, odd_out, 25);
            assert!(x + odd_box.0 <= odd_out.0, "{name}: x={x}");
            assert!(y + odd_box.1 <= odd_out.1, "{name}: y={y}");
        }
    }

    #[test]
    fn place_at_clamps_exact_fit_and_oversized_panels_to_origin() {
        for name in ["top-left", "top-center", "top-right", "bottom-left", "bottom-center", "bottom-right"] {
            let a = corner_of(name);
            assert_eq!(place_at(a, (1920, 1080), (1920, 1080), 20), (0, 0), "exact fit {name}");
            assert_eq!(place_at(a, (2000, 1200), (1920, 1080), 20), (0, 0), "oversized {name}");
        }
    }

    #[test]
    fn live_set_updates_panel_corner_through_place() {
        assert!(set("panel_corner", "top-center"));
        assert_eq!(place((200, 30), (1000, 500), 14), (400, 14));
        assert!(set("panel_corner", "bottom-center"));
        assert_eq!(place((200, 30), (1000, 500), 14), (400, 500 - 30 - 14));
        assert!(set("panel_corner", "top-left"));
    }
}
