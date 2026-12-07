//! Live UI tracer (build 1.0.2.1; RVAs from the preferred base
//! `0x140000000`). Measurement only, off by default: `LARP_UI_TRACE=1`.
//!
//! Why: two mouse fixes deduced from the binary failed in the game. This
//! records what the title itself does while the menus are driven with the
//! pad (message, receiver, order, result, caller), so the mouse can replay
//! the same path instead of guessing it.
//!
//! Read from the 1.0.2.1 binary for this module (static analysis):
//! - The screen's input context (vtable `0x619e180`, built by `0x58696b0`;
//!   its event handler `0x583f9b0` is slot 4) owns the input message
//!   dispatch: `0x22beda0(ctx, msg)` is called for every message whose type
//!   is the input message base (`0x1b15260`, type `[0x6969740]`). It walks the
//!   context's layer stack (`+0x60` entries, `+0x5c` count; an entry is
//!   `key + 8`, the key being the layer widget's name hash): the top layer's
//!   lists (`0x22bee30`: `+0x1c/+0x20`, `+0x0c/+0x10`, then `+0x2c/+0x30` for
//!   the message class of `0x2a4f070`), lower layers by `0x22beea0`, and an
//!   unhandled message goes to `0x22beed0` (Accept/Back/... of the context).
//! - Each list `{count, items[16 B]}` is walked by `0x22bf000`, which gives
//!   every item to `0x22bf0f0(item, msg)`: item `{obj, u8 kind}`; kind 0 is
//!   a behaviour, `0x235b8e0` jumps to its slot 21 (`vt+0xa8`, the message
//!   handler) when `+0x3c` (on) is 1, else slot 22; kind 1 an object whose
//!   slot 21 is called when its `+0x3c` is 1 (`0x2a84130`). Result 0 (not
//!   for me), 1, 2 (taken). This is the "message X to behaviour Y" point.
//! - Behaviours: `+0x30` widget holder (widget `[holder + 0x10]`, `0x530dc70`),
//!   `+0x38` name hash [I], `+0x3c` on.
//!   Widgets: `+0x70` parent, `+0x134` name hash (the widget path of
//!   `0x50c330`). Class: the getter the object's IsA calls (slot 3 for
//!   behaviours and widgets, slot 1/0 for messages) reads the class type id,
//!   whose first u32 is joaat(class name) as written.
//!
//! How: entry hooks (`larp_loader::callhook::hook_entry`) on the functions of
//! [`POINTS`], each placed only when the function's first bytes are 1.0.2.1's
//! (compared through `crate::memcheck`; one whose entry another module has
//! detoured is left out, with a warning). With the recording off a hook only
//! tests a flag. With it on, the hook writes an "in" line (arguments, the
//! objects they point at, the caller) and takes the function's return
//! (`callhook::after_stub`) to write an "out" line (the result). Nothing in
//! the title is written but the hooked entries; no title function is
//! called; every read of title memory goes through `crate::memcheck`.
//!
//! F11 (polled by the UI's per-frame update `0x31f560`, the game window in
//! front) turns the recording on and off. Lines go to
//! `<LARP_DATA_DIR or %LOCALAPPDATA%\larp\data>\ui-trace-<local date>.log`
//! (JSON, one object a line, appended); the normal log gets
//! `ui trace: recording on/off` and a summary.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Instant;

use larp_loader::callhook::{self, Before, Regs};

use crate::memcheck;

const PREFERRED: usize = 0x1_4000_0000;

/// What a hooked function is, for what its lines carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    /// The UI's per-frame update: F11 (no line of its own).
    Frame,
    Dispatch,
    Deliver,
    /// A behaviour's message handler (slot 21): `(behaviour, message)`.
    Handler,
    ActivateSel,
    Activate,
}

/// One hooked function: its name in the lines, RVA, the bytes of 1.0.2.1
/// compared before the hook (whole instructions, no `gs:` access), how many
/// of them the entry hook displaces (whole instructions, 5 or more).
struct Point {
    name: &'static str,
    rva: usize,
    check: &'static [u8],
    prologue: usize,
    what: What,
}

const fn p(name: &'static str, rva: usize, check: &'static [u8], prologue: usize, what: What) -> Point {
    Point { name, rva, check, prologue, what }
}

