//! Where a window can be taken to change its size. Round corners leave little of a square one, so inside a band follows the
//! arc, and outside, as Windows does it with its own frames, a strip beside the edge counts too: a window of its own below
//! the program's one that has no picture at all and hands the button on. A program of another make knows nothing of the band,
//! so there the strip lies above its window and covers the edge one sees as well.
use super::{px, wide};
use std::{cell::{Cell, RefCell}, ptr::{null, null_mut}};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{ClientToScreen, CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, HRGN, RGN_AND, RGN_DIFF, SetWindowRgn};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Logical pixels: the strip outside, the band inside at a side and at a corner, how far a corner reaches along a side.
const OUT: i32 = 14;
const SIDE: i32 = 6;
const BAND: i32 = 12;
const LEG: i32 = 52;
/// The band over the side of another program's window: its scroll bar may begin right there.
const OVER: i32 = 4;
/// And over its upper corners: small title buttons, like Telegram's, reach right into them.
const HIGH: i32 = 5;

struct Grip { over: isize, h: HWND, size: Cell<(i32, i32, i32)>, above: Cell<bool> }

impl Drop for Grip {
    fn drop(&mut self) { unsafe { DestroyWindow(self.h) }; }
}

thread_local!(static GRIPS: RefCell<Vec<Grip>> = const { RefCell::new(Vec::new()) });

/// The part of the edge at `p` of a window of `w` x `h` with corners of `radius`, and how deep inside it `p` is (negative
/// outside). None: too far inside. All in pixels, `at` turns logical ones into them.
pub(super) fn zone(p: POINT, w: i32, h: i32, radius: i32, at: impl Fn(i32) -> i32) -> Option<(u32, i32)> {
    let (part, deep, corner) = nearest(p, w, h, radius, &at);
    (deep < at(if corner { BAND } else { SIDE })).then_some((part, deep))
}

/// As `zone`, however deep inside; and whether it is a corner.
fn nearest(p: POINT, w: i32, h: i32, radius: i32, at: &impl Fn(i32) -> i32) -> (u32, i32, bool) {
    let (left, top) = (p.x < w - 1 - p.x, p.y < h - 1 - p.y);
    let (x, y) = (if left { p.x } else { w - 1 - p.x }, if top { p.y } else { h - 1 - p.y }); // from the nearest sides
    let deep = if x < radius && y < radius {
        let (u, v) = ((radius - x) as f32, (radius - y) as f32);
        (radius as f32 - (u * u + v * v).sqrt()).floor() as i32
    } else { x.min(y) };
    let corner = x < at(LEG) && y < at(LEG);
    (match (corner, left, top) {
        (true, true, true) => HTTOPLEFT,
        (true, false, true) => HTTOPRIGHT,
        (true, true, false) => HTBOTTOMLEFT,
        (true, false, false) => HTBOTTOMRIGHT,
        _ if x < y => if left { HTLEFT } else { HTRIGHT },
        _ => if top { HTTOP } else { HTBOTTOM },
    }, deep, corner)
}

/// What a strip above a window of `w` x `h` covers, from `out` outside: `side` deep at the sides, `high` along the upper arcs
/// and `band` along the lower ones.
unsafe fn ring(w: i32, h: i32, radius: i32, out: i32, side: i32, (high, band): (i32, i32)) -> HRGN {
    let flat = 1.0 - std::f32::consts::FRAC_1_SQRT_2; // from the square corner to the arc, for a radius of 1
    let d = (radius + out) * 2;
    unsafe {
        let all = CreateRoundRectRgn(0, 0, w + out * 2 + 1, h + out * 2 + 1, d, d);
        for (deep, from, to) in [(high, 0, out + h / 2), (band, out + h / 2, h + out * 2)] {
            let inner = ((radius as f32 - (radius - deep) as f32 * std::f32::consts::FRAC_1_SQRT_2 - side as f32).max(0.0) / flat) as i32 * 2;
            let hole = CreateRoundRectRgn(out + side, out + side, out + w - side + 1, out + h - side + 1, inner, inner);
            let half = CreateRectRgn(0, from, w + out * 2, to);
            CombineRgn(hole, hole, half, RGN_AND);
            CombineRgn(all, all, hole, RGN_DIFF);
            DeleteObject(half);
            DeleteObject(hole);
        }
        all
    }
}

