//! Keyboard key caps or PlayStation symbols in place of the title's Xbox
//! button pictures.
//!
//! The title draws a control's prompt as an icon of one UI movie, picked by
//! an icon number, and has icons for gamepad controls only. [`key_caps`]
//! redraws that movie: each icon becomes the key that the keyboard's stand-in
//! gamepad binds to the icon's control. [`playstation`] redraws the letters
//! of the buttons as a PlayStation pad's symbols. [`hook`] hands the redrawn
//! movie to the title. The movie is recognised by its structure, and nothing
//! of it is kept here. Prompts do not follow rebinding or a device change,
//! and the title's animated prompts keep their own pictures.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use larp_core::pad::{
    PadControl, VK_BACK, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_TAB, VK_UP,
    fallback_key,
};
use larp_formats::gfx::{
    self, Change, Contour, Depth, Edge, Movie, Placement, Point, ShapeBody, Sprite,
};

#[cfg(windows)]
mod font;
#[cfg(windows)]
pub mod hook;
mod playstation;

/// What the icon movie's button pictures become.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Key caps of the keys the keyboard's stand-in gamepad binds.
    KeyCaps,
    /// A PlayStation pad's symbols, in the title's own button frames.
    PlayStation,
}

impl Style {
    /// `movie` redrawn in this style, its lettering from `glyph`.
    #[cfg_attr(
        not(windows),
        expect(dead_code, reason = "only the Windows hook redraws the movie")
    )]
    pub(crate) fn redraw(
        self,
        movie: &[u8],
        glyph: &dyn Fn(char) -> Option<Glyph>,
    ) -> Result<Vec<u8>, Refusal> {
        match self {
            Self::KeyCaps => key_caps(movie, glyph),
            Self::PlayStation => playstation::playstation(movie, glyph),
        }
    }
}

/// An offset from an image's base to an 8-byte pointer.
#[derive(Debug, Clone, Copy)]
pub struct PointerOffset(pub u32);

/// An offset from an image's base to a function's first instruction.
#[derive(Debug, Clone, Copy)]
pub struct CodeOffset(pub u32);

/// Where a build keeps what the hook needs.
#[derive(Debug, Clone, Copy)]
pub struct HookOffsets {
    /// The pointer through which the UI runtime calls the function that
    /// builds a movie's address from a request.
    pub movie_address_builder: PointerOffset,
    /// The function that assigns C text to a UI runtime string.
    pub string_assign: CodeOffset,
}

/// The icon numbers and the gamepad controls each one pictures: the
/// numbers in the class names of the icon movie's sprites (Series 1.0.2.1),
/// matched to the pictures the title's own icons show.
const ICONS: &[(u32, &[PadControl])] = {
    use PadControl as C;
    const LEFT: &[PadControl] = &[
        C::LeftStickUp,
        C::LeftStickLeft,
        C::LeftStickDown,
        C::LeftStickRight,
    ];
    const RIGHT: &[PadControl] = &[
        C::RightStickUp,
        C::RightStickLeft,
        C::RightStickDown,
        C::RightStickRight,
    ];
    const PAD: &[PadControl] = &[C::Up, C::Down, C::Left, C::Right];
    &[
        (4, &[C::Up]),
        (5, &[C::Down]),
        (6, &[C::Left]),
        (7, &[C::Right]),
        (8, PAD),
        (9, PAD),
        (10, &[C::Up, C::Down]),
        (11, &[C::Left, C::Right]),
        (12, &[C::LeftStickUp]),
        (13, &[C::LeftStickDown]),
        (14, &[C::LeftStickLeft]),
        (15, &[C::LeftStickRight]),
        (16, &[C::LeftStick]),
        (17, LEFT),
        (18, &[C::LeftStickUp, C::LeftStickDown]),
        (19, &[C::LeftStickLeft, C::LeftStickRight]),
        (20, LEFT),
        (21, &[C::RightStickUp]),
        (22, &[C::RightStickDown]),
        (23, &[C::RightStickLeft]),
        (24, &[C::RightStickRight]),
        (25, &[C::RightStick]),
        (26, RIGHT),
        (27, &[C::RightStickUp, C::RightStickDown]),
        (28, &[C::RightStickLeft, C::RightStickRight]),
        (29, RIGHT),
        (30, &[C::A]),
        (31, &[C::B]),
        (32, &[C::X]),
        (33, &[C::Y]),
        (34, &[C::LeftShoulder]),
        (35, &[C::LeftTrigger]),
        (36, &[C::RightShoulder]),
        (37, &[C::RightTrigger]),
        (38, &[C::Menu]),
        (39, &[C::View]),
        (58, LEFT),
        (59, RIGHT),
    ]
};

/// A movie with fewer icons than this is not the icon movie.
const FEWEST_ICONS: usize = 20;
/// Controls whose icons the icon movie has besides.
const FACE_BUTTONS: [PadControl; 4] = [PadControl::A, PadControl::B, PadControl::X, PadControl::Y];

/// One icon cell: 64 pixels of 20 twips, the size of the title's own icon
/// pictures (Series 1.0.2.1).
const CELL_TWIPS: i32 = 1280;
/// The cap's distance from the cell's edge and its corner radius.
const CAP_MARGIN_TWIPS: i32 = 50;
const CAP_RADIUS_TWIPS: i32 = 220;
/// The label's distance from the cell's edge.
const LABEL_MARGIN_TWIPS: i32 = 250;
/// The tallest a row of a label is drawn: half the cell, so that a letter
/// and a sign of one key are drawn the same height.
const TALLEST_ROW_TWIPS: f64 = 640.0;
/// The distance between a label's two rows, in ems.
const ROW_EMS: f64 = 1.05;

const WHITE: [u8; 4] = [0xFF; 4];
const BLACK: [u8; 4] = [0, 0, 0, 0xFF];

/// A position in ems, x right; y up from the baseline in a glyph, down from
/// the first row's baseline once placed in a label.
pub(crate) type EmPoint = [f64; 2];

/// A character's outline, outer contours clockwise, and how far the pen
/// moves after it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Glyph {
    pub(crate) contours: Vec<Contour<EmPoint>>,
    pub(crate) advance_ems: f64,
}

/// What a key cap shows for a virtual key; `None` for a key without one.
/// Mouse buttons (virtual keys 1, 2, 4, 5 and 6) and the modifiers are there
/// for the mouse and keyboard bindings ([`use_bound_keys`]); the stand-in
/// pad binds none of them.
fn key_label(virtual_key: u8) -> Option<&'static str> {
    const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    const DIGITS: &str = "0123456789";
    Some(match virtual_key {
        0x01 => "LMB",
        0x02 => "RMB",
        0x04 => "MMB",
        0x05 => "M4",
        0x06 => "M5",
        VK_BACK => "\u{232B}",
        VK_TAB => "Tab",
        VK_RETURN => "\u{21B5}",
        0x10 | 0xA0 | 0xA1 => "Shift",
        0x11 | 0xA2 | 0xA3 => "Ctrl",
        0x12 | 0xA4 | 0xA5 => "Alt",
        0x14 => "Caps",
        VK_ESCAPE => "Esc",
        0x20 => "Space",
        0x21 => "PgUp",
        0x22 => "PgDn",
        0x23 => "End",
        0x24 => "Home",
        VK_LEFT => "\u{2190}",
        VK_UP => "\u{2191}",
        VK_RIGHT => "\u{2192}",
        VK_DOWN => "\u{2193}",
        0x2D => "Ins",
        0x2E => "Del",
        0x70 => "F1",
        0x71 => "F2",
        0x72 => "F3",
        0x73 => "F4",
        0x74 => "F5",
        0x75 => "F6",
        0x76 => "F7",
        0x77 => "F8",
        0x78 => "F9",
        0x79 => "F10",
        0x7A => "F11",
        0x7B => "F12",
        b'0'..=b'9' => {
            let at = usize::from(virtual_key - b'0');
            DIGITS.get(at..=at)?
        }
        b'A'..=b'Z' => {
            // As the player's keyboard prints it ([`use_printed_letters`]).
            let letter = PRINTED.get().map_or(virtual_key, |p| p[usize::from(virtual_key - b'A')]);
            let at = usize::from(letter.wrapping_sub(b'A'));
            LETTERS.get(at..=at)?
        }
        _ => return None,
    })
}

