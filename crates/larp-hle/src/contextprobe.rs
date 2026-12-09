//! Input-context probe (build 1.0.2.1; RVAs from the preferred base
//! `0x140000000`). Measurement only, off by default: `LARP_CONTEXT_PROBE=1`
//! logs which of the title's input contexts are on (a minigame, a menu, on
//! foot, in a vehicle), so a run's log says which context a puzzle uses and
//! which of its own actions (sticks and buttons) it reads.
//!
//! Three log-only detours, each placed only when the function's bytes are
//! build 1.0.2.1's (another build gets no hook and a warning):
//! - `0x19cfa60(rcx = out, edx, r8d = hash, r9d, [rsp+0x28] = ptr)`: asks
//!   for / looks up a context (takes the mapper's lock `0x14ab77b98`, calls
//!   `0x41ca020`, leaves through the unlock). Callers read a 4-byte result
//!   back from `out`.
//! - `0x1baf210(ecx = hash, edx, r8d, r9d, [rsp+0x28] = qword)`: switches
//!   the context by hash (keeps the last hash in `[0x1476cfb18]`).
//! - `0x41cb8e0` (no arguments): the input mapper's update, once a frame.
//!   Before the title's update the probe reads every slot's top context with
//!   the title's own `0x41cb7a0(out, user, slot)` under the mapper's lock
//!   (the title's recursive lock functions `0x4b40` / `0x4d9dab0`): the
//!   contexts the title's input uses this frame. Slot 0 holds
//!   `OnFoot`/`InVehicle`; menus and minigames sit in higher slots.
//!
//! Each detour calls the title's function with the title's arguments and
//! returns its value unchanged.
//!
//! Lines (all `context probe: ...`):
//! - the first [`FIRST_LINES`] calls of each distinct (function, hash) and a
//!   line when a function's hash changes (at most [`CHANGE_LINES_PER_WINDOW`]
//!   per ~5 s, the rest counted);
//! - `slot tops changed`: the slots' top contexts, when they change (same
//!   limit);
//! - `context details`: once per context, the first time it is on top of a
//!   slot: its group and its own actions by name, and for the stick
//!   minigames whether the title reads the stick's POSITION or its motion;
//! - a summary every ~5 s with the calls per context and the tops.
//!
//! Ported from `contextprobe.rs` of nicolasferreiraxn/larp (branch
//! `pr/native-kbm`, 55e8b87; GPL-3.0), cut to the log-only part: no menu
//! cursor, no key mapping, nothing sent to the title. The data files beside
//! this module come from the same branch (`keymap_context_actions.tsv`, the
//! action names of `inputnames.rs`).
//!
//! `LARP_PUZZLE_MOUSE=1` (off by default) places only the update detour and
//! uses the tops it reads: while a minigame that reads a stick's POSITION
//! is on top ([`auto_right_drag`], [`auto_left_drag`]), the mouse places
//! that stick without the drag key held.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

const PREFERRED: usize = 0x1_4000_0000;
/// The first 16 hex digits of build 1.0.2.1's BLAKE3 (as `crate::vehicle`).
const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";

/// Asks for / looks up a context: `(out, edx, hash, r9d, ptr)`.
const REQUEST: usize = 0x019c_fa60;
/// `push r15; push r14; push r12`: whole instructions, no branch or
/// RIP-relative operand, no branch into them.
const REQUEST_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x54];
/// `0x19cfa60..0x19cfacc`, the whole function up to its tail `jmp`.
const REQUEST_CODE: [u8; 0x6c] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x38, 0x4c, 0x8b, 0xa4,
    0x24, 0x90, 0x00, 0x00, 0x00, 0x4c, 0x8d, 0x3d, 0x1c, 0x81, 0x1a, 0x09, 0x49, 0x89, 0xce, 0x44,
    0x89, 0xce, 0x44, 0x89, 0xc7, 0x89, 0xd3, 0x4c, 0x89, 0xf9, 0xe8, 0xb1, 0x50, 0x63, 0xfe, 0x41,
    0x8a, 0x04, 0x24, 0x48, 0x8d, 0x4c, 0x24, 0x36, 0x89, 0xda, 0x41, 0x89, 0xf8, 0x41, 0x89, 0xf1,
    0x88, 0x01, 0x41, 0x8a, 0x44, 0x24, 0x01, 0x88, 0x41, 0x01, 0x48, 0x89, 0x4c, 0x24, 0x20, 0x4c,
    0x89, 0xf1, 0xe8, 0x69, 0xa5, 0x7f, 0x02, 0x4c, 0x89, 0xf9, 0x48, 0x83, 0xc4, 0x38, 0x5b, 0x5f,
    0x5e, 0x41, 0x5c, 0x41, 0x5e, 0x41, 0x5f, 0xe9, 0xe4, 0xdf, 0x3c, 0x03,
];
/// Switches the context by hash: `(hash, edx, r8d, r9d, qword)`.
const SWITCH: usize = 0x01ba_f210;
/// `push r15; push r14; push r13`: as above.
const SWITCH_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// `0x1baf210..0x1baf259`, up to `cmp esi, 0xf5a638b9` (`OnFoot`).
const SWITCH_CODE: [u8; 0x49] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xe8,
    0x02, 0x00, 0x00, 0x44, 0x89, 0xcb, 0x45, 0x89, 0xc7, 0x89, 0xd5, 0x89, 0xce, 0x45, 0x85, 0xc0,
    0x75, 0x13, 0x39, 0x35, 0xe0, 0x08, 0xb2, 0x05, 0x75, 0x0b, 0x89, 0x2d, 0xdc, 0x08, 0xb2, 0x05,
    0xe9, 0x39, 0x05, 0x00, 0x00, 0x48, 0x8b, 0x3d, 0xec, 0x7b, 0xfa, 0x08, 0x48, 0x8d, 0x4c, 0x24,
    0x60, 0x48, 0x89, 0xfa, 0xe8, 0x97, 0xf1, 0x1d, 0xff,
];
/// The last hash `SWITCH` kept, and the `edx` kept with it.
const SWITCH_CURRENT: usize = 0x076c_fb18;
const SWITCH_CURRENT_ARG: usize = 0x076c_fb1c;

