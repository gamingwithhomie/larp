//! How the performance panels look, from the settings menu (live) or the
//! start (`LARP_PANEL_*`, set by `larp run` from the menu's file): the corner
//! the small and medium panels sit in, how dark the shade behind the panels
//! is, and which of their parts show. Also where the mouse put the panels in
//! place of their corner: with the settings menu open, the left button held
//! on a panel drags it (`larp_hle::paneldrag` gives the window's messages).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};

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
/// The corner: bit 0 the right side, bit 1 the bottom (`u8::MAX` unread).
static CORNER: AtomicU8 = AtomicU8::new(u8::MAX);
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
    match value.trim() {
        "top-right" | "right" => 1,
        "bottom-left" => 2,
        "bottom-right" => 3,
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

/// The corner: whether it is on the right, and whether at the bottom.
pub fn sides() -> (bool, bool) {
    let mut c = CORNER.load(Ordering::Relaxed);
    if c == u8::MAX {
        c = corner_of(&var("panel_corner").unwrap_or_default());
        CORNER.store(c, Ordering::Relaxed);
    }
    (c & 1 != 0, c & 2 != 0)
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

/// A whole room beside a box, in the parts a place is kept in.
const WHOLE: u32 = 10_000;
/// [`AT`] while the panels are in their corner.
const IN_CORNER: u32 = UNREAD - 1;
/// Where the mouse put the small and medium panels, in place of their corner: how much of the
/// room beside the box is left of it, and how much of the room above and below is above it, each
/// in [`WHOLE`]ths, as `x << 16 | y` ([`UNREAD`] until the start was read). A share of the room
/// and no count of pixels, so that the box is whole on an output of any size and stays against
/// an edge it was put against when its own size changes.
static AT: AtomicU32 = AtomicU32::new(UNREAD);

/// A place as it is kept (`x,y`, each 0 to [`WHOLE`]); none if `value` is not one.
fn at_of(value: &str) -> Option<(u32, u32)> {
    let (x, y) = value.trim().split_once(',')?;
    let part = |v: &str| v.trim().parse::<u32>().ok().filter(|&p| p <= WHOLE);
    Some((part(x)?, part(y)?))
}

/// Whether `value` is a place as the mouse's drag keeps it (`panel_at` in the menu's file).
pub fn is_place(value: &str) -> bool {
    at_of(value).is_some()
}

fn packed(at: Option<(u32, u32)>) -> u32 {
    at.map_or(IN_CORNER, |(x, y)| x << 16 | y)
}

/// The place the mouse put the panels at, if they are not in their corner.
fn at() -> Option<(u32, u32)> {
    let mut a = AT.load(Ordering::Acquire);
    if a == UNREAD {
        let read = packed(var("panel_at").as_deref().and_then(at_of));
        // (A drag that began before the first reading stays.)
        let _ = AT.compare_exchange(UNREAD, read, Ordering::AcqRel, Ordering::Acquire);
        a = AT.load(Ordering::Acquire);
    }
    (a != IN_CORNER).then_some((a >> 16, a & 0xFFFF))
}

/// Sets an option of the panels by its key in the menu's file, at once.
/// False if the key is not one of theirs.
pub fn set(key: &str, value: &str) -> bool {
    match key {
        "panel_corner" => {
            // A corner chosen puts the panels back in one, wherever the mouse had put them.
            CORNER.store(corner_of(value), Ordering::Relaxed);
            AT.store(IN_CORNER, Ordering::Release);
        }
        "panel_at" => AT.store(packed(at_of(value)), Ordering::Release),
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

/// Where a box `(w, h)` goes in an output `(width, height)`: where the mouse put it, else in
/// the corner, `margin` from its edges (at the edge where it does not fit).
pub(crate) fn place(size: (u32, u32), output: (u32, u32), margin: u32) -> (u32, u32) {
    placed(at(), sides(), size, output, margin)
}

/// [`place`] for a place the mouse chose (`at`; none: the corner) and a corner's sides.
fn placed(
    at: Option<(u32, u32)>,
    (right, bottom): (bool, bool),
    (w, h): (u32, u32),
    (width, height): (u32, u32),
    margin: u32,
) -> (u32, u32) {
    let (room_x, room_y) = (width.saturating_sub(w), height.saturating_sub(h));
    if let Some((x, y)) = at {
        return (part(room_x, x), part(room_y, y));
    }
    let x = if right { room_x.saturating_sub(margin) } else { margin.min(room_x) };
    let y = if bottom { room_y.saturating_sub(margin) } else { margin.min(room_y) };
    (x, y)
}

/// `share` [`WHOLE`]ths of `room`, to the nearest pixel.
fn part(room: u32, share: u32) -> u32 {
    ((u64::from(room) * u64::from(share.min(WHOLE)) + u64::from(WHOLE / 2)) / u64::from(WHOLE)) as u32
}

/// How much of `room` its first `px` pixels are, in [`WHOLE`]ths (none of a room of nothing).
fn share(px: u32, room: u32) -> u32 {
    if room == 0 {
        return 0;
    }
    ((u64::from(px.min(room)) * u64::from(WHOLE) + u64::from(room / 2)) / u64::from(room)) as u32
}

/// A box as it was drawn in the panels' place: the output's size, the box's top left corner on
/// it and the box's size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Drawn {
    output: (u32, u32),
    at: (u32, u32),
    size: (u32, u32),
}

/// The output of the last box drawn, as `width << 32 | height`.
static DRAWN_ON: AtomicU64 = AtomicU64::new(0);
/// The last box drawn: sixteen bits each of its left, top, width and height (0: none yet).
static DRAWN_BOX: AtomicU64 = AtomicU64::new(0);

/// A panel was drawn in the panels' place, at `at` of an output: what the mouse can take hold
/// of. Called at each present that draws one: two stores, no lock.
pub(crate) fn drawn(output: (u32, u32), at: (u32, u32), size: (u32, u32)) {
    let short = |v: u32| u64::from(v.min(0xFFFF));
    DRAWN_ON.store(u64::from(output.0) << 32 | u64::from(output.1), Ordering::Relaxed);
    DRAWN_BOX.store(
        short(at.0) << 48 | short(at.1) << 32 | short(size.0) << 16 | short(size.1),
        Ordering::Relaxed,
    );
}

/// The box the corner's panel was last drawn as, while one shows.
fn last() -> Option<Drawn> {
    let (on, b) = (DRAWN_ON.load(Ordering::Relaxed), DRAWN_BOX.load(Ordering::Relaxed));
    let short = |shift: u32| (b >> shift) as u32 & 0xFFFF;
    let d = Drawn {
        output: ((on >> 32) as u32, on as u32),
        at: (short(48), short(32)),
        size: (short(16), short(0)),
    };
    (super::corner_shown() && d.size.0 > 0 && d.size.1 > 0 && d.output.0 > 0 && d.output.1 > 0)
        .then_some(d)
}

/// The mouse's hold of a panel: the pixel of the output it took it at, how far that is from the
/// box's top left corner, and whether it moved since.
struct Hold {
    from: (i64, i64),
    grip: (i64, i64),
    moved: bool,
}

static HOLD: Mutex<Option<Hold>> = Mutex::new(None);
/// Whether the mouse holds a panel: all that most of the window's messages read of this.
static HELD: AtomicBool = AtomicBool::new(false);

/// A point given as shares of the output across and down (0 to 1 on it, past that off it), as
/// a pixel of an output.
fn pixel((nx, ny): (f32, f32), (width, height): (u32, u32)) -> (i64, i64) {
    ((nx * width as f32).floor() as i64, (ny * height as f32).floor() as i64)
}

fn on(d: &Drawn, (x, y): (i64, i64)) -> bool {
    let (left, top) = (i64::from(d.at.0), i64::from(d.at.1));
    (left..left + i64::from(d.size.0)).contains(&x) && (top..top + i64::from(d.size.1)).contains(&y)
}

/// Where the box `d` is kept when the mouse, holding it `grip` from its top left corner, is at
/// the pixel `to`: whole on the output, however far off it the mouse is.
fn dragged(d: &Drawn, grip: (i64, i64), to: (i64, i64)) -> (u32, u32) {
    let room = (d.output.0.saturating_sub(d.size.0), d.output.1.saturating_sub(d.size.1));
    let along =
        |to: i64, grip: i64, room: u32| share((to - grip).clamp(0, i64::from(room)) as u32, room);
    (along(to.0, grip.0, room.0), along(to.1, grip.1, room.1))
}

/// Whether the point (shares of the output across and down) is on the panel shown.
pub fn over(nx: f32, ny: f32) -> bool {
    last().is_some_and(|d| on(&d, pixel((nx, ny), d.output)))
}

/// The mouse's button went down at the point: it holds the panel if the point is on it.
pub fn hold(nx: f32, ny: f32) -> bool {
    let Some(d) = last() else { return false };
    let from = pixel((nx, ny), d.output);
    if !on(&d, from) {
        return false;
    }
    let grip = (from.0 - i64::from(d.at.0), from.1 - i64::from(d.at.1));
    *HOLD.lock().unwrap_or_else(|e| e.into_inner()) = Some(Hold { from, grip, moved: false });
    HELD.store(true, Ordering::Release);
    true
}

/// Whether the mouse holds a panel.
pub fn held() -> bool {
    HELD.load(Ordering::Acquire)
}

/// The mouse moved to the point while it holds the panel: the panel goes with it from the next
/// present on. A press that never leaves its pixel moves nothing, so that a click on a panel in
/// its corner leaves it there.
pub fn drag(nx: f32, ny: f32) {
    let mut hold = HOLD.lock().unwrap_or_else(|e| e.into_inner());
    let (Some(h), Some(d)) = (hold.as_mut(), last()) else { return };
    let to = pixel((nx, ny), d.output);
    if !h.moved && to == h.from {
        return;
    }
    h.moved = true;
    AT.store(packed(Some(dragged(&d, h.grip, to))), Ordering::Release);
}

/// The mouse let the panel go: where it put it, as the menu's file keeps it (`panel_at`), or
/// none if it did not hold one or never moved it.
pub fn let_go() -> Option<String> {
    let hold = HOLD.lock().unwrap_or_else(|e| e.into_inner()).take();
    HELD.store(false, Ordering::Release);
    let (x, y) = at().filter(|_| hold.is_some_and(|h| h.moved))?;
    Some(format!("{x},{y}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_HD: (u32, u32) = (1920, 1080);

    #[test]
    fn a_place_is_two_shares_of_the_room() {
        assert_eq!(at_of("0,0"), Some((0, 0)));
        assert_eq!(at_of(" 2500 , 10000 "), Some((2500, 10000)));
        for not_one in ["", "top-left", "5000", "5000,", "10001,0", "0,10001", "-1,0", "1,2,3", "0.5,0.5"] {
            assert_eq!(at_of(not_one), None, "{not_one:?}");
            assert!(!is_place(not_one));
        }
        assert!(is_place("5000,5000"));
    }

    #[test]
    fn a_corner_keeps_its_margin_and_a_place_goes_edge_to_edge() {
        let size = (400, 60);
        assert_eq!(placed(None, (false, false), size, FULL_HD, 16), (16, 16));
        assert_eq!(placed(None, (true, true), size, FULL_HD, 16), (1920 - 400 - 16, 1080 - 60 - 16));
        assert_eq!(placed(Some((0, 0)), (true, true), size, FULL_HD, 16), (0, 0));
        assert_eq!(placed(Some((5000, 5000)), (false, false), size, FULL_HD, 16), (760, 510));
        assert_eq!(placed(Some((10000, 10000)), (false, false), size, FULL_HD, 16), (1520, 1020));
        // A box larger than the output has no room: it starts at the edge.
        assert_eq!(placed(Some((10000, 10000)), (false, false), (4000, 3000), FULL_HD, 16), (0, 0));
    }

    /// What a drag keeps puts the box back at the pixel it was let go at (to the nearest of the
    /// room's parts where the room has more pixels than parts).
    #[test]
    fn a_share_of_the_room_gives_back_its_pixel() {
        for room in [0u32, 1, 7, 1020, 1520, 3440, 65_000] {
            for px in [0, 1, room / 3, room / 2, room.saturating_sub(1), room] {
                let px = px.min(room);
                let off = part(room, share(px, room)).abs_diff(px);
                assert!(off <= room / WHOLE, "{px} of {room}: {off} off");
            }
        }
        assert_eq!(share(5, 0), 0);
        assert_eq!(share(900, 300), WHOLE);
    }

    #[test]
    fn a_dragged_box_follows_the_mouse_and_stays_whole_on_the_output() {
        let d = Drawn { output: FULL_HD, at: (16, 16), size: (400, 60) };
        // Held 10 across and 20 down from its corner, moved to the middle.
        let kept = dragged(&d, (10, 20), (970, 530));
        assert_eq!(placed(Some(kept), (false, false), d.size, d.output, 16), (960, 510));
        // Past any edge (the mouse is captured, so it can be off the window) it stops there.
        assert_eq!(dragged(&d, (10, 20), (-500, -500)), (0, 0));
        assert_eq!(dragged(&d, (10, 20), (9000, 9000)), (WHOLE, WHOLE));
        assert_eq!(dragged(&d, (10, 20), (9000, -3)), (WHOLE, 0));
    }

    #[test]
    fn a_point_is_on_the_box_inside_its_edges_only() {
        let d = Drawn { output: FULL_HD, at: (100, 50), size: (400, 60) };
        assert!(on(&d, (100, 50)));
        assert!(on(&d, (499, 109)));
        assert!(!on(&d, (99, 50)));
        assert!(!on(&d, (500, 109)));
        assert!(!on(&d, (499, 110)));
        assert_eq!(pixel((0.5, 0.5), FULL_HD), (960, 540));
        assert_eq!(pixel((-0.25, 1.5), FULL_HD), (-480, 1620));
    }

    /// The whole of a drag, on the one panel there is (the only test that shows one and moves
    /// it): a click leaves the panel in its corner, a drag puts it where it is let go and gives
    /// what the menu's file keeps, and choosing a corner puts it back in one.
    #[test]
    fn a_drag_moves_the_panel_and_a_corner_chosen_puts_it_back() {
        set("panel_corner", "top-left");
        // No panel shows: nothing to hold.
        drawn(FULL_HD, (16, 16), (400, 60));
        assert!(!over(0.05, 0.03));
        assert!(!hold(0.05, 0.03));
        super::super::show_in_corner(super::super::Panel { columns: 1, rows: Vec::new() });
        assert!(over(0.05, 0.03));
        assert!(!over(0.5, 0.5));
        assert!(!hold(0.5, 0.5));
        assert!(!held());

        // A click: held, never moved, let go.
        assert!(hold(0.05, 0.03));
        assert!(held());
        drag(0.05, 0.03);
        assert_eq!(let_go(), None);
        assert!(!held());
        assert_eq!(place((400, 60), FULL_HD, 16), (16, 16));

        // A drag towards the middle, then past the output's bottom right corner.
        assert!(hold(0.05, 0.03));
        drag(0.5, 0.5);
        assert_ne!(place((400, 60), FULL_HD, 16), (16, 16));
        drag(1.5, 1.5);
        assert_eq!(let_go().as_deref(), Some("10000,10000"));
        assert_eq!(place((400, 60), FULL_HD, 16), (1520, 1020));
        assert_eq!(let_go(), None);

        // The place as the next start gives it, then a corner chosen in the menu.
        assert!(set("panel_at", "5000,0"));
        assert_eq!(place((400, 60), FULL_HD, 16), (760, 0));
        assert!(set("panel_corner", "bottom-right"));
        assert_eq!(place((400, 60), FULL_HD, 16), (1920 - 400 - 16, 1080 - 60 - 16));
        set("panel_corner", "top-left");
        super::super::hide_corner();
    }
}