/// The hooked functions (bytes read from the 1.0.2.1 executable).
const POINTS: [Point; 13] = [
    // push r14; push rsi; push rdi; push rbx; sub rsp, 0x28; mov rsi, [rip+..]
    p("frame", 0x031_f560, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x28, 0x48, 0x8b, 0x35, 0xa0, 0x58, 0xb0, 0x09], 5, What::Frame),
    p("dispatch", 0x22b_eda0, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x8b, 0x41, 0x5c, 0x48, 0x89, 0xd6, 0x48, 0x89, 0xcf], 7, What::Dispatch),
    p("deliver", 0x22b_f0f0, &[0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xd6, 0x48, 0x89, 0xcf], 6, What::Deliver),
    p("selectable.msg", 0x232_c680, &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x98, 0x00, 0x00, 0x00], 5, What::Handler),
    p("hotkey.msg", 0x233_1730, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53], 6, What::Handler),
    p("mapcursor.msg", 0x232_36e0, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53], 6, What::Handler),
    p("handler_2350ba0.msg", 0x235_0ba0, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x50, 0x48, 0x8d, 0x5c, 0x24, 0x44, 0x48, 0x89, 0xce], 7, What::Handler),
    p("adjustable.msg", 0x233_2a60, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x89, 0xcf, 0x48, 0x89, 0xd6], 7, What::Handler),
    p("tabselectable.msg", 0x232_9b40, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec, 0x98, 0x00, 0x00, 0x00], 6, What::Handler),
    p("tabcontrol.msg", 0x232_aa60, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x89, 0xcf, 0x8a, 0x89, 0xd1, 0x02, 0x00, 0x00], 7, What::Handler),
    p("secondaryscroll.msg", 0x232_d0d0, &[0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x38, 0x48, 0x8b, 0x02], 5, What::Handler),
    p("selectable.activate", 0x232_cc00, &[0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xcf, 0x48, 0x8b, 0x49, 0x30, 0x89, 0xd6], 7, What::ActivateSel),
    p("activate", 0x232_9e60, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28], 6, What::Activate),
];
const N: usize = POINTS.len();
const FRAME: usize = 0;

/// One routine per point (the entry thunk passes only the registers).
unsafe extern "C" fn before<const I: usize>(regs: *mut Regs) {
    // SAFETY: the thunk's saved registers, as `entered` expects.
    unsafe { entered(I, regs) }
}

const BEFORES: [Before; N] = [
    before::<0>, before::<1>, before::<2>, before::<3>, before::<4>, before::<5>, before::<6>, before::<7>,
    before::<8>, before::<9>, before::<10>, before::<11>, before::<12>,
];

// Fields read (see the module's notes).
const BEH_HOLDER: usize = 0x30;
const BEH_NAME: usize = 0x38;
const BEH_ON: usize = 0x3c;
const HOLDER_WIDGET: usize = 0x10;
const WIDGET_PARENT: usize = 0x70;
const WIDGET_NAME: usize = 0x134;
const CTX_ROOT: usize = 0x10;
const CTX_DEPTH: usize = 0x5c;
const CTX_STACK: usize = 0x60;
const ITEM_KIND: usize = 0x8;

/// Widget path depth, layer keys per dispatch line.
const PATH_DEPTH: usize = 12;
const LAYERS_SHOWN: usize = 6;
/// F11 is polled at most this often (µs).
const POLL_EVERY_US: u64 = 30_000;
const FLUSH_EVERY_US: u64 = 1_000_000;
const VK_F11: i32 = 0x7a;

static ON: LazyLock<bool> = LazyLock::new(|| larp_core::switch::on("LARP_UI_TRACE"));
static RECORDING: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
static IMAGE_END: AtomicUsize = AtomicUsize::new(0);
static TEXT_START: AtomicUsize = AtomicUsize::new(0);
static TEXT_END: AtomicUsize = AtomicUsize::new(0);
static AFTER: AtomicUsize = AtomicUsize::new(0);
static SEQ: AtomicU64 = AtomicU64::new(0);
static LINES: AtomicU64 = AtomicU64::new(0);
static COUNTS: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
static SEGMENT: AtomicU64 = AtomicU64::new(0);
static LAST_POLL_US: AtomicU64 = AtomicU64::new(0);
static LAST_FLUSH_US: AtomicU64 = AtomicU64::new(0);
static F11_DOWN: AtomicBool = AtomicBool::new(false);
static WRITER: Mutex<Option<(std::io::BufWriter<std::fs::File>, PathBuf)>> = Mutex::new(None);
/// Vtable -> class hash (0: none found).
static CLASSES: LazyLock<Mutex<HashMap<usize, u32>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// A call under way whose return this thread took.
struct Pending {
    ret: u64,
    point: usize,
    seq: u64,
}