/// The mapper's update (no arguments): the tick.
const TICK: usize = 0x041c_b8e0;
/// `push rsi; sub rsp, 0x20` (the next instruction is RIP-relative).
const TICK_PROLOGUE: [u8; 5] = [0x56, 0x48, 0x83, 0xec, 0x20];
const TICK_CODE: [u8; 0x20] = [
    0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x8d, 0x0d, 0xac, 0xc2, 0x9a, 0x06, 0xe8, 0x4f, 0x92, 0xe3,
    0xfb, 0xe8, 0x7a, 0x99, 0x23, 0xfd, 0xe8, 0xe5, 0x85, 0x74, 0xfd, 0xe8, 0x30, 0xfa, 0xff, 0xff,
];
/// The title's lock and unlock (`rcx` = the lock; recursive).
const LOCK: usize = 0x0000_4b40;
const LOCK_CODE: [u8; 0x10] = [
    0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x8b, 0x69, 0x1c, 0x48,
];
const UNLOCK: usize = 0x04d9_dab0;
const UNLOCK_CODE: [u8; 0x10] = [
    0x48, 0x8b, 0x01, 0xff, 0x49, 0x10, 0x75, 0x2a, 0x49, 0xb8, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff,
];
/// The mapper's lock (what `0x41c9310`, `0x19cfa60` and `0x41cb8e0` take).
const MAPPER_LOCK: usize = 0x0ab7_7b98;
/// A slot's top context (`rcx` = out, `edx` = user, `r8d` = slot).
const CONTEXT_TOP: usize = 0x041c_b7a0;
const CONTEXT_TOP_CODE: [u8; 0x20] = [
    0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x44, 0x89, 0xc3, 0x41, 0x89, 0xd0, 0x48, 0x89,
    0xce, 0x8b, 0x0d, 0x5d, 0xd0, 0x9a, 0x06, 0x8a, 0x15, 0x58, 0xeb, 0x9a, 0x06, 0x41, 0x89, 0xd9,
];
/// Slots made so far, and the user byte the slot functions take.
const CONTEXT_SLOTS: usize = 0x0ab7_8814;
const CONTEXT_USER: usize = 0x0ab7_a315;
/// The most slots read.
const MOST_SLOTS: u32 = 0x100;

/// Lines for the first calls of each distinct (function, hash).
const FIRST_LINES: u64 = 4;
/// Distinct (function, hash) pairs that get their first lines; later ones are only counted.
const MAX_PAIRS_LOGGED: usize = 512;
/// "Hash changed" and "tops changed" lines per summary window.
const CHANGE_LINES_PER_WINDOW: u64 = 32;
const SUMMARY_EVERY_US: u64 = 5_000_000;
/// Contexts listed per function in a summary (most called first).
const SUMMARY_TOP: usize = 24;
/// Action names listed per context in its details line.
const DETAIL_ACTIONS: usize = 48;

/// The stick minigames whose right-stick (or single-stick) axes the title
/// reads with the camera off, and how (`keymap_mouse_axes.tsv` of the same
/// branch): `position` = the stick's position (held where it is pushed),
/// `motion` = how far it moved.
const STICK_MINIGAMES: [(u32, &str); 5] = [
    (0xF4FD_C93B, "position (single stick: INPUT_LOCKPICK_SINGLE_STICK_LR/UD)"),
    (0xD8F9_E406, "position (two sticks: INPUT_LOCKPICK_RIGHT_LR/UD and the left stick)"),
    (0x479A_57FA, "motion (INPUT_LOCKPICK_RIGHT_LR/UD)"),
    (0x1A77_3CEE, "motion (INPUT_MINIGAME_ROTATE_RIGHT_STICK_X/Y)"),
    (0x243F_5354, "motion (INPUT_SCRIPT_RIGHT_AXIS_X/Y)"),
];