/// The letter the player's keyboard prints where the US layout has each of A to Z, for
/// the letters read by their place (`larp_core::pad::LETTER_POSITIONS`): on AZERTY the
/// prompt for forward shows Z, the key pressed, not W. Unset: the US letters.
static PRINTED: OnceLock<[u8; 26]> = OnceLock::new();

/// Has the prompts name letters as `printed` gives them (`gameinput::printed_letters`).
/// Called before the hook is placed; `false` when given already.
pub fn use_printed_letters(printed: [u8; 26]) -> bool {
    PRINTED.set(printed).is_ok()
}

/// The keys F1's MOUSE AND KEYBOARD binds to each control (`bindings.ini`),
/// when it is on: the prompts show those in place of the stand-in pad's.
static BOUND_KEYS: OnceLock<Vec<(PadControl, Vec<u8>)>> = OnceLock::new();

/// Has the prompts show `keys` (each control's keys, first choice first)
/// instead of the stand-in pad's. Called before the hook is placed; `false`
/// when keys were given already. A control that none of its keys can name
/// (bound to the mouse wheel, or not at all: the right stick is the mouse)
/// keeps its gamepad picture.
pub fn use_bound_keys(keys: Vec<(PadControl, Vec<u8>)>) -> bool {
    BOUND_KEYS.set(keys).is_ok()
}

/// `LARP_MOUSE_PROMPTS=1` with mouse and keyboard: the right stick's
/// direction icons (the camera, the stick minigames) show a mouse.
static MOUSE_RIGHT_STICK: OnceLock<()> = OnceLock::new();

/// Has the right stick's direction icons drawn as a mouse in a key cap
/// (the mouse is the right stick). Called before the hook is placed.
pub fn use_mouse_for_right_stick() -> bool {
    MOUSE_RIGHT_STICK.set(()).is_ok()
}

/// More icons drawn as a mouse, by number (`LARP_MOUSE_PROMPT_ICONS`): a
/// stick picture that only the mouse-placed minigames use.
static MOUSE_ICON_NUMBERS: OnceLock<Vec<u32>> = OnceLock::new();

/// Has the icons `numbers` (the known ones) drawn as a mouse too; gives the
/// numbers taken. Called before the hook is placed.
pub fn use_mouse_for_icons(numbers: &[u32]) -> Vec<u32> {
    let known: Vec<u32> = numbers.iter().copied().filter(|&n| controls(n).is_some()).collect();
    if MOUSE_ICON_NUMBERS.set(known.clone()).is_err() {
        return Vec::new();
    }
    known
}

/// An icon of only the right stick's directions, drawn as a mouse when `on`.
fn mouse_icon(on: bool, controls: &[PadControl]) -> bool {
    use PadControl as C;
    on && !controls.is_empty()
        && controls.iter().all(|c| {
            matches!(c, C::RightStickUp | C::RightStickDown | C::RightStickLeft | C::RightStickRight)
        })
}

/// The colour of the pressed button in a mouse-button icon (a warm orange,
/// clear on the white cap and beside the black mouse).
const ACCENT: [u8; 4] = [0xFF, 0x8A, 0x00, 0xFF];

/// A mouse button a key cap names (`LMB`, `RMB`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MouseButton {
    Left,
    Right,
}

/// The mouse button an icon's labels name alone, when the mouse icons are on.
fn mouse_button(on: bool, labels: &[&str]) -> Option<MouseButton> {
    match (on, labels) {
        (true, ["LMB"]) => Some(MouseButton::Left),
        (true, ["RMB"]) => Some(MouseButton::Right),
        _ => None,
    }
}

/// [`mouse_picture`] split by colour: the rest of the mouse, and `button` alone.
fn mouse_picture_pressed(button: MouseButton) -> (Vec<Contour>, Vec<Contour>) {
    let mut parts = mouse_picture();
    let pressed = parts.remove(match button {
        MouseButton::Left => 0,
        MouseButton::Right => 1,
    });
    (parts, vec![pressed])
}

/// A mouse seen from above, in the cell: two buttons over the body, with a
/// gap between them (outer contours clockwise, as the cap). In order: left
/// button, right button, body.
fn mouse_picture() -> Vec<Contour> {
    let point = |x, y| Point { x, y };
    let curve = |cx, cy, x, y| Edge::Curve {
        control: point(cx, cy),
        to: point(x, y),
    };
    let (left, middle_low, middle_high, right) = (420, 620, 660, 860);
    let (top, buttons_end, body_top, bottom) = (300, 560, 600, 980);
    let button_radius = 160;
    let body_radius = 200;
    vec![
        // Left button: its outer top corner rounded.
        Contour {
            start: point(left + button_radius, top),
            edges: vec![
                Edge::Line(point(middle_low, top)),
                Edge::Line(point(middle_low, buttons_end)),
                Edge::Line(point(left, buttons_end)),
                Edge::Line(point(left, top + button_radius)),
                curve(left, top, left + button_radius, top),
            ],
        },
        // Right button.
        Contour {
            start: point(middle_high, top),
            edges: vec![
                Edge::Line(point(right - button_radius, top)),
                curve(right, top, right, top + button_radius),
                Edge::Line(point(right, buttons_end)),
                Edge::Line(point(middle_high, buttons_end)),
                Edge::Line(point(middle_high, top)),
            ],
        },
        // The body: its bottom corners rounded.
        Contour {
            start: point(left, body_top),
            edges: vec![
                Edge::Line(point(right, body_top)),
                Edge::Line(point(right, bottom - body_radius)),
                curve(right, bottom, right - body_radius, bottom),
                Edge::Line(point(left + body_radius, bottom)),
                curve(left, bottom, left, bottom - body_radius),
                Edge::Line(point(left, body_top)),
            ],
        },
    ]
}

/// The mouse to move: [`mouse_picture`] made smaller about the cell's
/// centre, with an arrow on each side pointing out (outer contours
/// clockwise, as the cap). Gives the mouse, then the four arrows.
fn mouse_move_picture() -> (Vec<Contour>, Vec<Contour>) {
    const MOUSE_PERCENT: i32 = 65;
    // Each arrow's tip and base, from the cell's edge, and half its width.
    const TIP: i32 = 120;
    const BASE: i32 = 300;
    const HALF_WIDTH: i32 = 120;
    let centre = CELL_TWIPS / 2;
    let point = |x, y| Point { x, y };
    let shrink = |p: Point| {
        point(
            centre + (p.x - centre) * MOUSE_PERCENT / 100,
            centre + (p.y - centre) * MOUSE_PERCENT / 100,
        )
    };
    let mouse = mouse_picture().iter().map(|contour| contour.map(shrink)).collect();
    let triangle = |a: Point, b: Point, c: Point| Contour {
        start: a,
        edges: vec![Edge::Line(b), Edge::Line(c), Edge::Line(a)],
    };
    let (far_tip, far_base) = (CELL_TWIPS - TIP, CELL_TWIPS - BASE);
    let (low, high) = (centre - HALF_WIDTH, centre + HALF_WIDTH);
    let arrows = vec![
        triangle(point(centre, TIP), point(high, BASE), point(low, BASE)),
        triangle(point(far_tip, centre), point(far_base, high), point(far_base, low)),
        triangle(point(centre, far_tip), point(low, far_base), point(high, far_base)),
        triangle(point(TIP, centre), point(BASE, low), point(BASE, high)),
    ];
    (mouse, arrows)
}

