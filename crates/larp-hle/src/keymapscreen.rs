//! The keyboard in the title's own settings screen (part K3;
//! build 1.0.2.1, RVAs from
//! the preferred base `0x140000000`). Off by default:
//! `LARP_KEYMAP_SCREEN=log` (the hooks log, nothing changes) or
//! `LARP_KEYMAP_SCREEN=1`. No screen of ours: the cells, the tab, its
//! sections and its rows are the title's objects, made by the title's own
//! functions; only their texts are ours.
//!
//! Read from the 1.0.2.1 binary for this module:
//! - K3, the Controls tab's 18 cells. `0x2390070(model, context entry, PAD_*,
//!   &cell)` fills one cell: the label of the pad source in the layout's
//!   context (`inputs`, then `holdInputs`), through `0x2390250` (label ->
//!   text hash), into a list `{capacity 5, count, {u32 text, u8 hold} x 5}`
//!   given to `0x238faa0(cell, &list)`, which copies it into the cell (`+0`
//!   capacity, `+4` count, `+8` entries), resets the alternation (`+0x34`,
//!   `+0x38`), sets `IsHoldInput` (`+0x39`) and `CurrentAction` (`+0x30`,
//!   published to the binding manager `[0x9e24da8]`). Both fills call it:
//!   `0x238fd00` (the model's rebuild) and `0x23accd0` (the focused preview
//!   row, event `0xC1008322`); the 3-second tap/hold alternation
//!   `0x238fbc0` takes the next entry of the cell.
//! - Texts: `0x37580d0(&db, key, raw, &found)` is the text databases'
//!   lookup; its two callers `0xc3f5fb` (text objects) and `0x375d28c`.
//!   Entries are 16 bytes `{vtable, char*}` (class learnt from a found
//!   entry, as another module does).
//! - The pad picture `IMG_Gamepad` is `TiledTextureId` `CONTROLLER` of the
//!   prefab `info_box_controller` (`ui_content.rpf` entry `000773`): texture
//!   #0 of `data\ttdb\ui\platform.ttpf` (BC7 1024x512; found by the K3b
//!   agent). No keyboard picture is in the Xbox build
//!   (no `TiledTextureId` of a keyboard in the 1,166 prefabs, no keyboard
//!   movie, `input_icons.gfx` has the 38 pad pictures only): replacing the
//!   picture needs a texture replacement in `larp-gpu` (pending, K3b).
//!
//! What this module does:
//! - K3 (`LARP_KEYMAP_SCREEN=1`, `LARP_KEYMAP_CELLS=0` leaves it out; only
//!   while keyboard+mouse is on, `LARP_CONTROLS` not `pad`): a detour on
//!   `0x2390070`; after the title's fill, each entry of the cell gets a text
//!   key of ours whose text is "<keys> — <the title's own text of the
//!   entry>" (its `SETTINGS_CONTROLS_*` text, looked up, so translated), and
//!   the list is given again to the title's `0x238faa0`. The keys: with the
//!   native keymap live (`crate::keymap`, steps N3/N5) the entry's action's
//!   keys, else the keys of the bindings on that pad button in the preview
//!   context's group; without it the keys the virtual pad binds to that
//!   button (`controls.ini`): what really does it.
//! - Every read of the title's memory goes through `crate::memcheck`.
//! - K3 with the keyboard (as the classic PC layout's prompts): each cell shows the main
//!   key of the action the title labels there, as that key's own icon (the
//!   input icons' draw `0x2a52d80` gets a copy of the list with
//!   `Main_Button_<0x100 + VK>` in place of the cell's pad icon) beside the
//!   title's text; without a key icon, "<short key> — <text>" and no pad
//!   icon. Key names by the keyboard layout (`GetKeyNameTextW`). Only while
//!   the Controls tab is the one shown: the settings screen's update
//!   `0x2350ff0` (detoured) reads the tab of its list (`screen + 0x80` the
//!   provider, `+ 0x1008` its list, `+ 0x22c` the tab), and the flag lapses
//!   when that update stops running (the screen closed).
//! - K3 follows the keyboard+mouse setting as it is now (`controls.ini`,
//!   also changed in game), not as it was at start.
//!
//! Hook patterns as `crate::menumappings` (code bytes of build 1.0.2.1
//! compared before anything is written or called, the `gs:[0x58]` reads the
//! loader rewrites left out; another build gets no hook and a warning).
//! What is compared and placed: the two calls of the text lookup
//! `0x37580d0` (`0xc3f5fb`, `0x375d28c`) are patched; `0x27f6c70`,
//! `0x2a52d80`, `0x2390070` and `0x2350ff0` are detoured; `0x37580d0` and
//! `0x238faa0` are called (`0x37580d0` may carry another module's detour:
//! its bytes after the jump are compared). Install before
//! `crate::promptrelayout::install_icon_draws`: this module then owns the
//! detour of `0x2a52d80`, and its hook notes the draws for it.
//! GPL-3.0, like the other input modules.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use crate::namehash::joaat;
use crate::inputnames::param_name;

const PREFERRED: usize = 0x1_4000_0000;

// ---------------------------------------------------------------------------
// The title's functions and their code in build 1.0.2.1.
// ---------------------------------------------------------------------------

/// `0x2390070(model, context entry, PAD_*, &cell)`: fills one cell (detoured).
const FILL_CELL: usize = 0x0239_0070;
const FILL_CELL_PROLOGUE: [u8; 8] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x58];
const FILL_CELL_CODE: [u8; 0x20] = [
    0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x58, 0x48, 0xc7, 0x44, 0x24, 0x28, 0x05, 0x00, 0x00,
    0x00, 0x4c, 0x89, 0xce, 0x44, 0x8b, 0x0a, 0x45, 0x85, 0xc9, 0x0f, 0x84, 0xd2, 0x00, 0x00, 0x00,
];
/// `0x238faa0(cell, &list)`: copies the entries and publishes `CurrentAction`.
const SET_CELL: usize = 0x0238_faa0;
const SET_CELL_CODE: [u8; 0x10] = [
    0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x89, 0xce, 0x48, 0x39, 0xca, 0x74, 0x2c, 0xc7, 0x46,
];

/// `0x37580d0`: the text lookup (maybe detoured by another module:
/// compared from byte 6, after its jump).
const TEXT_LOOKUP: usize = 0x0375_80d0;
const TEXT_LOOKUP_CODE: [u8; 0x20] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x78,
    0xc5, 0xf9, 0x7f, 0x74, 0x24, 0x60, 0x4c, 0x89, 0xce, 0x44, 0x89, 0xc5, 0x89, 0xd3, 0x48, 0x89,
];
/// Its two calls.
const TEXT_SITE_A: usize = 0x00c3_f5fb;
const TEXT_SITE_A_CODE: [u8; 5] = [0xe8, 0xd0, 0x8a, 0xb1, 0x02];
const TEXT_SITE_B: usize = 0x0375_d28c;
const TEXT_SITE_B_CODE: [u8; 5] = [0xe8, 0x3f, 0xae, 0xff, 0xff];
/// A key every language's `Settings` database has (`Display`): its entry
/// gives the class of the title's text entries.
const PROBE_TEXT_KEY: u32 = 0xc399_a717;

