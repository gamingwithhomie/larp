//! The gamepad button and its key together in one icon, so that a prompt
//! is right whichever device the player holds (the title loads its icon
//! movie once, so the prompts cannot follow a device change).
//!
//! Each icon becomes a small white disc in the cell's upper left, holding
//! the Xbox button's name (A, LB, RT, LS ...), and a larger white key cap in
//! its lower right, holding the key that the keyboard binds to the same
//! control, both with a thin black edge and black lettering. The two are
//! drawn apart, not overlapping: a shape here is one fill, and overlapping
//! contours of one fill may cancel out. The back shape takes the white,
//! the front shape the black, and any shapes between are drawn empty.
//!
//! Some buttons are drawn rather than lettered: View as its two squares,
//! the direction pad as a cross with the arms to press filled. Two or more
//! directions (WASD, the arrow keys) get a key each, placed as on the
//! keyboard (W above A S D), across the icon's bottom, under a smaller
//! button.

use std::collections::{HashMap, HashSet};

use larp_core::pad::PadControl;
use larp_formats::gfx::{self, Contour, Edge, ShapeBody};

use super::playstation::{
    Symbol, Twips, circle, lettering, options, polygon, ring, rounded, rounded_box, symbol,
    touchpad,
};
use super::{CELL_TWIPS, Glyph, Icons, Refusal, controls, input_labels, read_icons};

/// The button's disc: its middle (on the diagonal) and radius, as shares
/// of the cell. It stays clear of the key cap's rounded corner.
const DISC_MIDDLE: f64 = 0.26;
const DISC_RADIUS: f64 = 0.235;
/// The room of the button's name, as a share of the disc's radius each way.
const DISC_LETTERING: f64 = 0.6;
/// The key cap's top-left corner and bottom-right corner, and its corner
/// radius, as shares of the cell.
const CAP_FROM: f64 = 0.42;
const CAP_TO: f64 = 0.985;
const CAP_RADIUS: f64 = 0.1;
/// The black edge of the disc and the cap, as a share of the cell.
const EDGE: f64 = 0.035;
/// The room of the key's lettering, inset from the cap's edge, as a share
/// of the cell.
const CAP_INSET: f64 = 0.075;

const WHITE: [u8; 4] = [0xFF; 4];
const BLACK: [u8; 4] = [0, 0, 0, 0xFF];

/// Whose pad the buttons are drawn as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Family {
    Xbox,
    /// A DualSense's: the face symbols, L1/R1/L2/R2/L3/R3, the touchpad
    /// for View and the Options button for Menu.
    PlayStation,
}

/// The names an icon's button may be given, the first whose characters
/// the font has is drawn.
fn button_names(controls: &[PadControl], family: Family) -> &'static [&'static str] {
    use PadControl as C;
    // Any part of a stick (one way, a pair or all four) is named after the
    // stick: every control of the icon is one of `of`, not all of `of`.
    let within =
        |of: &[PadControl]| !controls.is_empty() && controls.iter().all(|c| of.contains(c));
    if family == Family::PlayStation {
        match controls {
            [C::LeftShoulder] => return &["L1"],
            [C::RightShoulder] => return &["R1"],
            [C::LeftTrigger] => return &["L2"],
            [C::RightTrigger] => return &["R2"],
            [C::LeftStick] => return &["L3"],
            [C::RightStick] => return &["R3"],
            // Drawn, not lettered.
            [C::A | C::B | C::X | C::Y | C::Menu] => return &[],
            _ => {}
        }
    }
    match controls {
        [C::A] => &["A"],
        [C::B] => &["B"],
        [C::X] => &["X"],
        [C::Y] => &["Y"],
        [C::LeftShoulder] => &["LB"],
        [C::RightShoulder] => &["RB"],
        [C::LeftTrigger] => &["LT"],
        [C::RightTrigger] => &["RT"],
        [C::LeftStick] => &["LS"],
        [C::RightStick] => &["RS"],
        [C::Menu] => &["\u{2261}", "M"],
        _ if within(&[
            C::LeftStickUp,
            C::LeftStickDown,
            C::LeftStickLeft,
            C::LeftStickRight,
        ]) =>
        {
            &["L"]
        }
        _ if within(&[
            C::RightStickUp,
            C::RightStickDown,
            C::RightStickLeft,
            C::RightStickRight,
        ]) =>
        {
            &["R"]
        }
        _ => &[],
    }
}

/// The outline a button's name is drawn in, after the pad's own parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Outline {
    /// A round button with its name: A, B, X, Y and Menu.
    Disc,
    /// A PlayStation face button: a disc holding its symbol.
    Face(Symbol),
    /// The PlayStation View button: a disc holding the touchpad.
    Touchpad,
    /// The PlayStation Menu button: a disc holding the Options button.
    Options,
    /// The View button: a disc holding two overlapping squares, drawn
    /// rather than lettered, as the font may lack the sign.
    View,
    /// The direction pad: a wide cross, the arms to press filled (up,
    /// down, left, right).
    Pad([bool; 4]),
    /// A thumbstick: a disc with a ring inside (pressed in, or pushed any
    /// way), else with the title's own marks for the ways to push it.
    Stick(Mark),
    /// A wide shoulder button, its inner end taller.
    Bumper(Side),
    /// A tall trigger, its outer top corner rounded off.
    Trigger(Side),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

/// The direction pad's arms, in the order of [`Outline::Pad`].
const PAD: [PadControl; 4] = [
    PadControl::Up,
    PadControl::Down,
    PadControl::Left,
    PadControl::Right,
];

impl Outline {
    /// Whether the button's name is lettered in it.
    fn lettered(self) -> bool {
        !matches!(
            self,
            Self::View | Self::Pad(_) | Self::Face(_) | Self::Touchpad | Self::Options
        )
    }
}

fn outline(controls: &[PadControl], family: Family) -> Outline {
    use PadControl as C;
    if family == Family::PlayStation {
        match controls {
            [C::A] => return Outline::Face(Symbol::Cross),
            [C::B] => return Outline::Face(Symbol::Circle),
            [C::X] => return Outline::Face(Symbol::Square),
            [C::Y] => return Outline::Face(Symbol::Triangle),
            [C::View] => return Outline::Touchpad,
            [C::Menu] => return Outline::Options,
            _ => {}
        }
    }
    let stick = |c: &PadControl| {
        matches!(
            c,
            C::LeftStick
                | C::RightStick
                | C::LeftStickUp
                | C::LeftStickDown
                | C::LeftStickLeft
                | C::LeftStickRight
                | C::RightStickUp
                | C::RightStickDown
                | C::RightStickLeft
                | C::RightStickRight
        )
    };
    match controls {
        [C::LeftShoulder] => Outline::Bumper(Side::Left),
        [C::RightShoulder] => Outline::Bumper(Side::Right),
        [C::LeftTrigger] => Outline::Trigger(Side::Left),
        [C::RightTrigger] => Outline::Trigger(Side::Right),
        [C::View] => Outline::View,
        _ if !controls.is_empty() && controls.iter().all(|c| PAD.contains(c)) => {
            Outline::Pad(PAD.map(|arm| controls.contains(&arm)))
        }
        _ if !controls.is_empty() && controls.iter().all(stick) => {
            Outline::Stick(stick_ways(controls).map_or(Mark::Ring, Mark::Arrows))
        }
        _ => Outline::Disc,
    }
}