/// The item wheel's own icons (`LARP_WHEEL_ICONS=1`): the icon numbers its
/// prompts are given instead of RB, LT and RT (the next panel, the previous
/// and the next weapon of a slot), which take the scroll wheel, the cover
/// key and the enter-vehicle key there (`LARP_ITEM_WHEEL_KEYS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WheelIcons {
    pub panel: u32,
    pub prev: u32,
    pub next: u32,
}

/// Icon numbers the title has twice (the same controls, drawn the same
/// way), and the icon each spare one stands in for: with
/// [`WHEEL_ICONS`] on, the title's own uses of a spare are shown with its
/// twin, and the spare is the item wheel's.
const WHEEL_SPARES: [(u32, u32); 3] = [(59, 26), (9, 8), (29, 26)];

static WHEEL_WANTED: OnceLock<()> = OnceLock::new();
/// Set once the icon movie has the wheel's icons drawn.
static WHEEL_ICONS: OnceLock<WheelIcons> = OnceLock::new();

/// Has the item wheel's prompts drawn with their own icons. Called before
/// the hook is placed.
pub fn use_wheel_icons() -> bool {
    WHEEL_WANTED.set(()).is_ok()
}

/// Whether [`use_wheel_icons`] was called.
pub fn wheel_icons_wanted() -> bool {
    WHEEL_WANTED.get().is_some()
}

/// The item wheel's icon numbers, once the icon movie has them drawn.
pub fn wheel_icons() -> Option<WheelIcons> {
    WHEEL_ICONS.get().copied()
}

/// The icon a spare number stands in for, once the wheel's icons are drawn.
pub fn stand_in(number: u32) -> Option<u32> {
    WHEEL_ICONS.get()?;
    WHEEL_SPARES.iter().find(|&&(spare, _)| spare == number).map(|&(_, twin)| twin)
}

/// The numbers the wheel's icons take: the first spare the mouse wheel, the
/// next two the previous and next weapon.
fn wheel_numbers() -> WheelIcons {
    WheelIcons {
        panel: WHEEL_SPARES[0].0,
        prev: WHEEL_SPARES[1].0,
        next: WHEEL_SPARES[2].0,
    }
}

/// The key cap labels of the wheel's previous / next weapon keys: the cover
/// key's (RB) and the enter-vehicle key's (Y), `E` first when it is bound.
fn wheel_labels(bound: Option<&[(PadControl, Vec<u8>)]>) -> Option<(&'static str, &'static str)> {
    let first_of = |control: PadControl, prefer: Option<u8>| {
        let keys: Vec<u8> = bound?
            .iter()
            .filter(|(to, _)| *to == control)
            .flat_map(|(_, keys)| keys.iter().copied())
            .collect();
        prefer
            .filter(|key| keys.contains(key))
            .and_then(key_label)
            .or_else(|| keys.iter().find_map(|&key| key_label(key)))
    };
    Some((
        first_of(PadControl::RightShoulder, None)?,
        first_of(PadControl::Y, Some(b'E'))?,
    ))
}

/// A mouse with its scroll wheel lit: the buttons drawn apart, and the
/// wheel between them (outer contours clockwise). Gives the mouse, then the
/// wheel.
fn mouse_wheel_picture() -> (Vec<Contour>, Vec<Contour>) {
    let point = |x, y| Point { x, y };
    let curve = |cx, cy, x, y| Edge::Curve {
        control: point(cx, cy),
        to: point(x, y),
    };
    let mut mouse = mouse_picture();
    // The buttons' inner edges move out, to leave the wheel room.
    let (left_inner, right_inner) = (585, 695);
    let widen = |contour: &Contour, from: i32, to: i32| {
        contour.map(|p: Point| if p.x == from { point(to, p.y) } else { p })
    };
    mouse[0] = widen(&mouse[0], 620, left_inner);
    mouse[1] = widen(&mouse[1], 660, right_inner);
    let (left, right, top, bottom, r) = (605, 675, 330, 530, 35);
    let wheel = Contour {
        start: point(left + r, top),
        edges: vec![
            Edge::Line(point(right - r, top)),
            curve(right, top, right, top + r),
            Edge::Line(point(right, bottom - r)),
            curve(right, bottom, right - r, bottom),
            Edge::Line(point(left + r, bottom)),
            curve(left, bottom, left, bottom - r),
            Edge::Line(point(left, top + r)),
            curve(left, top, left + r, top),
        ],
    };
    (mouse, vec![wheel])
}

fn input_labels(controls: &[PadControl]) -> Option<Vec<&'static str>> {
    labels_for(BOUND_KEYS.get().map(Vec::as_slice), controls)
}

/// [`input_labels`] with the bound keys given: with them, a control shows
/// the first of its keys that has a label; without, the stand-in pad's key.
fn labels_for(
    bound: Option<&[(PadControl, Vec<u8>)]>,
    controls: &[PadControl],
) -> Option<Vec<&'static str>> {
    controls
        .iter()
        .map(|&control| match bound {
            Some(bound) => bound
                .iter()
                .filter(|(bound_to, _)| *bound_to == control)
                .flat_map(|(_, keys)| keys)
                .find_map(|&key| key_label(key)),
            None => key_label(fallback_key(control)),
        })
        .collect()
}

/// The key cap: a rounded square, clockwise.
fn cap() -> Contour {
    let (low, high) = (CAP_MARGIN_TWIPS, CELL_TWIPS - CAP_MARGIN_TWIPS);
    let (near, far) = (low + CAP_RADIUS_TWIPS, high - CAP_RADIUS_TWIPS);
    let point = |x, y| Point { x, y };
    let corner = |cx, cy, x, y| Edge::Curve {
        control: point(cx, cy),
        to: point(x, y),
    };
    Contour {
        start: point(near, low),
        edges: vec![
            Edge::Line(point(far, low)),
            corner(high, low, high, near),
            Edge::Line(point(high, far)),
            corner(high, high, far, high),
            Edge::Line(point(near, high)),
            corner(low, high, low, far),
            Edge::Line(point(low, near)),
            corner(low, low, near, low),
        ],
    }
}

/// The labels of `keys` placed in the cell, from `glyphs`: in one row, or
/// in two rows of two keys for four. `None` when a character has no glyph.
fn label(keys: &[&str], glyphs: &HashMap<char, Glyph>) -> Option<Vec<Contour>> {
    let rows: Vec<String> = if keys.len() == 4 {
        keys.chunks(2).map(<[&str]>::concat).collect()
    } else {
        vec![keys.concat()]
    };
    // Each row's contours, x from the row's start, y down from the first
    // row's baseline.
    let mut placed: Vec<Vec<Contour<EmPoint>>> = Vec::new();
    let mut down = 0.0;
    for row in rows {
        let mut contours = Vec::new();
        let mut pen = 0.0;
        for character in row.chars() {
            let glyph = glyphs.get(&character)?;
            let place = |[x, y]: EmPoint| [x + pen, down - y];
            contours.extend(glyph.contours.iter().map(|contour| contour.map(place)));
            pen += glyph.advance_ems;
        }
        placed.push(contours);
        down += ROW_EMS;
    }
    let extent = |contours: &[Contour<EmPoint>], axis: usize| {
        contours
            .iter()
            .flat_map(Contour::points)
            .fold((f64::MAX, f64::MIN), |(low, high), point| {
                (low.min(point[axis]), high.max(point[axis]))
            })
    };
    let widths: Vec<(f64, f64)> = placed.iter().map(|row| extent(row, 0)).collect();
    let heights: Vec<(f64, f64)> = placed.iter().map(|row| extent(row, 1)).collect();
    let widest = widths
        .iter()
        .map(|(low, high)| high - low)
        .fold(0.0, f64::max);
    let tallest_row = heights
        .iter()
        .map(|(low, high)| high - low)
        .fold(0.0, f64::max);
    let (top, bottom) = heights
        .iter()
        .fold((f64::MAX, f64::MIN), |(low, high), &(a, b)| {
            (low.min(a), high.max(b))
        });
    if !(widest > 0.0 && tallest_row > 0.0) {
        return None;
    }
    let room = f64::from(CELL_TWIPS - 2 * LABEL_MARGIN_TWIPS);
    let scale = (room / widest)
        .min(room / (bottom - top))
        .min(TALLEST_ROW_TWIPS / tallest_row);
    let middle = f64::from(CELL_TWIPS) / 2.0;
    let mut contours = Vec::new();
    for (row, (low, high)) in placed.iter().zip(&widths) {
        // Inside the cell by construction, so the conversion keeps the value.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a position inside one icon cell"
        )]
        let twips = |[x, y]: EmPoint| Point {
            x: (middle + (x - (low + high) / 2.0) * scale).round() as i32,
            y: (middle + (y - (top + bottom) / 2.0) * scale).round() as i32,
        };
        contours.extend(row.iter().map(|contour| contour.map(twips)));
    }
    Some(contours)
}

