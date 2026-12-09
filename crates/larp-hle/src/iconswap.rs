//! The input icons of a prompt, by its token (build 1.0.2.1; RVAs from the
//! preferred base `0x140000000`).
//!
//! The title turns a prompt's token (text like `~INPUT_…~`, `INPUT_…|…`,
//! `ACTION…`, `BLIP_…`) into the numbers of the icons it shows with
//! `0x5b6c900(rcx, rdx = token text, r8 = icons)`; the icon movie's class
//! for a number is `input_icons.Main_Button_<n>` (`0x2a52d80` makes it).
//! Since the token names the action, an icon can be told apart by the
//! action it stands for, not only by its button.
//!
//! `LARP_ICON_PROBE=1` (off by default, log only): each distinct token once,
//! with the icon record the title filled in.
//!
//! `LARP_WHEEL_ICONS=1` (off by default; with the keyboard's key caps): the
//! item wheel's prompts get icons of their own, drawn by
//! `larp_game::prompts` in icon numbers the title has twice: the next panel
//! (`INPUT_HUD_QUICK_SELECT_NEXT_WHEEL`, RB) the scroll wheel, the previous /
//! next weapon (`…_PREV_ITEM` / `…_NEXT_ITEM`, LT / RT) the keys that press
//! them there. Every other prompt that the title gives a spare number is
//! given its twin instead, which looks the same. Measured (run of
//! 2026-12-09): the wheel's tokens are `INPUT_HUD_QUICK_SELECT_<ACTION>|PromptId=…`,
//! each with one icon (record: the number at +0, the count at +0x18, the
//! kind at +0x1c, 5 for input icons).

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};

const PREFERRED: usize = 0x1_4000_0000;
/// The first 16 hex digits of build 1.0.2.1's BLAKE3 (as `crate::vehicle`).
const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";

/// Token → icons: `(rcx, rdx = token text, r8 = icon record) -> al`.
const RESOLVE: usize = 0x05b6_c900;
/// `push r15; push r14; push r13`: whole instructions, no branch or
/// RIP-relative operand, no branch into them.
const RESOLVE_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
/// `0x5b6c900..0x5b6c920`: the pushes, `sub rsp, 0x148`,
/// `mov dword [r8+0x1c], 6`, `test rdx, rdx`, `je`.
const RESOLVE_CODE: [u8; 0x20] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0x48,
    0x01, 0x00, 0x00, 0x41, 0xc7, 0x40, 0x1c, 0x06, 0x00, 0x00, 0x00, 0x48, 0x85, 0xd2, 0x0f, 0x84,
];
/// The bytes of the icon record logged.
const RECORD_BYTES: usize = 0x20;
/// The longest token text read.
const LONGEST_TOKEN: usize = 160;
/// The most distinct tokens logged.
const MOST_TOKENS: usize = 400;

static PROBE: LazyLock<bool> =
    LazyLock::new(|| std::env::var("LARP_ICON_PROBE").is_ok_and(|v| v.trim() == "1"));

/// The record's kind for input icons, and where its count and kind are.
const KIND_INPUT_ICONS: u32 = 5;
const COUNT_AT: usize = 0x18;
const KIND_AT: usize = 0x1c;
/// The most icon numbers a record holds (before its count).
const MOST_ICONS: u32 = (COUNT_AT / 4) as u32;

/// The action a token names: after a leading `~`, up to `|` or `~`.
fn action_of(token: &[u8]) -> &[u8] {
    let token = token.strip_prefix(b"~").unwrap_or(token);
    let end = token.iter().position(|&b| b == b'|' || b == b'~').unwrap_or(token.len());
    &token[..end]
}

/// The icon numbers of a record of input icons, rewritten for the wheel's
/// icons: one of the wheel's actions gets its own icon; any other prompt
/// given a spare number gets that number's twin. Whether anything changed.
fn rewrite(
    action: &[u8],
    numbers: &mut [u32],
    icons: larp_game::prompts::WheelIcons,
    stand_in: impl Fn(u32) -> Option<u32>,
) -> bool {
    let own = match action {
        b"INPUT_HUD_QUICK_SELECT_NEXT_WHEEL" => Some(icons.panel),
        b"INPUT_HUD_QUICK_SELECT_PREV_ITEM" => Some(icons.prev),
        b"INPUT_HUD_QUICK_SELECT_NEXT_ITEM" => Some(icons.next),
        _ => None,
    };
    if let (Some(own), [only]) = (own, &mut *numbers) {
        *only = own;
        return true;
    }
    let mut changed = false;
    for number in numbers.iter_mut() {
        if let Some(twin) = stand_in(*number) {
            *number = twin;
            changed = true;
        }
    }
    changed
}