/// What a stick's disc shows besides its letter, as the title's own
/// pictures do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    /// A ring inside: the stick pressed in, or pushed any way.
    Ring,
    /// A triangle on each side to push it to (up, down, left, right).
    Arrows([bool; 4]),
    /// An arrow around the letter: turn the stick, clockwise or not.
    Turn { clockwise: bool },
}

/// The ways a stick's controls push it (up, down, left, right): `None`
/// for none or all four.
fn stick_ways(controls: &[PadControl]) -> Option<[bool; 4]> {
    use PadControl as C;
    let ways = [
        [C::LeftStickUp, C::RightStickUp],
        [C::LeftStickDown, C::RightStickDown],
        [C::LeftStickLeft, C::RightStickLeft],
        [C::LeftStickRight, C::RightStickRight],
    ]
    .map(|way| controls.iter().any(|c| way.contains(c)));
    (ways.contains(&true) && ways.contains(&false)).then_some(ways)
}

/// The turning icons: a stick's letter with an arrow around it. Their
/// controls are the stick's four ways, as for pushing it any way.
fn turning(number: u32) -> Option<Mark> {
    match number {
        20 | 29 => Some(Mark::Turn { clockwise: true }),
        58 | 59 => Some(Mark::Turn { clockwise: false }),
        _ => None,
    }
}

/// The direction pad's cross: its arms' half width and reach from its
/// middle (at the disc's), as shares of the cell. Clear of the key cap: the
/// arms beside the cap end above it and left of it.
const PAD_HALF: f64 = 0.12;
const PAD_REACH: f64 = 0.25;
/// The white gap between a filled arm and the cross's edge, as a share of
/// the edge: without it a filled arm merges with the edge into one shape.
const PAD_GAP: f64 = 0.7;
/// The Options button's height (its lines, the gap and its pill) in frames,
/// as `playstation::options` draws it.
const OPTIONS_TALL: f64 = 1.1;
/// The View button's squares: each one's side and the front one's offset
/// down and right, as shares of the disc's lettering room, and their
/// stroke as a share of a side.
const VIEW_SIDE: f64 = 0.74;
const VIEW_OFFSET: f64 = 0.26;
const VIEW_STROKE: f64 = 0.14;

/// The direction pad's cross around `middle`, clockwise (y down), from the
/// top arm's left corner.
fn pad_cross(middle: Twips, half: f64, reach: f64) -> Vec<Twips> {
    let [x, y] = middle;
    let (h, r) = (half, reach);
    vec![
        [x - h, y - r],
        [x + h, y - r],
        [x + h, y - h],
        [x + r, y - h],
        [x + r, y + h],
        [x + h, y + h],
        [x + h, y + r],
        [x - h, y + r],
        [x - h, y + h],
        [x - r, y + h],
        [x - r, y - h],
        [x - h, y - h],
    ]
}

/// A filled box, clockwise (y down).
fn filled_box(left: f64, top: f64, right: f64, bottom: f64) -> Contour<Twips> {
    polygon(
        &[[left, top], [right, top], [right, bottom], [left, bottom]],
        true,
    )
}

/// The View button's two squares in `room` (left, top, right, bottom),
/// black: the front one whole, the back one up and left of it only where
/// the front one does not cover it. The pieces only touch, none overlap.
fn view_squares(room: [f64; 4]) -> Vec<Contour<Twips>> {
    let [left, top, right, bottom] = room;
    let size = (right - left).min(bottom - top);
    let (side, offset, stroke) = (
        VIEW_SIDE * size,
        VIEW_OFFSET * size,
        VIEW_STROKE * VIEW_SIDE * size,
    );
    let (bl, bt) = (
        (left + right - side - offset) / 2.0,
        (top + bottom - side - offset) / 2.0,
    );
    let (br, bb) = (bl + side, bt + side);
    let (fl, ft, fr, fb) = (bl + offset, bt + offset, br + offset, bb + offset);
    vec![
        // The back square: its top, left side, the right side down to the
        // front square, and the bottom across to it.
        filled_box(bl, bt, br, bt + stroke),
        filled_box(bl, bt + stroke, bl + stroke, bb),
        filled_box(br - stroke, bt + stroke, br, ft),
        filled_box(bl + stroke, bb - stroke, fl, bb),
        // The front square's frame.
        filled_box(fl, ft, fr, ft + stroke),
        filled_box(fl, fb - stroke, fr, fb),
        filled_box(fl, ft + stroke, fl + stroke, fb - stroke),
        filled_box(fr - stroke, ft + stroke, fr, fb - stroke),
    ]
}

