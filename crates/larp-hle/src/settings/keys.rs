//! The KEYS tab's pages: the title's own controller pages (on foot, aiming,
//! melee, land and water vehicles, aircraft, bicycle, swimming, parachute),
//! each action with the pad button it is on, in the order the title lists
//! them (the owner's list from the title's pages, 2026-12-05). A key is
//! given to a button, so changing it on one page changes it on every page
//! where the button acts; the help says where.

/// An action of a page: its words (a message key), the row of
/// `gameinput::mouse::CONTROLS` it is on, and whether the button is held.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Action {
    pub(super) what: &'static str,
    pub(super) control: &'static str,
    pub(super) hold: bool,
}

/// A page of the title's controls: its name (a message key) and actions.
pub(super) struct GamePage {
    pub(super) name: &'static str,
    pub(super) actions: &'static [Action],
}

const fn press(what: &'static str, control: &'static str) -> Action {
    Action { what, control, hold: false }
}

const fn hold(what: &'static str, control: &'static str) -> Action {
    Action { what, control, hold: true }
}

/// The four ways of the left stick, under a page's own word for them.
macro_rules! moves {
    ($verb:literal) => {
        [
            press(concat!("keys.verb.", $verb, ".forward"), "moveup"),
            press(concat!("keys.verb.", $verb, ".back"), "movedown"),
            press(concat!("keys.verb.", $verb, ".left"), "moveleft"),
            press(concat!("keys.verb.", $verb, ".right"), "moveright"),
        ]
    };
}

const ON_FOOT_MOVES: [Action; 4] = moves!("move");
const TURN_MOVES: [Action; 4] = moves!("turn");
const AIR_MOVES: [Action; 4] = moves!("pitch_roll");
const LEAN_MOVES: [Action; 4] = moves!("turn_lean");
const GLIDE_MOVES: [Action; 4] = moves!("glide");

const fn join<const A: usize, const B: usize, const C: usize, const N: usize>(
    a: [Action; A],
    b: [Action; B],
    c: [Action; C],
) -> [Action; N] {
    assert!(A + B + C == N);
    // `Action` holds only `&'static str` and `bool`: copied field by field.
    let mut out = [const { Action { what: "", control: "", hold: false } }; N];
    let mut i = 0;
    while i < A {
        out[i] = Action { what: a[i].what, control: a[i].control, hold: a[i].hold };
        i += 1;
    }
    let mut j = 0;
    while j < B {
        out[A + j] = Action { what: b[j].what, control: b[j].control, hold: b[j].hold };
        j += 1;
    }
    let mut k = 0;
    while k < C {
        out[A + B + k] = Action { what: c[k].what, control: c[k].control, hold: c[k].hold };
        k += 1;
    }
    out
}

const ON_FOOT: [Action; 26] = join(
    [
        press("keys.act.map", "view"),
        press("keys.act.holster", "lb"),
        hold("keys.act.loadout", "lb"),
        hold("keys.act.aim_interact", "lt"),
        press("keys.act.phone", "dpadup"),
        hold("keys.act.phone_app", "dpadup"),
        press("keys.act.radio", "dpadleft"),
        hold("keys.act.radio_menu", "dpadleft"),
        press("keys.act.objective", "dpaddown"),
        hold("keys.act.quick_nav", "dpaddown"),
        hold("keys.act.partner_menu", "dpadright"),
        press("keys.act.detonate", "dpadright"),
        press("keys.act.run", "ls"),
    ],
    ON_FOOT_MOVES,
    [
        press("keys.act.pause", "menu"),
        press("keys.act.cover", "rb"),
        press("keys.act.shoot", "rt"),
        press("keys.act.interact", "y"),
        press("keys.act.melee", "x"),
        press("keys.act.crouch", "b"),
        hold("keys.act.rest", "b"),
        press("keys.act.jump_climb", "a"),
        hold("keys.act.look_behind", "rs"),
    ],
);