thread_local! {
    static PENDING: RefCell<Vec<Pending>> = const { RefCell::new(Vec::new()) };
}

fn now_us() -> u64 {
    static START: LazyLock<Instant> = LazyLock::new(Instant::now);
    START.elapsed().as_micros() as u64
}

// ---------------------------------------------------------------------------
// Reads (all through `crate::memcheck`).
// ---------------------------------------------------------------------------

/// # Safety
/// `at` is the title's memory (its image, heaps or stacks), as `crate::memcheck::read`
/// requires.
unsafe fn rd<T: memcheck::Plain>(at: usize) -> Option<T> {
    // SAFETY: the caller's contract, forwarded.
    unsafe {
        if at < 0x1_0000 || (at as u64) >> 47 != 0 {
            return None;
        }
        memcheck::read::<T>(at)
    }
}

/// # Safety
/// as [`rd`]: `at` is the title's memory.
unsafe fn rd_ptr(at: usize) -> Option<usize> {
    // SAFETY: the caller's contract, forwarded.
    unsafe {
        rd::<u64>(at).map(|v| v as usize).filter(|&v| v >= 0x1_0000 && (v as u64) >> 47 == 0)
    }
}

fn in_image(at: usize) -> bool {
    let base = BASE.load(Ordering::Relaxed);
    base != 0 && at >= base && at < IMAGE_END.load(Ordering::Relaxed)
}

fn in_text(at: usize) -> bool {
    at >= TEXT_START.load(Ordering::Relaxed) && at < TEXT_END.load(Ordering::Relaxed)
}

fn rva(at: usize) -> usize {
    at.wrapping_sub(BASE.load(Ordering::Relaxed))
}

/// The target of the first `call rel32` in `code` (at address `at`).
fn first_call(code: &[u8], at: usize) -> Option<usize> {
    (0..code.len().saturating_sub(4)).find_map(|i| {
        (code[i] == 0xe8).then(|| {
            let rel = i32::from_le_bytes([code[i + 1], code[i + 2], code[i + 3], code[i + 4]]);
            (at + i + 5).wrapping_add_signed(rel as isize)
        })
    })
}

/// What a type getter at `at` gives: `mov eax, [rip+d]; mov [rcx], eax; ret`
/// (the address of the type id) or `mov dword [rcx], imm32; ret` (the id).
#[derive(Debug, PartialEq, Eq)]
enum Getter {
    Global(usize),
    Immediate(u32),
}

fn getter(code: &[u8], at: usize) -> Option<Getter> {
    if code.len() >= 9 && code[0] == 0x8b && code[1] == 0x05 && code[6..9] == [0x89, 0x01, 0xc3] {
        let d = i32::from_le_bytes([code[2], code[3], code[4], code[5]]);
        return Some(Getter::Global((at + 6).wrapping_add_signed(d as isize)));
    }
    if code.len() >= 7 && code[0] == 0xc7 && code[1] == 0x01 && code[6] == 0xc3 {
        return Some(Getter::Immediate(u32::from_le_bytes([code[2], code[3], code[4], code[5]])));
    }
    None
}

/// The class hash of an object: the getter its IsA/type slot calls.
/// `message` tries slots 1 and 0 (messages and events), else 3 and 0
/// (behaviours and widgets). Cached per vtable.
/// # Safety
/// `obj` is the title's memory: a hooked call's argument or a pointer read from one.
unsafe fn class_of(obj: usize, message: bool) -> Option<(usize, u32)> {
    // SAFETY: the caller's contract (title memory).
    unsafe {
        let vt = rd_ptr(obj)?;
        if !in_image(vt) {
            return None;
        }
        if let Some(&h) = CLASSES.lock().unwrap_or_else(|e| e.into_inner()).get(&vt) {
            return (h != 0).then_some((vt, h));
        }
        let slots: &[usize] = if message { &[1, 0] } else { &[3, 0, 1] };
        let mut found = 0u32;
        for &slot in slots {
            let Some(f) = rd_ptr(vt + slot * 8).filter(|&f| in_text(f)) else { continue };
            let mut code = [0u8; 40];
            if !memcheck::read_bytes(f, &mut code) {
                continue;
            }
            let Some(g) = first_call(&code, f).filter(|&g| in_text(g)) else { continue };
            let mut gcode = [0u8; 9];
            if !memcheck::read_bytes(g, &mut gcode) {
                continue;
            }
            let hash = match getter(&gcode, g) {
                Some(Getter::Global(at)) if in_image(at) => rd::<u32>(at),
                Some(Getter::Immediate(v)) => Some(v),
                _ => None,
            };
            if let Some(h) = hash.filter(|&h| h != 0) {
                found = h;
                break;
            }
        }
        CLASSES.lock().unwrap_or_else(|e| e.into_inner()).insert(vt, found);
        (found != 0).then_some((vt, found))
    }
}