/// The stick's inner ring: its radius as a share of the disc's, and its
/// stroke as a share of the edge's.
const STICK_RING: f64 = 0.72;
const STICK_STROKE: f64 = 0.7;
/// The bumper's and the trigger's boxes (left, top, right, bottom, as
/// shares of the cell; clear of the key cap, which starts at CAP_FROM on
/// both axes), drawn for the left side and mirrored about the box's middle
/// for the right.
const BUMPER_BOX: [f64; 4] = [0.02, 0.06, 0.64, 0.38];
const TRIGGER_BOX: [f64; 4] = [0.025, 0.02, 0.40, 0.62];
/// Their corners in a unit box (left side), clockwise from the top left (y down), and
/// each corner's radius as a share of the box's smaller side.
// The bumper's inner end is the taller one (user, 12-08: outer-tall read reversed).
const BUMPER_CORNERS: [Twips; 4] = [[0.0, 0.3], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
const BUMPER_RADII: [f64; 4] = [0.25, 0.7, 0.2, 0.25];
const TRIGGER_CORNERS: [Twips; 4] = [[0.0, 0.0], [1.0, 0.12], [1.0, 1.0], [0.0, 1.0]];
const TRIGGER_RADII: [f64; 4] = [0.75, 0.3, 0.2, 0.2];
/// The room of the name in each, as a share of the box: left, top, right
/// and bottom insets.
const BUMPER_LETTERING: [f64; 4] = [0.14, 0.34, 0.14, 0.16];
const TRIGGER_LETTERING: [f64; 4] = [0.13, 0.34, 0.13, 0.14];

/// A polygon (clockwise, y down) with each corner rounded by its radius: a
/// curve from `radius` before the corner to `radius` after it.
fn rounded_polygon(points: &[Twips], radii: &[f64]) -> Contour<Twips> {
    let n = points.len();
    let toward = |from: Twips, to: Twips, by: f64| {
        let d = [to[0] - from[0], to[1] - from[1]];
        let len = d[0].hypot(d[1]);
        [from[0] + d[0] / len * by, from[1] + d[1] / len * by]
    };
    let before = |i: usize| toward(points[i], points[(i + n - 1) % n], radii[i]);
    let after = |i: usize| toward(points[i], points[(i + 1) % n], radii[i]);
    let start = after(0);
    let mut edges = Vec::new();
    for i in (1..n).chain([0]) {
        edges.push(Edge::Line(before(i)));
        edges.push(Edge::Curve {
            control: points[i],
            to: after(i),
        });
    }
    Contour { start, edges }
}

/// A bumper's or trigger's outline and its inside (`edge` in), and the
/// room of its name.
fn shoulder(
    area: [f64; 4],
    corners: [Twips; 4],
    radii: [f64; 4],
    lettering: [f64; 4],
    side: Side,
    edge: f64,
) -> (Contour<Twips>, Contour<Twips>, [f64; 4]) {
    let [left, top, right, bottom] = area;
    let (w, h) = (right - left, bottom - top);
    let mirror = side == Side::Right;
    let mut points: Vec<Twips> = corners
        .iter()
        .map(|&[u, v]| [left + (if mirror { 1.0 - u } else { u }) * w, top + v * h])
        .collect();
    let mut radii: Vec<f64> = radii.iter().map(|r| r * w.min(h)).collect();
    if mirror {
        // Mirrored, the corners run the other way round: reverse them.
        points.reverse();
        radii.reverse();
    }
    let inner_points = inset_polygon(&points, edge);
    let inner_radii: Vec<f64> = radii.iter().map(|r| (r - edge).max(0.0)).collect();
    let [l, t, r, b] = lettering;
    let room = [left + l * w, top + t * h, right - r * w, bottom - b * h];
    (
        rounded_polygon(&points, &radii),
        rounded_polygon(&inner_points, &inner_radii),
        room,
    )
}

/// A key drawn as a picture instead of lettered: words like "Shift" or
/// "LMB" are too small to read in the cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum KeyPicture {
    /// A hollow arrow pointing up, as printed on the key.
    Shift,
    /// The space bar's sign, ␣: a flat bracket open at the top.
    Space,
    /// A mouse, the pressed button filled.
    Mouse(MouseButton),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MouseButton {
    Left,
    Right,
    Middle,
}

fn key_picture(label: &str) -> Option<KeyPicture> {
    Some(match label {
        "Shift" => KeyPicture::Shift,
        "Space" => KeyPicture::Space,
        "LMB" => KeyPicture::Mouse(MouseButton::Left),
        "RMB" => KeyPicture::Mouse(MouseButton::Right),
        "MMB" => KeyPicture::Mouse(MouseButton::Middle),
        _ => return None,
    })
}

/// What the key cap shows.
#[derive(Clone, Debug, PartialEq)]
enum Key {
    /// Lettering, in one or two rows.
    Rows(Vec<String>),
    Picture(KeyPicture),
    /// Directions on keys of their own, each where it sits on the keyboard:
    /// up above down, left and right beside it (W over A S D). Each key
    /// with its place: column and row of [`SPREAD_COLUMNS`] and
    /// [`SPREAD_ROWS`].
    Spread(Vec<([usize; 2], Key)>),
}

/// Where a direction's key sits in the spread keys: up at the top in the
/// middle, left, down and right below.
fn spread_place(control: PadControl) -> Option<[usize; 2]> {
    use PadControl as C;
    Some(match control {
        C::Up | C::LeftStickUp | C::RightStickUp => [1, 0],
        C::Left | C::LeftStickLeft | C::RightStickLeft => [0, 1],
        C::Down | C::LeftStickDown | C::RightStickDown => [1, 1],
        C::Right | C::LeftStickRight | C::RightStickRight => [2, 1],
        _ => return None,
    })
}

/// Whether `controls` take keys of their own: two or more directions, or
/// one way of a stick. The game lays a stick's one way over its turning
/// icon (hot-wiring: L and L pushed right, one on the other), so the one
/// key has to sit where it sits among the four, the button where the
/// four's button is.
fn spread(controls: &[PadControl]) -> bool {
    use PadControl as C;
    match controls {
        [C::Up | C::Down | C::Left | C::Right] => false,
        [_] => true,
        _ => controls.len() >= 2,
    }
}

/// The key side for `controls`, `keys` their labels in the same order:
/// two or more directions spread over keys of their own, else one cap.
fn key_for(controls: &[PadControl], keys: &[&str]) -> Key {
    let places: Option<Vec<[usize; 2]>> = controls.iter().map(|&c| spread_place(c)).collect();
    match places {
        Some(places) if spread(controls) && places.len() == keys.len() => Key::Spread(
            places
                .into_iter()
                .zip(keys)
                .map(|(place, &label)| (place, key(&[label])))
                .collect(),
        ),
        _ => key(keys),
    }
}

/// The spread keys: three columns across the icon's bottom and two rows,
/// each key a square, as shares of the cell. With them the button is drawn
/// smaller, in the corner above them.
const SPREAD_LEFT: f64 = 0.08;
const SPREAD_RIGHT: f64 = 0.985;
const SPREAD_GAP: f64 = 0.02;
const SPREAD_KEY: f64 = (SPREAD_RIGHT - SPREAD_LEFT - 2.0 * SPREAD_GAP) / 3.0;
const SPREAD_COLUMNS: [f64; 3] = [
    SPREAD_LEFT,
    SPREAD_LEFT + SPREAD_KEY + SPREAD_GAP,
    SPREAD_LEFT + 2.0 * (SPREAD_KEY + SPREAD_GAP),
];
const SPREAD_ROWS: [f64; 2] = [
    SPREAD_RIGHT - 2.0 * SPREAD_KEY - SPREAD_GAP,
    SPREAD_RIGHT - SPREAD_KEY,
];
/// A spread key's corner radius, edge and lettering inset against the one
/// big cap's.
const SPREAD_SCALE: f64 = 0.64;
/// A pair of keys (up and down, or left and right) fills the room the
/// four would: each key this big, the pair down the right side or along
/// the bottom.
const PAIR_KEY: f64 = (SPREAD_RIGHT - SPREAD_LEFT - SPREAD_GAP) / 2.0;
/// The button's disc above spread keys: its middle and radius.
const SPREAD_DISC_MIDDLE: f64 = 0.205;
const SPREAD_DISC_RADIUS: f64 = 0.19;

fn key(keys: &[&str]) -> Key {
    match keys {
        [one] => key_picture(one).map_or_else(|| Key::Rows(key_rows(keys)), Key::Picture),
        _ => Key::Rows(key_rows(keys)),
    }
}

/// The shift arrow's outline in a unit box, clockwise (y down), and its
/// stroke as a share of the box.
const SHIFT_ARROW: [Twips; 7] = [
    [0.5, 0.0],
    [1.0, 0.52],
    [0.74, 0.52],
    [0.74, 1.0],
    [0.26, 1.0],
    [0.26, 0.52],
    [0.0, 0.52],
];
const SHIFT_STROKE: f64 = 0.12;
/// The space sign: its width over its height, and its stroke as a share
/// of its height.
const SPACE_ASPECT: f64 = 2.4;
const SPACE_STROKE: f64 = 0.3;
/// The mouse: its width as a share of its height, its outline's and its
/// dividers' stroke and where the buttons end, as shares of its height.
const MOUSE_WIDTH: f64 = 0.66;
const MOUSE_STROKE: f64 = 0.1;
const MOUSE_BUTTONS: f64 = 0.44;
/// The mouse's corner radius, as a share of half its width.
const MOUSE_ROUNDING: f64 = 0.7;

/// `points` (a clockwise polygon, y down) drawn in by `by` on every side:
/// each edge moved inwards, each corner where its two edges now meet.
fn inset_polygon(points: &[Twips], by: f64) -> Vec<Twips> {
    let n = points.len();
    let edge = |i: usize| {
        let (a, b) = (points[i], points[(i + 1) % n]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let len = d[0].hypot(d[1]);
        // Clockwise on the screen, the inside is to the right of an edge.
        let inward = [-d[1] / len, d[0] / len];
        ([a[0] + inward[0] * by, a[1] + inward[1] * by], d)
    };
    (0..n)
        .map(|i| {
            let (p1, d1) = edge((i + n - 1) % n);
            let (p2, d2) = edge(i);
            let cross = d1[0] * d2[1] - d1[1] * d2[0];
            if cross.abs() < f64::EPSILON {
                return p2;
            }
            let s = ((p2[0] - p1[0]) * d2[1] - (p2[1] - p1[1]) * d2[0]) / cross;
            [p1[0] + d1[0] * s, p1[1] + d1[1] * s]
        })
        .collect()
}

/// The middle and the size of the largest box of `aspect` (width over
/// height) in `room`.
fn fitted(room: [f64; 4], aspect: f64) -> (Twips, [f64; 2]) {
    let [left, top, right, bottom] = room;
    let height = (bottom - top).min((right - left) / aspect);
    (
        [(left + right) / 2.0, (top + bottom) / 2.0],
        [height * aspect, height],
    )
}

/// `picture` drawn in `room`, black on the white cap.
fn picture(picture: KeyPicture, room: [f64; 4]) -> Vec<Contour<Twips>> {
    match picture {
        KeyPicture::Shift => {
            let ([x, y], [w, h]) = fitted(room, 1.0);
            let outline: Vec<Twips> = SHIFT_ARROW
                .iter()
                .map(|[u, v]| [x + (u - 0.5) * w, y + (v - 0.5) * h])
                .collect();
            let hole = inset_polygon(&outline, SHIFT_STROKE * h);
            vec![polygon(&outline, true), polygon(&hole, false)]
        }
        KeyPicture::Space => {
            let ([x, y], [w, h]) = fitted(room, SPACE_ASPECT);
            let (left, right, top, bottom) = (x - w / 2.0, x + w / 2.0, y - h / 2.0, y + h / 2.0);
            let stroke = SPACE_STROKE * h;
            // One shape: the bar and its two upright ends.
            vec![polygon(
                &[
                    [left, top],
                    [left + stroke, top],
                    [left + stroke, bottom - stroke],
                    [right - stroke, bottom - stroke],
                    [right - stroke, top],
                    [right, top],
                    [right, bottom],
                    [left, bottom],
                ],
                true,
            )]
        }
        KeyPicture::Mouse(button) => {
            let ([x, y], [w, h]) = fitted(room, MOUSE_WIDTH);
            let stroke = MOUSE_STROKE * h;
            // Rounder corners would be wider than a button, and its filled shape would
            // fold over itself.
            let radius = w / 2.0 * MOUSE_ROUNDING;
            let body = rounded_box([x, y], [w / 2.0, h / 2.0], radius);
            let inner_radius = radius - stroke;
            let inner = rounded_box([x, y], [w / 2.0 - stroke, h / 2.0 - stroke], inner_radius);
            let mut contours = ring(body, &inner);
            // Inside the outline: the buttons above the bar, split by a line down
            // the middle. Each piece only touches the next, so none overlap.
            let (left, right) = (x - w / 2.0 + stroke, x + w / 2.0 - stroke);
            let top = y - h / 2.0 + stroke;
            let bar = y - h / 2.0 + MOUSE_BUTTONS * h;
            let half = stroke / 2.0;
            let rect =
                |l: f64, t: f64, r: f64, b: f64| polygon(&[[l, t], [r, t], [r, b], [l, b]], true);
            contours.push(rect(left, bar, right, bar + stroke));
            match button {
                MouseButton::Left => {
                    // The left button, its top-left corner the outline's.
                    let start = [left, top + inner_radius];
                    contours.push(Contour {
                        start,
                        edges: vec![
                            Edge::Curve {
                                control: [left, top],
                                to: [left + inner_radius, top],
                            },
                            Edge::Line([x - half, top]),
                            Edge::Line([x - half, bar]),
                            Edge::Line([left, bar]),
                            Edge::Line(start),
                        ],
                    });
                    contours.push(rect(x - half, top, x + half, bar));
                }
                MouseButton::Right => {
                    let start = [x + half, top];
                    contours.push(Contour {
                        start,
                        edges: vec![
                            Edge::Line([right - inner_radius, top]),
                            Edge::Curve {
                                control: [right, top],
                                to: [right, top + inner_radius],
                            },
                            Edge::Line([right, bar]),
                            Edge::Line([x + half, bar]),
                            Edge::Line(start),
                        ],
                    });
                    contours.push(rect(x - half, top, x + half, bar));
                }
                MouseButton::Middle => {
                    // A wide wheel in place of the dividing line.
                    contours.push(rect(x - 1.5 * stroke, top, x + 1.5 * stroke, bar));
                }
            }
            contours
        }
    }
}

/// The keys `controls` show: the bound ones, or for the right stick's
/// directions, which no key is bound to (the mouse moves it), the keys
/// mouse & keyboard always has for it: I J K L, as W A S D are the left's.
fn key_labels(controls: &[PadControl]) -> Option<Vec<&'static str>> {
    input_labels(controls).or_else(|| controls.iter().map(|&c| right_stick_key(c)).collect())
}

fn right_stick_key(control: PadControl) -> Option<&'static str> {
    use PadControl as C;
    Some(match control {
        C::RightStickUp => "I",
        C::RightStickLeft => "J",
        C::RightStickDown => "K",
        C::RightStickRight => "L",
        _ => return None,
    })
}