/// The title's context and action hash: joaat of the lower-case name.
pub(crate) const fn joaat(name: &str) -> u32 {
    let bytes = name.as_bytes();
    let mut h: u32 = 0;
    let mut i = 0;
    while i < bytes.len() {
        h = h.wrapping_add(bytes[i].to_ascii_lowercase() as u32);
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
        i += 1;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

// The immediates the study read at the call sites.
const _: () = assert!(joaat("OnFoot") == 0xf5a6_38b9);
const _: () = assert!(joaat("InVehicle") == 0x579f_fac8);
const _: () = assert!(joaat("InteractionLockOn") == 0xbf02_50a2);
const _: () = assert!(joaat("NoPlayerControl") == 0x250a_2665);

static WANTED: LazyLock<bool> =
    LazyLock::new(|| std::env::var("LARP_CONTEXT_PROBE").is_ok_and(|v| v.trim() == "1"));

/// Whether `LARP_CONTEXT_PROBE=1` (the probe asked for).
pub fn wanted() -> bool {
    *WANTED
}

/// `LARP_PUZZLE_MOUSE=1` (off by default): while a stick minigame of
/// [`AUTO_RIGHT_DRAG`] is on top of a slot, the mouse places the right stick
/// by itself (`crate::modules::gameinput::mouse`'s puzzle drag, as if
/// `right_stick_drag` were held). Needs the tick (the slots' tops), placed
/// for it even without the probe's lines.
static PUZZLE_MOUSE: LazyLock<bool> =
    LazyLock::new(|| std::env::var("LARP_PUZZLE_MOUSE").is_ok_and(|v| v.trim() == "1"));

/// The stick minigames that read the RIGHT stick's POSITION and nothing else
/// of the mouse (`keymap_default.tsv` of the same branch: `PAD_RX`/`PAD_RY`).
/// The single-stick lockpick (key copying, the door of a car theft) and the
/// two-stick lockpick inside the car (its left stick stays on the move keys).
const AUTO_RIGHT_DRAG: [u32; 2] = [0xF4FD_C93B, 0xD8F9_E406];

/// The stick minigames whose LEFT stick the mouse places (and nothing of the
/// right stick): the door lockpick, its two unnamed axes on `PAD_LX`/`PAD_LY`
/// (`keymap_default.tsv`) plus RT pressed again and again (the left mouse
/// button stays RT). Measured in a run: the stick must find an angle.
const AUTO_LEFT_DRAG: [u32; 1] = [0xE6D4_4067];

/// The context of [`AUTO_RIGHT_DRAG`] on top of a slot at the last tick (0: none).
static RIGHT_DRAG_CONTEXT: AtomicU32 = AtomicU32::new(0);
/// The context of [`AUTO_LEFT_DRAG`] on top of a slot at the last tick (0: none).
static LEFT_DRAG_CONTEXT: AtomicU32 = AtomicU32::new(0);

/// The mouse should place the right stick now (`LARP_PUZZLE_MOUSE=1` and a
/// minigame of [`AUTO_RIGHT_DRAG`] on).
pub fn auto_right_drag() -> bool {
    *PUZZLE_MOUSE && RIGHT_DRAG_CONTEXT.load(Ordering::Relaxed) != 0
}

/// The mouse should place the left stick now (`LARP_PUZZLE_MOUSE=1` and a
/// minigame of [`AUTO_LEFT_DRAG`] on).
pub fn auto_left_drag() -> bool {
    *PUZZLE_MOUSE && LEFT_DRAG_CONTEXT.load(Ordering::Relaxed) != 0
}

/// The first top that is one of `list` (0: none).
fn drag_context(tops: &[(u32, u32)], list: &[u32]) -> u32 {
    tops.iter().map(|&(_, h)| h).find(|h| list.contains(h)).unwrap_or(0)
}

/// The first top that is a minigame of [`AUTO_RIGHT_DRAG`] (0: none).
#[cfg(test)]
fn right_drag_context(tops: &[(u32, u32)]) -> u32 {
    drag_context(tops, &AUTO_RIGHT_DRAG)
}

// ---------------------------------------------------------------------------
// The contexts and actions (data files of the control data).
// ---------------------------------------------------------------------------

const CONTEXTS_TSV: &str = include_str!("contextprobe_contexts.tsv");
const ACTIONS_TXT: &str = include_str!("contextprobe_actions.txt");

#[derive(Debug, Default)]
struct ContextInfo {
    name: Option<&'static str>,
    group: Option<&'static str>,
    group_hash: u32,
    actions: Vec<u32>,
}

/// `hash \t name \t group hash \t group name \t actions` per line (`#`: a
/// comment). A line that does not parse is left out.
fn parse_contexts(text: &'static str) -> HashMap<u32, ContextInfo> {
    let mut map = HashMap::new();
    for line in text.lines() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&'static str> = line.split('\t').collect();
        let Some(Ok(hash)) = cols.first().map(|c| u32::from_str_radix(c.trim(), 16)) else {
            continue;
        };
        let text_of = |i: usize| cols.get(i).map(|c| c.trim()).filter(|c| !c.is_empty());
        let info = ContextInfo {
            name: text_of(1),
            group_hash: text_of(2).and_then(|g| u32::from_str_radix(g, 16).ok()).unwrap_or(0),
            group: text_of(3),
            actions: text_of(4)
                .map(|a| a.split(',').filter_map(|h| u32::from_str_radix(h.trim(), 16).ok()).collect())
                .unwrap_or_default(),
        };
        map.insert(hash, info);
    }
    map
}

fn parse_actions(text: &'static str) -> HashMap<u32, &'static str> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|name| (joaat(name), name))
        .collect()
}