const AIMING: [Action; 21] = join(
    [
        press("keys.act.map", "view"),
        press("keys.act.holster", "lb"),
        hold("keys.act.loadout", "lb"),
        hold("keys.act.aim_interact", "lt"),
        press("keys.act.zoom_in", "dpadup"),
        press("keys.act.switch_shoulder", "dpadleft"),
        press("keys.act.zoom_out", "dpaddown"),
        press("keys.act.detonate", "dpadright"),
        press("keys.act.run", "ls"),
    ],
    ON_FOOT_MOVES,
    [
        press("keys.act.pause", "menu"),
        press("keys.act.cover", "rb"),
        hold("keys.act.quick_throw", "rb"),
        press("keys.act.shoot", "rt"),
        press("keys.act.quick_swap", "y"),
        press("keys.act.melee", "x"),
        press("keys.act.crouch", "b"),
        press("keys.act.zoom_throw_path", "rs"),
    ],
);

const MELEE: [Action; 10] = join(
    [press("keys.act.map", "view"), hold("keys.act.lock_on", "lt")],
    ON_FOOT_MOVES,
    [
        press("keys.act.pause", "menu"),
        press("keys.act.grapple", "rt"),
        press("keys.act.punch_kick", "x"),
        press("keys.act.block_dodge", "a"),
    ],
);

const VEHICLES: [Action; 26] = join(
    [
        press("keys.act.map", "view"),
        press("keys.act.holster", "lb"),
        hold("keys.act.loadout", "lb"),
        press("keys.act.brake_reverse", "lt"),
        press("keys.act.phone", "dpadup"),
        hold("keys.act.interact", "dpadup"),
        press("keys.act.indicate_left", "dpadleft"),
        hold("keys.act.vehicle_menu", "dpadleft"),
        press("keys.act.objective", "dpaddown"),
        hold("keys.act.quick_nav", "dpaddown"),
        press("keys.act.indicate_right", "dpadright"),
        hold("keys.act.partner_menu", "dpadright"),
        press("keys.act.horn_nitrous", "ls"),
    ],
    TURN_MOVES,
    [
        press("keys.act.pause", "menu"),
        press("keys.act.shoot", "rb"),
        press("keys.act.accelerate", "rt"),
        press("keys.act.enter_exit", "y"),
        press("keys.act.melee", "x"),
        press("keys.act.headlights", "b"),
        hold("keys.act.duck", "b"),
        press("keys.act.handbrake", "a"),
        hold("keys.act.look_behind", "rs"),
    ],
);

const AIRCRAFT: [Action; 22] = join(
    [
        press("keys.act.map", "view"),
        press("keys.act.holster", "lb"),
        hold("keys.act.loadout", "lb"),
        press("keys.act.throttle_down", "flight_throttle_down"),
        press("keys.act.phone", "dpadup"),
        press("keys.act.radio", "dpadleft"),
        hold("keys.act.vehicle_menu", "dpadleft"),
        press("keys.act.objective", "dpaddown"),
        hold("keys.act.quick_nav", "dpaddown"),
        hold("keys.act.partner_menu", "dpadright"),
        press("keys.act.undercarriage", "flight_gear"),
    ],
    AIR_MOVES,
    [
        press("keys.act.pause", "menu"),
        press("keys.act.shoot", "flight_fire"),
        press("keys.act.throttle_up", "flight_throttle_up"),
        press("keys.act.enter_exit", "y"),
        press("keys.act.yaw_left", "flight_yaw_left"),
        press("keys.act.yaw_right", "flight_yaw_right"),
        hold("keys.act.look_behind", "rs"),
    ],
);

const BICYCLE: [Action; 22] = join(
    [
        press("keys.act.map", "view"),
        press("keys.act.holster", "lb"),
        hold("keys.act.loadout", "lb"),
        press("keys.act.brake_reverse", "lt"),
        press("keys.act.phone", "dpadup"),
        hold("keys.act.interact", "dpadup"),
        press("keys.act.objective", "dpaddown"),
        hold("keys.act.quick_nav", "dpaddown"),
        hold("keys.act.partner_menu", "dpadright"),
        press("keys.act.bell", "ls"),
    ],
    LEAN_MOVES,
    [
        press("keys.act.pause", "menu"),
        press("keys.act.shoot", "rb"),
        press("keys.act.pedal", "rt"),
        press("keys.act.dismount", "y"),
        press("keys.act.melee", "x"),
        press("keys.act.bunnyhop", "b"),
        press("keys.act.sprint", "a"),
        hold("keys.act.look_behind", "rs"),
    ],
);