/// Detours of other modules put a 5-byte jump and traps over this many
/// bytes of these functions: compared from here on.
const DETOURED_FROM: usize = 6;

/// The screen's `back` link (`back` hotkey, `FlowOp.Link`).
const BACK_LINK: u32 = 0x3741_8674;
const _: () = assert!(joaat("back") == BACK_LINK);

/// The cells: 18 of 0x3c bytes from the model's start (`0x238fd00`).
const CELL_SIZE: usize = 0x3c;
const CELLS_IN_MODEL: usize = 18;
/// A cell's count and entries.
const CELL_COUNT: usize = 4;
const CELL_ENTRIES: usize = 8;
const CELL_MAX: usize = 5;

const STYLE_DEFAULT: u32 = 0xe4df_46d5;
const _: () = assert!(joaat("DEFAULT") == STYLE_DEFAULT);

// ---------------------------------------------------------------------------
// The rows: the bindings of `crate::keymap` (step N3), section by section.
// ---------------------------------------------------------------------------

/// The title's languages (`data/lang/<name>_final.rpf`): English, Brazilian
/// Portuguese, French, German, Italian, Spanish, Mexican Spanish, Japanese,
/// Korean, Chinese (simplified, traditional), Polish, Russian.
const LANGS: [&str; 13] = ["en", "pt", "fr", "de", "it", "es", "mx", "ja", "ko", "zhs", "zht", "pl", "ru"];
const LANG_EN: usize = 0;
const LANG_PT: usize = 1;
/// The layer's catalog (`locales/*.json`) for each of the title's languages:
/// Mexican Spanish takes Spanish; Italian, Japanese and Korean, which the
/// layer has no catalog for, English.
const LOCALE_OF: [&str; 13] = ["en", "pt-BR", "fr", "de", "en", "es", "es", "en", "en", "zh-CN", "zh-TW", "pl", "ru"];

/// The game's language: an index of [`LANGS`] (not known yet: the layer's
/// language, Portuguese or English).
fn lang() -> usize {
    match TITLE_LANGUAGE.load(Ordering::Acquire) {
        0 => {
            if larp_core::i18n::language().to_ascii_lowercase().starts_with("pt") {
                LANG_PT
            } else {
                LANG_EN
            }
        }
        n => (n as usize - 1).min(LANGS.len() - 1),
    }
}

/// The title's language for our texts: 1 + its index in [`LANGS`], 0 not
/// known yet.
static TITLE_LANGUAGE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Our text `keymap_page.<key>` (`locales/*.json`) in the game's language
/// ([`LOCALE_OF`]); not known yet, the layer's.
fn say(key: &str) -> String {
    let tag = match TITLE_LANGUAGE.load(Ordering::Acquire) {
        0 => larp_core::i18n::language(),
        _ => LOCALE_OF[lang()],
    };
    let key = format!("keymap_page.{key}");
    larp_core::i18n::lookup_for(tag, &key).map_or(key, str::to_owned)
}

/// A key's name as the page shows it (`KEY_*` = the virtual key, `MOUSE_*`).
fn key_name(param: u32) -> String {
    let fixed = match param {
        0x08 => Some("Backspace"),
        0x09 => Some("Tab"),
        0x0d => Some("Enter"),
        0x10 | 0xa0 => Some("Shift"),
        0x11 | 0xa2 => Some("Ctrl"),
        0x12 | 0xa4 => Some("Alt"),
        0xa1 => return say("key.r_shift"),
        0xa3 => return say("key.r_ctrl"),
        0xa5 => Some("AltGr"),
        0x14 => Some("Caps"),
        0x1b => Some("Esc"),
        0x20 => return say("key.space"),
        0x21 => Some("PgUp"),
        0x22 => Some("PgDn"),
        0x23 => Some("End"),
        0x24 => Some("Home"),
        0x25 => return say("key.left"),
        0x26 => return say("key.up"),
        0x27 => return say("key.right"),
        0x28 => return say("key.down"),
        0x2d => Some("Insert"),
        0x2e => Some("Delete"),
        0x1000 => return say("key.left_click"),
        0x1001 => return say("key.right_click"),
        0x1002 => return say("key.middle_click"),
        0x1003 => return say("key.mouse4"),
        0x1004 => return say("key.mouse5"),
        0x1008 => return say("key.wheel_up"),
        0x1009 => return say("key.wheel_down"),
        0x100a | 0x100b => Some("Mouse"),
        _ => None,
    };
    if let Some(f) = fixed {
        return f.to_owned();
    }
    match param {
        0x30..=0x39 | 0x41..=0x5a => char::from(param as u8).to_string(),
        0x60..=0x69 => format!("Num {}", param - 0x60),
        0x70..=0x87 => format!("F{}", param - 0x6f),
        0..=0xff => layout_key_name(param as u8)
            .or_else(|| param_name(param).map(|n| n.trim_start_matches("KEY_").to_owned()))
            .unwrap_or_else(|| format!("{param:#x}")),
        _ => param_name(param).map_or_else(|| format!("{param:#x}"), |n| n.trim_start_matches("KEY_").to_owned()),
    }
}

/// The key's name in the keyboard layout in use (Windows' own names: on
/// ABNT2 the key `KEY_OEM_4` is `´`), for the keys outside the table above.
fn layout_key_name(vk: u8) -> Option<String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyNameTextW, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW};
    // SAFETY: a plain query of the keyboard layout.
    let scan = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC_EX) };
    if scan & 0xff == 0 {
        return None;
    }
    let extended = (scan & 0xff00) == 0xe000;
    let lparam = ((scan & 0xff) << 16) | if extended { 1 << 24 } else { 0 };
    let mut buffer = [0u16; 32];
    // SAFETY: our buffer and its length.
    let n = unsafe { GetKeyNameTextW(lparam as i32, buffer.as_mut_ptr(), buffer.len() as i32) };
    (n > 0).then(|| String::from_utf16_lossy(&buffer[..n as usize]).to_uppercase()).filter(|t| !t.trim().is_empty())
}

/// `crate::keymap::bindings()`, kept for a moment (the page reads it for
/// every row) and dropped at each change of ours.
struct Snapshot {
    at: Instant,
    all: Arc<Vec<crate::keymap::Binding>>,
    by_id: Arc<HashMap<String, usize>>,
}
static SNAPSHOT: Mutex<Option<Snapshot>> = Mutex::new(None);
const SNAPSHOT_FOR: Duration = Duration::from_millis(250);

fn snapshot() -> (Arc<Vec<crate::keymap::Binding>>, Arc<HashMap<String, usize>>) {
    let mut s = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(snap) = s.as_ref()
        && snap.at.elapsed() < SNAPSHOT_FOR
    {
        return (snap.all.clone(), snap.by_id.clone());
    }
    let all = Arc::new(crate::keymap::bindings());
    let by_id = Arc::new(all.iter().enumerate().map(|(i, b)| (b.id.clone(), i)).collect::<HashMap<_, _>>());
    *s = Some(Snapshot { at: Instant::now(), all: all.clone(), by_id: by_id.clone() });
    (all, by_id)
}