/// # Safety
/// `obj` is the title's memory: a hooked call's argument or a pointer read from one.
unsafe fn class_json(j: &mut String, obj: usize, message: bool) -> Option<u32> {
    // SAFETY: the caller's contract (title memory).
    unsafe {
        match class_of(obj, message) {
            Some((vt, h)) => {
                let _ = write!(j, ",\"vt\":\"{:x}\",\"cls\":\"{}\"", rva(vt), cls_name(h));
                Some(h)
            }
            None => {
                if let Some(vt) = rd_ptr(obj) {
                    let _ = write!(j, ",\"vt\":\"{:x}\"", rva(vt));
                }
                None
            }
        }
    }
}

fn cls_name(h: u32) -> String {
    format!("0x{h:08x}")
}

/// A widget's path of name hashes, leaf first.
/// # Safety
/// `widget` is the title's memory: a hooked call's argument or a pointer read from one.
unsafe fn widget_path(widget: usize) -> Vec<u32> {
    // SAFETY: the caller's contract (title memory).
    unsafe {
        let mut path = Vec::new();
        let mut w = widget;
        for _ in 0..PATH_DEPTH {
            let Some(name) = rd::<u32>(w + WIDGET_NAME) else { break };
            path.push(name);
            match rd_ptr(w + WIDGET_PARENT) {
                Some(parent) if parent != w => w = parent,
                _ => break,
            }
        }
        path
    }
}

/// # Safety
/// `widget` is the title's memory: a hooked call's argument or a pointer read from one.
unsafe fn widget_json(widget: usize) -> String {
    // SAFETY: the caller's contract (title memory).
    unsafe {
        let mut j = format!("{{\"p\":\"{widget:#x}\"");
        class_json(&mut j, widget, false);
        let path: Vec<String> = widget_path(widget).iter().map(|h| format!("\"{h:08x}\"")).collect();
        let _ = write!(j, ",\"path\":[{}]}}", path.join(","));
        j
    }
}

/// # Safety
/// `beh` is the title's memory: a hooked call's argument or a pointer read from one.
unsafe fn behaviour_widget(beh: usize) -> Option<usize> {
    // SAFETY: the caller's contract (title memory).
    unsafe {
        rd_ptr(beh + BEH_HOLDER).and_then(|holder| rd_ptr(holder + HOLDER_WIDGET))
    }
}

/// A behaviour: class, name hash, on, its widget.
/// # Safety
/// `beh` is the title's memory: a hooked call's argument or a pointer read from one.
unsafe fn behaviour_json(beh: usize) -> String {
    // SAFETY: the caller's contract (title memory).
    unsafe {
        let mut j = format!("{{\"p\":\"{beh:#x}\"");
        class_json(&mut j, beh, false);
        if let Some(name) = rd::<u32>(beh + BEH_NAME) {
            let _ = write!(j, ",\"nm\":\"{name:08x}\"");
        }
        if let Some(on) = rd::<u8>(beh + BEH_ON) {
            let _ = write!(j, ",\"on\":{on}");
        }
        if let Some(w) = behaviour_widget(beh) {
            let _ = write!(j, ",\"w\":{}", widget_json(w));
        }
        j.push('}');
        j
    }
}

/// A message: class (type), its first bytes after the vtable.
/// # Safety
/// `msg` is the title's memory: a hooked call's argument or a pointer read from one.
unsafe fn message_json(msg: usize) -> String {
    // SAFETY: the caller's contract (title memory).
    unsafe {
        let mut j = format!("{{\"p\":\"{msg:#x}\"");
        class_json(&mut j, msg, true);
        let mut b = [0u8; 24];
        if memcheck::read_bytes(msg + 8, &mut b) {
            let _ = write!(j, ",\"b\":\"{}\"", hex(&b));
        }
        j.push('}');
        j
    }
}