/// Behind which window something has to go to lie right above `h`; what `ours` knows is passed over.
pub(super) fn right_above(h: HWND, ours: impl Fn(HWND) -> bool) -> HWND {
    unsafe {
        let top = |h: HWND| GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
        let mut above = GetWindow(h, GW_HWNDPREV);
        while !above.is_null() && ours(above) { above = GetWindow(above, GW_HWNDPREV); }
        // behind the last window that always stays in front only if the program's window is one of them
        if above.is_null() || top(above) != top(h) { if top(h) { HWND_TOPMOST } else { HWND_TOP } } else { above }
    }
}

/// `h` is the strip of some window.
pub(super) fn is(h: HWND) -> bool { GRIPS.with(|g| g.try_borrow().is_ok_and(|g| g.iter().any(|g| g.h == h))) }

/// Deeper than this the program's own controls and the buttons come first.
pub(super) fn first(h: HWND) -> i32 { px(h, SIDE) }

fn point(lp: LPARAM) -> POINT { POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 } }

fn owner(h: HWND) -> HWND { unsafe { GetWindowLongPtrW(h, GWLP_USERDATA) as HWND } }

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let over = owner(h);
        match m {
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            WM_CLOSE => 0, // it goes with its window
            WM_NCHITTEST if !over.is_null() => {
                // measured by this strip itself: the frame of another program's window goes further than one sees
                let (mut r, out) = (RECT::default(), px(over, OUT));
                GetWindowRect(h, &mut r);
                let (radius, above) = GRIPS.with(|g| g.try_borrow().ok().and_then(|g| g.iter().find(|g| g.h == h).map(|g| (g.size.get().2, g.above.get())))).unwrap_or((0, false));
                let p = POINT { x: lp as i16 as i32 - r.left - out, y: (lp >> 16) as i16 as i32 - r.top - out };
                let (w, ht, at) = (r.right - r.left - out * 2, r.bottom - r.top - out * 2, |v| px(over, v));
                // above a window it is only where the edge is, by its region
                if above { nearest(p, w, ht, radius, &at).0 as LRESULT } else { zone(p, w, ht, radius, at).map_or(HTNOWHERE, |z| z.0) as LRESULT }
            }
            WM_NCLBUTTONDOWN if !over.is_null() && GRIPS.with(|g| g.try_borrow().is_ok_and(|g| g.iter().any(|g| g.h == h && g.above.get()))) => {
                SetForegroundWindow(over);
                super::pull::begin(h, over, wp as u32, point(lp));
                0
            }
            WM_MOUSEMOVE => {
                let mut p = point(lp);
                ClientToScreen(h, &mut p);
                super::pull::go(p);
                0
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE => { super::pull::end(); 0 }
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
        Some(Grip { over: over as isize, h, size: Cell::new((0, 0, 0)), above: Cell::new(false) })
    }
}

/// The window `h` lies at `r` (screen pixels) now, with corners of `radius`: its strip goes along, or away while the size
/// cannot be changed there.
pub(super) fn follow(h: HWND, r: &RECT, radius: i32) { lay(h, r, radius, None) }

/// The same for a window of another program: the strip goes right behind `behind`, above that window.
pub(super) fn over(h: HWND, r: &RECT, radius: i32, behind: HWND) { lay(h, r, radius, Some(behind)) }