// ---------------------------------------------------------------------------
// Switches and state.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Off,
    Log,
    On,
}

static MODE: LazyLock<Mode> = LazyLock::new(|| match std::env::var("LARP_KEYMAP_SCREEN") {
    // Upstream's Input mode Gamepad: no keyboard page.
    _ if crate::modules::gameinput::mouse::controls_mode() == crate::modules::gameinput::mouse::ControlsMode::Pad => {
        Mode::Off
    }
    Ok(v) if v.trim() == "1" => Mode::On,
    Ok(v) if v.trim().eq_ignore_ascii_case("log") => Mode::Log,
    _ => Mode::Off,
});

fn sub_switch(var: &str) -> bool {
    *MODE == Mode::On && std::env::var(var).map_or(true, |v| v.trim() != "0")
}
static CELLS: LazyLock<bool> = LazyLock::new(|| sub_switch("LARP_KEYMAP_CELLS"));

static BASE: AtomicUsize = AtomicUsize::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static ORIGINAL_FILL_CELL: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_ICON_DRAW: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_ICON_NUMBER: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_SCREEN_UPDATE: AtomicUsize = AtomicUsize::new(0);

/// `0x2350ff0(screen)`: the settings screen's update (detoured).
const SCREEN_UPDATE: usize = 0x0235_0ff0;
const SCREEN_UPDATE_PROLOGUE: [u8; 9] = [0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x48];
const SCREEN_UPDATE_CODE: [u8; 0x10] = [
    0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x48, 0x48, 0x89, 0xce, 0xe8, 0x4f, 0x8a, 0xe8,
];
/// Offsets: the provider in the screen, the list in the provider, the
/// list's tab.
const SCREEN_PROVIDER: usize = 0x80;
const PROVIDER_LIST: usize = 0x1008;
const LIST_TAB: usize = 0x22c;
/// `0x27f6c70(n)`: the icon numbers an inline `~INPUT_<n>~` token may name
/// (`n - 4 < 0x24`: the pad's icons 4..0x27); its one caller is the token's
/// icon lookup `0x1d87150`. Detoured: the native key icons the icon movie
/// has (`0x100 + VK`, `0x200 + mouse`) are accepted too.
const ICON_NUMBER: usize = 0x027f_6c70;
const ICON_NUMBER_PROLOGUE: [u8; 6] = [0x83, 0xc1, 0xfc, 0x83, 0xf9, 0x24];
const ICON_NUMBER_CODE: [u8; 0xa] = [0x83, 0xc1, 0xfc, 0x83, 0xf9, 0x24, 0x0f, 0x92, 0xc0, 0xc3];
/// `0x1d87150`'s call of it (its only caller).
const ICON_NUMBER_CALL: usize = 0x01d8_7266;
const ICON_NUMBER_CALL_CODE: [u8; 5] = [0xe8, 0x05, 0xfa, 0xa6, 0x00];
/// The input icons' draw (detoured, K3).
const ICON_DRAW: usize = 0x02a5_2d80;
const ICON_DRAW_PROLOGUE: [u8; 6] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55];
const ICON_DRAW_CODE: [u8; 0x13] = [
    0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x81, 0xec, 0xe8,
    0x00, 0x00, 0x00,
];

fn base() -> usize {
    BASE.load(Ordering::Acquire)
}

/// A value of the title's memory, read through `crate::memcheck` (checked,
/// and a copy that cannot fault).
///
/// # Safety
/// `at`: title memory (or 0) that no Rust value owns
/// or borrows, of objects alive for the call (on the UI thread), as
/// `crate::memcheck::read` requires.
unsafe fn peek<T: crate::memcheck::Plain>(at: usize) -> Option<T> {
    // SAFETY: `at` as the caller promised (# Safety);
    // every other address is the title's image or an object read out of it,
    // read through `crate::memcheck`'s checked copies.
    unsafe {
        crate::memcheck::read::<T>(at)
    }
}

/// A C string of the title's memory, up to 1024 bytes, each page checked.
///
/// # Safety
/// `at`: title memory (or 0) that no Rust value owns
/// or borrows, of objects alive for the call (on the UI thread), as
/// `crate::memcheck::read` requires.
unsafe fn peek_c_string(at: usize) -> Option<String> {
    // SAFETY: `at` as the caller promised (# Safety);
    // every other address is the title's image or an object read out of it,
    // read through `crate::memcheck`'s checked copies.
    unsafe {
        let mut out = Vec::new();
        let mut p = at;
        while out.len() < 1024 {
            let page_end = (p | 0xfff) + 1;
            let n = (page_end - p).min(1024 - out.len());
            let mut bytes = vec![0u8; n];
            if !crate::memcheck::read_bytes(p, &mut bytes) {
                return None;
            }
            if let Some(z) = bytes.iter().position(|&b| b == 0) {
                out.extend_from_slice(&bytes[..z]);
                return Some(String::from_utf8_lossy(&out).into_owned());
            }
            out.extend_from_slice(&bytes);
            p += n;
        }
        None
    }
}
fn say_once(what: &str) -> bool {
    static SAID: LazyLock<Mutex<std::collections::HashSet<String>>> = LazyLock::new(Default::default);
    SAID.lock().unwrap_or_else(|e| e.into_inner()).insert(what.to_owned())
}

// ---------------------------------------------------------------------------
// Texts: entries of the title's class with our words, answered at the two
// calls of the title's lookup when no database has the key.
// ---------------------------------------------------------------------------

type TextLookupFn = unsafe extern "C" fn(*mut u64, u32, u32, usize) -> usize;

/// Our entries `{vtable, char*}` by key (kept for good; the words pointer
/// is swapped when the text changes, the old words are leaked).
static ENTRIES: LazyLock<Mutex<HashMap<u32, usize>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static ENTRY_VTABLE: AtomicUsize = AtomicUsize::new(0);

/// The title's lookup as its callers make it: any loaded database.
///
/// # Safety
/// On a title thread that may take the text lock (the UI thread).
unsafe fn title_text_entry(key: u32) -> usize {
    let mut any_db: u64 = 0xffff_ffff_0000_0000;
    // SAFETY: the title's lookup (or the detour in front of it), with an
    // invalid database (every loaded one) and no database out, as its
    // callers pass them.
    unsafe { std::mem::transmute::<usize, TextLookupFn>(base() + TEXT_LOOKUP)(&mut any_db, key, 0, 0) }
}

/// The title's words for a text key, if a database has it.
///
/// # Safety
/// As [`title_text_entry`].
unsafe fn title_text(key: u32) -> Option<String> {
    // SAFETY: the title's own arguments of this call (or the caller's promise)
    // and objects read out of them or of its image, read through
    // `crate::memcheck`'s checked copies, on the title's thread.
    unsafe {
        // SAFETY: the caller's.
        let entry = title_text_entry(key);
        if entry == 0 || ENTRIES.lock().unwrap_or_else(|e| e.into_inner()).values().any(|&e| e == entry) {
            return None;
        }
        // A text entry the title found: `{vtable, char*}`.
        let text = peek::<usize>(entry + 8)?;
        if text == 0 {
            return None;
        }
        peek_c_string(text)
    }
}

