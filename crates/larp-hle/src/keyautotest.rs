//! Self-test of the keys inside the game, first part: the plan of a group
//! (`LARP_KEY_AUTOTEST=<group>`; off by default; build 1.0.2.1).
//!
//! A group is where the user puts the character (on foot in the open, in a
//! parked car, the map open, the pause menu, a confirmation window, or the
//! contexts on now). Its plan: for each binding of the key table
//! (`crate::keymap`, the keys in use) in the group, the key, the parameter it
//! reaches the mapper as, the value it gives the action (+1, -1, 0) and how
//! it must be pressed to fire the action: from the sequences of the title's
//! pad mapping of the action, read at the key table's compile (tap, hold N
//! ms, double press...). One press per key and way of pressing; the keys
//! whose actions open something (pause, map, wheels, leaving the car...) go
//! last; keys whose bindings include a harmful action (detonate, drop the
//! weapon, attack...) are counted apart.
//!
//! Once the keys are by action in the mapper, the plan is logged (a dry run:
//! nothing is pressed). Needs `LARP_NATIVE_KBM=1` and `LARP_NATIVE_KEYMAP=1`.

use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::keymap::{self, Binding};

/// The confirmation window's context (`0xD60D9673`).
const WARNING_CONTEXT: u32 = 0xd60d_9673;
/// Before the key: the actions already non-zero are noise (the time estimate).
const BASELINE_MS: u64 = 350;
/// After the last release (a tap's action fires on the release).
const SETTLE_MS: u64 = 700;
/// A tap's down time (the key stays down at least one device update).
const TAP_MS: u32 = 80;
/// A hold's time past the sequence's.
const HOLD_MARGIN_MS: u32 = 300;
/// An unknown "hold, then more" sequence.
const LONG_HOLD_MS: u32 = 600;
/// Actions a key must not trigger by surprise (counted apart in the plan).
const DANGEROUS: &[&str] = &[
    "INPUT_DETONATE",
    "INPUT_DROP_WEAPON",
    "INPUT_DROP_AMMO",
    // Firing (a wanted level). A punch or a grab in an empty place does
    // nothing (F and E stay in the test).
    "INPUT_ATTACK",
    "INPUT_ATTACK2",
    "INPUT_MELEE_GRAPPLE_ATTACK",
    "INPUT_VEH_ATTACK",
    "INPUT_VEH_ATTACK2",
    "INPUT_VEH_CAR_ATTACK",
    "INPUT_VEH_PASSENGER_ATTACK",
    "INPUT_VEH_FLY_ATTACK",
    "INPUT_VEH_BOAT_ATTACK",
    "INPUT_VEH_DRAFT_ATTACK",
    "INPUT_VEH_DROP_PROJECTILE",
    "INPUT_PARACHUTE_DETACH",
    "INPUT_MERCY_KILL",
    "INPUT_CARRIABLE_SUICIDE",
    "INPUT_HOGTIE",
    "INPUT_ARREST",
    "INPUT_INTERACT_LOCKON_ROB",
    "INPUT_THROW_GRENADE",
    "INPUT_QUIT",
    "INPUT_MINIGAME_QUIT",
    "INPUT_FRONTEND_DELETE",
    "INPUT_ENTER_CHEAT_CODE",
];

/// Actions that open or close something (the contexts change): their keys
/// go last.
const OPENERS: &[&str] = &[
    "INPUT_FRONTEND_PAUSE",
    "INPUT_FRONTEND_PAUSE_ALTERNATE",
    "INPUT_MAP",
    "INPUT_PLAYER_MENU",
    "INPUT_OPEN_WHEEL_MENU",
    "INPUT_OPEN_EMOTE_WHEEL",
    "INPUT_SELECT_ITEM_WHEEL",
    "INPUT_QUICK_USE_ITEM",
    "INPUT_CHARACTER_WHEEL",
    "INPUT_FRONTEND_PHOTO_MODE",
    "INPUT_FRONTEND_SOCIAL_CLUB",
    "INPUT_PHONE",
    "INPUT_ENTER",
    "INPUT_VEH_EXIT",
    "INPUT_COVER",
    "INPUT_FRONTEND_ACCEPT",
    "INPUT_FRONTEND_RDOWN",
    "INPUT_FRONTEND_CANCEL",
    "INPUT_FRONTEND_RRIGHT",
    "INPUT_FRONTEND_KEYMAPPING_CANCEL",
    "INPUT_GAME_MENU_ACCEPT",
    "INPUT_GAME_MENU_CANCEL",
    "INPUT_MAP_MENU_ACCEPT",
    "INPUT_MAP_MENU_CANCEL",
    "INPUT_MAP_MENU_SELECT",
    "INPUT_CELLPHONE_CANCEL",
    "INPUT_FEED_INTERACT",
    // The confirmation window's "Yes" and "No".
    "INPUT_FEED_MESSAGE_ACCEPT",
    "INPUT_FEED_MESSAGE_BACK",
];