/// The turning arrow's band: its middle and width as shares of the room
/// inside the disc's edge, white left between it and the edge.
const TURN_MIDDLE: f64 = 0.7;
const TURN_STROKE: f64 = 0.15;
/// A direction triangle: its depth and half width as shares of the room
/// inside the disc's edge.
const ARROW_DEPTH: f64 = 0.24;
const ARROW_HALF: f64 = 0.24;

/// A triangle inside the disc's edge (`room` from the middle) on each side
/// to push the stick to, pointing out.
fn stick_arrows(middle: Twips, room: f64, ways: [bool; 4]) -> Vec<Contour<Twips>> {
    let [x, y] = middle;
    let (tip, base, half) = (room * 0.92, room * (0.92 - ARROW_DEPTH), room * ARROW_HALF);
    // Up, down, left, right: the way out, and across it.
    let sides: [([f64; 2], [f64; 2]); 4] = [
        ([0.0, -1.0], [1.0, 0.0]),
        ([0.0, 1.0], [1.0, 0.0]),
        ([-1.0, 0.0], [0.0, 1.0]),
        ([1.0, 0.0], [0.0, 1.0]),
    ];
    ways.into_iter()
        .zip(sides)
        .filter(|(way, _)| *way)
        .map(|(_, ([ox, oy], [ax, ay]))| {
            polygon(
                &[
                    [x + ox * tip, y + oy * tip],
                    [x + ox * base + ax * half, y + oy * base + ay * half],
                    [x + ox * base - ax * half, y + oy * base - ay * half],
                ],
                true,
            )
        })
        .collect()
}