/// Learns the class of the title's entries once.
///
/// # Safety
/// As [`title_text_entry`].
unsafe fn learn_entry_class() -> Option<usize> {
    // SAFETY: the title's own arguments of this call (or the caller's promise)
    // and objects read out of them or of its image, read through
    // `crate::memcheck`'s checked copies, on the title's thread.
    unsafe {
        let vt = ENTRY_VTABLE.load(Ordering::Acquire);
        if vt != 0 {
            return Some(vt);
        }
        // SAFETY: the caller's.
        let probe = title_text_entry(PROBE_TEXT_KEY);
        if probe == 0 {
            return None;
        }
        let base = base();
        let vt = peek::<usize>(probe).unwrap_or(0);
        if vt <= base || vt >= base + image_size(base) {
            if say_once("bad entry class") {
                tracing::warn!(vtable = format_args!("{vt:#x}"), "keymap screen: the title's text entry is not the class expected: no texts of ours");
            }
            return None;
        }
        ENTRY_VTABLE.store(vt, Ordering::Release);
        tracing::info!(vtable = format_args!("{:#x}", PREFERRED + vt - base), "keymap screen: the title's text entry class learnt");
        Some(vt)
    }
}

fn leak_words(words: &str) -> usize {
    std::ffi::CString::new(words.replace('\0', "")).map_or(0, |c| c.into_raw() as usize)
}

/// Our words at `at` (a string [`leak_words`] made, never freed) are
/// `words` already: no new string for the same words.
fn same_words(at: usize, words: &str) -> bool {
    // SAFETY: `at` is 0 or a pointer [`leak_words`] gave (`CString::into_raw`,
    // kept for good).
    at != 0 && unsafe { std::ffi::CStr::from_ptr(at as *const std::ffi::c_char) }.to_bytes() == words.replace('\0', "").as_bytes()
}

/// Sets the words of our key `key`. Making a new entry needs the class
/// (`learn`: on the UI thread); an existing one only gets new words.
///
/// # Safety
/// With `learn`, as [`title_text_entry`].
unsafe fn set_text(key: u32, words: &str, learn: bool) -> bool {
    let entries = ENTRIES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&entry) = entries.get(&key) {
        // SAFETY: our entry; the words pointer is one aligned word.
        let slot = unsafe { &*((entry + 8) as *const AtomicUsize) };
        if !same_words(slot.load(Ordering::Acquire), words) {
            let new = leak_words(words);
            if new != 0 {
                slot.store(new, Ordering::Release);
            }
        }
        return true;
    }
    if !learn {
        return false;
    }
    drop(entries);
    // SAFETY: the caller's.
    let Some(vt) = (unsafe { learn_entry_class() }) else { return false };
    let words_at = leak_words(words);
    if words_at == 0 {
        return false;
    }
    let entry = Box::leak(Box::new([AtomicUsize::new(vt), AtomicUsize::new(words_at)])) as *mut _ as usize;
    ENTRIES.lock().unwrap_or_else(|e| e.into_inner()).insert(key, entry);
    true
}

/// At the title's two calls of its lookup: the lookup, then ours.
unsafe extern "C" fn text_site(db: *mut u64, key: u32, raw: u32, found_db: usize) -> usize {
    // SAFETY: the title's lookup with its own caller's arguments.
    let entry = unsafe { std::mem::transmute::<usize, TextLookupFn>(base() + TEXT_LOOKUP)(db, key, raw, found_db) };
    if entry != 0 || key == 0 {
        return entry;
    }
    ENTRIES.lock().unwrap_or_else(|e| e.into_inner()).get(&key).copied().unwrap_or(0)
}

// ---------------------------------------------------------------------------
// K3: the Controls tab's cells.
// ---------------------------------------------------------------------------

/// A cell's list as `0x238faa0` takes it.
#[repr(C)]
struct CellList {
    capacity: u32,
    count: u32,
    entries: [u64; CELL_MAX],
}

type FillCellFn = unsafe extern "C" fn(usize, usize, u32, usize) -> u64;
type SetCellFn = unsafe extern "C" fn(usize, *const CellList) -> u64;

/// The model's preview context (`model + 0x43c`, enum `0x61c2c70`) as a
/// group of `crate::keymap`.
const MODEL_CONTEXT: usize = 0x43c;
fn context_group(context: u32) -> &'static str {
    match context {
        3 => "PARACHUTE",
        4..=6 => "InVehicle",
        _ => "OnFoot",
    }
}

/// The virtual pad's keys of a pad source (`controls.ini`).
fn pad_keys(pad: u32) -> Vec<u32> {
    use larp_core::pad::PadControl as C;
    let controls: &[C] = match pad {
        0x3000 => &[C::Up],
        0x3001 => &[C::Right],
        0x3002 => &[C::Down],
        0x3003 => &[C::Left],
        0x3004 => &[C::Y],
        0x3005 => &[C::B],
        0x3006 => &[C::A],
        0x3007 => &[C::X],
        0x3008 => &[C::LeftShoulder],
        0x3009 => &[C::LeftTrigger],
        0x300a => &[C::LeftStick],
        0x300b => &[C::RightShoulder],
        0x300c => &[C::RightTrigger],
        0x300d => &[C::RightStick],
        0x300e => &[C::View],
        0x300f => &[C::Menu],
        0x3010 | 0x3011 => &[C::LeftStickUp, C::LeftStickLeft, C::LeftStickDown, C::LeftStickRight],
        0x3012 | 0x3013 => &[C::RightStickUp, C::RightStickLeft, C::RightStickDown, C::RightStickRight],
        _ => &[],
    };
    let bound = crate::modules::gameinput::mouse::bound_keys();
    let mut keys = Vec::new();
    for c in controls {
        if let Some((_, list)) = bound.iter().find(|(b, _)| b == c) {
            for &k in list {
                if !keys.contains(&u32::from(k)) {
                    keys.push(u32::from(k));
                }
            }
        }
    }
    keys
}


fn joaat_exact(name: &str) -> u32 {
    let mut h: u32 = 0;
    for &b in name.as_bytes() {
        h = h.wrapping_add(u32::from(b));
        h = h.wrapping_add(h << 10);
        h ^= h >> 6;
    }
    h = h.wrapping_add(h << 3);
    h ^= h >> 11;
    h.wrapping_add(h << 15)
}