fn lay(h: HWND, r: &RECT, radius: i32, behind: Option<HWND>) {
    // a program of another make (`bare`) may have no frame at all and size itself: its box to maximize tells it can
    let bare = behind.is_some() || unsafe { GetPropW(h, wide(super::MARK).as_ptr()) } as usize >= super::RAW;
    let can = WS_THICKFRAME | if bare { WS_MAXIMIZEBOX } else { 0 };
    let wanted = unsafe { GetWindowLongW(h, GWL_STYLE) } as u32 & can != 0 && super::floats(h);
    if !wanted { return hide(h); }
    GRIPS.with(|g| {
        let Ok(mut g) = g.try_borrow_mut() else { return };
        if !g.iter().any(|g| g.over == h as isize) { g.extend(make(h)); }
        let Some(g) = g.iter().find(|g| g.over == h as isize) else { return };
        let out = px(h, OUT);
        let size @ (w, ht, _) = (r.right - r.left + out * 2, r.bottom - r.top + out * 2, radius);
        unsafe {
            // both are asked, not just the first that differs
            if (g.size.replace(size) != size) | (g.above.replace(behind.is_some()) != behind.is_some()) {
                let d = (radius + out) * 2;
                let rgn = if behind.is_some() { ring(w - out * 2, ht - out * 2, radius, out, px(h, OVER), (px(h, HIGH), px(h, BAND))) } else { CreateRoundRectRgn(0, 0, w + 1, ht + 1, d, d) };
                SetWindowRgn(g.h, rgn, 0); // Windows keeps the region
            }
            SetWindowPos(g.h, behind.unwrap_or(h), r.left - out, r.top - out, w, ht, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW);
        }
    });
}

/// The strip of `h` goes where that window went. False: there is none.
pub(super) fn along(h: HWND, r: &RECT) -> bool {
    let strip = GRIPS.with(|g| g.try_borrow().ok().and_then(|g| g.iter().find(|g| g.over == h as isize).map(|g| g.h)));
    strip.inspect(|s| super::around::to(*s, r.left - px(h, OUT), r.top - px(h, OUT))).is_some()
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
        // the four sides, inside and up to fourteen pixels outside
        for (x, y, part) in [(500, 3, HTTOP), (500, -14, HTTOP), (500, 597, HTBOTTOM), (500, 613, HTBOTTOM), (3, 300, HTLEFT), (-14, 300, HTLEFT), (997, 300, HTRIGHT), (1013, 300, HTRIGHT)] { assert_eq!(at(x, y), Some(part), "{x} {y}"); }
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
    fn above_another_window_the_strip_covers_the_edge_one_sees() {
        use windows_sys::Win32::Graphics::Gdi::PtInRegion;
        for radius in [28, 8] {
            let rgn = unsafe { ring(1000, 600, radius, 14, OVER, (HIGH, BAND)) };
            let has = |x: i32, y: i32| unsafe { PtInRegion(rgn, x + 14, y + 14) } != 0;
            // on the sides and just outside of them, but not on what the program shows
            for (x, y) in [(500, 0), (500, 3), (500, -12), (0, 300), (3, 300), (-12, 300), (999, 300), (996, 300), (500, 599), (1011, 300)] { assert!(has(x, y), "{radius}: {x} {y}"); }
            for (x, y) in [(500, 5), (994, 300), (500, 594), (24, 24), (60, 8), (500, 300)] { assert!(!has(x, y), "{radius}: {x} {y}"); }
            // around the arc in each corner, from the square corner to well inside of what one sees
            let arc = (radius as f32 * (1.0 - std::f32::consts::FRAC_1_SQRT_2)) as i32;
            for d in [0, arc, arc + 3, arc + 6] {
                for (x, y, part) in [(d, d, HTTOPLEFT), (999 - d, d, HTTOPRIGHT), (d, 599 - d, HTBOTTOMLEFT), (999 - d, 599 - d, HTBOTTOMRIGHT)] {
                    assert_eq!(has(x, y), y > 300 || d < arc + 6, "{radius}: {x} {y}");
                    assert_eq!(nearest(POINT { x, y }, 1000, 600, radius, &|v| v).0, part);
                }
            }
            assert!(!has(999 - 18, 12) && !has(999 - 12, 12), "Telegram's cross");
            unsafe { DeleteObject(rgn) };
        }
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
            assert_eq!(GRIPS.with_borrow(|g| g.iter().map(|g| (g.over, g.size.get())).collect::<Vec<_>>()), [(a as isize, (428, 328, 28))]);
            let grip = GRIPS.with_borrow(|g| g[0].h);
            assert_eq!(GetWindowLongW(grip, GWL_EXSTYLE) as u32 & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE), WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE);
            lift(a);
            assert!(IsWindow(grip) == 0 && GRIPS.with_borrow(|g| g.is_empty()));
            DestroyWindow(a);
            DestroyWindow(b);
        }
    }
}