/// An arrow around the letter, `radius` its band's middle: from the top,
/// three quarters round, its head pointing on the way to turn.
fn turn_arrow(middle: Twips, radius: f64, stroke: f64, clockwise: bool) -> Vec<Contour<Twips>> {
    use std::f64::consts::{FRAC_PI_2, PI};
    let [x, y] = middle;
    // Screen angles, y down: clockwise grows the angle. Mirrored when not.
    let turn = if clockwise { 1.0 } else { -1.0 };
    let point = |angle: f64, from: f64| {
        let angle = -FRAC_PI_2 + turn * angle;
        [x + from * angle.cos(), y + from * angle.sin()]
    };
    let (outer, inner) = (radius + stroke / 2.0, radius - stroke / 2.0);
    let (from, to) = (0.0, 1.45 * PI);
    const STEPS: usize = 24;
    let along = |i: usize| from + (to - from) * i as f64 / STEPS as f64;
    let mut band: Vec<Twips> = (0..=STEPS).map(|i| point(along(i), outer)).collect();
    band.extend((0..=STEPS).rev().map(|i| point(along(i), inner)));
    // The head: wider than the band, its base on the band's end, its tip on
    // along the way.
    let wide = stroke * 1.5;
    let head = [
        point(to, radius + wide),
        point(to + stroke * 2.2 / radius, radius),
        point(to, radius - wide),
    ];
    vec![polygon(&band, true), polygon(&head, true)]
}

/// The key labels as rows: two rows of two keys for four, else one row.
fn key_rows(keys: &[&str]) -> Vec<String> {
    if keys.len() == 4 {
        keys.chunks(2).map(<[&str]>::concat).collect()
    } else {
        vec![keys.concat()]
    }
}

/// One icon's contours: the white (disc and cap) and the black (their
/// edges and both letterings). `None` when a character has no glyph.
fn icon(
    name: &str,
    shape: Outline,
    key: &Key,
    glyphs: &HashMap<char, Glyph>,
) -> Option<(Vec<Contour<Twips>>, Vec<Contour<Twips>>)> {
    let cell = f64::from(CELL_TWIPS);
    let at = |share: f64| share * cell;
    let box_at = |area: [f64; 4]| area.map(at);

    // The button: its white outline, its black edge and lettering.
    let mut white = Vec::new();
    let mut black = Vec::new();
    let spread = matches!(key, Key::Spread(_));
    let (disc_middle, disc_radius) = if spread {
        (SPREAD_DISC_MIDDLE, SPREAD_DISC_RADIUS)
    } else {
        (DISC_MIDDLE, DISC_RADIUS)
    };
    // The direction pad's cross shrinks with the disc.
    let pad_scale = disc_radius / DISC_RADIUS;
    match shape {
        Outline::Disc | Outline::Stick(_) => {
            let middle = [at(disc_middle); 2];
            let radius = at(disc_radius);
            let disc = circle(middle, radius, true);
            black.extend(ring(disc.clone(), &circle(middle, radius - at(EDGE), true)));
            white.push(disc);
            let mut half = radius * DISC_LETTERING;
            let inner = radius * STICK_RING;
            let stroke = at(EDGE) * STICK_STROKE;
            match shape {
                Outline::Stick(Mark::Ring) => {
                    black.extend(ring(
                        circle(middle, inner, true),
                        &circle(middle, inner - stroke, true),
                    ));
                    half = (inner - stroke) * 0.68;
                }
                Outline::Stick(Mark::Arrows(ways)) => {
                    black.extend(stick_arrows(middle, radius - at(EDGE), ways));
                    half = (inner - stroke) * 0.62;
                }
                Outline::Stick(Mark::Turn { clockwise }) => {
                    let room = radius - at(EDGE);
                    black.extend(turn_arrow(
                        middle,
                        room * TURN_MIDDLE,
                        room * TURN_STROKE,
                        clockwise,
                    ));
                    half = room * (TURN_MIDDLE - TURN_STROKE / 2.0) * 0.7;
                }
                _ => {}
            }
            let room = [
                middle[0] - half,
                middle[1] - half,
                middle[0] + half,
                middle[1] + half,
            ];
            black.extend(lettering(name, glyphs, room)?.concat());
        }
        Outline::View | Outline::Face(_) | Outline::Touchpad | Outline::Options => {
            let middle = [at(disc_middle); 2];
            let radius = at(disc_radius);
            let disc = circle(middle, radius, true);
            black.extend(ring(disc.clone(), &circle(middle, radius - at(EDGE), true)));
            white.push(disc);
            let half = radius * DISC_LETTERING;
            match shape {
                Outline::Face(drawn) => {
                    black.extend(symbol(drawn, middle, 2.0 * (radius - at(EDGE))));
                }
                // As wide as the lettering's room is tall (the touchpad is
                // wider than its frame), well inside the disc.
                Outline::Touchpad => black.push(touchpad(middle, 2.0 * half)),
                // Its lines and pill are about OPTIONS_TALL frames tall.
                Outline::Options => black.extend(options(middle, 2.0 * half / OPTIONS_TALL)),
                _ => black.extend(view_squares([
                    middle[0] - half,
                    middle[1] - half,
                    middle[0] + half,
                    middle[1] + half,
                ])),
            }
        }
        Outline::Pad(pressed) => {
            let middle = [at(disc_middle); 2];
            let (half, reach, edge) = (
                at(PAD_HALF * pad_scale),
                at(PAD_REACH * pad_scale),
                at(EDGE),
            );
            let outer = pad_cross(middle, half, reach);
            let inner = pad_cross(middle, half - edge, reach - edge);
            black.extend(ring(polygon(&outer, true), &polygon(&inner, true)));
            white.push(polygon(&outer, true));
            // Each arm to press filled, a white gap from the edge and open to the
            // middle square: no piece touches another.
            let [x, y] = middle;
            let gap = edge * PAD_GAP;
            let (h, r) = (half - edge - gap, reach - edge - gap);
            let inner_half = half - edge;
            let arms = [
                [x - h, y - r, x + h, y - inner_half],
                [x - h, y + inner_half, x + h, y + r],
                [x - r, y - h, x - inner_half, y + h],
                [x + inner_half, y - h, x + r, y + h],
            ];
            for (arm, [l, t, r, b]) in pressed.into_iter().zip(arms) {
                if arm {
                    black.push(filled_box(l, t, r, b));
                }
            }
        }
        Outline::Bumper(side) | Outline::Trigger(side) => {
            let (area, corners, radii, letters) = if matches!(shape, Outline::Bumper(_)) {
                (BUMPER_BOX, BUMPER_CORNERS, BUMPER_RADII, BUMPER_LETTERING)
            } else {
                (
                    TRIGGER_BOX,
                    TRIGGER_CORNERS,
                    TRIGGER_RADII,
                    TRIGGER_LETTERING,
                )
            };
            let (outer, inner, room) =
                shoulder(box_at(area), corners, radii, letters, side, at(EDGE));
            black.extend(ring(outer.clone(), &inner));
            white.push(outer);
            black.extend(lettering(name, glyphs, room)?.concat());
        }
    }

    match key {
        Key::Spread(keys) => {
            let places: Vec<[usize; 2]> = keys.iter().map(|(place, _)| *place).collect();
            for (place, one) in keys {
                let ([left, top], size) = spread_spot(&places, *place);
                let area = [left, top, left + size, top + size].map(at);
                key_cap(
                    area,
                    at(1.0) * SPREAD_SCALE * size / SPREAD_KEY,
                    one,
                    glyphs,
                    &mut white,
                    &mut black,
                )?;
            }
        }
        one => {
            let area = [CAP_FROM, CAP_FROM, CAP_TO, CAP_TO].map(at);
            key_cap(area, at(1.0), one, glyphs, &mut white, &mut black)?;
        }
    }
    Some((white, black))
}