/// A cell's keys: with the native keymap live (`crate::keymap`, the virtual
/// pad presses nothing then), the keys of the entry's action, else of the
/// bindings of the context's group on that pad button; without it, the
/// keys the virtual pad binds to that button (what really does it).
fn cell_keys(text: u32, pad: u32, group: &str) -> (Vec<u32>, &'static str) {
    if !crate::keymap::live() {
        return (pad_keys(pad).into_iter().take(1).collect(), "virtual pad (controls.ini, its first key)");
    }
    let (all, by_id) = snapshot();
    let first = |b: &crate::keymap::Binding| b.keys.iter().flatten().copied().next();
    // The action the title labels there (`SETTINGS_CONTROLS_*`), its main key.
    if let Some(ids) = label_actions(text) {
        // Looking around is the mouse's movement (`MOUSE_X`, its own icon).
        if ids.contains(&"INPUT_LOOK_LR") {
            return (vec![0x100a], "the mouse's movement (MOUSE_X)");
        }
        for id in ids {
            // An axis: the direction "up" (or "left") of the stick action.
            for candidate in [(*id).to_string(), format!("{id}:UP"), format!("{id}:LEFT")] {
                if let Some(&i) = by_id.get(&candidate)
                    && let Some(k) = first(&all[i])
                {
                    return (vec![k], "the action of the label (crate::keymap, its main key)");
                }
            }
        }
    }
    // A label without an action of its own: the first binding of the
    // context's group on that pad button, a named one first.
    let pad_name = param_name(pad).unwrap_or("");
    let on_pad = |b: &&crate::keymap::Binding| b.group == group && b.pad.split('/').next() == Some(pad_name);
    let named = all.iter().filter(on_pad).filter(|b| !b.action.starts_with("0x")).find_map(first);
    let any = all.iter().filter(on_pad).find_map(first);
    (named.or(any).into_iter().collect(), "the first binding of the pad button in the group (crate::keymap)")
}

/// The actions of a `SETTINGS_CONTROLS_*` label, best first: the title's
/// labels of `uiSettingsGamepadControlsData` and the `INPUT_*` that does it.
fn label_actions(text: u32) -> Option<&'static [&'static str]> {
    CELL_LABELS.iter().find_map(|&(label, ids)| {
        let key = format!("SETTINGS_CONTROLS_{label}");
        (joaat(&key) == text || joaat_exact(&key) == text).then_some(ids)
    })
}

/// `uiSettingsGamepadControlsData`'s labels and their actions (names read in
/// `crate::inputnames`; the labels without an action of that name fall to
/// the pad button's binding).
const CELL_LABELS: [(&str, &[&str]); 60] = [
    ("ACCURATE_AIM", &["INPUT_ACCURATE_AIM"]),
    ("AIM", &["INPUT_AIM"]),
    ("ATTACK", &["INPUT_ATTACK"]),
    ("CAMERA_DISTANCE", &["INPUT_NEXT_CAMERA"]),
    ("COVER", &["INPUT_COVER"]),
    ("DETONATE", &["INPUT_DETONATE"]),
    ("DUCK", &["INPUT_DUCK"]),
    ("DUCK_AIM", &["INPUT_DUCK"]),
    ("ENTER_INTERACT", &["INPUT_ENTER", "INPUT_CONTEXT_Y"]),
    ("HOLSTER", &["INPUT_TOGGLE_HOLSTER"]),
    ("HUD", &["INPUT_REVEAL_HUD", "INPUT_HUD_SPECIAL"]),
    ("HUD_NAVIGATE", &["INPUT_HUD_SPECIAL"]),
    ("JUMP", &["INPUT_JUMP"]),
    ("LOADOUT", &["INPUT_OPEN_WHEEL_MENU"]),
    ("LOOK", &["INPUT_LOOK_LR"]),
    ("LOOK_BEHIND", &["INPUT_LOOK_BEHIND"]),
    ("MAP", &["INPUT_MAP"]),
    ("MELEE", &["INPUT_MELEE_ATTACK", "INPUT_MELEE_ATTACK_LIGHT"]),
    ("MELEE_ATTACK", &["INPUT_MELEE_ATTACK", "INPUT_MELEE_ATTACK_LIGHT"]),
    ("MELEE_DODGE", &["INPUT_MELEE_BLOCK"]),
    ("MELEE_GRAPPLE", &["INPUT_MELEE_GRAPPLE"]),
    ("MELEE_LOCK_ON", &["INPUT_AIM"]),
    ("MOVE", &["INPUT_MOVE_UD"]),
    ("PAUSE", &["INPUT_FRONTEND_PAUSE"]),
    ("PHONE", &["INPUT_PHONE"]),
    ("PHONE_SCANNER", &["INPUT_PHONE"]),
    ("QUICK_SWAP", &["INPUT_SELECT_NEXT_WEAPON"]),
    ("RADIO_TOGGLE", &["INPUT_VEH_NEXT_RADIO"]),
    ("SCOPE_ZOOM_IN", &["INPUT_SNIPER_ZOOM_IN_ONLY", "INPUT_SNIPER_ZOOM"]),
    ("SCOPE_ZOOM_OUT", &["INPUT_SNIPER_ZOOM_OUT_ONLY"]),
    ("SPRINT", &["INPUT_SPRINT"]),
    ("SWIM_DIVE", &["INPUT_DIVE", "INPUT_DUCK"]),
    ("SWIM_SPEED", &["INPUT_SPRINT"]),
    ("SWIM_STRAFE", &["INPUT_MOVE_LR"]),
    ("SWIM_SURFACE", &["INPUT_JUMP"]),
    ("SWITCH_CHARACTER", &["INPUT_CHARACTER_WHEEL"]),
    ("SWITCH_SHOULDER", &["INPUT_SWITCH_SHOULDER"]),
    ("VEHICLE_ACCELERATE", &["INPUT_VEH_ACCELERATE"]),
    ("VEHICLE_BRAKE", &["INPUT_VEH_BRAKE"]),
    ("VEHICLE_DUCK", &["INPUT_VEH_DUCK"]),
    ("VEHICLE_EXIT", &["INPUT_VEH_EXIT"]),
    ("VEHICLE_HANDBRAKE", &["INPUT_VEH_HANDBRAKE"]),
    ("VEHICLE_HEADLIGHTS", &["INPUT_VEH_HEADLIGHT"]),
    ("VEHICLE_HORN", &["INPUT_VEH_HORN"]),
    ("VEHICLE_MENU", &["INPUT_VEH_SELECT_NEXT_WEAPON"]),
    ("VEHICLE_TURN", &["INPUT_VEH_MOVE_LR"]),
    ("AIRCRAFT_PITCH_ROLL", &["INPUT_VEH_FLY_PITCH_UD"]),
    ("AIRCRAFT_THROTTLE_DOWN", &["INPUT_VEH_FLY_THROTTLE_DOWN"]),
    ("AIRCRAFT_THROTTLE_UP", &["INPUT_VEH_FLY_THROTTLE_UP"]),
    ("AIRCRAFT_YAW_LEFT", &["INPUT_VEH_FLY_YAW_LEFT"]),
    ("AIRCRAFT_YAW_RIGHT", &["INPUT_VEH_FLY_YAW_RIGHT"]),
    ("CYCLE_BRAKE", &["INPUT_VEH_PUSHBIKE_REAR_BRAKE", "INPUT_VEH_BRAKE"]),
    ("CYCLE_BRAKE_BELL", &["INPUT_VEH_HORN"]),
    ("CYCLE_BRAKE_FRONT", &["INPUT_VEH_PUSHBIKE_FRONT_BRAKE"]),
    ("CYCLE_BRAKE_REAR", &["INPUT_VEH_PUSHBIKE_REAR_BRAKE"]),
    ("CYCLE_BUNNYHOP", &["INPUT_VEH_JUMP"]),
    ("CYCLE_DISMOUNT", &["INPUT_VEH_EXIT"]),
    ("CYCLE_PEDAL", &["INPUT_VEH_PUSHBIKE_PEDAL"]),
    ("CYCLE_SPRINT", &["INPUT_VEH_PUSHBIKE_SPRINT"]),
    ("PARACHUTE_OPEN", &["INPUT_PARACHUTE_DEPLOY"]),
];