/// [`rewrite`] on the title's record, when it holds input icons.
///
/// # Safety
/// `record` is the record the title has just filled, readable and writable
/// for its first `0x20` bytes.
unsafe fn rewrite_record(token: &[u8], record: *mut u8, icons: larp_game::prompts::WheelIcons) {
    // SAFETY: per the caller.
    let (count, kind) = unsafe {
        (
            record.add(COUNT_AT).cast::<u32>().read_unaligned(),
            record.add(KIND_AT).cast::<u32>().read_unaligned(),
        )
    };
    if kind != KIND_INPUT_ICONS || count == 0 || count > MOST_ICONS {
        return;
    }
    let mut numbers: Vec<u32> = (0..count as usize)
        // SAFETY: inside the record's first 0x18 bytes.
        .map(|i| unsafe { record.cast::<u32>().add(i).read_unaligned() })
        .collect();
    if rewrite(action_of(token), &mut numbers, icons, larp_game::prompts::stand_in) {
        for (i, number) in numbers.into_iter().enumerate() {
            // SAFETY: as above.
            unsafe { record.cast::<u32>().add(i).write_unaligned(number) };
        }
    }
}
static ORIGINAL_RESOLVE: AtomicUsize = AtomicUsize::new(0);
static SEEN: LazyLock<Mutex<HashSet<Vec<u8>>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

type ResolveFn = unsafe extern "C" fn(usize, *const u8, *mut u8) -> u64;

/// Whether `len` bytes from `address` are committed, readable memory.
fn readable(address: usize, len: usize) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_NOACCESS, VirtualQuery,
    };
    if address < 0x1_0000 {
        return false;
    }
    let Some(end) = address.checked_add(len) else {
        return false;
    };
    let mut at = address;
    while at < end {
        // SAFETY: `info` is ours; VirtualQuery only reads the page tables.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        let got = unsafe {
            VirtualQuery(at as *const core::ffi::c_void, &raw mut info, size_of::<MEMORY_BASIC_INFORMATION>())
        };
        if got == 0 || info.State != MEM_COMMIT || info.Protect == 0 || info.Protect & (PAGE_NOACCESS | PAGE_GUARD) != 0 {
            return false;
        }
        at = (info.BaseAddress as usize).saturating_add(info.RegionSize);
    }
    true
}

/// The token's bytes up to its NUL (at most [`LONGEST_TOKEN`]). The title's
/// function reads the text to its NUL itself (`strlen`), so the bytes read
/// here, which stop at the NUL, are its own.
fn token_bytes(text: *const u8) -> Option<Vec<u8>> {
    if text.is_null() {
        return None;
    }
    let mut bytes = Vec::new();
    for at in 0..LONGEST_TOKEN {
        // SAFETY: up to the NUL, which the title's function reads too.
        let byte = unsafe { text.add(at).read() };
        if byte == 0 {
            break;
        }
        bytes.push(byte);
    }
    Some(bytes)
}

