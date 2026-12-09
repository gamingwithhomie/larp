//! Layered windows a mod shows over the title's window (ViceHook's overlay,
//! which its plugins' menus and its console draw on) drawn into the frames
//! presented instead, as a placed picture ([`super::show_placed`]).
//!
//! A window over the title's only shows while the desktop composes the
//! screen: presented straight to the screen (frame generation's presents
//! often are), the title's frames hide it, and it shows for a moment after
//! Alt+Tab. Drawn into the frames where larp's own panels are, it shows on
//! every frame.
//!
//! [`take_over`] points a mod's imports of `UpdateLayeredWindow` and
//! `ShowWindow` at hooks here. A window it paints with a 32-bit DIB is taken:
//! its picture, cropped to what it covers, is placed at the same place of
//! the output, and the window itself is never painted (a layered window
//! never painted shows nothing). Hiding it hides the picture.
//!
//! Its imports of `GetClientRect` are pointed here too: the title's window
//! says its client area is as large as the frames presented, which may be
//! larger than the window (a swap chain larger than the monitor), so the
//! mod paints at the frames' own size and its picture is placed pixel for
//! pixel.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{BLENDFUNCTION, DIBSECTION, GetCurrentObject, GetObjectW, HDC, OBJ_BITMAP, ScreenToClient};

type UpdateFn =
    unsafe extern "system" fn(HWND, HDC, *const POINT, *const SIZE, HDC, *const POINT, u32, *const BLENDFUNCTION, u32) -> i32;
type ShowFn = unsafe extern "system" fn(HWND, i32) -> i32;
type ClientFn = unsafe extern "system" fn(HWND, *mut RECT) -> i32;

static UPDATE: AtomicUsize = AtomicUsize::new(0);
static SHOW: AtomicUsize = AtomicUsize::new(0);
static CLIENT: AtomicUsize = AtomicUsize::new(0);
/// The window whose picture is placed.
static TAKEN: AtomicUsize = AtomicUsize::new(0);
/// The window it stands over (the title's).
static OWNER: AtomicUsize = AtomicUsize::new(0);
/// The size of the frames presented, width in the high half: 0 before the first.
static OUTPUT: AtomicU64 = AtomicU64::new(0);

const SW_HIDE: i32 = 0;
const GW_OWNER: u32 = 4;

/// Points the imports of `UpdateLayeredWindow`, `ShowWindow` and `GetClientRect` of the
/// module loaded from `path` at this module's hooks.
pub fn take_over(path: &Path) {
    let Some(module) = module_of(path) else { return };
    let Some(user32) = system_module("user32.dll") else { return };
    let update = export(user32, c"UpdateLayeredWindow");
    let show = export(user32, c"ShowWindow");
    let client = export(user32, c"GetClientRect");
    let (Some(update), Some(show), Some(client)) = (update, show, client) else { return };
    let _ = UPDATE.compare_exchange(0, update, Ordering::AcqRel, Ordering::Acquire);
    let _ = SHOW.compare_exchange(0, show, Ordering::AcqRel, Ordering::Acquire);
    let _ = CLIENT.compare_exchange(0, client, Ordering::AcqRel, Ordering::Acquire);
    let hooks = [
        (update, update_hook as *const () as usize),
        (show, show_hook as *const () as usize),
        (client, client_hook as *const () as usize),
    ];
    // SAFETY: a module loaded in this process; its import address table is
    // patched entry by entry, and a hook forwards to what the entry held.
    let patched = unsafe { patch_imports(module, &hooks) };
    if patched > 0 {
        tracing::info!(path = %path.display(), patched, "overlay: its layered windows are drawn into the frames");
    }
}