static CELL_LINES: AtomicU64 = AtomicU64::new(0);

/// In place of `0x2390070`: the title's fill, then the cell's entries get
/// texts with the keys.
unsafe extern "C" fn fill_cell_hook(model: usize, context: usize, pad: u32, cell: usize) -> u64 {
    // SAFETY: the title's own arguments of this call (or the caller's promise)
    // and objects read out of them or of its image, read through
    // `crate::memcheck`'s checked copies, on the title's thread.
    unsafe {
        let original = ORIGINAL_FILL_CELL.load(Ordering::Acquire);
        // SAFETY: the detour stored the copy before the hook could be reached.
        let r = std::mem::transmute::<usize, FillCellFn>(original)(model, context, pad, cell);
        if cell == 0 || model == 0 || !ACTIVE.load(Ordering::Acquire) {
            return r;
        }
        // Only one of the model's 18 cells (the layout `0x238fd00` fills), on the
        // UI thread that owns it (the title's own call).
        let offset = cell.wrapping_sub(model);
        if offset % CELL_SIZE != 0 || offset / CELL_SIZE >= CELLS_IN_MODEL {
            if say_once("cell outside the model") {
                tracing::warn!(
                    model = format_args!("{model:#x}"),
                    cell = format_args!("{cell:#x}"),
                    "keymap screen: K3 a cell that is not one of the model's 18: left as the title made it"
                );
            }
            return r;
        }
        // The cell the title just filled (`0x238faa0`'s layout) and the model's
        // context (`0x23903c0` writes it), read through the guarded copies.
        let Some(preview) = peek::<u32>(model + MODEL_CONTEXT) else { return r };
        let count = peek::<u32>(cell + CELL_COUNT).unwrap_or(0) as usize;
        let mut entries = [0u64; CELL_MAX];
        for (i, slot) in entries.iter_mut().enumerate().take(count.min(CELL_MAX)) {
            *slot = peek::<u64>(cell + CELL_ENTRIES + i * 8).unwrap_or(0);
        }
        if count == 0 || count > CELL_MAX {
            return r;
        }
        let group = context_group(preview);
        let mut list = CellList { capacity: CELL_MAX as u32, count: count as u32, entries };
        let icons_on = key_icons_on();
        let mut info = CellInfo { cell, icons: [None; CELL_MAX] };
        let mut said = Vec::new();
        let mut rewrote = false;
        let mut from = "";
        for (n, slot) in list.entries.iter_mut().enumerate().take(count) {
            let text = (*slot & 0xffff_ffff) as u32;
            let hold = (*slot >> 32) & 0xff;
            if text == 0 {
                continue;
            }
            let (keys, source) = cell_keys(text, pad, group);
            from = source;
            let Some(&key) = keys.first() else { continue };
            // As the classic PC layout's prompts: the key's own icon beside the title's text.
            let icon = larp_game::prompts::native_icon(key);
            info.icons[n] = icon;
            // SAFETY: the UI thread, inside the title's fill.
            let label = title_text(text).unwrap_or_default();
            if icons_on && icon.is_some() {
                said.push(format!("[icon {:#x} {}] {label}", icon.unwrap_or(0), key_name(key)));
                continue;
            }
            // No icon for the key: the key's short name before the title's text.
            let words = format!("{} — {label}", key_name(key));
            let ours = joaat(&format!("larp_km_cell_{pad:x}_{hold}_{text:08x}"));
            if k3_live() {
                // SAFETY: the UI thread.
                if set_text(ours, &words, true) {
                    *slot = (*slot & !0xffff_ffff) | u64::from(ours);
                    rewrote = true;
                }
            }
            said.push(words);
        }
        if k3_live() && rewrote {
            // SAFETY: the title's function (bytes compared at install) with the
            // cell it just filled and a list of its own layout.
            std::mem::transmute::<usize, SetCellFn>(base() + SET_CELL)(cell, &list);
        }
        if let Some(index) = cell.checked_sub(model).map(|o| o / CELL_SIZE)
            && index < CELLS_IN_MODEL
        {
            CELLS_NOW.lock().unwrap_or_else(|e| e.into_inner())[index] = Some(info);
        }
        if CELL_LINES.fetch_add(1, Ordering::Relaxed) < 54 {
            tracing::info!(
                pad = %crate::inputnames::param_label(pad),
                context = preview,
                group,
                entries = count,
                keys_from = from,
                key_icons = icons_on,
                rewritten = k3_live(),
                "keymap screen: K3 cell of the Controls tab: {}",
                said.join(" | ")
            );
        }
        r
    }
}

/// What the cells' icons show with the keyboard: per cell (model order),
/// the cell and the key icon of each entry (`None`: no icon, the key is in
/// the text).
#[derive(Clone, Copy)]
struct CellInfo {
    cell: usize,
    icons: [Option<u32>; CELL_MAX],
}
static CELLS_NOW: Mutex<[Option<CellInfo>; CELLS_IN_MODEL]> = Mutex::new([None; CELLS_IN_MODEL]);
/// The pad icon each cell's token draws (`~INPUT_n~` of the prefab
/// `info_box_controller`), in the model's cell order (`0x238fd00`).
const CELL_ICONS: [u32; CELLS_IN_MODEL] = [39, 38, 35, 37, 34, 36, 4, 5, 6, 7, 33, 30, 32, 31, 17, 16, 26, 25];
/// A cell's current entry (`0x238fbc0` alternates it, `+0x34`).
const CELL_CURRENT: usize = 0x34;
/// The Controls tab is the one shown (the screen's update), and the frame
/// of that update: the flag counts only while the update runs.
static CONTROLS_SHOWN: AtomicBool = AtomicBool::new(false);
static CONTROLS_FRAME: AtomicU64 = AtomicU64::new(0);
const CONTROLS_TAB: u32 = 0x1b24_3adf;
/// Frames the flag outlives the screen's last update.
const CONTROLS_FRAMES: u64 = 4;

/// The Controls tab was shown by the screen's update of this frame or of
/// one of the last few.
fn controls_shown() -> bool {
    CONTROLS_SHOWN.load(Ordering::Acquire) && controls_fresh(CONTROLS_FRAME.load(Ordering::Acquire), larp_gpu::frame::current())
}

fn controls_fresh(updated: u64, now: u64) -> bool {
    now.saturating_sub(updated) <= CONTROLS_FRAMES
}
/// The title's last input (`[0xab7b114]`, `{param << 8 | device}`).
const LAST_INPUT_FRAME: usize = 0x0ab7_b114;