/// In place of `RESOLVE`: the title's function, then (probe) a line for a
/// token not seen before.
unsafe extern "C" fn resolve(this: usize, text: *const u8, record: *mut u8) -> u64 {
    let original = ORIGINAL_RESOLVE.load(Ordering::Acquire);
    // SAFETY: the detour stored the copy before the hook could be reached;
    // the arguments are the title's own.
    let ret = unsafe { std::mem::transmute::<usize, ResolveFn>(original)(this, text, record) };
    if let Some(icons) = larp_game::prompts::wheel_icons()
        && ret & 0xff != 0
        && !record.is_null()
        && let Some(token) = token_bytes(text)
    {
        // SAFETY: the caller's record (a stack record of 0x20 bytes or more:
        // the title writes +0x1c itself), just filled.
        unsafe { rewrite_record(&token, record, icons) };
    }
    if *PROBE {
        if let Some(token) = token_bytes(text) {
            let new = {
                let mut seen = SEEN.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                seen.len() < MOST_TOKENS && seen.insert(token.clone())
            };
            if new && !record.is_null() && readable(record.addr(), RECORD_BYTES) {
                // SAFETY: the record the title has just filled, readable.
                let words: Vec<u32> = (0..RECORD_BYTES / 4)
                    .map(|i| unsafe { record.cast::<u32>().add(i).read_unaligned() })
                    .collect();
                tracing::info!(
                    token = %String::from_utf8_lossy(&token),
                    ret = format_args!("{:#x}", ret & 0xff),
                    record = ?words,
                    "icon probe: token"
                );
            }
        }
    }
    ret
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

/// Places the detour when `LARP_ICON_PROBE=1` and the image is build
/// 1.0.2.1 (its hash and the function's bytes).
///
/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub unsafe fn install(blake3_hex: &str, base: usize) {
    if !*PROBE && !larp_game::prompts::wheel_icons_wanted() {
        return;
    }
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) || !bytes_match(base, RESOLVE, &RESOLVE_CODE) {
        tracing::warn!("icon probe: not build 1.0.2.1's code: no hook");
        return;
    }
    // SAFETY: the caller's promise; the prologue is whole instructions
    // without branches or RIP-relative operands, at the function's start.
    match unsafe { larp_loader::detour(base + RESOLVE, &RESOLVE_PROLOGUE, &[], resolve as *const () as usize, &ORIGINAL_RESOLVE) } {
        Ok(()) => tracing::info!(at = format_args!("{:#x}", PREFERRED + RESOLVE), "icon probe: hook placed"),
        Err(e) => tracing::warn!(error = %e, "icon probe: hook not placed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_read_to_its_nul() {
        let text = b"~INPUT_HUD_QUICK_SELECT_NEXT_WHEEL~\0junk";
        assert_eq!(token_bytes(text.as_ptr()).unwrap(), b"~INPUT_HUD_QUICK_SELECT_NEXT_WHEEL~");
        assert!(token_bytes(std::ptr::null()).is_none());
    }

    const ICONS: larp_game::prompts::WheelIcons =
        larp_game::prompts::WheelIcons { panel: 59, prev: 9, next: 29 };

    fn twins(n: u32) -> Option<u32> {
        match n {
            59 | 29 => Some(26),
            9 => Some(8),
            _ => None,
        }
    }

    #[test]
    fn a_token_names_its_action() {
        assert_eq!(action_of(b"INPUT_HUD_QUICK_SELECT_NEXT_WHEEL|PromptId=X"), b"INPUT_HUD_QUICK_SELECT_NEXT_WHEEL");
        assert_eq!(action_of(b"~INPUT_COVER~"), b"INPUT_COVER");
        assert_eq!(action_of(b"BLIP_APP"), b"BLIP_APP");
    }

    /// The wheel's three actions get their own icons; any other prompt's
    /// spare number becomes its twin; the rest is left.
    #[test]
    fn only_the_wheel_s_prompts_get_its_icons() {
        let mut n = [36];
        assert!(rewrite(b"INPUT_HUD_QUICK_SELECT_NEXT_WHEEL", &mut n, ICONS, twins));
        assert_eq!(n, [59]);
        let mut n = [35];
        assert!(rewrite(b"INPUT_HUD_QUICK_SELECT_PREV_ITEM", &mut n, ICONS, twins));
        assert_eq!(n, [9]);
        let mut n = [37];
        assert!(rewrite(b"INPUT_HUD_QUICK_SELECT_NEXT_ITEM", &mut n, ICONS, twins));
        assert_eq!(n, [29]);
        let mut n = [36];
        assert!(!rewrite(b"INPUT_COVER", &mut n, ICONS, twins));
        assert_eq!(n, [36]);
        let mut n = [9, 59, 30];
        assert!(rewrite(b"INPUTGROUP_X", &mut n, ICONS, twins));
        assert_eq!(n, [8, 26, 30]);
    }

    #[test]
    fn off_without_the_variable() {
        assert!(!*PROBE || std::env::var("LARP_ICON_PROBE").is_ok());
    }
}