/// Any object: class and `+0x3c`.
/// # Safety
/// `obj` is the title's memory: a hooked call's argument or a pointer read from one.
unsafe fn object_json(obj: usize) -> String {
    // SAFETY: the caller's contract (title memory).
    unsafe {
        let mut j = format!("{{\"p\":\"{obj:#x}\"");
        class_json(&mut j, obj, false);
        if let Some(on) = rd::<u8>(obj + BEH_ON) {
            let _ = write!(j, ",\"on\":{on}");
        }
        j.push('}');
        j
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().fold(String::with_capacity(b.len() * 2), |mut s, x| {
        let _ = write!(s, "{x:02x}");
        s
    })
}

// ---------------------------------------------------------------------------
// The caller.
// ---------------------------------------------------------------------------

/// The caller: the return address of this call (when the return is our
/// stub, the real one this thread keeps).
fn callers(ret: u64, outer: &[u64]) -> Vec<usize> {
    let stub = AFTER.load(Ordering::Relaxed) as u64;
    let ret = if ret == stub { outer.last().copied().unwrap_or(0) } else { ret } as usize;
    if in_text(ret) { vec![rva(ret)] } else { Vec::new() }
}

// ---------------------------------------------------------------------------
// The lines.
// ---------------------------------------------------------------------------

fn tid() -> u32 {
    // SAFETY: no arguments.
    unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() }
}

fn write_line(line: &str) {
    let mut w = WRITER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((file, _)) = w.as_mut() {
        let _ = file.write_all(line.as_bytes());
        let _ = file.write_all(b"\n");
        LINES.fetch_add(1, Ordering::Relaxed);
    }
}

/// The fields of an "in" line.
/// # Safety
/// `regs` are the arguments of a hooked title call: the objects it was handed are the title's,
/// the rest are plain values that are only read when they point into title objects.
unsafe fn enter_fields(what: What, regs: &Regs) -> String {
    // SAFETY: the caller's contract: the hooked call's arguments are the title's objects.
    unsafe {
        let (rcx, rdx, r8) = (regs.rcx as usize, regs.rdx as usize, regs.r8);
        let mut j = String::new();
        match what {
            What::Frame => {}
            What::Dispatch => {
                let depth = rd::<u32>(rcx + CTX_DEPTH).unwrap_or(0);
                let _ = write!(j, ",\"ctx\":{}", object_json(rcx));
                if let Some(root) = rd_ptr(rcx + CTX_ROOT) {
                    let _ = write!(j, ",\"root\":{}", widget_json(root));
                }
                let mut layers = Vec::new();
                if let Some(stack) = rd_ptr(rcx + CTX_STACK) {
                    for k in (0..depth.min(64) as usize).rev().take(LAYERS_SHOWN) {
                        if let Some(e) = rd_ptr(stack + k * 8) {
                            layers.push(rd::<u32>(e - 8).map_or("null".to_string(), |h| format!("\"{h:08x}\"")));
                        }
                    }
                }
                let _ = write!(j, ",\"depth\":{depth},\"layers\":[{}],\"msg\":{}", layers.join(","), message_json(rdx));
            }
            What::Deliver => {
                let kind = rd::<u8>(rcx + ITEM_KIND).unwrap_or(0xff);
                let obj = rd_ptr(rcx).unwrap_or(0);
                let _ = write!(j, ",\"kind\":{kind}");
                if obj != 0 {
                    let _ = write!(j, ",\"obj\":{}", if kind == 0 { behaviour_json(obj) } else { object_json(obj) });
                }
                let _ = write!(j, ",\"msg\":\"{rdx:#x}\"");
                if let Some((_, h)) = class_of(rdx, true) {
                    let _ = write!(j, ",\"type\":\"{}\"", cls_name(h));
                }
            }
            What::Handler => {
                let _ = write!(j, ",\"beh\":{},\"msg\":{}", behaviour_json(rcx), message_json(rdx));
                if let Some(w) = rd::<u64>(rcx + 0x98) {
                    let _ = write!(j, ",\"wants\":\"{w:#x}\"");
                }
            }
            What::ActivateSel => {
                let _ = write!(j, ",\"beh\":{},\"flags\":\"{:#x}\"", behaviour_json(rcx), regs.rdx as u32);
            }
            What::Activate => {
                let ev = rd::<u32>(rcx + 0x78).unwrap_or(0);
                let ops: Vec<String> = [0x60, 0x68, 0x70]
                    .iter()
                    .map(|&o| format!("\"{:#x}\"", rd::<u64>(rcx + o).unwrap_or(0)))
                    .collect();
                let _ = write!(
                    j,
                    ",\"beh\":{},\"rdx\":\"{rdx:#x}\",\"flags\":\"{:#x}\",\"event\":\"{ev:08x}\",\"ops\":[{}]",
                    behaviour_json(rcx),
                    r8 as u32,
                    ops.join(",")
                );
            }
        }
        j
    }
}

