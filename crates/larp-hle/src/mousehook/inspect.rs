//! Read-only detector for the in-hand item interaction on the checked title build.

use std::sync::atomic::{AtomicUsize, Ordering};

use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

use super::{LOCAL_PLAYER, UI_APP_ACTIVE, UI_APP_MGR, bytes, ptr_ok};

const FIND_ITEM_TASK: usize = 0x04f3_e9a0;
const FIND_ITEM_TASK_ENTRY: [u8; 9] = [0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x28, 0x44];
const HAS_TAG: usize = 0x0114_6370;
const HAS_TAG_ENTRY: [u8; 9] = [0x56, 0x57, 0x0f, 0xb7, 0x05, 0x2f, 0x58, 0x15, 0x08];
const INSPECTION_TAG: u32 = 0x5191_c7fe;
const INSPECT_TEXT_APP: u32 = 0xc2da_7498;
const FLIPPED_SIDE_FLAG: u64 = 0x0400_0000_0000_0000;

static BASE: AtomicUsize = AtomicUsize::new(0);

pub(super) fn arm(base: usize, app_functions_checked: bool) {
    if app_functions_checked
        && bytes(base, FIND_ITEM_TASK, FIND_ITEM_TASK_ENTRY.len()) == FIND_ITEM_TASK_ENTRY
        && bytes(base, HAS_TAG, HAS_TAG_ENTRY.len()) == HAS_TAG_ENTRY
    {
        BASE.store(base, Ordering::Release);
    }
}

pub(crate) fn active() -> bool {
    let base = BASE.load(Ordering::Acquire);
    base != 0 && in_hand(base).unwrap_or(false)
}

fn in_hand(base: usize) -> Option<bool> {
    let player = u64::from_le_bytes(read((base + LOCAL_PLAYER) as u64)?);
    let handle = u32::from_le_bytes(read(player.checked_add(0x9c)?)?);
    if handle & 0x003e_0000 != 0x0006_0000 {
        return None;
    }

    type FindTask = unsafe extern "system" fn(u32, bool, u32) -> u64;
    // SAFETY: checked at arm; these arguments are used for the same query at 0x1436b0c11.
    let task = unsafe {
        let find: FindTask = std::mem::transmute(base + FIND_ITEM_TASK);
        find(handle, false, u32::MAX)
    };
    if !ptr_ok(task) {
        return None;
    }
    let task_fields = read::<0x53c>(task + 0xd0)?;
    let task_word = u32::from_le_bytes(task_fields[..4].try_into().unwrap());
    if task_word & 0x7ff != 0x162 {
        return None;
    }
    let record = u64::from_le_bytes(task_fields[0x320..0x328].try_into().unwrap());
    if !ptr_ok(record) {
        return None;
    }
    let record_fields = read::<0x14>(record + 0x38)?;
    let flags = u64::from_le_bytes(record_fields[..8].try_into().unwrap());
    let tag_set = u32::from_le_bytes(record_fields[0x10..].try_into().unwrap());
    let side = u32::from_le_bytes(task_fields[0x538..].try_into().unwrap());
    if !hands_on_phase(flags, side) {
        return None;
    }

    type HasTag = unsafe extern "system" fn(u32, u32) -> bool;
    // SAFETY: checked at arm; the title passes these two hash arguments at 0x1424bb653.
    let tagged = unsafe {
        let has_tag: HasTag = std::mem::transmute(base + HAS_TAG);
        has_tag(tag_set, INSPECTION_TAG)
    };
    if !tagged {
        return None;
    }
    Some(!text_overlay_active(base)?)
}

fn hands_on_phase(flags: u64, side: u32) -> bool {
    // The tag persists through put-away, but flipping changes only this one phase bit.
    matches!(side, 1 | 2) && (flags & !FLIPPED_SIDE_FLAG) == 0x0100_1920
}

fn text_overlay_active(base: usize) -> Option<bool> {
    let manager = u64::from_le_bytes(read((base + UI_APP_MGR) as u64)?);
    let fields = read::<0x2a>(manager)?;
    let entries = u64::from_le_bytes(fields[0x20..0x28].try_into().unwrap());
    let count = u16::from_le_bytes(fields[0x28..].try_into().unwrap());
    if !ptr_ok(entries) || !(1..=256).contains(&count) {
        return None;
    }
    type IsAppActive = unsafe extern "system" fn(*const u8, u16, u32) -> bool;
    // SAFETY: checked at arm; this is the same app table lookup as for the phone.
    unsafe {
        let active: IsAppActive = std::mem::transmute(base + UI_APP_ACTIVE);
        Some(active(entries as *const u8, count, INSPECT_TEXT_APP))
    }
}

fn read<const N: usize>(address: u64) -> Option<[u8; N]> {
    if !ptr_ok(address) {
        return None;
    }
    let mut data = [0; N];
    // SAFETY: the OS checks the source; `data` is writable for exactly N bytes.
    let copied = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const _,
            data.as_mut_ptr().cast(),
            N,
            std::ptr::null_mut(),
        )
    };
    (copied != 0).then_some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hands_on_phase_accepts_both_sides_and_rejects_put_away() {
        for side in [1, 2] {
            assert!(hands_on_phase(0x0100_1920, side));
            assert!(hands_on_phase(0x0400_0000_0100_1920, side));
            for flags in [
                0,
                0x0920,
                0x0008_0900,
                0x0010_0900,
                0x0010_0800,
                0x0200_0000_0100_1920,
            ] {
                assert!(!hands_on_phase(flags, side), "side {side} flags {flags:#x}");
            }
        }
        for side in [0, 3, u32::MAX] {
            assert!(!hands_on_phase(0x0100_1920, side));
            assert!(!hands_on_phase(0x0400_0000_0100_1920, side));
        }
    }
}
