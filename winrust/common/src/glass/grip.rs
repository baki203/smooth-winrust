//! Where a window can be taken to change its size. Round corners leave little of a square one, so inside a band follows the
//! arc, and outside, as Windows does it with its own frames, a strip beside the edge counts too: a window of its own below
//! the program's one that has no picture at all and hands the button on.
use super::{px, wide};
use std::{cell::{Cell, RefCell}, ptr::{null, null_mut}};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateRoundRectRgn, SetWindowRgn};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Logical pixels: the strip outside, the band inside at a side and at a corner, how far a corner reaches along a side.
const OUT: i32 = 8;
const SIDE: i32 = 6;
const BAND: i32 = 12;
const LEG: i32 = 52;

struct Grip { over: isize, h: HWND, size: Cell<(i32, i32, i32)> }

impl Drop for Grip {
    fn drop(&mut self) { unsafe { DestroyWindow(self.h) }; }
}

thread_local!(static GRIPS: RefCell<Vec<Grip>> = const { RefCell::new(Vec::new()) });

/// The part of the edge at `p` of a window of `w` x `h` with corners of `radius`, and how deep inside it `p` is (negative
/// outside). None: too far inside. All in pixels, `at` turns logical ones into them.
pub(super) fn zone(p: POINT, w: i32, h: i32, radius: i32, at: impl Fn(i32) -> i32) -> Option<(u32, i32)> {
    let (left, top) = (p.x < w - 1 - p.x, p.y < h - 1 - p.y);
    let (x, y) = (if left { p.x } else { w - 1 - p.x }, if top { p.y } else { h - 1 - p.y }); // from the nearest sides
    let deep = if x < radius && y < radius {
        let (u, v) = ((radius - x) as f32, (radius - y) as f32);
        (radius as f32 - (u * u + v * v).sqrt()).floor() as i32
    } else { x.min(y) };
    let corner = x < at(LEG) && y < at(LEG);
    if deep >= at(if corner { BAND } else { SIDE }) { return None; }
    Some((match (corner, left, top) {
        (true, true, true) => HTTOPLEFT,
        (true, false, true) => HTTOPRIGHT,
        (true, true, false) => HTBOTTOMLEFT,
        (true, false, false) => HTBOTTOMRIGHT,
        _ if x < y => if left { HTLEFT } else { HTRIGHT },
        _ => if top { HTTOP } else { HTBOTTOM },
    }, deep))
}

/// Deeper than this the program's own controls and the buttons come first.
pub(super) fn first(h: HWND) -> i32 { px(h, SIDE) }

fn owner(h: HWND) -> HWND { unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) as HWND } }

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let over = owner(h);
        match m {
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            WM_CLOSE => 0, // it goes with its window
            WM_NCHITTEST if !over.is_null() => {
                let mut r = RECT::default();
                GetWindowRect(over, &mut r);
                let p = POINT { x: lp as i16 as i32 - r.left, y: (lp >> 16) as i16 as i32 - r.top };
                zone(p, r.right - r.left, r.bottom - r.top, super::corner(over), |v| px(over, v)).map_or(HTNOWHERE, |z| z.0) as LRESULT
            }
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if !over.is_null() => {
                SetForegroundWindow(over);
                PostMessageW(over, m, wp, lp);
                0
            }
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}

fn make(over: HWND) -> Option<Grip> {
    thread_local!(static READY: Cell<bool> = const { Cell::new(false) });
    unsafe {
        let (inst, class) = (GetModuleHandleW(null()), wide("WinRustGlassGrip"));
        if !READY.replace(true) {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() });
        }
        // without a surface of its own Windows shows nothing, but the pointer still finds it
        let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), inst, null());
        if h.is_null() { return None; }
        SetWindowLongPtrW(h, GWLP_USERDATA, over as isize);
        Some(Grip { over: over as isize, h, size: Cell::new((0, 0, 0)) })
    }
}