/// The fields of an "out" line: the result.
fn return_fields(what: What, rax: u64) -> String {
    match what {
        What::Dispatch => format!(",\"r\":{}", rax as u8),
        What::Deliver | What::Handler | What::ActivateSel | What::Activate => format!(",\"r\":{}", rax as u32),
        What::Frame => format!(",\"rax\":\"{rax:#x}\""),
    }
}

/// A hooked function was entered (`callhook`'s routine).
///
/// # Safety
/// `regs` is the block `callhook`'s thunk saved, on the caller's stack.
unsafe fn entered(point: usize, regs: *mut Regs) {
    if point == FRAME {
        frame_tick();
        return;
    }
    if !RECORDING.load(Ordering::Relaxed) {
        return;
    }
    let stub = AFTER.load(Ordering::Relaxed);
    if stub == 0 || point >= N {
        return;
    }
    // SAFETY: the caller's promise.
    let regs = unsafe { &mut *regs };
    let what = POINTS[point].what;
    let seq = SEQ.fetch_add(1, Ordering::Relaxed) + 1;
    COUNTS[point].fetch_add(1, Ordering::Relaxed);
    let (outer, depth): (Vec<u64>, usize) = PENDING.with(|p| {
        let p = p.borrow();
        (p.iter().map(|x| x.ret).collect(), p.len())
    });
    let stack = callers(regs.ret, &outer);
    // SAFETY: `regs` are the arguments of the title call just hooked, on its thread.
    let fields = unsafe { enter_fields(what, regs) };
    let stack: Vec<String> = stack.iter().map(|r| format!("\"{r:x}\"")).collect();
    let line = format!(
        "{{\"k\":\"in\",\"seq\":{seq},\"d\":{depth},\"f\":{},\"t\":{},\"us\":{},\"fn\":\"{}\",\"rva\":\"{:x}\"{fields},\"stack\":[{}]}}",
        larp_gpu::frame::current(),
        tid(),
        now_us(),
        POINTS[point].name,
        POINTS[point].rva,
        stack.join(",")
    );
    write_line(&line);
    PENDING.with(|p| {
        p.borrow_mut().push(Pending {
            ret: regs.ret,
            point,
            seq,
        })
    });
    regs.ret = stub as u64;
}

/// A function whose return `entered` took returned.
unsafe extern "C" fn returned(rax: u64, slot: *mut u64) {
    let Some(p) = PENDING.with(|c| c.borrow_mut().pop()) else {
        // A return of ours with nothing kept cannot go anywhere.
        std::process::abort();
    };
    // SAFETY: the stub's return-address slot on the stack.
    unsafe { *slot = p.ret };
    let what = POINTS[p.point].what;
    let fields = return_fields(what, rax);
    let line = format!(
        "{{\"k\":\"out\",\"seq\":{},\"f\":{},\"fn\":\"{}\"{fields}}}",
        p.seq,
        larp_gpu::frame::current(),
        POINTS[p.point].name
    );
    write_line(&line);
}

// ---------------------------------------------------------------------------
// F11, the file.
// ---------------------------------------------------------------------------

/// The data folder (`LARP_DATA_DIR`, else `%LOCALAPPDATA%\larp\data`),
/// never the game's folder.
fn data_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("LARP_DATA_DIR").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("larp").join("data"))
}

fn local_now() -> (String, String) {
    let mut t = windows_sys::Win32::Foundation::SYSTEMTIME::default();
    // SAFETY: a SYSTEMTIME of ours.
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut t) };
    let date = format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay);
    let stamp = format!("{date}T{:02}:{:02}:{:02}.{:03}", t.wHour, t.wMinute, t.wSecond, t.wMilliseconds);
    (date, stamp)
}

fn trace_file_name(date: &str) -> String {
    format!("ui-trace-{date}.log")
}

fn open_file() -> Option<PathBuf> {
    let mut w = WRITER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, path)) = w.as_ref() {
        return Some(path.clone());
    }
    let dir = data_dir()?;
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(trace_file_name(&local_now().0));
    match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        Ok(f) => {
            *w = Some((std::io::BufWriter::with_capacity(1 << 20, f), path.clone()));
            Some(path)
        }
        Err(e) => {
            tracing::warn!(path = %path.display(), error = %e, "ui trace: the trace file cannot be opened: nothing recorded");
            None
        }
    }
}