// ---------------------------------------------------------------------------
// The groups (where the user puts the character).
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Group {
    OnFoot,
    Vehicle,
    Map,
    Menu,
    Warning,
    All,
    /// The bindings of the contexts on when F12 is pressed (rule R1,
    /// `crate::contextprobe::active_contexts`): any screen, a shop too.
    Now,
}

/// What the group `now` selects, read when the run starts.
#[derive(Default)]
struct Selection {
    active: Vec<u32>,
}

impl Selection {
    fn now(group: Group) -> Self {
        match group {
            Group::Now => Self {
                active: crate::contextprobe::active_contexts().unwrap_or_default(),
            },
            _ => Self::default(),
        }
    }

    /// The group takes this binding's `key`.
    fn wants(&self, group: Group, b: &Binding) -> bool {
        match group {
            Group::Now => self.active.iter().any(|&c| crate::inputrules::owns(c, b.action_hash)),
            _ => group.wants(b),
        }
    }
}

impl Group {
    fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "onfoot" => Some(Self::OnFoot),
            "vehicle" => Some(Self::Vehicle),
            "map" => Some(Self::Map),
            "menu" => Some(Self::Menu),
            "warning" => Some(Self::Warning),
            "all" => Some(Self::All),
            "now" => Some(Self::Now),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::OnFoot => "onfoot",
            Self::Vehicle => "vehicle",
            Self::Map => "map",
            Self::Menu => "menu",
            Self::Warning => "warning",
            Self::All => "all",
            Self::Now => "now",
        }
    }

    /// The table's bindings this group tests (by the table's group).
    fn wants(self, b: &Binding) -> bool {
        let has = |c: &str| b.group == c;
        match self {
            Self::OnFoot => has("OnFoot"),
            Self::Vehicle => has("InVehicle"),
            Self::Map => has("map"),
            Self::Menu => has("FrontendMenu") || has("GameMenu") || has("GameMenuMouse"),
            Self::Warning => b.own_contexts.contains(&WARNING_CONTEXT),
            Self::All => true,
            // Decided when the run starts ([`Selection`]).
            Self::Now => false,
        }
    }
}

static GROUP: LazyLock<Option<Group>> = LazyLock::new(|| {
    let v = std::env::var("LARP_KEY_AUTOTEST").ok()?;
    let v = v.trim();
    if v.is_empty() || v == "0" {
        return None;
    }
    let g = Group::parse(v);
    if g.is_none() {
        tracing::warn!(value = v, "autotest: LARP_KEY_AUTOTEST is not onfoot, vehicle, map, menu, warning, all or now: off");
    }
    g
});

/// `LARP_KEY_AUTOTEST=<group>` was asked for.
pub fn requested() -> bool {
    GROUP.is_some()
}