/// Takes `hwnd`'s picture from `src` into the placed picture: true when
/// taken (the window is not painted), false to let the window be painted.
///
/// # Safety
/// The arguments are those `UpdateLayeredWindow` was called with.
unsafe fn take(hwnd: HWND, dst: *const POINT, size: *const SIZE, src_dc: HDC, src: *const POINT) -> bool {
    if dst.is_null() || size.is_null() || src_dc.is_null() {
        return false;
    }
    // SAFETY: plain queries on live handles.
    let owner = unsafe { GetWindow(hwnd, GW_OWNER) };
    if owner.is_null() {
        return false;
    }
    let mut dib: DIBSECTION = unsafe { std::mem::zeroed() };
    // SAFETY: as above; `dib` is as large as asked.
    let read = unsafe {
        let bitmap = GetCurrentObject(src_dc, OBJ_BITMAP as u32);
        GetObjectW(bitmap, std::mem::size_of::<DIBSECTION>() as i32, (&raw mut dib).cast())
    };
    let bm = dib.dsBm;
    if read != std::mem::size_of::<DIBSECTION>() as i32 || bm.bmBits.is_null() || bm.bmBitsPixel != 32 {
        return false;
    }
    // SAFETY: non-null, checked above.
    let (dst, size) = unsafe { (*dst, *size) };
    let from = if src.is_null() { POINT { x: 0, y: 0 } } else { unsafe { *src } };
    if size.cx <= 0 || size.cy <= 0 || from.x < 0 || from.y < 0 || from.x + size.cx > bm.bmWidth || from.y + size.cy > bm.bmHeight.abs() {
        return false;
    }
    // ponytail: GetObject reports a top-down DIB's height as positive, so rows are read top-down
    // as ViceHook paints them; a mod painting a bottom-up DIB would show flipped.
    let rows = bm.bmHeight.unsigned_abs() as usize;
    let pitch = bm.bmWidthBytes as usize;
    // SAFETY: the DIB's bits, `rows` rows of `pitch` bytes, live while it is selected.
    let bits = unsafe { std::slice::from_raw_parts(bm.bmBits as *const u8, rows * pitch) };
    let pixel = |x: usize, y: usize| {
        let at = y * pitch + x * 4;
        [bits[at], bits[at + 1], bits[at + 2], bits[at + 3]]
    };
    let (x0, y0) = (from.x as usize, from.y as usize);
    let (w, h) = (size.cx as usize, size.cy as usize);
    TAKEN.store(hwnd as usize, Ordering::Release);
    OWNER.store(owner as usize, Ordering::Release);
    let Some((left, top, right, bottom)) = covered(w, h, |x, y| pixel(x0 + x, y0 + y)[3]) else {
        super::hide_placed();
        return true;
    };
    let mut pixels = Vec::with_capacity((right - left) * (bottom - top));
    for y in top..bottom {
        for x in left..right {
            pixels.push(straight(pixel(x0 + x, y0 + y)));
        }
    }
    let mut corner = POINT { x: dst.x + left as i32, y: dst.y + top as i32 };
    let mut client = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: plain queries on live handles; `client` is writable.
    let placed = unsafe { ScreenToClient(owner, &mut corner) != 0 && client_hook(owner, &mut client) != 0 };
    if !placed || client.right <= 0 || client.bottom <= 0 {
        return false;
    }
    let picture = Placed {
        at: (corner.x, corner.y),
        width: (right - left) as u32,
        height: (bottom - top) as u32,
        pixels,
        client: (client.right as u32, client.bottom as u32),
    };
    super::show_placed(Arc::new(move |width, height| picture.on(width, height)));
    true
}

/// A taken picture: where it stands in the window's client area, and that
/// area's size, to put it on an output of another size.
struct Placed {
    at: (i32, i32),
    width: u32,
    height: u32,
    pixels: Vec<[u8; 4]>,
    client: (u32, u32),
}

impl Placed {
    /// The picture put on an output `width` x `height`: scaled by the
    /// output's size over the client area's (nearest pixel), cut to the
    /// output.
    fn on(&self, width: u32, height: u32) -> Option<((u32, u32), u32, u32, Vec<[u8; 4]>)> {
        OUTPUT.store(u64::from(width) << 32 | u64::from(height), Ordering::Release);
        let (sx, sy) = (width as f32 / self.client.0 as f32, height as f32 / self.client.1 as f32);
        let x0 = (self.at.0 as f32 * sx).round() as i64;
        let y0 = (self.at.1 as f32 * sy).round() as i64;
        let w = ((self.width as f32 * sx).round() as i64).max(1);
        let h = ((self.height as f32 * sy).round() as i64).max(1);
        let (left, top) = (x0.max(0), y0.max(0));
        let (right, bottom) = ((x0 + w).min(i64::from(width)), (y0 + h).min(i64::from(height)));
        if right <= left || bottom <= top {
            return None;
        }
        let mut pixels = Vec::with_capacity(((right - left) * (bottom - top)) as usize);
        for y in top..bottom {
            let from_y = (((y - y0) as f32 / sy) as u32).min(self.height - 1);
            for x in left..right {
                let from_x = (((x - x0) as f32 / sx) as u32).min(self.width - 1);
                pixels.push(self.pixels[(from_y * self.width + from_x) as usize]);
            }
        }
        Some(((left as u32, top as u32), (right - left) as u32, (bottom - top) as u32, pixels))
    }
}