/// The window `h` lies at `r` (screen pixels) now, with corners of `radius`: its strip goes along, or away while the size
/// cannot be changed there.
pub(super) fn follow(h: HWND, r: &RECT, radius: i32) {
    // a program of another make (`bare`) may have no frame at all and size itself: its box to maximize tells it can
    let can = WS_THICKFRAME | if unsafe { GetPropW(h, wide(super::MARK).as_ptr()) } as usize >= super::RAW { WS_MAXIMIZEBOX } else { 0 };
    let wanted = unsafe { GetWindowLongW(h, GWL_STYLE) } as u32 & can != 0 && super::floats(h);
    if !wanted { return hide(h); }
    GRIPS.with(|g| {
        let Ok(mut g) = g.try_borrow_mut() else { return };
        if !g.iter().any(|g| g.over == h as isize) { g.extend(make(h)); }
        let Some(g) = g.iter().find(|g| g.over == h as isize) else { return };
        let out = px(h, OUT);
        let size @ (w, ht, _) = (r.right - r.left + out * 2, r.bottom - r.top + out * 2, radius);
        unsafe {
            if g.size.replace(size) != size {
                let d = (radius + out) * 2;
                SetWindowRgn(g.h, CreateRoundRectRgn(0, 0, w + 1, ht + 1, d, d), 0); // Windows keeps the region
            }
            SetWindowPos(g.h, h, r.left - out, r.top - out, w, ht, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW);
        }
    });
}

pub(super) fn hide(h: HWND) {
    GRIPS.with(|g| if let Ok(g) = g.try_borrow() {
        if let Some(g) = g.iter().find(|g| g.over == h as isize) { unsafe { ShowWindow(g.h, SW_HIDE) }; }
    });
}

pub(super) fn lift(h: HWND) {
    // dropped outside the borrow: destroying a window sends messages
    let gone = GRIPS.with(|g| g.try_borrow_mut().ok().and_then(|mut g| g.iter().position(|g| g.over == h as isize).map(|i| g.swap_remove(i))));
    drop(gone);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edge_can_be_taken_all_around_inside_and_outside() {
        let at = |x, y| zone(POINT { x, y }, 1000, 600, 28, |v| v).map(|z| z.0);
        // the four sides, inside and up to eight pixels outside
        for (x, y, part) in [(500, 3, HTTOP), (500, -8, HTTOP), (500, 597, HTBOTTOM), (500, 607, HTBOTTOM), (3, 300, HTLEFT), (-8, 300, HTLEFT), (997, 300, HTRIGHT), (1007, 300, HTRIGHT)] { assert_eq!(at(x, y), Some(part), "{x} {y}"); }
        // the corners: on the arc, in what is cut off, along the sides and outside
        for (x, y) in [(8, 8), (0, 0), (15, 15), (50, 3), (3, 50), (40, 11), (-5, 20), (20, -5)] {
            assert_eq!(at(x, y), Some(HTTOPLEFT), "{x} {y}");
            assert_eq!(at(999 - x, y), Some(HTTOPRIGHT));
            assert_eq!(at(x, 599 - y), Some(HTBOTTOMLEFT));
            assert_eq!(at(999 - x, 599 - y), Some(HTBOTTOMRIGHT));
        }
        for (x, y) in [(500, 300), (500, 6), (20, 20), (60, 8), (8, 60)] { assert_eq!(at(x, y), None, "{x} {y}"); }
    }

    #[test]
    fn the_strip_lies_around_a_window_that_can_be_resized_and_only_there() {
        unsafe {
            let class = wide("STATIC");
            let new = |style| CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), null(), style, 200, 200, 400, 300, null_mut(), null_mut(), null_mut(), null());
            let (a, b) = (new(WS_POPUP | WS_THICKFRAME), new(WS_POPUP));
            let r = RECT { left: 200, top: 200, right: 600, bottom: 500 };
            // never shown: only what was made for which window
            GRIPS.with_borrow_mut(|g| g.extend(make(a)));
            let size = RECT { left: -30_000, top: -30_000, right: -29_600, bottom: -29_700 };
            follow(a, &size, 28);
            follow(b, &r, 28);
            assert_eq!(GRIPS.with_borrow(|g| g.iter().map(|g| (g.over, g.size.get())).collect::<Vec<_>>()), [(a as isize, (416, 316, 28))]);
            let grip = GRIPS.with_borrow(|g| g[0].h);
            assert_eq!(GetWindowLongW(grip, GWL_EXSTYLE) as u32 & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE), WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE);
            lift(a);
            assert!(IsWindow(grip) == 0 && GRIPS.with_borrow(|g| g.is_empty()));
            DestroyWindow(a);
            DestroyWindow(b);
        }
    }
}