static CONTEXTS: LazyLock<HashMap<u32, ContextInfo>> = LazyLock::new(|| parse_contexts(CONTEXTS_TSV));
static ACTIONS: LazyLock<HashMap<u32, &'static str>> = LazyLock::new(|| parse_actions(ACTIONS_TXT));

/// The context's name, `?` when the control data has the hash without a
/// name, `-` when the hash is not a context of it.
fn name_of(hash: u32) -> &'static str {
    match CONTEXTS.get(&hash) {
        Some(ContextInfo { name: Some(name), .. }) => name,
        Some(_) => "?",
        None => "-",
    }
}

fn label(hash: u32) -> String {
    format!("{}({hash:#010x})", name_of(hash))
}

fn action_label(hash: u32) -> String {
    ACTIONS.get(&hash).map_or_else(|| format!("{hash:#010x}"), |n| (*n).to_owned())
}

fn stick_mode(hash: u32) -> Option<&'static str> {
    STICK_MINIGAMES.iter().find(|&&(h, _)| h == hash).map(|&(_, m)| m)
}

/// The details line's fields of a context: group, own actions by name.
fn details(hash: u32) -> (String, String) {
    let Some(info) = CONTEXTS.get(&hash) else {
        return ("not a context of the control data".to_owned(), "none".to_owned());
    };
    let group = match (info.group, info.group_hash) {
        (_, 0) => "none".to_owned(),
        (Some(g), h) => format!("{g}({h:#010x})"),
        (None, h) => format!("?({h:#010x})"),
    };
    if info.actions.is_empty() {
        return (group, "none".to_owned());
    }
    let mut text = info
        .actions
        .iter()
        .take(DETAIL_ACTIONS)
        .map(|&a| action_label(a))
        .collect::<Vec<_>>()
        .join(" ");
    if info.actions.len() > DETAIL_ACTIONS {
        let _ = write!(text, " +{} more", info.actions.len() - DETAIL_ACTIONS);
    }
    (group, text)
}

// ---------------------------------------------------------------------------
// Counting and the summary.
// ---------------------------------------------------------------------------

static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_REQUEST: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SWITCH: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_TICK: AtomicUsize = AtomicUsize::new(0);
static TOPS_OK: AtomicBool = AtomicBool::new(false);
static NEXT_SUMMARY_US: AtomicU64 = AtomicU64::new(0);
static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Hooked {
    Request = 0,
    Switch = 1,
}

#[derive(Default)]
struct Counts {
    total: u64,
    window: u64,
}

#[derive(Default)]
struct State {
    counts: HashMap<(Hooked, u32), Counts>,
    /// Each function's hash on its previous call.
    last: [Option<u32>; 2],
    /// Lines of changes (hash or tops) in this window, and those not logged.
    changes_logged: u64,
    changes_not_logged: u64,
    /// The slots' tops at the last tick (`(slot, hash)`, lowest slot first).
    tops: Vec<(u32, u32)>,
    /// Tops changes in this window.
    tops_changes: u64,
    /// Contexts whose details line was written.
    detailed: HashSet<u32>,
}

/// A call that gets a line: its number for this (function, hash), and the
/// function's previous hash when it differs (`Some(None)`: the first call).
#[derive(Clone, Copy)]
struct Why {
    call: u64,
    changed_from: Option<Option<u32>>,
}

fn now_us() -> u64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_micros() as u64
}

fn image_size(base: usize) -> usize {
    // SAFETY: a mapped image keeps its headers.
    unsafe {
        let nt = base + ((base + 0x3c) as *const u32).read_unaligned() as usize;
        ((nt + 0x50) as *const u32).read_unaligned() as usize
    }
}

fn bytes_match(base: usize, rva: usize, expected: &[u8]) -> bool {
    if rva.saturating_add(expected.len()) > image_size(base) {
        return false;
    }
    // SAFETY: inside the mapped image, whose headers gave its size.
    unsafe { std::slice::from_raw_parts((base + rva) as *const u8, expected.len()) == expected }
}

/// A dword of the title's data (inside the image: checked at install).
fn read_u32(rva: usize) -> u32 {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return 0;
    }
    // SAFETY: an RVA inside the mapped image (checked against its size at install).
    unsafe { ((base + rva) as *const u32).read_unaligned() }
}

fn read_u8(rva: usize) -> u8 {
    let base = BASE.load(Ordering::Acquire);
    if base == 0 {
        return 0;
    }
    // SAFETY: as `read_u32`.
    unsafe { ((base + rva) as *const u8).read() }
}

/// Counts a call; says whether it gets a line.
fn note(state: &mut State, which: Hooked, hash: u32) -> Option<Why> {
    let pairs = state.counts.len();
    let known = state.counts.contains_key(&(which, hash));
    let counts = state.counts.entry((which, hash)).or_default();
    counts.total += 1;
    counts.window += 1;
    let call = counts.total;
    let previous = std::mem::replace(&mut state.last[which as usize], Some(hash));
    let changed_from = (previous != Some(hash)).then_some(previous);
    if call <= FIRST_LINES && (known || pairs < MAX_PAIRS_LOGGED) {
        return Some(Why { call, changed_from });
    }
    if changed_from.is_some() && take_change_line(state) {
        return Some(Why { call, changed_from });
    }
    None
}