/// The keys' icons are drawn (`larp_game::prompts`' native icons in the
/// icon movie, `crate::prompticons` on) and the keyboard or mouse was used
/// last, as the title's own device byte says.
fn key_icons_on() -> bool {
    // SAFETY: every address here is the title's image or an object read out
    // of it (its globals, its live UI objects), read through
    // `crate::memcheck`'s checked copies; no Rust value owns that memory.
    unsafe {
        if !larp_game::prompts::native_requested() || !crate::prompticons::active() {
            return false;
        }
        let last = peek::<u32>(base() + LAST_INPUT_FRAME).unwrap_or(0);
        last == 0 || (last >> 8) & 0xf000 != 0x3000
    }
}

/// The icon list the icon draw gets (`0x2a52d80` arg 2): `i32` icons at
/// `+0`, count `+0x18`, then the rest the draw reads up to `+0x2f`.
const ICON_LIST_SIZE: usize = 0x30;
const ICON_LIST_COUNT: usize = 0x18;
type IconNumberFn = unsafe extern "C" fn(u32) -> u8;
static ICON_NUMBER_LINES: AtomicU64 = AtomicU64::new(0);

/// The source parameter of a native key icon number (`0x100 + VK`,
/// `0x200 + mouse`).
fn icon_param(n: u32) -> Option<u32> {
    match n {
        0x100..=0x1ff => Some(n - 0x100),
        0x200..=0x20b => Some(0x1000 + n - 0x200),
        _ => None,
    }
}

/// In place of `0x27f6c70`: the title's answer, or a native key icon the
/// icon movie has (so `~INPUT_333~` draws the M key's icon in a text).
unsafe extern "C" fn icon_number_hook(n: u32) -> u8 {
    let original = ORIGINAL_ICON_NUMBER.load(Ordering::Acquire);
    // SAFETY: the detour stored the copy before the hook could be reached.
    let title = unsafe { std::mem::transmute::<usize, IconNumberFn>(original)(n) };
    if title & 1 != 0 || !ACTIVE.load(Ordering::Acquire) || !k3_live() {
        return title;
    }
    let Some(param) = icon_param(n) else { return title };
    if larp_game::prompts::native_icon(param) != Some(n) {
        return title;
    }
    if ICON_NUMBER_LINES.fetch_add(1, Ordering::Relaxed) < 24 {
        tracing::info!(
            icon = n,
            key = %crate::keymap::key_name(param),
            shows = %larp_game::prompts::native_icon_text(n),
            "keymap screen: K4 the title's text token ~INPUT_{n}~ drawn as the native key icon Main_Button_{n} (0x27f6c70 accepts it)"
        );
    }
    1
}

type IconDrawFn =
    unsafe extern "C" fn(usize, usize, usize, usize, u8, u8, u8, u8, u8, usize, usize) -> u64;

static ICON_LINES: AtomicU64 = AtomicU64::new(0);

/// In place of `0x2a52d80` (the input icons' draw, one caller `0x1be3da0`):
/// on the Controls tab with the keyboard, a cell's pad icon becomes the key
/// icon of the action the cell shows (a copy of the list goes to the title).
#[allow(clippy::too_many_arguments)]
unsafe extern "C" fn icon_draw_hook(
    a: usize,
    list: usize,
    c: usize,
    d: usize,
    e: u8,
    f: u8,
    g: u8,
    h: u8,
    i: u8,
    j: usize,
    k: usize,
) -> u64 {
    // SAFETY: the title's own arguments of this call (or the caller's promise)
    // and objects read out of them or of its image, read through
    // `crate::memcheck`'s checked copies, on the title's thread.
    unsafe {
        let original = ORIGINAL_ICON_DRAW.load(Ordering::Acquire);
        // `LARP_PROMPT_RELAYOUT`: the text element laid out now drew input icons
        // (this module owns the detour of `0x2a52d80` when it is placed first).
        crate::promptrelayout::note_icon_draw();
        // SAFETY: the detour stored the copy before the hook could be reached.
        let call = |l: usize| { std::mem::transmute::<usize, IconDrawFn>(original)(a, l, c, d, e, f, g, h, i, j, k) };
        if !k3_live() || !controls_shown() || list == 0 || !key_icons_on() {
            return call(list);
        }
        let mut copy = [0u8; ICON_LIST_SIZE];
        if !crate::memcheck::read_bytes(list, &mut copy) {
            return call(list);
        }
        let count = u32::from_le_bytes(copy[ICON_LIST_COUNT..ICON_LIST_COUNT + 4].try_into().unwrap_or_default());
        if count != 1 {
            return call(list);
        }
        let pad_icon = u32::from_le_bytes(copy[0..4].try_into().unwrap_or_default());
        let Some(index) = CELL_ICONS.iter().position(|&n| n == pad_icon) else { return call(list) };
        let Some(info) = CELLS_NOW.lock().unwrap_or_else(|e| e.into_inner())[index] else { return call(list) };
        let current = peek::<u32>(info.cell + CELL_CURRENT).map_or(0, |n| n as usize).min(CELL_MAX - 1);
        let key_icon = info.icons[current].or(info.icons[0]);
        match key_icon {
            Some(icon) => copy[0..4].copy_from_slice(&icon.to_le_bytes()),
            // No key icon for the cell's action: no pad picture either (the key
            // is in the cell's text).
            None => copy[ICON_LIST_COUNT..ICON_LIST_COUNT + 4].copy_from_slice(&0u32.to_le_bytes()),
        }
        let key_icon = key_icon.unwrap_or(0);
        if ICON_LINES.fetch_add(1, Ordering::Relaxed) < 18 {
            tracing::info!(
                pad_icon,
                key_icon = format_args!("{key_icon:#x}"),
                shows = %larp_game::prompts::native_icon_text(key_icon),
                "keymap screen: K3 the cell's pad icon drawn as the key icon of its action (0x2a52d80, Main_Button_{key_icon})"
            );
        }
        call(copy.as_ptr() as usize)
    }
}

type ScreenUpdateFn = unsafe extern "C" fn(usize) -> u64;

/// In place of `0x2350ff0`: the title's update, then whether the Controls
/// tab is the one shown (for the cells' icons).
unsafe extern "C" fn screen_update_hook(screen: usize) -> u64 {
    let original = ORIGINAL_SCREEN_UPDATE.load(Ordering::Acquire);
    // SAFETY: the detour stored the copy before the hook could be reached.
    let r = unsafe { std::mem::transmute::<usize, ScreenUpdateFn>(original)(screen) };
    if screen == 0 || !ACTIVE.load(Ordering::Acquire) {
        return r;
    }
    // SAFETY: the screen the title updates, its provider and list (fields
    // the title reads the same way), read through `crate::memcheck`.
    let tab = unsafe { peek::<u32>(screen + SCREEN_PROVIDER + PROVIDER_LIST + LIST_TAB) };
    CONTROLS_SHOWN.store(tab == Some(CONTROLS_TAB), Ordering::Release);
    CONTROLS_FRAME.store(larp_gpu::frame::current(), Ordering::Release);
    r
}

// ---------------------------------------------------------------------------
// Install.
// ---------------------------------------------------------------------------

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