fn flush() {
    let mut w = WRITER.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((f, _)) = w.as_mut() {
        let _ = f.flush();
    }
}

fn foreground_is_ours() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0u32;
    // SAFETY: plain queries; `pid` is ours.
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        GetWindowThreadProcessId(hwnd, &mut pid);
        pid == windows_sys::Win32::System::Threading::GetCurrentProcessId()
    }
}

fn set_recording(on: bool) {
    let frame = larp_gpu::frame::current();
    let stamp = local_now().1;
    if on {
        let Some(path) = open_file() else { return };
        let segment = SEGMENT.fetch_add(1, Ordering::Relaxed) + 1;
        for c in &COUNTS {
            c.store(0, Ordering::Relaxed);
        }
        LINES.store(0, Ordering::Relaxed);
        write_line(&format!(
            "{{\"k\":\"rec\",\"on\":true,\"seg\":{segment},\"f\":{frame},\"time\":\"{stamp}\",\"base\":\"{:#x}\",\"pid\":{}}}",
            BASE.load(Ordering::Relaxed),
            std::process::id()
        ));
        RECORDING.store(true, Ordering::Release);
        tracing::info!(segment, frame, file = %path.display(), "ui trace: recording on (F11)");
    } else {
        RECORDING.store(false, Ordering::Release);
        let segment = SEGMENT.load(Ordering::Relaxed);
        let lines = LINES.load(Ordering::Relaxed);
        write_line(&format!("{{\"k\":\"rec\",\"on\":false,\"seg\":{segment},\"f\":{frame},\"time\":\"{stamp}\",\"lines\":{lines}}}"));
        flush();
        let mut counts = String::new();
        for (i, c) in COUNTS.iter().enumerate() {
            let n = c.load(Ordering::Relaxed);
            if n != 0 {
                let _ = write!(counts, "{}{}={n}", if counts.is_empty() { "" } else { " " }, POINTS[i].name);
            }
        }
        let path = WRITER.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(_, p)| p.display().to_string());
        tracing::info!(
            segment,
            frame,
            lines,
            calls = %if counts.is_empty() { "none".to_string() } else { counts },
            file = path.as_deref().unwrap_or("-"),
            "ui trace: recording off (F11)"
        );
    }
}

/// Every UI frame (the UI's owner thread): F11, the flush.
fn frame_tick() {
    let now = now_us();
    let last = LAST_POLL_US.load(Ordering::Relaxed);
    if now.saturating_sub(last) >= POLL_EVERY_US
        && LAST_POLL_US.compare_exchange(last, now, Ordering::Relaxed, Ordering::Relaxed).is_ok()
    {
        // SAFETY: a plain query.
        let down = unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(VK_F11) } < 0;
        if down {
            if !F11_DOWN.swap(true, Ordering::AcqRel) && foreground_is_ours() {
                set_recording(!RECORDING.load(Ordering::Acquire));
            }
        } else {
            F11_DOWN.store(false, Ordering::Release);
        }
    }
    if RECORDING.load(Ordering::Relaxed) {
        // To disk about once a second (a crash keeps the lines before it).
        let flushed = LAST_FLUSH_US.load(Ordering::Relaxed);
        if now.saturating_sub(flushed) >= FLUSH_EVERY_US
            && LAST_FLUSH_US.compare_exchange(flushed, now, Ordering::Relaxed, Ordering::Relaxed).is_ok()
        {
            flush();
        }
    }
}

// ---------------------------------------------------------------------------
// Install.
// ---------------------------------------------------------------------------

/// The mapped image's size and `.text` (RVAs), from its headers.
/// # Safety
/// `base` is the mapped title image.
unsafe fn image_layout(base: usize) -> Option<(usize, usize, usize)> {
    // SAFETY: the title's image headers.
    unsafe {
        let nt = base + rd::<u32>(base + 0x3c)? as usize;
        let size = rd::<u32>(nt + 0x50)? as usize;
        let sections = usize::from(rd::<u16>(nt + 6)?);
        let optional = usize::from(rd::<u16>(nt + 0x14)?);
        let first = nt + 0x18 + optional;
        (0..sections).find_map(|i| {
            let s = first + i * 40;
            let name = rd::<[u8; 8]>(s)?;
            name.starts_with(b".text").then(|| {
                let vsize = rd::<u32>(s + 8)? as usize;
                let va = rd::<u32>(s + 12)? as usize;
                Some((size, va, va + vsize))
            })?
        })
    }
}