/// Where a spread key goes, as shares of the cell: its top-left corner and
/// its side. Two keys in one column or one row are a pair and bigger.
fn spread_spot(places: &[[usize; 2]], [column, row]: [usize; 2]) -> ([f64; 2], f64) {
    let step = PAIR_KEY + SPREAD_GAP;
    match places {
        [[a, _], [b, _]] if a == b => (
            [SPREAD_RIGHT - PAIR_KEY, SPREAD_LEFT + step * row as f64],
            PAIR_KEY,
        ),
        [[_, a], [_, b]] if a == b => (
            [
                SPREAD_LEFT + step * (column / 2) as f64,
                SPREAD_RIGHT - PAIR_KEY,
            ],
            PAIR_KEY,
        ),
        _ => ([SPREAD_COLUMNS[column], SPREAD_ROWS[row]], SPREAD_KEY),
    }
}

/// One key cap in `area` (left, top, right, bottom, in twips): white, its
/// black edge and its lettering or picture. `cell` sizes the corner, edge
/// and inset as shares of it (the whole cell for the one big cap, less for
/// spread keys).
fn key_cap(
    area: [f64; 4],
    cell: f64,
    key: &Key,
    glyphs: &HashMap<char, Glyph>,
    white: &mut Vec<Contour<Twips>>,
    black: &mut Vec<Contour<Twips>>,
) -> Option<()> {
    let [l, t, r, b] = area;
    let middle = [(l + r) / 2.0, (t + b) / 2.0];
    let half = [(r - l) / 2.0, (b - t) / 2.0];
    let (radius, edge, inset) = (CAP_RADIUS * cell, EDGE * cell, CAP_INSET * cell);
    let cap = rounded_box(middle, half, radius);
    let cap_inner = rounded_box(
        middle,
        [half[0] - edge, half[1] - edge],
        (radius - edge).max(0.0),
    );
    black.extend(ring(cap.clone(), &cap_inner));
    let (left, right, top, bottom) = (l + inset, r - inset, t + inset, b - inset);
    match key {
        Key::Picture(drawn) => black.extend(picture(*drawn, [left, top, right, bottom])),
        Key::Rows(rows) => {
            let row_height = (bottom - top) / rows.len() as f64;
            for (index, row) in rows.iter().enumerate() {
                let upper = top + row_height * index as f64;
                let room = [left, upper, right, upper + row_height];
                black.extend(lettering(row, glyphs, room)?.concat());
            }
        }
        // Spread keys are laid out by `icon`, never one inside another.
        Key::Spread(_) => return None,
    }
    white.push(cap);
    Some(())
}

/// `movie` with each known icon drawn as its button's disc and its key's
/// cap side by side, lettered with `glyph`'s outlines.
#[cfg_attr(
    not(any(windows, test)),
    expect(dead_code, reason = "only the Windows hook draws the icons")
)]
pub(crate) fn combined(
    movie: &[u8],
    glyph: &dyn Fn(char) -> Option<Glyph>,
    family: Family,
) -> Result<Vec<u8>, Refusal> {
    let Icons { movie, icons } = read_icons(movie)?;
    // The font is asked for each character once.
    let mut asked = HashSet::new();
    let mut glyphs: HashMap<char, Glyph> = HashMap::new();
    let mut ask = |text: &str| {
        for character in text.chars() {
            if asked.insert(character)
                && let Some(found) = glyph(character)
            {
                glyphs.insert(character, found);
            }
        }
    };
    for (number, _) in &icons {
        let Some(controls) = controls(*number) else {
            continue;
        };
        button_names(controls, family)
            .iter()
            .for_each(|name| ask(name));
        key_labels(controls)
            .into_iter()
            .flatten()
            .for_each(&mut ask);
    }
    let mut bodies: Vec<ShapeBody> = Vec::new();
    for (number, shapes) in &icons {
        let [back, between @ .., front] = shapes.as_slice() else {
            continue;
        };
        let Some(controls) = controls(*number) else {
            continue;
        };
        let shape = turning(*number).map_or_else(|| outline(controls, family), Outline::Stick);
        // A drawn button (View, the direction pad) needs no name.
        let found = button_names(controls, family)
            .iter()
            .find(|name| name.chars().all(|c| glyphs.contains_key(&c)));
        let Some(name) = found.copied().or((!shape.lettered()).then_some("")) else {
            continue;
        };
        let Some(keys) = key_labels(controls) else {
            continue;
        };
        let Some((white, black)) = icon(name, shape, &key_for(controls, &keys), &glyphs) else {
            continue;
        };
        bodies.push(gfx::shape(*back, WHITE, &rounded(&white)).ok_or(Refusal::Unreadable)?);
        for &shape in between {
            bodies.push(gfx::shape(shape, BLACK, &[]).ok_or(Refusal::Unreadable)?);
        }
        bodies.push(gfx::shape(*front, BLACK, &rounded(&black)).ok_or(Refusal::Unreadable)?);
    }
    if bodies.is_empty() {
        return Err(Refusal::NothingDrawn);
    }
    movie.replace_shapes(&bodies).ok_or(Refusal::Unreadable)
}

#[cfg(test)]
mod tests {
    use larp_formats::gfx::{Contour, Edge};

    use super::super::Glyph;
    use super::super::fixtures::{icon_movie, known_icons};
    use super::{
        CAP_FROM, CAP_RADIUS, DISC_MIDDLE, DISC_RADIUS, Family, Key, KeyPicture, MouseButton,
        SHIFT_ARROW, combined, inset_polygon, key, key_rows, right_stick_key,
    };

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

    #[test]
    fn the_icon_movie_is_redrawn() {
        let movie = icon_movie(&known_icons());
        let drawn = combined(&movie, &square, Family::Xbox).expect("redrawn");
        assert_ne!(drawn, movie);
    }

    #[test]
    fn the_disc_stays_clear_of_the_caps_corner() {
        // The cap's corner arc is centred CAP_RADIUS in from its corner.
        let arc = CAP_FROM + CAP_RADIUS;
        let apart = (arc - DISC_MIDDLE) * std::f64::consts::SQRT_2;
        assert!(apart - CAP_RADIUS > DISC_RADIUS, "{apart}");
        // And clear of its straight edges.
        // The cap's straight edges start where its corner arc ends.
        assert!(DISC_MIDDLE + DISC_RADIUS < arc);
    }