/// One more change line in this window, if any is left.
fn take_change_line(state: &mut State) -> bool {
    if state.changes_logged < CHANGE_LINES_PER_WINDOW {
        state.changes_logged += 1;
        true
    } else {
        state.changes_not_logged += 1;
        false
    }
}

fn lock_state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn why_text(why: Why) -> String {
    match why.changed_from {
        None => format!("call {}", why.call),
        Some(None) => format!("call {}, first call of this function", why.call),
        Some(Some(from)) => format!("call {}, changed from {}", why.call, label(from)),
    }
}

fn hex_or_null<T: std::fmt::LowerHex>(value: Option<T>) -> String {
    value.map_or_else(|| "null".to_owned(), |v| format!("{v:#x}"))
}

/// `slot3=Name(0x...) slot19=...`, or `none`.
fn tops_text(tops: &[(u32, u32)]) -> String {
    if tops.is_empty() {
        return "none".to_owned();
    }
    tops.iter().map(|&(slot, hash)| format!("slot{slot}={}", label(hash))).collect::<Vec<_>>().join(" ")
}

/// `name(hash)=count ...`, most called first.
fn listing(counts: &mut [(u32, u64)]) -> String {
    if counts.is_empty() {
        return "none".to_owned();
    }
    counts.sort_unstable_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut text = String::new();
    for &(hash, count) in counts.iter().take(SUMMARY_TOP) {
        if !text.is_empty() {
            text.push(' ');
        }
        let _ = write!(text, "{}={count}", label(hash));
    }
    if counts.len() > SUMMARY_TOP {
        let _ = write!(text, " +{} more", counts.len() - SUMMARY_TOP);
    }
    text
}

fn maybe_summary() {
    let now = now_us();
    let next = NEXT_SUMMARY_US.load(Ordering::Relaxed);
    if next == 0 {
        let _ = NEXT_SUMMARY_US.compare_exchange(0, now + SUMMARY_EVERY_US, Ordering::Relaxed, Ordering::Relaxed);
        return;
    }
    if now < next
        || NEXT_SUMMARY_US
            .compare_exchange(next, now + SUMMARY_EVERY_US, Ordering::Relaxed, Ordering::Relaxed)
            .is_err()
    {
        return;
    }
    let (request, request_calls, switch, switch_calls, not_logged, tops, tops_changes) = {
        let mut state = lock_state();
        let mut per: [Vec<(u32, u64)>; 2] = [Vec::new(), Vec::new()];
        for (&(which, hash), counts) in state.counts.iter_mut() {
            if counts.window != 0 {
                per[which as usize].push((hash, counts.window));
                counts.window = 0;
            }
        }
        let not_logged = std::mem::take(&mut state.changes_not_logged);
        state.changes_logged = 0;
        let tops_changes = std::mem::take(&mut state.tops_changes);
        let [mut request, mut switch] = per;
        let request_calls = request.iter().map(|&(_, c)| c).sum::<u64>();
        let switch_calls = switch.iter().map(|&(_, c)| c).sum::<u64>();
        (
            listing(&mut request),
            request_calls,
            listing(&mut switch),
            switch_calls,
            not_logged,
            tops_text(&state.tops),
            tops_changes,
        )
    };
    tracing::info!(
        frame = larp_gpu::frame::current(),
        tops = %tops,
        tops_changes,
        request_calls,
        request = %request,
        switch_calls,
        switch = %switch,
        switch_current = %label(read_u32(SWITCH_CURRENT)),
        switch_current_edx = format_args!("{:#x}", read_u32(SWITCH_CURRENT_ARG)),
        change_lines_dropped = not_logged,
        "context probe: the last ~5 s (tops = each slot's top context at the mapper's update; 19cfa60 = request, 1baf210 = switch)"
    );
}

// ---------------------------------------------------------------------------
// The detours.
// ---------------------------------------------------------------------------

type RequestFn = unsafe extern "C" fn(*mut u8, u32, u32, u32, *const u8) -> u64;
type SwitchFn = unsafe extern "C" fn(u32, u32, u32, u32, u64) -> u64;
type VoidFn = unsafe extern "C" fn();
type LockFn = unsafe extern "C" fn(usize);
type ContextTopFn = unsafe extern "C" fn(*mut u32, u32, u32);

