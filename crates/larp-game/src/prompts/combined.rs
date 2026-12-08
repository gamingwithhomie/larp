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

use std::collections::{HashMap, HashSet};

use larp_core::pad::PadControl;
use larp_formats::gfx::{self, Contour, Edge, ShapeBody};

use super::playstation::{Twips, circle, lettering, polygon, ring, rounded, rounded_box};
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

/// The names an icon's button may be given, the first whose characters
/// the font has is drawn.
fn button_names(controls: &[PadControl]) -> &'static [&'static str] {
    use PadControl as C;
    let all = |of: &[PadControl]| !controls.is_empty() && controls.iter().all(|c| of.contains(c));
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
        [C::View] => &["\u{29C9}", "V"],
        [C::Menu] => &["\u{2261}", "M"],
        [C::Up] => &["\u{2191}"],
        [C::Down] => &["\u{2193}"],
        [C::Left] => &["\u{2190}"],
        [C::Right] => &["\u{2192}"],
        _ if all(&[C::Up, C::Down, C::Left, C::Right]) => &["+"],
        _ if all(&[
            C::LeftStickUp,
            C::LeftStickDown,
            C::LeftStickLeft,
            C::LeftStickRight,
        ]) =>
        {
            &["L"]
        }
        _ if all(&[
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
    /// A round button: A, B, X, Y, View, Menu and the direction pad.
    Disc,
    /// A thumbstick seen from above: a disc with a ring inside.
    Stick,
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

fn outline(controls: &[PadControl]) -> Outline {
    use PadControl as C;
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
        _ if !controls.is_empty() && controls.iter().all(stick) => Outline::Stick,
        _ => Outline::Disc,
    }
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
}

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
    match shape {
        Outline::Disc | Outline::Stick => {
            let middle = [at(DISC_MIDDLE); 2];
            let radius = at(DISC_RADIUS);
            let disc = circle(middle, radius, true);
            black.extend(ring(disc.clone(), &circle(middle, radius - at(EDGE), true)));
            white.push(disc);
            let mut half = radius * DISC_LETTERING;
            if shape == Outline::Stick {
                let inner = radius * STICK_RING;
                let stroke = at(EDGE) * STICK_STROKE;
                black.extend(ring(
                    circle(middle, inner, true),
                    &circle(middle, inner - stroke, true),
                ));
                half = (inner - stroke) * 0.68;
            }
            let room = [
                middle[0] - half,
                middle[1] - half,
                middle[0] + half,
                middle[1] + half,
            ];
            black.extend(lettering(name, glyphs, room)?.concat());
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

    let cap_middle = [at((CAP_FROM + CAP_TO) / 2.0); 2];
    let cap_half = at((CAP_TO - CAP_FROM) / 2.0);
    let cap = rounded_box(cap_middle, [cap_half; 2], at(CAP_RADIUS));
    let cap_inner = rounded_box(
        cap_middle,
        [cap_half - at(EDGE); 2],
        (at(CAP_RADIUS) - at(EDGE)).max(0.0),
    );

    black.extend(ring(cap.clone(), &cap_inner));

    let (left, right) = (at(CAP_FROM + CAP_INSET), at(CAP_TO - CAP_INSET));
    let (top, bottom) = (left, right);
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
    }
    white.push(cap);
    Some((white, black))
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
        button_names(controls).iter().for_each(|name| ask(name));
        input_labels(controls)
            .into_iter()
            .flatten()
            .for_each(|key| ask(key));
    }
    let mut bodies: Vec<ShapeBody> = Vec::new();
    for (number, shapes) in &icons {
        let [back, between @ .., front] = shapes.as_slice() else {
            continue;
        };
        let Some(controls) = controls(*number) else {
            continue;
        };
        let Some(name) = button_names(controls)
            .iter()
            .find(|name| name.chars().all(|c| glyphs.contains_key(&c)))
        else {
            continue;
        };
        let Some(keys) = input_labels(controls) else {
            continue;
        };
        let Some((white, black)) = icon(name, outline(controls), &key(&keys), &glyphs) else {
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
        CAP_FROM, CAP_RADIUS, DISC_MIDDLE, DISC_RADIUS, Key, KeyPicture, MouseButton, SHIFT_ARROW,
        combined, inset_polygon, key, key_rows,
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
        let drawn = combined(&movie, &square).expect("redrawn");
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
    fn four_keys_are_two_rows() {
        assert_eq!(key_rows(&["W", "A", "S", "D"]), ["WA", "SD"]);
        assert_eq!(key_rows(&["E"]), ["E"]);
    }
}