// ---------------------------------------------------------------------------
// How a key is pressed: from the sequences of the action's mappings.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum Press {
    /// Down a moment (one device update at least), then up.
    Tap,
    /// Down for the sequence's time plus a margin.
    Hold(u32),
    /// Down, up, down in one device update (the title's double press is
    /// within 99 ms: shorter than a frame here), then held `ms` (0 = a tap).
    Double(u32),
    /// `n` taps.
    Mash(u8),
    /// A tap, then down again held `ms`.
    TapHold(u32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Step {
    down: bool,
    /// Since the step before.
    after_ms: u32,
    /// May go in the same device update as the step before.
    same_update: bool,
}

impl Press {
    fn steps(self) -> Vec<Step> {
        let s = |down, after_ms, same_update| Step { down, after_ms, same_update };
        match self {
            Self::Tap => vec![s(true, 0, false), s(false, TAP_MS, false)],
            Self::Hold(ms) => vec![s(true, 0, false), s(false, ms + HOLD_MARGIN_MS, false)],
            Self::Double(ms) => vec![
                s(true, 0, false),
                s(false, 0, true),
                s(true, 0, true),
                s(false, if ms == 0 { TAP_MS } else { ms + HOLD_MARGIN_MS }, false),
            ],
            Self::Mash(n) => (0..n)
                .flat_map(|i| [s(true, if i == 0 { 0 } else { TAP_MS }, false), s(false, TAP_MS, false)])
                .collect(),
            Self::TapHold(ms) => vec![
                s(true, 0, false),
                s(false, TAP_MS, false),
                s(true, 0, false),
                s(false, ms + HOLD_MARGIN_MS, false),
            ],
        }
    }

    /// About how long the key is busy (to pick the cheapest of an action's
    /// sequences and to say how long the test takes).
    fn total_ms(self) -> u32 {
        self.steps().iter().map(|s| s.after_ms).sum()
    }

    fn label(self) -> String {
        match self {
            Self::Tap => "tap".to_owned(),
            Self::Hold(ms) => format!("hold {} ms", ms + HOLD_MARGIN_MS),
            Self::Double(0) => "double tap".to_owned(),
            Self::Double(ms) => format!("double tap and hold {} ms", ms + HOLD_MARGIN_MS),
            Self::Mash(n) => format!("{n} taps"),
            Self::TapHold(ms) => format!("tap and hold {} ms", ms + HOLD_MARGIN_MS),
        }
    }
}

/// The sequences of the title's control mappings: hash, how to press, what it is.
const SEQUENCES: &[(u32, Press, &str)] = &[
    (0x96d0_4da8, Press::Tap, "NONZERO"),
    (0xac1d_2ebd, Press::Tap, "NONZERO"),
    (0xc3c5_9df7, Press::Tap, "NONZERO"),
    (0x7a23_5616, Press::Tap, "PRESSED"),
    (0x672f_4642, Press::Tap, "PRESSED"),
    (0xd5aa_92c7, Press::Tap, "DOWN"),
    (0x43a6_47ae, Press::Tap, "RELEASED"),
    (0x5463_1318, Press::Tap, "RELEASED"),
    (0xe68a_4a98, Press::Tap, "weapon (threshold 0.8)"),
    (0x0f4e_4851, Press::Tap, "tap 600 ms"),
    (0x2061_b9e9, Press::Tap, "tap 1000 ms"),
    (0x33af_1186, Press::Tap, "tap 250 ms"),
    (0x4ef8_5216, Press::Tap, "tap 300 ms"),
    (0x643b_144a, Press::Tap, "tap 350 ms"),
    (0xac2f_cc52, Press::Tap, "tap 200 ms"),
    (0xf802_192c, Press::Tap, "tap 200 ms"),
    (0x3d83_2647, Press::Tap, "RELEASED -> PRESSED 132 ms -> RELEASED 132 ms"),
    (0xb5a8_e5e0, Press::Tap, "RELEASED -> PRESSED 132 ms -> RELEASED 132 ms"),
    (0x1f8c_af0e, Press::Hold(100), "hold 100 ms"),
    (0x64cb_29f8, Press::Hold(100), "hold 100 ms"),
    (0x3514_be4e, Press::Hold(150), "hold 150 ms"),
    (0x2cdb_8317, Press::Hold(200), "hold 200 ms"),
    (0x44a2_7fb3, Press::Hold(200), "hold 200 ms"),
    (0xa228_0bf7, Press::Hold(200), "hold 200 ms"),
    (0x8007_9af3, Press::Hold(250), "hold 250 ms"),
    (0x9c27_5d02, Press::Hold(250), "hold 250 ms"),
    (0x7cf7_dbba, Press::Hold(250), "DOWN 250 ms"),
    (0x8585_e370, Press::Hold(300), "hold 300 ms"),
    (0x8b9b_59fb, Press::Hold(300), "hold 300 ms"),
    (0xb84e_23a5, Press::Hold(300), "hold 300 ms"),
    (0xc3d1_55ca, Press::Hold(300), "hold 300 ms"),
    (0xbb28_6e83, Press::Hold(500), "hold 500 ms"),
    (0x2715_4641, Press::Hold(700), "hold 700 ms"),
    (0xff7a_7cb6, Press::Hold(1000), "DOWN 1000 ms"),
    (0xdf22_90a9, Press::Hold(225), "PRESSED -> DOWN 150 ms -> DOWN 75 ms"),
    (0x9bf6_9f5c, Press::Hold(320), "PRESSED 20 ms -> DOWN 150 ms -> DOWN 150 ms"),
    (0x54bd_588a, Press::Hold(480), "PRESSED -> DOWN 200 ms -> DOWN 200 ms -> DOWN 80 ms"),
    (0x63e2_5320, Press::Hold(500), "PRESSED -> DOWN 350 ms -> DOWN 150 ms"),
    (0x996b_3358, Press::Hold(725), "PRESSED -> DOWN 350 ms -> DOWN 300 ms -> DOWN 75 ms"),
    (0x1334_3b57, Press::Hold(LONG_HOLD_MS), "PRESSED -> DOWN 200 ms -> ?"),
    (0x254b_1c19, Press::Hold(LONG_HOLD_MS), "PRESSED -> DOWN -> ?"),
    (0x6735_d26f, Press::Hold(LONG_HOLD_MS), "PRESSED -> DOWN 250 ms -> ?"),
    (0x7403_d847, Press::Hold(LONG_HOLD_MS), "PRESSED -> DOWN 200 ms -> ?"),
    (0xfd26_1a5e, Press::Hold(700), "PRESSED+? -> DOWN+NONZERO 200 ms -> DOWN"),
    (0xfbe1_582a, Press::Double(0), "PRESSED+PRESSED 99 ms (double tap)"),
    (0x26f5_da58, Press::Double(LONG_HOLD_MS), "PRESSED+PRESSED 99 ms -> DOWN"),
    (0x4e32_8ea0, Press::Double(LONG_HOLD_MS), "PRESSED+PRESSED 99 ms -> DOWN"),
    (0x86c9_12c8, Press::Mash(5), "PRESSED x5 in 400 ms"),
    (0x45b4_af31, Press::TapHold(400), "DOWN+PRESSED -> RELEASED 150 ms -> DOWN"),
];

/// How to press for one sequence, and its name; `None`: a sequence the
/// table does not know, which no press is planned for (a tap could test a
/// hold, a double press or a mash the wrong way).
fn sequence(seq: u32) -> (Option<Press>, String) {
    SEQUENCES
        .iter()
        .find(|s| s.0 == seq)
        .map_or_else(|| (None, format!("unknown {seq:#010x}")), |s| (Some(s.1), s.2.to_owned()))
}

/// How to press for these sequences (the cheapest known one: each of the
/// action's mappings fires it), and their names; `None` when none is known:
/// the binding is not planned and not pressed.
fn press_of(seqs: &[u32]) -> (Option<Press>, String) {
    if seqs.is_empty() {
        return (Some(Press::Tap), "NONZERO (no sequence read)".to_owned());
    }
    let all: Vec<(Option<Press>, String)> = seqs.iter().map(|&s| sequence(s)).collect();
    let press = all.iter().filter_map(|a| a.0).min_by_key(|p| (p.total_ms(), *p));
    let names: Vec<String> = all.into_iter().map(|a| a.1).collect();
    (press, names.join("; "))
}

/// The value a row is planned with: the binding's, only when a press is
/// known for it (`None` counts it as unplanned).
fn planned_value(value: Option<i8>, press: Option<Press>) -> Option<i8> {
    press.and(value)
}

// ---------------------------------------------------------------------------
// The plan of a run.
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Row {
    b: Binding,
    /// The key sent (as typed).
    key: u32,
    /// As it reaches the mapper (Esc of the pause: 0xE8); `None` = no mapping.
    param: Option<u32>,
    /// The value the key gives the action (+1, -1, 0); `None` = not planned.
    value: Option<i8>,
    sequences: String,
}

struct Item {
    key: u32,
    press: Press,
    rows: Vec<usize>,
    opener: bool,
}

fn is_listed(list: &[&str], b: &Binding) -> bool {
    list.iter().any(|&n| n == b.action || n.eq_ignore_ascii_case(&b.action))
}

/// The rows and the presses for a group: one press per key and way of
/// pressing; the keys that open things last.
#[cfg(test)]
fn plan_rows(group: Group, all: &[Binding]) -> (Vec<Row>, Vec<Item>) {
    plan_rows_of(group, all, &Selection::default())
}

fn plan_rows_of(group: Group, all: &[Binding], sel: &Selection) -> (Vec<Row>, Vec<Item>) {
    let mut rows = Vec::new();
    for b in all {
        if !sel.wants(group, b) {
            continue;
        }
        for key in b.keys.iter().flatten().copied() {
            let planned = keymap::planned(&b.id);
            let (seqs, value) = match &planned {
                Some((s, v)) => (s.clone(), Some(*v)),
                None => (Vec::new(), None),
            };
            let (press, names) = press_of(&seqs);
            rows.push(Row {
                b: b.clone(),
                key,
                param: keymap::mapped_param(b, key),
                value: planned_value(value, press),
                sequences: names,
            });
        }
    }
    let mut items: Vec<Item> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        let seqs = keymap::planned(&r.b.id).map(|p| p.0).unwrap_or_default();
        // A binding with only unknown sequences is not pressed.
        let Some(press) = press_of(&seqs).0 else {
            continue;
        };
        match items.iter_mut().find(|it| it.key == r.key && it.press == press) {
            Some(it) => {
                it.rows.push(i);
                it.opener |= is_listed(OPENERS, &r.b);
            }
            None => items.push(Item {
                key: r.key,
                press,
                rows: vec![i],
                opener: is_listed(OPENERS, &r.b),
            }),
        }
    }
    items.sort_by_key(|it| (it.opener, it.key, it.press));
    (rows, items)
}