/// Places the hooks when `LARP_UI_TRACE=1`.
///
/// # Safety
/// `base` is the mapped title image and no title thread runs yet; this goes
/// after the modules that compare or detour the same functions (it hooks
/// only entries whose bytes are still 1.0.2.1's).
pub unsafe fn install(base: usize) {
    if !*ON {
        return;
    }
    // SAFETY: the caller's promise: `base` is the mapped title image.
    let Some((size, text_start, text_end)) = (unsafe { image_layout(base) }) else {
        tracing::warn!("ui trace: the image's headers cannot be read: no hook");
        return;
    };
    let stub = match callhook::after_stub(returned) {
        Ok(stub) => stub,
        Err(e) => {
            tracing::warn!(error = %e, "ui trace: no return stub: no hook");
            return;
        }
    };
    BASE.store(base, Ordering::Release);
    IMAGE_END.store(base + size, Ordering::Release);
    TEXT_START.store(base + text_start, Ordering::Release);
    TEXT_END.store(base + text_end, Ordering::Release);
    AFTER.store(stub, Ordering::Release);
    let mut placed = Vec::new();
    let mut left = Vec::new();
    for (i, point) in POINTS.iter().enumerate() {
        let at = base + point.rva;
        let mut found = vec![0u8; point.check.len()];
        // SAFETY: the title's image (`at` is one of its functions).
        if !unsafe { memcheck::read_bytes(at, &mut found) } || found != point.check {
            tracing::warn!(
                function = point.name,
                at = format_args!("{:#x}", PREFERRED + point.rva),
                found = %hex(&found),
                "ui trace: not 1.0.2.1's bytes (another build, or another module's detour): this point is not traced"
            );
            left.push(point.name);
            continue;
        }
        // SAFETY: the caller's promise; whole instructions without branches
        // or RIP-relative operands, compared just above.
        match unsafe { callhook::hook_entry(at, &point.check[..point.prologue], BEFORES[i]) } {
            Ok(()) => placed.push(point.name),
            Err(e) => {
                tracing::warn!(function = point.name, error = %e, "ui trace: hook not placed");
                left.push(point.name);
            }
        }
    }
    if !placed.contains(&POINTS[FRAME].name) {
        tracing::warn!("ui trace: no per-frame hook, so no F11: recording from the start");
        set_recording(true);
    }
    tracing::info!(
        placed = placed.len(),
        left_out = %if left.is_empty() { "none".to_string() } else { left.join(" ") },
        folder = %data_dir().map_or("-".to_string(), |d| d.display().to_string()),
        "ui trace: hooks placed (LARP_UI_TRACE=1; F11 starts/stops the recording, file ui-trace-<date>.log)"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_well_formed() {
        assert_eq!(BEFORES.len(), POINTS.len());
        assert_eq!(POINTS[FRAME].what, What::Frame);
        let mut rvas = std::collections::HashSet::new();
        for p in &POINTS {
            assert!(p.prologue >= 5 && p.prologue <= p.check.len(), "{}", p.name);
            assert!(rvas.insert(p.rva), "{} twice", p.name);
        }
    }

    #[test]
    fn getters_decode() {
        // mov eax, [rip+0x3f1a752]; mov [rcx], eax; ret  (0x2a4f500 -> 0x6969c58)
        let code = [0x8b, 0x05, 0x52, 0xa7, 0xf1, 0x03, 0x89, 0x01, 0xc3];
        assert_eq!(getter(&code, 0x2a4_f500), Some(Getter::Global(0x696_9c58)));
        // mov dword [rcx], 0xf700add2; ret
        let code = [0xc7, 0x01, 0xd2, 0xad, 0x00, 0xf7, 0xc3, 0xcc, 0xcc];
        assert_eq!(getter(&code, 0), Some(Getter::Immediate(0xf700_add2)));
        assert_eq!(getter(&[0x90; 9], 0), None);
        // push rsi; sub rsp,0x20; mov rcx,rdx; mov rsi,rdx; call 0x2a299a0 (at 0x2a543f0)
        let slot = [0x56, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xd1, 0x48, 0x89, 0xd6, 0xe8, 0xa0, 0x55, 0xfd, 0xff];
        assert_eq!(first_call(&slot, 0x2a5_43f0), Some(0x2a2_99a0));
    }

    #[test]
    fn the_file_is_named_by_date() {
        assert_eq!(trace_file_name("2026-12-06"), "ui-trace-2026-12-06.log");
        let (date, stamp) = local_now();
        assert_eq!(date.len(), 10);
        assert!(stamp.starts_with(&date));
    }
}