/// Every class name of `movie`, with its character id (`LARP_ICON_PROBE`'s
/// list of the icon movie's classes).
#[cfg_attr(not(windows), expect(dead_code, reason = "only the Windows hook logs it"))]
pub(crate) fn class_list(movie: &[u8]) -> Option<String> {
    let movie = Movie::parse(movie)?;
    let names: Vec<String> = movie
        .classes()?
        .into_iter()
        .map(|(id, name)| format!("{id}:{}", String::from_utf8_lossy(name)))
        .collect();
    Some(names.join(" "))
}

/// The icon number a class name ends in, after its last `_`.
fn icon_number(name: &[u8]) -> Option<u32> {
    let digits = name.get(name.iter().rposition(|&byte| byte == b'_')? + 1..)?;
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(digits).ok()?.parse().ok()
}

/// The shapes a sprite places, back to front, when it is one still frame of
/// placements; `None` when it changes over time or masks.
fn still_shapes(sprite: &Sprite) -> Option<Vec<u16>> {
    let mut placed: Vec<(Depth, u16)> = sprite
        .placements
        .iter()
        .map(|placement| match placement.change {
            Change::Place(character) if placement.frame == 0 => Some((placement.depth, character)),
            Change::Place(_)
            | Change::Mask(_)
            | Change::Replace(_)
            | Change::Modify
            | Change::Remove
            | Change::Unread => None,
        })
        .collect::<Option<_>>()?;
    placed.sort_unstable();
    if placed.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return None;
    }
    Some(placed.into_iter().map(|(_, shape)| shape).collect())
}

/// The controls an icon number pictures.
fn controls(number: u32) -> Option<&'static [PadControl]> {
    ICONS
        .iter()
        .find(|(known, _)| *known == number)
        .map(|(_, controls)| *controls)
}

/// How many times each character is placed, anywhere in a movie. `None`
/// when a placement does not say what it places.
fn uses(sprites: &[Sprite], timeline: &[Placement]) -> Option<HashMap<u16, u32>> {
    let mut uses = HashMap::new();
    let placements = sprites
        .iter()
        .flat_map(|sprite| &sprite.placements)
        .chain(timeline);
    for placement in placements {
        match placement.change {
            Change::Place(character) | Change::Mask(character) | Change::Replace(character) => {
                *uses.entry(character).or_insert(0) += 1;
            }
            Change::Modify | Change::Remove => {}
            Change::Unread => return None,
        }
    }
    Some(uses)
}

/// Why a movie was not redrawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// It is not the icon movie.
    NotIconMovie,
    /// It is the icon movie, but it places something this module cannot read.
    Unreadable,
    /// It is the icon movie, but no icon of it could be drawn: a glyph is
    /// missing, or a shape is drawn elsewhere too.
    NothingDrawn,
}

/// The icon movie, read: the movie, and each icon that may be drawn anew,
/// as its number and its shapes back to front. An icon is left out when a
/// shape of it is drawn elsewhere too, or is not one shape this module
/// writes.
struct Icons<'a> {
    movie: Movie<'a>,
    icons: Vec<(u32, Vec<u16>)>,
}

/// Reads `movie` as the icon movie.
fn read_icons(movie: &[u8]) -> Result<Icons<'_>, Refusal> {
    let movie = Movie::parse(movie).ok_or(Refusal::NotIconMovie)?;
    // The class table first: it alone tells most movies apart. The first
    // class of each known number names that icon's sprite.
    let mut numbers = HashSet::new();
    let mut wanted: HashMap<u16, u32> = HashMap::new();
    for (sprite, name) in movie.classes().ok_or(Refusal::NotIconMovie)? {
        let Some(number) = icon_number(name).filter(|&n| controls(n).is_some()) else {
            continue;
        };
        if numbers.insert(number) {
            wanted.entry(sprite).or_insert(number);
        }
    }
    let has_icon = |button: PadControl| {
        ICONS
            .iter()
            .any(|&(number, controls)| controls == [button] && numbers.contains(&number))
    };
    if numbers.len() < FEWEST_ICONS || !FACE_BUTTONS.into_iter().all(has_icon) {
        return Err(Refusal::NotIconMovie);
    }
    if movie.defines_buttons() {
        return Err(Refusal::Unreadable);
    }
    let sprites = movie.sprites().ok_or(Refusal::Unreadable)?;
    let timeline = movie.timeline().ok_or(Refusal::Unreadable)?;
    let uses = uses(&sprites, &timeline).ok_or(Refusal::Unreadable)?;
    let mut icons: Vec<(u32, Vec<u16>)> = sprites
        .iter()
        .filter_map(|sprite| Some((wanted.remove(&sprite.id)?, still_shapes(sprite)?)))
        .collect();
    if icons.iter().filter(|(_, shapes)| shapes.len() >= 2).count() < FEWEST_ICONS {
        return Err(Refusal::NotIconMovie);
    }
    let definitions = movie.shape_counts();
    icons.retain(|(_, shapes)| {
        shapes
            .iter()
            .all(|shape| uses.get(shape) == Some(&1) && definitions.get(shape) == Some(&1))
    });
    Ok(Icons { movie, icons })
}