    #[test]
    fn shift_and_the_mouse_buttons_are_pictures() {
        assert_eq!(key(&["Shift"]), Key::Picture(KeyPicture::Shift));
        assert_eq!(
            key(&["LMB"]),
            Key::Picture(KeyPicture::Mouse(MouseButton::Left))
        );
        assert_eq!(key(&["Space"]), Key::Picture(KeyPicture::Space));
        use super::PadControl as C;
        assert_eq!(right_stick_key(C::RightStickUp), Some("I"));
        assert_eq!(right_stick_key(C::RightStickRight), Some("L"));
        assert_eq!(right_stick_key(C::RightStick), None);
        assert_eq!(key(&["E"]), Key::Rows(vec!["E".into()]));
        assert_eq!(key(&["Shift", "E"]), Key::Rows(vec!["ShiftE".into()]));
    }

    #[test]
    fn the_shift_arrows_hole_lies_inside_it() {
        let hole = inset_polygon(&SHIFT_ARROW, 0.12);
        // The apex comes down, the stem's bottom comes up, the sides come in.
        assert!(hole[0][1] > 0.1 && hole[0][1] < 0.25, "{:?}", hole[0]);
        assert!(
            (hole[3][1] - 0.88).abs() < 1e-9 && (hole[3][0] - 0.62).abs() < 1e-9,
            "{:?}",
            hole[3]
        );
        assert!((hole[4][0] - 0.38).abs() < 1e-9, "{:?}", hole[4]);
    }

    #[test]
    fn a_mouse_buttons_corner_fits_in_the_button() {
        use super::{MOUSE_ROUNDING, MOUSE_STROKE, MOUSE_WIDTH};
        // In shares of the mouse's height.
        let inner_radius = MOUSE_WIDTH / 2.0 * MOUSE_ROUNDING - MOUSE_STROKE;
        let button = MOUSE_WIDTH / 2.0 - MOUSE_STROKE - MOUSE_STROKE / 2.0;
        assert!(
            inner_radius > 0.0 && inner_radius < button,
            "{inner_radius} {button}"
        );
    }

    #[test]
    fn the_shoulders_stay_in_the_cell_and_clear_of_the_cap() {
        use super::{BUMPER_BOX, CAP_FROM, TRIGGER_BOX};
        for [left, top, right, bottom] in [BUMPER_BOX, TRIGGER_BOX] {
            assert!(left >= 0.0 && top >= 0.0 && right <= 1.0 && bottom <= 1.0);
            // Left of the cap or above it.
            assert!(right < CAP_FROM || bottom < CAP_FROM);
        }
    }

    #[test]
    fn a_mirrored_shoulder_is_still_clockwise_and_its_inside_is_inside() {
        use super::{BUMPER_CORNERS, BUMPER_LETTERING, BUMPER_RADII, Side, shoulder};
        for side in [Side::Left, Side::Right] {
            let (outer, inner, room) = shoulder(
                [0.0, 0.0, 600.0, 300.0],
                BUMPER_CORNERS,
                BUMPER_RADII,
                BUMPER_LETTERING,
                side,
                40.0,
            );
            let span = |c: &Contour<[f64; 2]>| {
                c.points().fold(
                    [f64::MAX, f64::MAX, f64::MIN, f64::MIN],
                    |[l, t, r, b], [x, y]| [l.min(x), t.min(y), r.max(x), b.max(y)],
                )
            };
            let (o, i) = (span(&outer), span(&inner));
            assert!(
                i[0] > o[0] && i[1] > o[1] && i[2] < o[2] && i[3] < o[3],
                "{side:?} {o:?} {i:?}"
            );
            assert!(
                room[0] > i[0] && room[2] < i[2] && room[3] < i[3],
                "{side:?} {room:?}"
            );
            // Clockwise on the screen (y down): positive shoelace sum.
            let pts: Vec<[f64; 2]> = outer.points().collect();
            let turn: f64 = pts
                .iter()
                .zip(pts.iter().cycle().skip(1))
                .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
                .sum();
            assert!(turn > 0.0, "{side:?}");
        }
    }

    #[test]
    fn the_direction_pad_fills_only_the_arms_to_press() {
        use super::{Outline, outline};
        use larp_core::pad::PadControl as C;
        assert_eq!(
            outline(&[C::Up, C::Down], Family::Xbox),
            Outline::Pad([true, true, false, false])
        );
        assert_eq!(
            outline(&[C::Left, C::Right], Family::Xbox),
            Outline::Pad([false, false, true, true])
        );
        assert_eq!(
            outline(&[C::Right], Family::Xbox),
            Outline::Pad([false, false, false, true])
        );
        assert_eq!(
            outline(&[C::Up, C::Down, C::Left, C::Right], Family::Xbox),
            Outline::Pad([true; 4])
        );
        assert_eq!(outline(&[C::View], Family::Xbox), Outline::View);
        assert!(!Outline::View.lettered() && Outline::Disc.lettered());
    }

    #[test]
    fn the_cross_stays_in_the_cell_and_clear_of_the_cap() {
        use super::{CAP_FROM, PAD_HALF, PAD_REACH};
        assert!(DISC_MIDDLE - PAD_REACH >= 0.0);
        // The arms beside the cap end above and left of it.
        assert!(DISC_MIDDLE + PAD_HALF < CAP_FROM);
    }