/// In place of `REQUEST`: the title's function, logged.
unsafe extern "C" fn probe_request(out: *mut u8, arg2: u32, hash: u32, arg4: u32, arg5: *const u8) -> u64 {
    // SAFETY: the title's function reads these two bytes itself (`mov al, [r12]`, `[r12 + 1]`).
    let arg5_bytes = (!arg5.is_null()).then(|| unsafe { [arg5.read(), arg5.add(1).read()] });
    let original = ORIGINAL_REQUEST.load(Ordering::Acquire);
    // SAFETY: the detour stored the copy before the hook could be reached;
    // the arguments are the title's own.
    let ret = unsafe { std::mem::transmute::<usize, RequestFn>(original)(out, arg2, hash, arg4, arg5) };
    let why = note(&mut lock_state(), Hooked::Request, hash);
    if let Some(why) = why {
        // SAFETY: the callers' 4-byte result slot (read back by them).
        let out_after = (!out.is_null()).then(|| unsafe { out.cast::<u32>().read_unaligned() });
        tracing::info!(
            hash = format_args!("{hash:#010x}"),
            name = name_of(hash),
            why = %why_text(why),
            frame = larp_gpu::frame::current(),
            out_after = %hex_or_null(out_after),
            arg2 = format_args!("{arg2:#x}"),
            arg4 = format_args!("{arg4:#x}"),
            arg5_bytes = %hex_or_null(arg5_bytes.map(u16::from_le_bytes)),
            "context probe: 19cfa60 (request) call"
        );
    }
    maybe_summary();
    ret
}

/// In place of `SWITCH`: the title's function, logged.
unsafe extern "C" fn probe_switch(hash: u32, arg2: u32, arg3: u32, arg4: u32, arg5: u64) -> u64 {
    let before = read_u32(SWITCH_CURRENT);
    let original = ORIGINAL_SWITCH.load(Ordering::Acquire);
    // SAFETY: as in `probe_request`.
    let ret = unsafe { std::mem::transmute::<usize, SwitchFn>(original)(hash, arg2, arg3, arg4, arg5) };
    let why = note(&mut lock_state(), Hooked::Switch, hash);
    if let Some(why) = why {
        tracing::info!(
            hash = format_args!("{hash:#010x}"),
            name = name_of(hash),
            why = %why_text(why),
            frame = larp_gpu::frame::current(),
            arg2 = format_args!("{arg2:#x}"),
            arg3 = format_args!("{arg3:#x}"),
            arg4 = format_args!("{arg4:#x}"),
            arg5 = format_args!("{arg5:#x}"),
            current_before = %label(before),
            current_after = %label(read_u32(SWITCH_CURRENT)),
            "context probe: 1baf210 (switch) call"
        );
    }
    maybe_summary();
    ret
}

/// Every slot's top context, the mapper's lock held (`(slot, hash)`, the
/// empty slots left out).
fn read_tops(base: usize) -> Vec<(u32, u32)> {
    // SAFETY: the title's functions (bytes compared at install).
    let (lock, unlock, top) = unsafe {
        (
            std::mem::transmute::<usize, LockFn>(base + LOCK),
            std::mem::transmute::<usize, LockFn>(base + UNLOCK),
            std::mem::transmute::<usize, ContextTopFn>(base + CONTEXT_TOP),
        )
    };
    // SAFETY: the title's recursive mapper lock, taken and given back on this
    // thread (the mapper's update takes it next).
    unsafe { lock(base + MAPPER_LOCK) };
    let slots = read_u32(CONTEXT_SLOTS).min(MOST_SLOTS);
    let user = u32::from(read_u8(CONTEXT_USER));
    let mut tops = Vec::new();
    for slot in 0..slots {
        let mut out = 0u32;
        // SAFETY: the title's function with its lock held, for a slot it made.
        unsafe { top(&mut out, user, slot) };
        if out != 0 {
            tops.push((slot, out));
        }
    }
    // SAFETY: as above.
    unsafe { unlock(base + MAPPER_LOCK) };
    tops
}

/// The puzzle mouse's contexts from the tops; their changes logged.
fn note_right_drag(tops: &[(u32, u32)]) {
    for (list, slot, stick) in [
        (&AUTO_RIGHT_DRAG[..], &RIGHT_DRAG_CONTEXT, "right"),
        (&AUTO_LEFT_DRAG[..], &LEFT_DRAG_CONTEXT, "left"),
    ] {
        let now = drag_context(tops, list);
        let was = slot.swap(now, Ordering::Relaxed);
        if was != now && *PUZZLE_MOUSE {
            tracing::info!(
                frame = larp_gpu::frame::current(),
                context = %label(if now != 0 { now } else { was }),
                stick,
                "puzzle mouse: {}",
                if now != 0 {
                    "a stick minigame is on: the mouse places that stick (no key held)"
                } else {
                    "the minigame is gone: the stick recenters, the mouse is the camera's again"
                }
            );
        }
    }
}

/// The tops' changes and the new contexts' details, logged.
fn note_tops(tops: Vec<(u32, u32)>) {
    if !*WANTED {
        return;
    }
    let frame = larp_gpu::frame::current();
    let mut lines: Vec<(u32, u32)> = Vec::new();
    let changed_line = {
        let mut state = lock_state();
        if state.tops == tops {
            return;
        }
        state.tops_changes += 1;
        for &(slot, hash) in &tops {
            if state.detailed.insert(hash) {
                lines.push((slot, hash));
            }
        }
        let logged = take_change_line(&mut state);
        let before = std::mem::replace(&mut state.tops, tops);
        logged.then(|| (tops_text(&before), tops_text(&state.tops)))
    };
    if let Some((before, now)) = changed_line {
        tracing::info!(frame, now = %now, before = %before, "context probe: slot tops changed");
    }
    for (slot, hash) in lines {
        let (group, actions) = details(hash);
        tracing::info!(
            frame,
            context = %label(hash),
            slot,
            group = %group,
            stick = stick_mode(hash).unwrap_or("-"),
            actions = %actions,
            "context probe: context details (first time on top of a slot; actions = its own actions in the control data)"
        );
    }
}

