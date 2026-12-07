//! The mouse moves the performance panel. While the settings menu is open the mouse is let go
//! (`crate::modules::gameinput::mouse`), and the left button held on the small or the medium
//! panel drags it; where it is let go is kept in the menu's file beside the panels' corner
//! (`panel_at`), and choosing a corner in the menu puts the panel back in one. The panel's
//! place and its drawing are `larp_gpu::overlay::panels`'; here are the window's messages.
//!
//! With the menu closed, or the pointer anywhere but on the panel, every message goes on to the
//! title and the play's mouse as before. With it open and the pointer on the panel, the
//! pointer's shape is set here (the four-way arrow, put back to the plain one as it leaves), and
//! a press on the panel, the moves while it is held and its release are the drag's alone. The
//! panel is not moved while the environment fixes its corner or its place.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use larp_gpu::overlay::panels;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging as wm;

/// A point of a client area `size` as shares of it across and down: 0 to 1 inside it, past that
/// outside (the mouse is captured while it drags, so it goes on past the window's edges).
fn shares((x, y): (i32, i32), (width, height): (i32, i32)) -> Option<(f32, f32)> {
    (width > 0 && height > 0).then(|| (x as f32 / width as f32, y as f32 / height as f32))
}

/// A mouse message's point (its `lparam`: two signed words, client pixels).
fn point_of(lparam: isize) -> (i32, i32) {
    (i32::from(lparam as u16 as i16), i32::from((lparam >> 16) as u16 as i16))
}

fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut rect = RECT::default();
    // SAFETY: a plain query of the window whose message this is.
    if unsafe { wm::GetClientRect(hwnd, &mut rect) } == 0 {
        return (0, 0);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

/// Where the pointer is now, as shares of the window's client area.
fn pointer(hwnd: HWND) -> Option<(f32, f32)> {
    let mut at = POINT::default();
    // SAFETY: plain queries; `at` is ours.
    if unsafe { wm::GetCursorPos(&mut at) == 0 || ScreenToClient(hwnd, &mut at) == 0 } {
        return None;
    }
    shares((at.x, at.y), client_size(hwnd))
}

/// Whether the mouse may take the panel now: the menu is open (so the mouse is free) and
/// nothing fixes the panel's place.
fn may_move() -> bool {
    crate::settings::is_open() && !crate::settings::panel_place_fixed()
}

/// The client pixel the button went down at, as `x << 32 | y` (each as its 32 bits), and
/// whether the pointer has left the system's slack around it since: until it has, the press is a
/// click and the panel stays where it is (a hand is not still, and a panel moved a pixel out of
/// its corner would be kept as moved).
static PRESSED_AT: AtomicU64 = AtomicU64::new(0);
static DRAGGING: AtomicBool = AtomicBool::new(false);

/// Whether a pointer that went down at `from` and is at `to` has gone past the slack: `slack`
/// pixels across or down (Windows' own measure of where a drag begins).
fn past_slack(from: (i32, i32), to: (i32, i32), slack: (i32, i32)) -> bool {
    (to.0 - from.0).abs() >= slack.0.max(1) || (to.1 - from.1).abs() >= slack.1.max(1)
}

/// Whether the pointer, now at `to`, drags the panel: always once it has left the slack.
fn dragging(to: (i32, i32)) -> bool {
    if DRAGGING.load(Ordering::Relaxed) {
        return true;
    }
    let at = PRESSED_AT.load(Ordering::Relaxed);
    let from = ((at >> 32) as u32 as i32, at as u32 as i32);
    // SAFETY: plain queries of the system's metrics.
    let slack = unsafe { (wm::GetSystemMetrics(wm::SM_CXDRAG), wm::GetSystemMetrics(wm::SM_CYDRAG)) };
    let past = past_slack(from, to, slack);
    DRAGGING.store(past, Ordering::Relaxed);
    past
}

/// Whether the pointer is the four-way arrow set here.
static FOUR_WAY: AtomicBool = AtomicBool::new(false);

fn set_cursor(shape: windows_sys::core::PCWSTR) {
    // SAFETY: a system cursor (no module), set on the window's own thread.
    unsafe { wm::SetCursor(wm::LoadCursorW(std::ptr::null_mut(), shape)) };
}

/// The panel is let go where it is, and its place kept if it was moved.
fn let_go() {
    if let Some(at) = panels::let_go() {
        crate::settings::panel_put(&at);
    }
}

/// A message of the title's window, before the title or the play mouse gets it (the window's
/// thread). True if it was the drag's: the caller answers it and hands it no further.
pub(crate) fn on_message(hwnd: HWND, message: u32, lparam: isize) -> bool {
    let mut held = panels::held();
    if held && !crate::settings::is_open() {
        // The menu closed with the panel in hand (a key or the pad): it stays where it is, and
        // the mouse is the play's again.
        let_go();
        // SAFETY: the capture `WM_LBUTTONDOWN` took, on the same thread.
        unsafe { ReleaseCapture() };
        held = false;
    }
    match message {
        wm::WM_LBUTTONDOWN if !held && may_move() => {
            let at = point_of(lparam);
            let Some((nx, ny)) = shares(at, client_size(hwnd)) else {
                return false;
            };
            if !panels::hold(nx, ny) {
                return false;
            }
            PRESSED_AT.store(u64::from(at.0 as u32) << 32 | u64::from(at.1 as u32), Ordering::Relaxed);
            DRAGGING.store(false, Ordering::Relaxed);
            // SAFETY: the window's own thread. The moves and the button's release then come
            // here wherever the pointer goes.
            unsafe { SetCapture(hwnd) };
            true
        }
        wm::WM_MOUSEMOVE if held => {
            let to = point_of(lparam);
            if dragging(to)
                && let Some((nx, ny)) = shares(to, client_size(hwnd))
            {
                panels::drag(nx, ny);
            }
            true
        }
        wm::WM_LBUTTONUP if held => {
            // Let go first: the capture's release sends `WM_CAPTURECHANGED` at once.
            let_go();
            // SAFETY: the capture `WM_LBUTTONDOWN` took, on the same thread.
            unsafe { ReleaseCapture() };
            true
        }
        // The capture was taken away, or the window lost the focus: no release is coming.
        wm::WM_CAPTURECHANGED if held => {
            let_go();
            false
        }
        wm::WM_KILLFOCUS if held => {
            let_go();
            // SAFETY: as at the button's release.
            unsafe { ReleaseCapture() };
            false
        }
        // The four-way arrow over a panel that can be taken, and while it is held: the one
        // sign there is of it (and the one pointer a pad's player sees, whose own is hidden).
        wm::WM_SETCURSOR if lparam as u16 == wm::HTCLIENT as u16 => {
            let on_panel = held
                || (may_move() && pointer(hwnd).is_some_and(|(nx, ny)| panels::over(nx, ny)));
            if on_panel {
                set_cursor(wm::IDC_SIZEALL);
                FOUR_WAY.store(true, Ordering::Relaxed);
                return true;
            }
            if FOUR_WAY.load(Ordering::Relaxed) {
                // Off the panel again: the plain arrow, then whoever sets the pointer has its
                // say (a window class with no cursor of its own would keep the four-way one).
                FOUR_WAY.store(false, Ordering::Relaxed);
                set_cursor(wm::IDC_ARROW);
            }
            false
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_is_a_share_of_the_client_area_and_goes_on_past_it() {
        assert_eq!(shares((0, 0), (1920, 1080)), Some((0.0, 0.0)));
        assert_eq!(shares((960, 270), (1920, 1080)), Some((0.5, 0.25)));
        assert_eq!(shares((-480, 2160), (1920, 1080)), Some((-0.25, 2.0)));
        // A window with no client area (minimised) has no point.
        assert_eq!(shares((10, 10), (0, 1080)), None);
        assert_eq!(shares((10, 10), (1920, 0)), None);
    }

    /// A press that stays inside the slack is a click; past it across or down, a drag. A slack
    /// of nothing (a metric not given) still asks for a pixel.
    #[test]
    fn a_press_is_a_drag_once_past_the_slack() {
        let slack = (4, 4);
        assert!(!past_slack((100, 100), (100, 100), slack));
        assert!(!past_slack((100, 100), (103, 97), slack));
        assert!(past_slack((100, 100), (104, 100), slack));
        assert!(past_slack((100, 100), (100, 96), slack));
        assert!(past_slack((-3, 10), (-8, 10), slack));
        assert!(!past_slack((100, 100), (100, 100), (0, 0)));
        assert!(past_slack((100, 100), (101, 100), (0, 0)));
    }

    /// A message's point is two signed words: left of or above a captured window's client area
    /// it is negative, and must not come out as 65,000 pixels to the right.
    #[test]
    fn a_messages_point_keeps_its_sign() {
        let lparam = |x: i16, y: i16| ((y as u16 as isize) << 16) | x as u16 as isize;
        assert_eq!(point_of(lparam(300, 200)), (300, 200));
        assert_eq!(point_of(lparam(-5, -40)), (-5, -40));
        assert_eq!(point_of(lparam(-1, 700)), (-1, 700));
    }
}