/// `movie` with each known icon drawn as a key cap, labelled with `glyph`'s
/// outlines.
#[cfg_attr(
    not(any(windows, test)),
    expect(dead_code, reason = "only the Windows hook draws key caps")
)]
pub(crate) fn key_caps(
    movie: &[u8],
    glyph: &dyn Fn(char) -> Option<Glyph>,
) -> Result<Vec<u8>, Refusal> {
    let Icons { movie, icons } = read_icons(movie)?;
    // The font is asked for each character once.
    let mut asked = HashSet::new();
    let mut glyphs: HashMap<char, Glyph> = HashMap::new();
    // The item wheel's icons, when asked for and their keys have labels.
    let wheel = WHEEL_WANTED
        .get()
        .and_then(|()| wheel_labels(BOUND_KEYS.get().map(Vec::as_slice)))
        .map(|labels| (wheel_numbers(), labels));
    let wheel_chars = wheel.iter().flat_map(|(_, (prev, next))| prev.chars().chain(next.chars()));
    for character in icons
        .iter()
        .filter_map(|&(number, _)| input_labels(controls(number)?))
        .flatten()
        .flat_map(str::chars)
        .chain(wheel_chars)
    {
        if asked.insert(character)
            && let Some(found) = glyph(character)
        {
            glyphs.insert(character, found);
        }
    }
    let mut bodies: Vec<ShapeBody> = Vec::new();
    let mut wheel_drawn = 0;
    for (number, shapes) in &icons {
        // The back shape becomes the cap, the next one the label, and any
        // further ones nothing.
        let [back, front, rest @ ..] = shapes.as_slice() else {
            continue;
        };
        let Some(pictured) = controls(*number) else {
            continue;
        };
        let by_number = MOUSE_ICON_NUMBERS.get().is_some_and(|n| n.contains(number));
        let wheel_icon = wheel.and_then(|(numbers, (prev, next))| {
            if *number == numbers.panel {
                // The scroll wheel, lit, for the next panel.
                let (mouse, lit) = mouse_wheel_picture();
                Some(gfx::shape_fills(*front, &[(BLACK, &mouse), (ACCENT, &lit)]))
            } else if *number == numbers.prev || *number == numbers.next {
                let key = if *number == numbers.prev { prev } else { next };
                Some(label(&[key], &glyphs).and_then(|label| gfx::shape(*front, BLACK, &label)))
            } else {
                None
            }
        });
        if wheel_icon.as_ref().is_some_and(Option::is_some) {
            wheel_drawn += 1;
        }
        let drawn = if let Some(drawn) = wheel_icon {
            drawn
        } else if by_number || mouse_icon(MOUSE_RIGHT_STICK.get().is_some(), pictured) {
            // A stick the mouse moves: the mouse, arrows round it in the accent colour.
            let (mouse, arrows) = mouse_move_picture();
            gfx::shape_fills(*front, &[(BLACK, &mouse), (ACCENT, &arrows)])
        } else {
            let Some(keys) = input_labels(pictured) else {
                continue;
            };
            match mouse_button(MOUSE_RIGHT_STICK.get().is_some(), &keys) {
                // `LMB` / `RMB` alone: the mouse, that button in the accent colour.
                Some(button) => {
                    let (rest, pressed) = mouse_picture_pressed(button);
                    gfx::shape_fills(*front, &[(BLACK, &rest), (ACCENT, &pressed)])
                }
                None => label(&keys, &glyphs).and_then(|label| gfx::shape(*front, BLACK, &label)),
            }
        };
        let Some(label) = drawn else {
            continue;
        };
        // Fill style 0, as the title's own shapes have it: with the cap's
        // colour as style 1, the first screen stayed black in one run.
        bodies.push(gfx::shape(*back, WHITE, &[cap()]).ok_or(Refusal::Unreadable)?);
        bodies.push(label);
        for &shape in rest {
            bodies.push(gfx::shape(shape, BLACK, &[]).ok_or(Refusal::Unreadable)?);
        }
    }
    if bodies.is_empty() {
        return Err(Refusal::NothingDrawn);
    }
    let redrawn = movie.replace_shapes(&bodies).ok_or(Refusal::Unreadable)?;
    // The wheel's prompts are sent to its icons only when all three are drawn.
    if let Some((numbers, _)) = wheel
        && wheel_drawn == 3
    {
        let _ = WHEEL_ICONS.set(numbers);
    }
    Ok(redrawn)
}

/// Hand-built movies for the tests of this module and of [`hook`].
#[cfg(test)]
pub(crate) mod fixtures {
    use super::ICONS;

    pub(crate) const END: u16 = 0;
    pub(crate) const SHOW_FRAME: u16 = 1;
    pub(crate) const PLACE_OBJECT_2: u16 = 26;
    pub(crate) const DEFINE_SHAPE_3: u16 = 32;
    pub(crate) const DEFINE_SPRITE: u16 = 39;
    pub(crate) const PLACE_OBJECT_3: u16 = 70;
    pub(crate) const SYMBOL_CLASS: u16 = 76;

    /// The first sprite id the fixtures give.
    pub(crate) const FIRST_SPRITE: u16 = 60_000;

    pub(crate) fn tag(code: u16, body: &[u8]) -> Vec<u8> {
        let mut bytes = ((code << 6) | 0x3F).to_le_bytes().to_vec();
        bytes.extend(u32::try_from(body.len()).unwrap().to_le_bytes());
        bytes.extend(body);
        bytes
    }

    /// A placement of `shape` at `depth`, with a matrix.
    pub(crate) fn place(depth: u16, shape: u16) -> Vec<u8> {
        let mut body = vec![0b110];
        body.extend(depth.to_le_bytes());
        body.extend(shape.to_le_bytes());
        tag(PLACE_OBJECT_2, &body)
    }

    /// A placement of `shape` at `depth` as a mask over deeper ones.
    pub(crate) fn mask(depth: u16, shape: u16) -> Vec<u8> {
        let mut body = vec![0x46];
        body.extend(depth.to_le_bytes());
        body.extend(shape.to_le_bytes());
        tag(PLACE_OBJECT_2, &body)
    }

    /// The body a hand-built movie gives the shape `id`.
    pub(crate) fn picture(id: u16) -> Vec<u8> {
        [id.to_le_bytes(), [0xAB, 0xCD]].concat()
    }

    /// A movie of `shapes`, then sprites of their own tags, then a class
    /// table naming characters.
    pub(crate) fn movie(
        shapes: &[u16],
        sprites: &[(u16, Vec<Vec<u8>>)],
        classes: &[(u16, String)],
    ) -> Vec<u8> {
        let mut bytes = b"GFX\x0b\0\0\0\0\0\0\x1e\x01\0".to_vec();
        for &shape in shapes {
            bytes.extend(tag(DEFINE_SHAPE_3, &picture(shape)));
        }
        for (id, own) in sprites {
            let mut body = [id.to_le_bytes(), [0, 0]].concat();
            body.extend(own.concat());
            body.extend(tag(END, &[]));
            bytes.extend(tag(DEFINE_SPRITE, &body));
        }
        let mut table = u16::try_from(classes.len()).unwrap().to_le_bytes().to_vec();
        for (id, name) in classes {
            table.extend(id.to_le_bytes());
            table.extend(name.bytes());
            table.push(0);
        }
        bytes.extend(tag(SYMBOL_CLASS, &table));
        bytes.extend(tag(END, &[]));
        let len = u32::try_from(bytes.len()).unwrap().to_le_bytes();
        bytes[4..8].copy_from_slice(&len);
        bytes
    }

    /// Every known icon with three shapes of its own, placed back to
    /// front: 100 times its number, and the two after it.
    pub(crate) fn known_icons() -> Vec<(u32, Vec<u16>)> {
        ICONS
            .iter()
            .map(|&(number, _)| {
                let first = 100 * u16::try_from(number).unwrap();
                (number, vec![first, first + 1, first + 2])
            })
            .collect()
    }

    /// The parts of a movie, for a test to change before it is built.
    pub(crate) struct Parts {
        pub(crate) shapes: Vec<u16>,
        pub(crate) sprites: Vec<(u16, Vec<Vec<u8>>)>,
        pub(crate) classes: Vec<(u16, String)>,
    }

    impl Parts {
        pub(crate) fn movie(&self) -> Vec<u8> {
            movie(&self.shapes, &self.sprites, &self.classes)
        }
    }

    /// The parts of a movie of `icons`, each a sprite placing its shapes at
    /// depths 1, 2 and so on, with a class named for its number.
    pub(crate) fn parts(icons: &[(u32, Vec<u16>)]) -> Parts {
        let mut shapes: Vec<u16> = icons
            .iter()
            .flat_map(|(_, shapes)| shapes.clone())
            .collect();
        shapes.sort_unstable();
        shapes.dedup();
        let sprite = |index: usize| FIRST_SPRITE + u16::try_from(index).unwrap();
        let sprites = icons
            .iter()
            .enumerate()
            .map(|(index, (_, shapes))| {
                let placed = (1..).zip(shapes).map(|(depth, &shape)| place(depth, shape));
                (sprite(index), placed.collect())
            })
            .collect();
        let classes = icons
            .iter()
            .enumerate()
            .map(|(index, (number, _))| (sprite(index), format!("icon_{number}")))
            .collect();
        Parts {
            shapes,
            sprites,
            classes,
        }
    }