// ---------------------------------------------------------------------------
// The dry run.
// ---------------------------------------------------------------------------

/// The mapper's tick (`crate::nativekbm`, before the title's update): once
/// the keys are by action in the mapper, the group's plan is logged.
pub fn tick() {
    static LOGGED: AtomicBool = AtomicBool::new(false);
    let Some(group) = *GROUP else {
        return;
    };
    if LOGGED.load(Ordering::Relaxed) || !keymap::live() {
        return;
    }
    LOGGED.store(true, Ordering::Relaxed);
    let all = keymap::bindings();
    let (rows, items) = plan_rows_of(group, &all, &Selection::now(group));
    for r in &rows {
        tracing::debug!(
            binding = %r.b.id,
            key = %keymap::key_name(r.key),
            param = ?r.param,
            value = ?r.value,
            sequences = %r.sequences,
            "autotest: planned binding"
        );
    }
    for it in &items {
        let script: Vec<String> = it
            .press
            .steps()
            .iter()
            .map(|s| format!("{}+{}ms{}", if s.down { "down" } else { "up" }, s.after_ms, if s.same_update { "=" } else { "" }))
            .collect();
        tracing::debug!(
            key = %keymap::key_name(it.key),
            press = %it.press.label(),
            script = %script.join(" "),
            bindings = %it.rows.iter().map(|&r| rows[r].b.id.as_str()).collect::<Vec<_>>().join(","),
            opener = it.opener,
            "autotest: planned press"
        );
    }
    let seconds: u64 = items
        .iter()
        .map(|it| BASELINE_MS + u64::from(it.press.total_ms()) + SETTLE_MS + 150)
        .sum::<u64>()
        / 1000;
    tracing::info!(
        group = group.name(),
        bindings = rows.len(),
        presses = items.len(),
        openers = items.iter().filter(|it| it.opener).count(),
        harmful = items.iter().filter(|it| it.rows.iter().any(|&r| is_listed(DANGEROUS, &rows[r].b))).count(),
        unmapped = rows.iter().filter(|r| r.param.is_none()).count(),
        unplanned = rows.iter().filter(|r| r.value.is_none()).count(),
        about_s = seconds,
        "autotest: the group's plan (dry run: nothing is pressed)"
    );
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn groups_parse_and_name() {
        for g in ["onfoot", "vehicle", "map", "menu", "warning", "all", "now"] {
            assert_eq!(Group::parse(g).map(Group::name), Some(g));
        }
        assert_eq!(Group::parse(" Vehicle "), Some(Group::Vehicle));
        assert_eq!(Group::parse("x"), None);
    }

    #[test]
    fn sequences_are_listed_once() {
        let mut seen = HashSet::new();
        for s in SEQUENCES {
            assert!(seen.insert(s.0), "{:#x} twice", s.0);
        }
    }

    #[test]
    fn press_takes_the_cheapest_sequence() {
        assert_eq!(press_of(&[]).0, Some(Press::Tap));
        assert_eq!(press_of(&[0x3514_be4e]).0, Some(Press::Hold(150)));
        assert_eq!(press_of(&[0x3514_be4e, 0x96d0_4da8]).0, Some(Press::Tap));
        assert_eq!(press_of(&[0xfbe1_582a]).0, Some(Press::Double(0)));
    }

    /// An unknown sequence is never pressed as a tap: alone, the binding is
    /// not planned (no press, counted as unplanned).
    #[test]
    fn an_unknown_only_sequence_is_not_planned() {
        let (press, names) = press_of(&[0x1234_5678]);
        assert_eq!(press, None);
        assert!(names.starts_with("unknown 0x12345678"));
        assert_eq!(planned_value(Some(1), press), None);
    }

    /// With a known sequence beside an unknown one, the known one is pressed
    /// (each of the action's mappings fires it); the unknown is named.
    #[test]
    fn a_mixed_sequence_presses_the_known_one() {
        let (press, names) = press_of(&[0x1234_5678, 0x3514_be4e]);
        assert_eq!(press, Some(Press::Hold(150)));
        assert!(names.contains("unknown 0x12345678"));
        assert_eq!(planned_value(Some(-1), press), Some(-1));
        assert_eq!(planned_value(None, press), None);
    }

    #[test]
    fn steps_hold_long_enough() {
        assert_eq!(Press::Hold(150).total_ms(), 150 + HOLD_MARGIN_MS);
        let d = Press::Double(0).steps();
        assert_eq!(d.iter().filter(|s| s.down).count(), 2);
        assert!(d[1].same_update && d[2].same_update);
        assert_eq!(Press::Mash(5).steps().iter().filter(|s| s.down).count(), 5);
        // Every script ends with the key up.
        for p in [Press::Tap, Press::Hold(100), Press::Double(600), Press::Mash(3), Press::TapHold(400)] {
            assert!(!p.steps().last().unwrap().down);
        }
    }

    #[test]
    fn groups_cover_the_tables_keys() {
        let all = keymap::bindings();
        let with_key: Vec<&Binding> = all.iter().filter(|b| b.keys.iter().any(Option::is_some)).collect();
        assert!(with_key.iter().any(|b| Group::OnFoot.wants(b) && b.id == "INPUT_JUMP"));
        assert!(with_key.iter().any(|b| Group::Vehicle.wants(b) && b.id == "INPUT_VEH_ACCELERATE"));
        assert!(with_key.iter().any(|b| Group::Map.wants(b) && b.id == "INPUT_MAP_MENU_ACCEPT"));
        assert!(with_key.iter().any(|b| Group::Menu.wants(b) && b.id == "INPUT_FRONTEND_ACCEPT"));
        assert!(with_key.iter().any(|b| Group::Warning.wants(b) && b.id == "INPUT_FEED_MESSAGE_ACCEPT"));
        let (rows, items) = plan_rows(Group::All, &all);
        assert_eq!(rows.len(), with_key.iter().map(|b| b.keys.iter().flatten().count()).sum::<usize>());
        assert_eq!(items.iter().map(|i| i.rows.len()).sum::<usize>(), rows.len());
        // The keys that open things go last.
        let first_opener = items.iter().position(|i| i.opener).unwrap_or(items.len());
        assert!(items[first_opener..].iter().all(|i| i.opener));
    }

    /// `now` in a shop catalogue takes the shop's back (Esc and Backspace).
    #[test]
    fn now_selects_by_the_data() {
        use crate::inputrules::joaat;
        let all = keymap::bindings();
        let cancel = joaat("INPUT_GAME_MENU_CANCEL");
        let sel = Selection {
            active: vec![joaat("OnFoot"), joaat("NoPlayerControl"), joaat("ShopCatalogue")],
        };
        let (rows, _) = plan_rows_of(Group::Now, &all, &sel);
        let keys: Vec<u32> = rows.iter().filter(|r| r.b.action_hash == cancel).map(|r| r.key).collect();
        assert!(keys.contains(&keymap::KEY_ESCAPE) && keys.contains(&0x08), "{keys:x?}");
        assert!(!rows.iter().any(|r| r.b.id == "INPUT_JUMP"));
    }

    #[test]
    fn dangerous_and_openers_name_actions_of_the_table() {
        let all = keymap::bindings();
        let named = |n: &str| all.iter().any(|b| is_listed(&[n], b));
        for n in ["INPUT_DETONATE", "INPUT_DROP_WEAPON", "INPUT_ATTACK", "INPUT_VEH_ATTACK"] {
            assert!(DANGEROUS.contains(&n) && named(n), "{n}");
        }
        for n in ["INPUT_MAP", "INPUT_FRONTEND_PAUSE", "INPUT_VEH_EXIT", "INPUT_FEED_MESSAGE_ACCEPT"] {
            assert!(OPENERS.contains(&n) && named(n), "{n}");
        }
    }
}