const SWIMMING: [Action; 21] = join(
    [
        press("keys.act.map", "view"),
        press("keys.act.holster", "lb"),
        hold("keys.act.loadout", "lb"),
        press("keys.act.aim_strafe", "lt"),
        press("keys.act.radio", "dpadleft"),
        hold("keys.act.radio_menu", "dpadleft"),
        press("keys.act.objective", "dpaddown"),
        hold("keys.act.quick_nav", "dpaddown"),
        hold("keys.act.partner_menu", "dpadright"),
        press("keys.act.swim_faster", "ls"),
    ],
    LEAN_MOVES,
    [
        press("keys.act.pause", "menu"),
        press("keys.act.dive", "rb"),
        press("keys.act.shoot", "rt"),
        press("keys.act.dismount", "y"),
        press("keys.act.melee", "x"),
        press("keys.act.surface", "a"),
        hold("keys.act.look_behind", "rs"),
    ],
);

const PARACHUTE: [Action; 21] = join(
    [
        press("keys.act.map", "view"),
        press("keys.act.holster", "lb"),
        hold("keys.act.loadout", "lb"),
        press("keys.act.brake_left", "lt"),
        press("keys.act.phone", "dpadup"),
        hold("keys.act.phone_app", "dpadup"),
        press("keys.act.radio", "dpadleft"),
        hold("keys.act.radio_menu", "dpadleft"),
        press("keys.act.objective", "dpaddown"),
        hold("keys.act.quick_nav", "dpaddown"),
        hold("keys.act.partner_menu", "dpadright"),
    ],
    GLIDE_MOVES,
    [
        press("keys.act.pause", "menu"),
        press("keys.act.shoot", "rb"),
        press("keys.act.brake_right", "rt"),
        press("keys.act.detach", "y"),
        press("keys.act.open_parachute", "a"),
        hold("keys.act.look_behind", "rs"),
    ],
);

/// Land and water vehicles with keyboard driving (the default): W and S are the
/// triggers, the left mouse button shoots as RB does, the right one is free, and the
/// stick's forward and back (bikes, in the air) are keys of their own.
const VEHICLES_KEYBOARD: [Action; 26] = join(
    [
        press("keys.act.map", "view"),
        press("keys.act.holster", "lb"),
        hold("keys.act.loadout", "lb"),
        press("keys.act.phone", "dpadup"),
        hold("keys.act.interact", "dpadup"),
        press("keys.act.indicate_left", "radio_wheel"),
        hold("keys.act.vehicle_menu", "radio_wheel"),
        press("keys.act.objective", "dpaddown"),
        hold("keys.act.quick_nav", "dpaddown"),
        press("keys.act.indicate_right", "dpadright"),
        hold("keys.act.partner_menu", "dpadright"),
        press("keys.act.horn_nitrous", "horn"),
    ],
    [
        press("keys.act.accelerate", "moveup"),
        press("keys.act.brake_reverse", "movedown"),
        press("keys.verb.turn.left", "moveleft"),
        press("keys.verb.turn.right", "moveright"),
        press("keys.act.lean_forward", "lean_forward"),
        press("keys.act.lean_back", "lean_back"),
    ],
    [
        press("keys.act.pause", "menu"),
        press("keys.act.shoot_mouse", "rb"),
        press("keys.act.enter_exit", "y"),
        press("keys.act.melee", "x"),
        press("keys.act.headlights", "headlights"),
        hold("keys.act.duck", "headlights"),
        press("keys.act.handbrake", "handbrake"),
        hold("keys.act.look_behind", "rs"),
    ],
);