/// A function another module may have detoured: its own entry, or a jump
/// with the rest of its code as it was.
fn function_matches(base: usize, rva: usize, code: &[u8]) -> bool {
    bytes_match(base, rva, code)
        || (bytes_match(base, rva, &[0xe9]) && bytes_match(base, rva + DETOURED_FROM, &code[DETOURED_FROM..]))
}

/// Places the hooks when `LARP_KEYMAP_SCREEN` is `log` or `1` and every
/// function and reference used is build 1.0.2.1's. After
/// another module.
///
/// # Safety
/// `base` is the mapped title image and no title thread runs yet.
pub unsafe fn install(base: usize) {
    let mode = *MODE;
    if mode == Mode::Off {
        return;
    }
    let exact: [(&str, usize, &[u8]); 8] = [
        ("2390070 (fill a cell)", FILL_CELL, &FILL_CELL_CODE),
        ("2350ff0 (settings screen update)", SCREEN_UPDATE, &SCREEN_UPDATE_CODE),
        ("238faa0 (set a cell)", SET_CELL, &SET_CELL_CODE),
        ("c3f5fb (text lookup call)", TEXT_SITE_A, &TEXT_SITE_A_CODE),
        ("375d28c (text lookup call)", TEXT_SITE_B, &TEXT_SITE_B_CODE),
        ("2a52d80 (input icons' draw)", ICON_DRAW, &ICON_DRAW_CODE),
        ("27f6c70 (icon number check)", ICON_NUMBER, &ICON_NUMBER_CODE),
        ("1d87266 (its one call)", ICON_NUMBER_CALL, &ICON_NUMBER_CALL_CODE),
    ];
    let detoured: [(&str, usize, &[u8]); 1] = [("37580d0 (text lookup)", TEXT_LOOKUP, &TEXT_LOOKUP_CODE)];
    let bad = exact
        .iter()
        .find(|&&(_, rva, code)| !bytes_match(base, rva, code))
        .or_else(|| detoured.iter().find(|&&(_, rva, code)| !function_matches(base, rva, code)));
    if let Some(&(what, rva, _)) = bad {
        tracing::warn!(
            at = format_args!("{:#x}", PREFERRED + rva),
            function = what,
            "keymap screen: not build 1.0.2.1's code: no hooks (LARP_KEYMAP_SCREEN ignored)"
        );
        return;
    }
    BASE.store(base, Ordering::Release);
    LazyLock::force(&CELLS);
    let mnk = crate::modules::gameinput::mouse::mnk_enabled();

    // Call sites (the calls go on to the title's function, or to the
    // detour another module put in front of it).
    let sites: [(&str, usize, &[u8; 5], usize); 2] = [
        ("c3f5fb (text lookup call)", TEXT_SITE_A, &TEXT_SITE_A_CODE, text_site as *const () as usize),
        ("375d28c (text lookup call)", TEXT_SITE_B, &TEXT_SITE_B_CODE, text_site as *const () as usize),
    ];
    for (what, rva, old, hook) in sites {
        // SAFETY: the caller's promise; a direct call whose bytes were compared.
        if let Err(e) = unsafe { larp_loader::call_site(base + rva, old, hook) } {
            tracing::warn!(function = what, error = %e, "keymap screen: call site not patched: the rest left out");
            return;
        }
    }
    let detours: [(&str, usize, &[u8], usize, &AtomicUsize); 4] = [
        ("2350ff0 (settings screen update)", SCREEN_UPDATE, &SCREEN_UPDATE_PROLOGUE, screen_update_hook as *const () as usize, &ORIGINAL_SCREEN_UPDATE),
        ("27f6c70 (icon number check)", ICON_NUMBER, &ICON_NUMBER_PROLOGUE, icon_number_hook as *const () as usize, &ORIGINAL_ICON_NUMBER),
        ("2a52d80 (input icons' draw)", ICON_DRAW, &ICON_DRAW_PROLOGUE, icon_draw_hook as *const () as usize, &ORIGINAL_ICON_DRAW),
        ("2390070 (fill a cell)", FILL_CELL, &FILL_CELL_PROLOGUE, fill_cell_hook as *const () as usize, &ORIGINAL_FILL_CELL),
    ];
    for (what, rva, prologue, hook, original) in detours {
        // SAFETY: the caller's promise; whole instructions without branches
        // or RIP-relative operands at the function's entry (read in 1.0.2.1).
        if let Err(e) = unsafe { larp_loader::detour(base + rva, prologue, &[], hook, original) } {
            tracing::warn!(function = what, error = %e, "keymap screen: hook not placed: the rest left out");
            return;
        }
    }
    // With `log` the hooks only log: K3 shows the texts it would give.
    let on = mode == Mode::On;
    ACTIVE.store(true, Ordering::Release);
    tracing::info!(
        mode = ?mode,
        cells = on && *CELLS && mnk,
        keyboard_and_mouse = mnk,
        keymap = crate::keymap::requested(),
        "keymap screen: hooks placed (K3 cells of the Controls tab; build 1.0.2.1)"
    );
    if on && *CELLS && !mnk {
        tracing::info!("keymap screen: K3 off: LARP_CONTROLS=pad (the cells keep the pad)");
    }
    // The setting itself is read again each time ([`k3_live`]).
    K3_LIVE.store(on && *CELLS, Ordering::Release);
}

/// K3 rewrites (not only logs) the cells: `LARP_KEYMAP_SCREEN=1` and the
/// cells on at install, and keyboard+mouse on now (`controls.ini` can turn
/// it off in game).
static K3_LIVE: AtomicBool = AtomicBool::new(false);

fn k3_live() -> bool {
    K3_LIVE.load(Ordering::Acquire) && crate::modules::gameinput::mouse::mnk_enabled()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_controls_flag_lapses_when_the_screen_stops_updating() {
        assert!(controls_fresh(100, 100));
        assert!(controls_fresh(100, 100 + CONTROLS_FRAMES));
        assert!(!controls_fresh(100, 101 + CONTROLS_FRAMES));
        assert!(controls_fresh(100, 99));
    }

    #[test]
    fn the_same_words_are_not_made_again() {
        let at = leak_words("Space — Jump");
        assert!(same_words(at, "Space — Jump"));
        assert!(!same_words(at, "Space — Sprint"));
        assert!(!same_words(0, "Space — Jump"));
        // SAFETY: made by `leak_words` just above, freed once here.
        drop(unsafe { std::ffi::CString::from_raw(at as *mut std::ffi::c_char) });
    }

    #[test]
    fn key_names_are_short_and_localised() {
        assert_eq!(key_name(0x0d), "Enter");
        assert_eq!(key_name(0x1b), "Esc");
        assert_eq!(key_name(u32::from(b'A')), "A");
        assert_eq!(key_name(0x70), "F1");
        assert_eq!(key_name(0x60), "Num 0");
        for (tag, space) in [("en", "Space"), ("pt-BR", "Espaço")] {
            assert_eq!(larp_core::i18n::lookup_for(tag, "keymap_page.key.space"), Some(space));
        }
    }

}