/// In place of `TICK`: the slots' tops, then the title's update.
unsafe extern "C" fn probe_tick() {
    let base = BASE.load(Ordering::Acquire);
    if base != 0 && TOPS_OK.load(Ordering::Relaxed) {
        let tops = read_tops(base);
        note_right_drag(&tops);
        note_tops(tops);
        if *WANTED {
            maybe_summary();
        }
    }
    let original = ORIGINAL_TICK.load(Ordering::Acquire);
    // SAFETY: the detour stored the copy before the hook could be reached.
    unsafe { std::mem::transmute::<usize, VoidFn>(original)() };
}

// ---------------------------------------------------------------------------
// Install.
// ---------------------------------------------------------------------------

/// Places the log-only detours when `LARP_CONTEXT_PROBE=1` and the image is
/// build 1.0.2.1 (its hash and each function's bytes).
///
/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !*WANTED && !*PUZZLE_MOUSE {
        return;
    }
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        tracing::warn!("context probe: not build 1.0.2.1: no hook");
        return;
    }
    let size = image_size(base);
    if SWITCH_CURRENT_ARG + 4 > size || CONTEXT_USER + 1 > size || MAPPER_LOCK + 0x20 > size {
        tracing::warn!("context probe: the image is too small for build 1.0.2.1: no hook");
        return;
    }
    BASE.store(base, Ordering::Release);
    let tops_checks: [(&str, usize, &[u8]); 4] = [
        ("41cb8e0 (mapper update)", TICK, &TICK_CODE),
        ("4b40 (lock)", LOCK, &LOCK_CODE),
        ("4d9dab0 (unlock)", UNLOCK, &UNLOCK_CODE),
        ("41cb7a0 (slot top)", CONTEXT_TOP, &CONTEXT_TOP_CODE),
    ];
    let tops_ok = match tops_checks.iter().find(|&&(_, rva, code)| !bytes_match(base, rva, code)) {
        Some(&(what, rva, _)) => {
            tracing::warn!(
                at = format_args!("{:#x}", PREFERRED + rva),
                function = what,
                "context probe: not build 1.0.2.1's code: the slots' tops are not read"
            );
            false
        }
        None => true,
    };
    TOPS_OK.store(tops_ok, Ordering::Relaxed);
    type Hook<'a> = (&'a str, usize, &'a [u8], &'a [u8], usize, &'a AtomicUsize);
    let mut hooks: Vec<Hook<'_>> = Vec::new();
    // The request and switch only log: placed for the probe alone.
    if *WANTED {
        hooks.push(("19cfa60 (request)", REQUEST, &REQUEST_CODE, &REQUEST_PROLOGUE, probe_request as *const () as usize, &ORIGINAL_REQUEST));
        hooks.push(("1baf210 (switch)", SWITCH, &SWITCH_CODE, &SWITCH_PROLOGUE, probe_switch as *const () as usize, &ORIGINAL_SWITCH));
    }
    if !tops_ok && *PUZZLE_MOUSE {
        tracing::warn!("puzzle mouse: the slots' tops cannot be read: the mouse does not take the puzzles by itself");
    }
    if tops_ok {
        hooks.push(("41cb8e0 (mapper update)", TICK, &TICK_CODE, &TICK_PROLOGUE, probe_tick as *const () as usize, &ORIGINAL_TICK));
    }
    for (what, rva, code, prologue, hook, original) in hooks {
        if !bytes_match(base, rva, code) {
            tracing::warn!(
                at = format_args!("{:#x}", PREFERRED + rva),
                function = what,
                "context probe: not build 1.0.2.1's code: no hook"
            );
            if rva == TICK {
                TOPS_OK.store(false, Ordering::Relaxed);
            }
            continue;
        }
        // SAFETY: the caller's promise; the prologue is whole instructions
        // without branches or RIP-relative operands, and no branch of the
        // function lands inside it.
        match unsafe { larp_loader::detour(base + rva, prologue, &[], hook, original) } {
            Ok(()) => tracing::info!(
                at = format_args!("{:#x}", PREFERRED + rva),
                function = what,
                contexts = CONTEXTS.len(),
                actions = ACTIONS.len(),
                probe_lines = *WANTED,
                puzzle_mouse = *PUZZLE_MOUSE,
                "context probe: hook placed (the title's value is returned unchanged)"
            ),
            Err(e) => {
                if rva == TICK {
                    TOPS_OK.store(false, Ordering::Relaxed);
                }
                tracing::warn!(function = what, error = %e, "context probe: hook not placed");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_contexts_file_parses_with_names_and_groups() {
        let map = &*CONTEXTS;
        assert!(map.len() > 400, "{}", map.len());
        assert_eq!(name_of(joaat("OnFoot")), "OnFoot");
        assert_eq!(name_of(joaat("InVehicle")), "InVehicle");
        assert_eq!(name_of(0x1234_5678), "-");
        let safe = map.get(&0xAD32_6389).expect("the Minigame context");
        assert_eq!(safe.group, Some("Minigame"));
        assert_eq!(safe.group_hash, 0x5920_67FD);
        assert!(!safe.actions.is_empty());
    }

    /// The names of the mouse-axes table are the stick minigames' own actions.
    #[test]
    fn stick_minigames_own_their_axes() {
        let owns = |ctx: u32, action: &str| CONTEXTS[&ctx].actions.contains(&joaat(action));
        assert!(owns(0xF4FD_C93B, "INPUT_LOCKPICK_SINGLE_STICK_LR"));
        assert!(owns(0xF4FD_C93B, "INPUT_LOCKPICK_SINGLE_STICK_UD"));
        assert!(owns(0xD8F9_E406, "INPUT_LOCKPICK_RIGHT_LR"));
        assert!(owns(0x479A_57FA, "INPUT_LOCKPICK_RIGHT_UD"));
        assert!(owns(0x1A77_3CEE, "INPUT_MINIGAME_ROTATE_RIGHT_STICK_X"));
        assert!(owns(0x243F_5354, "INPUT_SCRIPT_RIGHT_AXIS_Y"));
        for (hash, _) in STICK_MINIGAMES {
            assert!(CONTEXTS.contains_key(&hash), "{hash:#010x}");
        }
    }

    #[test]
    fn action_names_resolve_and_details_name_them() {
        assert!(ACTIONS.len() > 700, "{}", ACTIONS.len());
        assert_eq!(action_label(joaat("INPUT_LOCKPICK_SINGLE_STICK_LR")), "INPUT_LOCKPICK_SINGLE_STICK_LR");
        let (group, actions) = details(0xF4FD_C93B);
        assert!(group.contains("0xf37c6bae"), "{group}");
        assert!(actions.contains("INPUT_LOCKPICK_SINGLE_STICK_LR"), "{actions}");
        assert_eq!(details(0x1234_5678).1, "none");
    }

    #[test]
    fn first_calls_and_changes_get_lines_within_the_window() {
        let mut state = State::default();
        for call in 1..=FIRST_LINES {
            let why = note(&mut state, Hooked::Request, 1).expect("a first call");
            assert_eq!(why.call, call);
        }
        assert!(note(&mut state, Hooked::Request, 1).is_none());
        // A change of hash: a line, until the window's change lines run out.
        for i in 0..CHANGE_LINES_PER_WINDOW {
            state.counts.entry((Hooked::Request, 2)).or_default().total = FIRST_LINES;
            let hash = if i % 2 == 0 { 2 } else { 1 };
            assert!(note(&mut state, Hooked::Request, hash).is_some(), "change {i}");
        }
        assert!(note(&mut state, Hooked::Request, 2).is_none());
        assert_eq!(state.changes_not_logged, 1);
    }

    #[test]
    fn tops_text_lists_slots() {
        assert_eq!(tops_text(&[]), "none");
        let text = tops_text(&[(0, joaat("OnFoot")), (19, 0xF4FD_C93B)]);
        assert!(text.starts_with("slot0=OnFoot(0xf5a638b9) slot19="), "{text}");
    }

    /// The puzzle mouse follows the single-stick minigame on any slot, and
    /// only the minigames that read the right stick's position.
    #[test]
    fn the_right_drag_context_is_the_position_minigame() {
        let on_foot = (0, joaat("OnFoot"));
        assert_eq!(right_drag_context(&[on_foot]), 0);
        assert_eq!(right_drag_context(&[on_foot, (4, 0xF4FD_C93B)]), 0xF4FD_C93B);
        let in_vehicle = (0, joaat("InVehicle"));
        assert_eq!(right_drag_context(&[in_vehicle, (4, 0xD8F9_E406)]), 0xD8F9_E406);
        // Motion minigames stay out (another mapping).
        assert_eq!(right_drag_context(&[on_foot, (4, 0x1A77_3CEE)]), 0);
        for h in AUTO_RIGHT_DRAG {
            assert!(stick_mode(h).is_some_and(|m| m.starts_with("position")), "{h:#010x}");
        }
    }

    /// The door lockpick takes the left stick, and only it; its two axes are
    /// its own and the lists do not overlap.
    #[test]
    fn the_door_lockpick_takes_the_left_stick() {
        let tops = [(0, joaat("OnFoot")), (4, 0xE6D4_4067)];
        assert_eq!(drag_context(&tops, &AUTO_LEFT_DRAG), 0xE6D4_4067);
        assert_eq!(right_drag_context(&tops), 0);
        assert!(AUTO_LEFT_DRAG.iter().all(|h| !AUTO_RIGHT_DRAG.contains(h)));
        let own = &CONTEXTS[&0xE6D4_4067].actions;
        assert!(own.contains(&0x91B5_2A34) && own.contains(&0x2732_ADE4));
        assert!(own.contains(&joaat("INPUT_CONTEXT_RT")));
    }

    #[test]
    fn off_without_the_variable() {
        // The tests run without LARP_CONTEXT_PROBE: nothing is placed.
        if std::env::var("LARP_CONTEXT_PROBE").is_err() {
            assert!(!wanted());
        }
    }
}