unsafe extern "system" fn update_hook(
    hwnd: HWND,
    dst_dc: HDC,
    dst: *const POINT,
    size: *const SIZE,
    src_dc: HDC,
    src: *const POINT,
    key: u32,
    blend: *const BLENDFUNCTION,
    flags: u32,
) -> i32 {
    // SAFETY: the arguments `UpdateLayeredWindow` was called with.
    if unsafe { take(hwnd, dst, size, src_dc, src) } {
        return 1;
    }
    // SAFETY: set before any import points here, to the real function.
    let update: UpdateFn = unsafe { std::mem::transmute(UPDATE.load(Ordering::Acquire)) };
    unsafe { update(hwnd, dst_dc, dst, size, src_dc, src, key, blend, flags) }
}

unsafe extern "system" fn show_hook(hwnd: HWND, command: i32) -> i32 {
    if command == SW_HIDE && hwnd as usize == TAKEN.load(Ordering::Acquire) {
        super::hide_placed();
    }
    // SAFETY: as in `update_hook`.
    let show: ShowFn = unsafe { std::mem::transmute(SHOW.load(Ordering::Acquire)) };
    unsafe { show(hwnd, command) }
}

/// `GetClientRect`, but the title's window answers the size of the frames
/// presented once one was.
unsafe extern "system" fn client_hook(hwnd: HWND, rect: *mut RECT) -> i32 {
    // SAFETY: as in `update_hook`.
    let client: ClientFn = unsafe { std::mem::transmute(CLIENT.load(Ordering::Acquire)) };
    let done = unsafe { client(hwnd, rect) };
    let output = OUTPUT.load(Ordering::Acquire);
    if done == 0 || rect.is_null() || output == 0 || hwnd as usize != OWNER.load(Ordering::Acquire) {
        return done;
    }
    // SAFETY: non-null, and just written by `GetClientRect`.
    unsafe { *rect = RECT { left: 0, top: 0, right: (output >> 32) as i32, bottom: (output & 0xFFFF_FFFF) as i32 } };
    done
}

/// The smallest box (left, top, right, bottom; right and bottom past it) of
/// a `w` x `h` picture holding every pixel `alpha` says is not clear.
fn covered(w: usize, h: usize, alpha: impl Fn(usize, usize) -> u8) -> Option<(usize, usize, usize, usize)> {
    let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if alpha(x, y) != 0 {
                left = left.min(x);
                right = right.max(x + 1);
                top = top.min(y);
                bottom = bottom.max(y + 1);
            }
        }
    }
    (right > left).then_some((left, top, right, bottom))
}

/// A DIB's premultiplied BGRA pixel as straight RGBA.
fn straight([b, g, r, a]: [u8; 4]) -> [u8; 4] {
    if a == 0 {
        return [0, 0, 0, 0];
    }
    let un = |c: u8| ((u32::from(c) * 255 + u32::from(a) / 2) / u32::from(a)).min(255) as u8;
    [un(r), un(g), un(b), a]
}