/// The title's pages, in its order.
pub(super) static PAGES: [GamePage; 8] = [
    GamePage { name: "keys.page.on_foot", actions: &ON_FOOT },
    GamePage { name: "keys.page.aiming", actions: &AIMING },
    GamePage { name: "keys.page.melee", actions: &MELEE },
    GamePage { name: "keys.page.vehicles", actions: &VEHICLES },
    GamePage { name: "keys.page.aircraft", actions: &AIRCRAFT },
    GamePage { name: "keys.page.bicycle", actions: &BICYCLE },
    GamePage { name: "keys.page.swimming", actions: &SWIMMING },
    GamePage { name: "keys.page.parachute", actions: &PARACHUTE },
];

/// The vehicles page as keyboard driving has it.
static VEHICLES_KEYBOARD_PAGE: GamePage = GamePage { name: "keys.page.vehicles", actions: &VEHICLES_KEYBOARD };

/// The page `i` as the controls are: with keyboard driving (`driving`), the vehicles
/// page is that of W and S.
pub(super) fn page(i: usize, driving: bool) -> &'static GamePage {
    let i = i.min(PAGES.len() - 1);
    if driving && i == 3 { &VEHICLES_KEYBOARD_PAGE } else { &PAGES[i] }
}

/// Keys no page of the title lists, on the MOUSE & KEYBOARD tab.
pub(super) static MORE: [Action; 6] = [
    hold("keys.act.walk", "walk"),
    press("keys.act.focus", "focus"),
    hold("keys.act.right_stick_mouse", "right_stick_mouse"),
    press("keys.act.driving_handbrake", "handbrake"),
    press("keys.act.lean_forward", "lean_forward"),
    press("keys.act.lean_back", "lean_back"),
];

/// Where else the button of `control` acts: each other page's actions on it,
/// as (page, action) message keys, in the pages' order (the vehicles page as
/// `driving` has it).
pub(super) fn elsewhere(control: &str, except: Option<&Action>, driving: bool) -> Vec<(&'static str, &'static Action)> {
    (0..PAGES.len())
        .map(|i| page(i, driving))
        .flat_map(|p| p.actions.iter().map(move |a| (p.name, a)))
        .filter(|(_, a)| a.control == control && except.is_none_or(|e| !std::ptr::eq(*a, e)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_is_on_a_row_of_the_controls() {
        let rows: Vec<&str> = crate::modules::gameinput::mouse::CONTROLS.iter().map(|m| m.key).collect();
        for page in &PAGES {
            for a in page.actions {
                assert!(rows.contains(&a.control), "{} on {}: no row {}", a.what, page.name, a.control);
            }
        }
        for a in MORE.iter().chain(VEHICLES_KEYBOARD.iter()) {
            assert!(rows.contains(&a.control), "{}", a.control);
        }
    }

    #[test]
    fn every_word_of_the_pages_is_in_english() {
        for page in &PAGES {
            assert!(larp_core::i18n::lookup(page.name).is_some(), "{}", page.name);
            for a in page.actions {
                assert!(larp_core::i18n::lookup(a.what).is_some(), "{}", a.what);
            }
        }
        for a in MORE.iter().chain(VEHICLES_KEYBOARD.iter()) {
            assert!(larp_core::i18n::lookup(a.what).is_some(), "{}", a.what);
        }
    }

    #[test]
    fn jump_is_also_the_handbrake_and_the_parachute() {
        let jump = PAGES[0].actions.iter().find(|a| a.what == "keys.act.jump_climb").unwrap();
        let other: Vec<&str> = elsewhere("a", Some(jump), false).iter().map(|(_, a)| a.what).collect();
        assert_eq!(
            other,
            ["keys.act.block_dodge", "keys.act.handbrake", "keys.act.sprint", "keys.act.surface", "keys.act.open_parachute"]
        );
        // With keyboard driving the car's handbrake has its own key.
        let other: Vec<&str> = elsewhere("a", Some(jump), true).iter().map(|(_, a)| a.what).collect();
        assert_eq!(other, ["keys.act.block_dodge", "keys.act.sprint", "keys.act.surface", "keys.act.open_parachute"]);
    }
}