    #[test]
    fn the_view_squares_do_not_overlap() {
        use super::view_squares;
        let boxes: Vec<[f64; 4]> = view_squares([0.0, 0.0, 1000.0, 1000.0])
            .iter()
            .map(|c| {
                c.points().fold(
                    [f64::MAX, f64::MAX, f64::MIN, f64::MIN],
                    |[l, t, r, b], [x, y]| [l.min(x), t.min(y), r.max(x), b.max(y)],
                )
            })
            .collect();
        for (i, a) in boxes.iter().enumerate() {
            assert!(a[0] < a[2] && a[1] < a[3], "{i} {a:?}");
            assert!(a[0] >= 0.0 && a[1] >= 0.0 && a[2] <= 1000.0 && a[3] <= 1000.0);
            for b in &boxes[i + 1..] {
                let apart = a[2] <= b[0] + 1e-9
                    || b[2] <= a[0] + 1e-9
                    || a[3] <= b[1] + 1e-9
                    || b[3] <= a[1] + 1e-9;
                assert!(apart, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn directions_are_spread_where_they_sit_on_the_keyboard() {
        use super::key_for;
        use larp_core::pad::PadControl as C;
        let wasd = key_for(
            &[
                C::LeftStickUp,
                C::LeftStickLeft,
                C::LeftStickDown,
                C::LeftStickRight,
            ],
            &["W", "A", "S", "D"],
        );
        let rows = |l: &str| Key::Rows(vec![l.into()]);
        assert_eq!(
            wasd,
            Key::Spread(vec![
                ([1, 0], rows("W")),
                ([0, 1], rows("A")),
                ([1, 1], rows("S")),
                ([2, 1], rows("D")),
            ])
        );
        assert_eq!(
            key_for(&[C::Left, C::Right], &["\u{2190}", "\u{2192}"]),
            Key::Spread(vec![([0, 1], rows("\u{2190}")), ([2, 1], rows("\u{2192}"))])
        );
        // One direction, or anything not a direction, stays one cap.
        assert_eq!(key_for(&[C::Up], &["\u{2191}"]), rows("\u{2191}"));
        // A stick's disc marks its ways as the title does: a triangle each
        // way, an arrow round it for the turning icons, else its ring.
        use super::{Mark, Outline, outline, stick_ways, turning};
        assert_eq!(
            stick_ways(&[C::LeftStickRight]),
            Some([false, false, false, true])
        );
        assert_eq!(
            stick_ways(&[C::RightStickUp, C::RightStickDown]),
            Some([true, true, false, false])
        );
        assert_eq!(stick_ways(&[C::LeftStick]), None);
        assert_eq!(
            outline(&[C::RightStickDown], Family::Xbox),
            Outline::Stick(Mark::Arrows([false, true, false, false]))
        );
        let four = [
            C::LeftStickUp,
            C::LeftStickLeft,
            C::LeftStickDown,
            C::LeftStickRight,
        ];
        assert_eq!(outline(&four, Family::Xbox), Outline::Stick(Mark::Ring));
        assert_eq!(turning(20), Some(Mark::Turn { clockwise: true }));
        assert_eq!(turning(59), Some(Mark::Turn { clockwise: false }));
        assert_eq!(turning(17), None);
        // One way of a stick sits where it sits among the four: the game
        // lays it over the stick's turning icon.
        assert_eq!(
            key_for(&[C::LeftStickRight], &["D"]),
            Key::Spread(vec![([2, 1], rows("D"))])
        );
        assert_eq!(
            key_for(&[C::RightStickLeft], &["J"]),
            Key::Spread(vec![([0, 1], rows("J"))])
        );
        assert_eq!(key_for(&[C::A], &["E"]), rows("E"));
    }

    #[test]
    fn spread_keys_stay_in_the_cell_and_clear_of_the_button() {
        use super::{
            PAD_HALF, PAD_REACH, SPREAD_COLUMNS, SPREAD_DISC_MIDDLE, SPREAD_DISC_RADIUS,
            SPREAD_KEY, SPREAD_ROWS, spread_spot,
        };
        let (middle, radius) = (SPREAD_DISC_MIDDLE, SPREAD_DISC_RADIUS);
        assert!(middle - radius >= 0.0);
        let reach = PAD_REACH * radius / DISC_RADIUS;
        let half = PAD_HALF * radius / DISC_RADIUS;
        assert!(middle - reach >= 0.0);
        let four = [[1, 0], [0, 1], [1, 1], [2, 1]];
        let up_down = [[1, 0], [1, 1]];
        let left_right = [[0, 1], [2, 1]];
        let spots = [&four[..], &up_down, &left_right]
            .into_iter()
            .flat_map(|places| places.iter().map(|&place| spread_spot(places, place)));
        let spots: Vec<_> = spots.collect();
        // The pairs' keys are bigger and do not overlap each other.
        assert!(spots[4].1 > SPREAD_KEY && spots[5].0[1] > spots[4].0[1] + spots[4].1);
        assert!(spots[7].0[0] > spots[6].0[0] + spots[6].1);
        assert_eq!(spots[0].0, [SPREAD_COLUMNS[1], SPREAD_ROWS[0]]);
        for ([left, top], size) in spots {
            assert!(left >= 0.0 && top >= 0.0);
            assert!(left + size <= 1.0 && top + size <= 1.0);
            // The key's nearest corner is outside the disc and the cross.
            let (dx, dy) = ((left - middle).max(0.0), (top - middle).max(0.0));
            assert!(dx.hypot(dy) > radius, "{left} {top}");
            assert!(left > middle + half || top > middle + reach);
        }
    }

    #[test]
    fn the_icon_movie_is_redrawn_with_playstation_buttons() {
        let movie = icon_movie(&known_icons());
        let xbox = combined(&movie, &square, Family::Xbox).expect("redrawn");
        let playstation = combined(&movie, &square, Family::PlayStation).expect("redrawn");
        assert_ne!(playstation, movie);
        assert_ne!(playstation, xbox);
    }

    #[test]
    fn playstation_buttons_get_their_symbols_and_names() {
        use super::super::playstation::Symbol;
        use super::{Outline, Side, button_names, outline};
        use larp_core::pad::PadControl as C;
        let ps = Family::PlayStation;
        assert_eq!(outline(&[C::A], ps), Outline::Face(Symbol::Cross));
        assert_eq!(outline(&[C::B], ps), Outline::Face(Symbol::Circle));
        assert_eq!(outline(&[C::X], ps), Outline::Face(Symbol::Square));
        assert_eq!(outline(&[C::Y], ps), Outline::Face(Symbol::Triangle));
        assert_eq!(outline(&[C::View], ps), Outline::Touchpad);
        assert_eq!(outline(&[C::Menu], ps), Outline::Options);
        assert_eq!(outline(&[C::LeftShoulder], ps), Outline::Bumper(Side::Left));
        assert_eq!(
            outline(&[C::Up, C::Down], ps),
            Outline::Pad([true, true, false, false])
        );
        assert_eq!(button_names(&[C::LeftShoulder], ps), ["L1"]);
        assert_eq!(button_names(&[C::RightTrigger], ps), ["R2"]);
        assert_eq!(button_names(&[C::LeftStick], ps), ["L3"]);
        assert!(button_names(&[C::A], ps).is_empty());
        assert!(!Outline::Face(Symbol::Cross).lettered());
        // The Xbox family keeps its names.
        assert_eq!(button_names(&[C::LeftShoulder], Family::Xbox), ["LB"]);
        assert_eq!(outline(&[C::A], Family::Xbox), Outline::Disc);
    }

    #[test]
    fn every_known_icon_is_redrawn_for_both_families() {
        use larp_formats::gfx::Movie;
        let movie = icon_movie(&known_icons());
        let original = Movie::parse(&movie).unwrap();
        for family in [Family::Xbox, Family::PlayStation] {
            let drawn = combined(&movie, &square, family).expect("redrawn");
            let drawn = Movie::parse(&drawn).unwrap();
            // Every icon of the table, the single and paired stick and
            // d-pad directions among them, has its back shape redrawn.
            for (number, shapes) in known_icons() {
                let back = shapes[0];
                assert_ne!(
                    drawn.shape_look(back),
                    original.shape_look(back),
                    "{family:?} icon {number}"
                );
            }
        }
    }

    #[test]
    fn every_part_of_a_stick_is_named_and_redrawn_for_both_families() {
        use larp_formats::gfx::Movie;
        let parts = [12, 13, 14, 15, 18, 19, 21, 22, 23, 24, 27, 28];
        let movie = icon_movie(&known_icons());
        let original = Movie::parse(&movie).unwrap();
        for family in [Family::Xbox, Family::PlayStation] {
            let drawn = combined(&movie, &square, family).expect("redrawn");
            let drawn = Movie::parse(&drawn).unwrap();
            for number in parts {
                let controls = crate::prompts::controls(number).unwrap();
                let stick = if number < 20 { "L" } else { "R" };
                assert_eq!(
                    super::button_names(controls, family),
                    [stick],
                    "{family:?} icon {number}"
                );
                let back = 100 * u16::try_from(number).unwrap();
                assert_ne!(
                    drawn.shape_look(back),
                    original.shape_look(back),
                    "{family:?} icon {number}"
                );
            }
        }
    }

    #[test]
    fn four_keys_are_two_rows() {
        assert_eq!(key_rows(&["W", "A", "S", "D"]), ["WA", "SD"]);
        assert_eq!(key_rows(&["E"]), ["E"]);
    }
}