/// Replaces each import address of `module` equal to a `(from, to)` pair's
/// `from` with its `to`. Returns how many were replaced.
///
/// # Safety
/// `module` is the base of a 64-bit image mapped in this process.
unsafe fn patch_imports(module: usize, pairs: &[(usize, usize)]) -> usize {
    use windows_sys::Win32::System::Memory::{PAGE_READWRITE, VirtualProtect};
    let read32 = |at: usize| unsafe { std::ptr::read_unaligned(at as *const u32) } as usize;
    let nt = module + read32(module + 0x3C);
    // The optional header's import directory: its RVA and size.
    let (imports, size) = (read32(nt + 0x90), read32(nt + 0x94));
    if imports == 0 || size == 0 {
        return 0;
    }
    let mut patched = 0;
    let mut descriptor = module + imports;
    loop {
        let (name, first_thunk) = (read32(descriptor + 12), read32(descriptor + 16));
        if name == 0 || first_thunk == 0 {
            break;
        }
        let mut slot = module + first_thunk;
        loop {
            // SAFETY: an entry of the import address table, which ends with a zero.
            let held = unsafe { std::ptr::read_volatile(slot as *const usize) };
            if held == 0 {
                break;
            }
            if let Some(&(_, to)) = pairs.iter().find(|&&(from, _)| from == held) {
                let mut old = 0;
                // SAFETY: the slot is inside the mapped image.
                if unsafe { VirtualProtect(slot as *const _, 8, PAGE_READWRITE, &mut old) } != 0 {
                    unsafe { std::ptr::write_volatile(slot as *mut usize, to) };
                    unsafe { VirtualProtect(slot as *const _, 8, old, &mut old) };
                    patched += 1;
                }
            }
            slot += 8;
        }
        descriptor += 20;
    }
    patched
}

fn module_of(path: &Path) -> Option<usize> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: NUL-terminated UTF-16 path.
    let module = unsafe { GetModuleHandleW(wide.as_ptr()) };
    (!module.is_null()).then_some(module as usize)
}

fn system_module(name: &str) -> Option<usize> {
    use windows_sys::Win32::System::LibraryLoader::LoadLibraryA;
    let name = std::ffi::CString::new(name).ok()?;
    // SAFETY: NUL-terminated name.
    let module = unsafe { LoadLibraryA(name.as_ptr().cast()) };
    (!module.is_null()).then_some(module as usize)
}

fn export(module: usize, name: &std::ffi::CStr) -> Option<usize> {
    use windows_sys::Win32::System::LibraryLoader::GetProcAddress;
    // SAFETY: a loaded module and a NUL-terminated name.
    unsafe { GetProcAddress(module as _, name.as_ptr().cast()) }.map(|f| f as usize)
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetWindow(hwnd: HWND, command: u32) -> HWND;
}

#[cfg(test)]
mod tests {
    use super::{Placed, covered, straight};

    #[test]
    fn the_box_holds_every_pixel_that_is_not_clear() {
        let alpha = |x: usize, y: usize| u8::from((2..5).contains(&x) && (1..3).contains(&y)) * 200;
        assert_eq!(covered(8, 6, alpha), Some((2, 1, 5, 3)));
        assert_eq!(covered(8, 6, |_, _| 0), None);
    }

    #[test]
    fn premultiplied_bgra_comes_out_straight_rgba() {
        assert_eq!(straight([0, 0, 128, 128]), [255, 0, 0, 128]);
        assert_eq!(straight([10, 20, 30, 255]), [30, 20, 10, 255]);
        assert_eq!(straight([5, 5, 5, 0]), [0, 0, 0, 0]);
    }

    #[test]
    fn a_picture_keeps_its_place_on_an_output_of_the_clients_size_and_scales_with_another() {
        let picture = Placed { at: (100, 50), width: 2, height: 2, pixels: vec![[1, 2, 3, 4]; 4], client: (1000, 500) };
        let (at, w, h, pixels) = picture.on(1000, 500).unwrap();
        assert_eq!((at, w, h, pixels.len()), ((100, 50), 2, 2, 4));
        let (at, w, h, _) = picture.on(2000, 1000).unwrap();
        assert_eq!((at, w, h), ((200, 100), 4, 4));
    }

    #[test]
    fn a_picture_past_the_output_is_cut_to_it() {
        let picture = Placed { at: (-1, 0), width: 3, height: 1, pixels: vec![[9, 9, 9, 9]; 3], client: (10, 10) };
        let (at, w, h, _) = picture.on(10, 10).unwrap();
        assert_eq!((at, w, h), ((0, 0), 2, 1));
    }
}