    pub(crate) fn icon_movie(icons: &[(u32, Vec<u16>)]) -> Vec<u8> {
        parts(icons).movie()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::HashMap;
    use std::time::{Duration, Instant};

    use larp_core::pad::{PadControl, VK_BACK, VK_RETURN, fallback_key};
    use larp_formats::gfx::{Contour, Edge, Point};

    use super::fixtures::{
        DEFINE_SHAPE_3, PLACE_OBJECT_3, SHOW_FRAME, icon_movie, known_icons, mask, parts, picture,
        place, tag,
    };
    use super::{Glyph, ICONS, Refusal, controls, icon_number, input_labels, key_caps, key_label, label};

    #[test]
    fn look_prompts_match_the_stock_controls() {
        use PadControl as C;
        let move_right_stick = [C::RightStickUp, C::RightStickLeft];
        assert_eq!(input_labels(&move_right_stick), Some(vec!["I", "J"]));
        assert_eq!(input_labels(&[C::RightStick]), Some(vec!["H"]));
    }

    /// A square half an em wide on the baseline, clockwise with y up.
    fn square(_: char) -> Option<Glyph> {
        Some(Glyph {
            contours: vec![Contour {
                start: [0.0, 0.0],
                edges: [[0.0, 0.5], [0.5, 0.5], [0.5, 0.0], [0.0, 0.0]]
                    .map(Edge::Line)
                    .to_vec(),
            }],
            advance_ems: 0.6,
        })
    }

    /// A square glyph for each character of `text`.
    fn squares(text: &str) -> HashMap<char, Glyph> {
        text.chars()
            .filter_map(|character| Some((character, square(character)?)))
            .collect()
    }

    /// `movie` with `tag` as its first tag, after its 13-byte header.
    fn with_first_tag(movie: &[u8], tag: &[u8]) -> Vec<u8> {
        let mut bytes = [&movie[..13], tag, &movie[13..]].concat();
        let len = u32::try_from(bytes.len()).unwrap().to_le_bytes();
        bytes[4..8].copy_from_slice(&len);
        bytes
    }

    /// The tags of a fixture movie (all with long headers) after its
    /// 13-byte header: code and body.
    fn fixture_tags(movie: &[u8]) -> Vec<(u16, &[u8])> {
        let mut found = Vec::new();
        let mut at = 13;
        while at < movie.len() {
            let code = u16::from_le_bytes([movie[at], movie[at + 1]]) >> 6;
            let len = u32::from_le_bytes(movie[at + 2..at + 6].try_into().unwrap());
            let end = at + 6 + usize::try_from(len).unwrap();
            found.push((code, &movie[at + 6..end]));
            at = end;
        }
        found
    }

    /// The body of each shape tag of a fixture movie, by the shape's id.
    fn shape_bodies(movie: &[u8]) -> Vec<(u16, &[u8])> {
        fixture_tags(movie)
            .into_iter()
            .filter(|&(code, _)| code == DEFINE_SHAPE_3)
            .map(|(_, body)| (u16::from_le_bytes([body[0], body[1]]), body))
            .collect()
    }

    /// The fill a written shape has, after its id and 7 bytes of bounds.
    fn fill(body: &[u8]) -> &[u8] {
        &body[9..17]
    }

    const WHITE_FILL: [u8; 8] = [1, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0x10];
    const BLACK_FILL: [u8; 8] = [1, 0, 0, 0, 0, 0xFF, 0, 0x10];

    /// Checks that the shapes `redrawn` names were drawn anew and every
    /// other shape kept the fixtures' picture.
    fn redrawn_only(movie: &[u8], redrawn: impl Fn(u16) -> bool) {
        for (id, body) in shape_bodies(movie) {
            assert_eq!(body != picture(id), redrawn(id), "{id}");
        }
    }

    #[test]
    fn every_known_icon_becomes_a_white_cap_under_a_black_label() {
        let mut icons = known_icons();
        // An icon whose number is not a gamepad control keeps its picture.
        icons.push((3, vec![1, 2]));
        let original = icon_movie(&icons);

        let redrawn = key_caps(&original, &square).unwrap();

        let bodies = shape_bodies(&redrawn);
        assert_eq!(bodies.len(), 3 * ICONS.len() + 2);
        for (id, body) in bodies {
            let empty = [
                &id.to_le_bytes()[..],
                &[0x08, 0x00, 1, 0, 0, 0, 0, 0xFF, 0, 0x10, 0x00],
            ]
            .concat();
            match (id < 100, id % 100) {
                (true, _) => assert_eq!(body, picture(id), "{id}"),
                (false, 0) => assert_eq!(fill(body), WHITE_FILL, "{id}"),
                (false, 1) => assert_eq!(fill(body), BLACK_FILL, "{id}"),
                (false, _) => assert_eq!(body, empty, "{id}"),
            }
        }
        assert_eq!(
            redrawn[4..8],
            u32::try_from(redrawn.len()).unwrap().to_le_bytes()
        );
        // Sprites, classes and the end tag are as they were.
        let others = |movie| {
            fixture_tags(movie)
                .into_iter()
                .filter(|&(code, _)| code != DEFINE_SHAPE_3)
                .map(|(code, body)| (code, body.to_vec()))
                .collect::<Vec<_>>()
        };
        assert_eq!(others(&redrawn), others(&original));
    }

    #[test]
    fn a_movie_with_few_known_icons_is_not_the_icon_movie() {
        // 19 known numbers, the face buttons among them.
        let mut icons = known_icons();
        icons.retain(|&(number, _)| number >= 21);
        icons.truncate(19);
        icons.push((3, vec![1, 2]));

        assert_eq!(
            key_caps(&icon_movie(&icons), &square),
            Err(Refusal::NotIconMovie)
        );
        assert_eq!(key_caps(b"GFX", &square), Err(Refusal::NotIconMovie));
    }

    #[test]
    fn a_movie_with_few_icons_of_two_shapes_is_not_the_icon_movie() {
        // Every number is known, but each icon is a single shape.
        let icons: Vec<(u32, Vec<u16>)> = known_icons()
            .into_iter()
            .map(|(number, shapes)| (number, shapes[..1].to_vec()))
            .collect();

        assert_eq!(
            key_caps(&icon_movie(&icons), &square),
            Err(Refusal::NotIconMovie)
        );
    }

    #[test]
    fn a_movie_with_a_button_leaves_its_icons_alone() {
        // A button's records name characters too.
        let button = tag(34, &[1, 0, 0, 0, 0, 0]);
        let movie = with_first_tag(&icon_movie(&known_icons()), &button);

        assert_eq!(key_caps(&movie, &square), Err(Refusal::Unreadable));
    }

    #[test]
    fn a_movie_without_the_face_buttons_is_not_the_icon_movie() {
        let mut icons = known_icons();
        icons.retain(|&(number, _)| number != 33);

        assert_eq!(
            key_caps(&icon_movie(&icons), &square),
            Err(Refusal::NotIconMovie)
        );
    }

    #[test]
    fn a_movie_where_no_icon_can_be_drawn_is_left_alone() {
        assert_eq!(
            key_caps(&icon_movie(&known_icons()), &|_| None),
            Err(Refusal::NothingDrawn)
        );
    }

    #[test]
    fn many_classes_and_sprites_are_looked_up_once_each() {
        // Classes that each named every sprite would take minutes here.
        let mut parts = parts(&known_icons());
        for id in 1..=59_999u16 {
            parts.classes.push((id, "extra_4".to_owned()));
            parts.sprites.push((id, Vec::new()));
        }

        let movie = parts.movie();

        let started = Instant::now();
        let redrawn = key_caps(&movie, &square);

        assert!(redrawn.is_ok());
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn an_icon_that_shares_a_shape_with_any_sprite_keeps_its_picture() {
        let mut parts = parts(&known_icons());
        // A sprite with no class draws icon 4's back shape too.
        parts.sprites.push((100, vec![place(1, 400)]));

        let redrawn = key_caps(&parts.movie(), &square).unwrap();

        redrawn_only(&redrawn, |id| id / 100 != 4);
    }

    #[test]
    fn an_icon_placing_something_other_than_a_shape_keeps_its_picture() {
        let mut parts = parts(&known_icons());
        // Icon 4's label is no shape of the movie.
        parts.shapes.retain(|&shape| shape != 401);

        let redrawn = key_caps(&parts.movie(), &square).unwrap();

        redrawn_only(&redrawn, |id| id / 100 != 4);
    }

    #[test]
    fn an_icon_whose_shape_is_defined_twice_keeps_its_picture() {
        let mut parts = parts(&known_icons());
        parts.shapes.push(400);

        let redrawn = key_caps(&parts.movie(), &square).unwrap();

        redrawn_only(&redrawn, |id| id / 100 != 4);
    }

    #[test]
    fn an_icon_with_a_mask_keeps_its_picture() {
        let mut parts = parts(&known_icons());
        parts.sprites[0].1[2] = mask(3, 402);

        let redrawn = key_caps(&parts.movie(), &square).unwrap();

        redrawn_only(&redrawn, |id| id / 100 != 4);
    }

    #[test]
    fn the_back_shape_is_found_by_depth_not_by_tag_order_or_id() {
        let icons = known_icons();
        let mut parts = parts(&icons);
        // Every icon places its shapes in id order, at depths 3, 2 and 1.
        for ((_, own), (_, shapes)) in parts.sprites.iter_mut().zip(&icons) {
            *own = (1..=3)
                .rev()
                .zip(shapes)
                .map(|(depth, &shape)| place(depth, shape))
                .collect();
        }

        let redrawn = key_caps(&parts.movie(), &square).unwrap();

        for (id, body) in shape_bodies(&redrawn) {
            match id % 100 {
                2 => assert_eq!(fill(body), WHITE_FILL, "{id}"),
                1 => assert_eq!(fill(body), BLACK_FILL, "{id}"),
                _ => assert_eq!(body.len(), 13, "{id}"),
            }
        }
    }

    #[test]
    fn an_icon_that_changes_over_frames_keeps_its_picture() {
        let mut parts = parts(&known_icons());
        // Icon 4 places its last shape in a second frame.
        parts.sprites[0].1.insert(2, tag(SHOW_FRAME, &[]));

        let redrawn = key_caps(&parts.movie(), &square).unwrap();

        redrawn_only(&redrawn, |id| id / 100 != 4);
    }

    #[test]
    fn a_placement_that_cannot_be_read_leaves_the_movie_alone() {
        let mut parts = parts(&known_icons());
        parts
            .sprites
            .push((100, vec![tag(PLACE_OBJECT_3, &[0, 0, 1, 0])]));

        assert_eq!(key_caps(&parts.movie(), &square), Err(Refusal::Unreadable));
    }

    #[test]
    fn a_second_icon_with_a_number_keeps_its_picture() {
        let mut icons = known_icons();
        icons.push((30, vec![1, 2]));

        let redrawn = key_caps(&icon_movie(&icons), &square).unwrap();

        redrawn_only(&redrawn, |id| id >= 100);
    }

    #[test]
    fn an_icon_whose_key_has_no_glyph_keeps_its_picture() {
        let no_arrows = |character: char| {
            if ('\u{2190}'..='\u{2193}').contains(&character) {
                None
            } else {
                square(character)
            }
        };

        let redrawn = key_caps(&icon_movie(&known_icons()), &no_arrows).unwrap();

        // Icons 4 to 11 are the direction pad's, on the arrow keys.
        redrawn_only(&redrawn, |id| !(4..=11).contains(&(id / 100)));
    }

    #[test]
    fn the_enter_key_labels_the_a_button_and_backspace_the_b_button() {
        let only = |wanted: char| {
            move |character: char| {
                if character == wanted {
                    square(character)
                } else {
                    None
                }
            }
        };

        let enter = key_caps(&icon_movie(&known_icons()), &only('\u{21B5}')).unwrap();
        let backspace = key_caps(&icon_movie(&known_icons()), &only('\u{232B}')).unwrap();

        redrawn_only(&enter, |id| id / 100 == 30);
        redrawn_only(&backspace, |id| id / 100 == 31);
        assert_eq!(key_label(VK_RETURN), Some("\u{21B5}"));
        assert_eq!(key_label(VK_BACK), Some("\u{232B}"));
        assert_eq!(controls(30), Some(&[PadControl::A][..]));
        assert_eq!(controls(31), Some(&[PadControl::B][..]));
    }

    #[test]
    fn each_character_is_asked_for_once() {
        let asked = Cell::new(0);
        let counting = |character| {
            asked.set(asked.get() + 1);
            square(character)
        };

        key_caps(&icon_movie(&known_icons()), &counting).unwrap();

        // Arrows 4, letters 16, "Esc" and "Tab" 5 more, Enter and Backspace 2.
        assert_eq!(asked.get(), 27);
    }

    #[test]
    fn every_key_of_the_stand_in_pad_has_a_label() {
        for control in ICONS.iter().flat_map(|(_, controls)| controls.iter()) {
            assert!(key_label(fallback_key(*control)).is_some(), "{control:?}");
        }
        assert_eq!(key_label(0x1B), Some("Esc"));
        assert_eq!(key_label(b'Q'), Some("Q"));
        assert_eq!(key_label(0x70), Some("F1"));
        assert_eq!(key_label(0xFF), None);
    }

    #[test]
    fn bound_keys_name_each_control_by_its_first_key_with_a_label() {
        use super::labels_for;
        let bound = vec![
            (PadControl::A, vec![0x0E, 0x10, 0x0D]),
            (PadControl::RightTrigger, vec![0x01]),
            (PadControl::X, vec![0x20]),
            (PadControl::Y, vec![b'5']),
        ];
        assert_eq!(labels_for(Some(&bound), &[PadControl::A]), Some(vec!["Shift"]));
        assert_eq!(labels_for(Some(&bound), &[PadControl::RightTrigger]), Some(vec!["LMB"]));
        assert_eq!(labels_for(Some(&bound), &[PadControl::X, PadControl::Y]), Some(vec!["Space", "5"]));
        // Not bound (the right stick is the mouse): the gamepad picture stays.
        assert_eq!(labels_for(Some(&bound), &[PadControl::RightStickUp]), None);
        // Without bindings, the stand-in pad's keys.
        assert_eq!(labels_for(None, &[PadControl::A]), Some(vec!["\u{21B5}"]));
    }

    fn line(x: i32, y: i32) -> Edge {
        Edge::Line(Point { x, y })
    }

    #[test]
    fn one_character_is_centred_at_the_tallest_size() {
        // Half an em drawn 640 twips tall, around the middle of a 1280-twip
        // cell.
        assert_eq!(
            label(&["A"], &squares("A")),
            Some(vec![Contour {
                start: Point { x: 320, y: 960 },
                edges: vec![
                    line(320, 320),
                    line(960, 320),
                    line(960, 960),
                    line(320, 960)
                ],
            }])
        );
    }

    #[test]
    fn four_keys_are_set_in_two_rows_inside_the_margin() {
        let contours = label(&["A", "B", "C", "D"], &squares("ABCD")).unwrap();

        // 1.55 ems of height fill the 780 twips between the margins.
        let starts: Vec<Point> = contours.iter().map(|contour| contour.start).collect();
        assert_eq!(
            starts,
            [
                Point { x: 363, y: 502 },
                Point { x: 665, y: 502 },
                Point { x: 363, y: 1030 },
                Point { x: 665, y: 1030 },
            ]
        );
        assert_eq!(
            contours[0].edges,
            [
                line(363, 250),
                line(615, 250),
                line(615, 502),
                line(363, 502)
            ]
        );
    }

    #[test]
    fn two_keys_of_four_characters_stay_in_one_row() {
        let contours = label(&["Esc", "\u{21B5}"], &squares("Esc\u{21B5}")).unwrap();

        assert_eq!(contours.len(), 4);
        assert!(
            contours
                .iter()
                .all(|contour| contour.start.y == contours[0].start.y)
        );
    }

    #[test]
    fn a_label_with_a_character_without_a_glyph_is_not_drawn() {
        assert_eq!(label(&["A", "B"], &squares("A")), None);
        assert_eq!(label(&[], &squares("A")), None);
    }

    #[test]
    fn a_class_name_gives_the_number_after_its_last_underscore() {
        assert_eq!(icon_number(b"icon_12"), Some(12));
        assert_eq!(icon_number(b"a_b_7"), Some(7));
        assert_eq!(icon_number(b"7"), None);
        assert_eq!(icon_number(b"icon_"), None);
        assert_eq!(icon_number(b"icon_1a"), None);
        assert_eq!(icon_number(b""), None);
        assert_eq!(icon_number(b"icon_99999999999"), None);
    }
}

#[cfg(test)]
mod mouse_prompt_tests {
    use larp_core::pad::PadControl as C;
    use larp_formats::gfx;

    use super::{
        ACCENT, BLACK, CAP_MARGIN_TWIPS, CELL_TWIPS, ICONS, MouseButton, mouse_button, mouse_icon,
        mouse_move_picture, mouse_picture, mouse_picture_pressed,
    };
    use super::{WHEEL_SPARES, controls, mouse_wheel_picture, wheel_labels, wheel_numbers};

    /// Each spare pictures the same controls as its twin, the spares are
    /// distinct, and the twins are not spares.
    #[test]
    fn a_wheel_spare_is_its_twin_s_double() {
        for (spare, twin) in WHEEL_SPARES {
            assert_eq!(controls(spare), controls(twin), "{spare} / {twin}");
            assert!(WHEEL_SPARES.iter().all(|&(s, _)| s != twin));
        }
        let n = wheel_numbers();
        assert!(n.panel != n.prev && n.prev != n.next && n.panel != n.next);
    }

    /// The previous / next weapon keys: the cover key's first label, and the
    /// enter-vehicle key's with `E` before `F`.
    #[test]
    fn the_wheel_keys_are_the_cover_and_enter_keys() {
        let bound = vec![
            (C::RightShoulder, vec![b'Q', 0x04]),
            (C::Y, vec![b'F', b'E']),
        ];
        assert_eq!(wheel_labels(Some(&bound)), Some(("Q", "E")));
        let no_e = vec![(C::RightShoulder, vec![b'Q']), (C::Y, vec![b'F'])];
        assert_eq!(wheel_labels(Some(&no_e)), Some(("Q", "F")));
        assert_eq!(wheel_labels(None), None);
    }

    /// The lit wheel: inside the cap, with the buttons drawn apart from it.
    #[test]
    fn the_scroll_wheel_mouse_fits_and_clears_its_buttons() {
        let (mouse, wheel) = mouse_wheel_picture();
        assert!(gfx::shape_fills(4, &[(BLACK, &mouse), (ACCENT, &wheel)]).is_some());
        let inside = CAP_MARGIN_TWIPS..=CELL_TWIPS - CAP_MARGIN_TWIPS;
        for p in mouse.iter().chain(&wheel).flat_map(|c| c.points()) {
            assert!(inside.contains(&p.x) && inside.contains(&p.y), "{p:?}");
        }
        let xs = |c: &gfx::Contour| {
            let v: Vec<i32> = c.points().map(|p| p.x).collect();
            (*v.iter().min().unwrap(), *v.iter().max().unwrap())
        };
        let (wheel_left, wheel_right) = xs(&wheel[0]);
        assert!(xs(&mouse[0]).1 < wheel_left && xs(&mouse[1]).0 > wheel_right);
    }

    /// The mouse to move: smaller, inside the cap, and clear of its four
    /// arrows, which point out from the centre.
    #[test]
    fn the_mouse_to_move_has_arrows_round_it() {
        let (mouse, arrows) = mouse_move_picture();
        assert_eq!((mouse.len(), arrows.len()), (3, 4));
        assert!(gfx::shape_fills(3, &[(BLACK, &mouse), (ACCENT, &arrows)]).is_some());
        let inside = CAP_MARGIN_TWIPS..=CELL_TWIPS - CAP_MARGIN_TWIPS;
        for point in mouse.iter().chain(&arrows).flat_map(|c| c.points()) {
            assert!(inside.contains(&point.x) && inside.contains(&point.y), "{point:?}");
        }
        let extent = |contours: &[gfx::Contour], x: bool| {
            let values: Vec<i32> =
                contours.iter().flat_map(|c| c.points()).map(|p| if x { p.x } else { p.y }).collect();
            (*values.iter().min().unwrap(), *values.iter().max().unwrap())
        };
        let (mouse_x, mouse_y) = (extent(&mouse, true), extent(&mouse, false));
        let centre = CELL_TWIPS / 2;
        let [up, right, down, left] = [0, 1, 2, 3].map(|i| std::slice::from_ref(&arrows[i]));
        assert!(extent(up, false).1 < mouse_y.0 && extent(up, false).0 < centre);
        assert!(extent(down, false).0 > mouse_y.1);
        assert!(extent(left, true).1 < mouse_x.0);
        assert!(extent(right, true).0 > mouse_x.1);
    }

    /// `LMB` / `RMB` alone become the mouse with that button lit; a key cap
    /// that names more, or another key, stays a key cap, and nothing when off.
    #[test]
    fn mouse_button_caps_light_their_button() {
        assert_eq!(mouse_button(true, &["LMB"]), Some(MouseButton::Left));
        assert_eq!(mouse_button(true, &["RMB"]), Some(MouseButton::Right));
        assert_eq!(mouse_button(true, &["MMB"]), None);
        assert_eq!(mouse_button(true, &["LMB", "Z"]), None);
        assert_eq!(mouse_button(false, &["LMB"]), None);
        let whole = mouse_picture();
        let (rest, pressed) = mouse_picture_pressed(MouseButton::Left);
        assert_eq!((rest.len(), pressed.len()), (2, 1));
        assert_eq!(pressed[0], whole[0]);
        let (_, pressed) = mouse_picture_pressed(MouseButton::Right);
        assert_eq!(pressed[0], whole[1]);
        assert!(gfx::shape_fills(7, &[(BLACK, &rest), (ACCENT, &pressed)]).is_some());
    }

    /// One colour through `shape_fills` is byte for byte `shape`; two colours
    /// write two fill styles and two index bits.
    #[test]
    fn shape_fills_keeps_one_colour_as_shape() {
        let whole = mouse_picture();
        let one = gfx::shape(9, BLACK, &whole).unwrap();
        let same = gfx::shape_fills(9, &[(BLACK, &whole)]).unwrap();
        assert_eq!(format!("{one:?}"), format!("{same:?}"));
        let (rest, pressed) = mouse_picture_pressed(MouseButton::Left);
        let two = format!("{:?}", gfx::shape_fills(9, &[(BLACK, &rest), (ACCENT, &pressed)]).unwrap());
        assert_ne!(two, format!("{one:?}"));
        assert!(gfx::shape_fills(9, &[]).is_none());
    }

    /// The right stick's direction icons become a mouse; its click (RS) and
    /// every other control keep their key, and nothing changes when off.
    #[test]
    fn only_right_stick_direction_icons_become_a_mouse() {
        let mice: Vec<u32> =
            ICONS.iter().filter(|(_, c)| mouse_icon(true, c)).map(|&(n, _)| n).collect();
        assert_eq!(mice, vec![21, 22, 23, 24, 26, 27, 28, 29, 59]);
        assert!(!mouse_icon(true, &[C::RightStick]));
        assert!(!mouse_icon(true, &[C::LeftStickUp, C::LeftStickDown]));
        assert!(ICONS.iter().all(|(_, c)| !mouse_icon(false, c)));
    }

    /// The picture is a shape the movie writer takes, inside the cap.
    #[test]
    fn the_mouse_is_closed_and_inside_the_cap() {
        let picture = mouse_picture();
        assert!(gfx::shape(1, BLACK, &picture).is_some());
        for point in picture.iter().flat_map(|c| c.points()) {
            for v in [point.x, point.y] {
                assert!((CAP_MARGIN_TWIPS..=CELL_TWIPS - CAP_MARGIN_TWIPS).contains(&v), "{v}");
            }
        }
    }
}