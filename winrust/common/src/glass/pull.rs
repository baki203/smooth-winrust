//! Another program's window sized by the strip above its edge. Handing the button on is not enough: Windows keeps for each
//! program which buttons are down, the button went down over the strip, and the program would let go of its edge at once. So
//! the strip holds the pointer and sizes the window itself, as far as the program allows.
use super::px;
use std::cell::{Cell, RefCell};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetCapture, ReleaseCapture, SetCapture, VK_LBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

struct Pull { strip: HWND, over: HWND, part: u32, from: POINT, at: RECT, last: RECT, min: (i32, i32), max: (i32, i32) }

/// Before a step: the window, how much larger it gets, and whether its left or its top side is the one that goes. And after it.
pub(crate) type Around = (fn(HWND, (i32, i32), (bool, bool)), fn(HWND));

thread_local! {
    static PULL: RefCell<Option<Pull>> = const { RefCell::new(None) };
    static SIZED: Cell<Option<Around>> = const { Cell::new(None) };
}

/// Who draws what lies around such a window: hears of every step at once, not when Windows gets to tell.
pub(crate) fn tell(f: Around) { SIZED.set(Some(f)); }

/// The rectangle after the pointer went by `dx`, `dy` with `part` of the edge: the opposite side stays where it is.
fn pulled(r: &RECT, part: u32, (dx, dy): (i32, i32), min: (i32, i32), max: (i32, i32)) -> RECT {
    let (left, right) = (matches!(part, HTLEFT | HTTOPLEFT | HTBOTTOMLEFT), matches!(part, HTRIGHT | HTTOPRIGHT | HTBOTTOMRIGHT));
    let (top, bottom) = (matches!(part, HTTOP | HTTOPLEFT | HTTOPRIGHT), matches!(part, HTBOTTOM | HTBOTTOMLEFT | HTBOTTOMRIGHT));
    let fit = |v: i32, (low, high): (i32, i32)| v.min(high).max(low);
    let mut o = *r;
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if left { o.left = r.right - fit(w - dx, (min.0, max.0)); }
    if right { o.right = r.left + fit(w + dx, (min.0, max.0)); }
    if top { o.top = r.bottom - fit(h - dy, (min.1, max.1)); }
    if bottom { o.bottom = r.top + fit(h + dy, (min.1, max.1)); }
    o
}

/// The button went down on the strip `strip` at `part` of the window `over`, at `from` on the screen.
pub(super) fn begin(strip: HWND, over: HWND, part: u32, from: POINT) {
    unsafe {
        let mut p = Pull { strip, over, part, from, at: RECT::default(), last: RECT::default(), min: (0, 0), max: (0, 0) };
        if GetWindowRect(over, &mut p.at) == 0 || IsHungAppWindow(over) != 0 { return; }
        let mut m = MINMAXINFO {
            ptMinTrackSize: POINT { x: GetSystemMetrics(SM_CXMINTRACK).max(px(over, 120)), y: GetSystemMetrics(SM_CYMINTRACK) },
            ptMaxTrackSize: POINT { x: GetSystemMetrics(SM_CXMAXTRACK), y: GetSystemMetrics(SM_CYMAXTRACK) },
            ..Default::default()
        };
        let mut r = 0;
        SendMessageTimeoutW(over, WM_GETMINMAXINFO, 0, &raw mut m as isize, SMTO_ABORTIFHUNG, 300, &mut r);
        (p.min, p.max, p.last) = ((m.ptMinTrackSize.x, m.ptMinTrackSize.y), (m.ptMaxTrackSize.x, m.ptMaxTrackSize.y), p.at);
        PULL.set(Some(p));
        SetCapture(strip);
    }
}

/// The pointer moved to `c` on the screen. One step for each picture of the screen, begun right after the last one was shown:
/// the window, its cut and its line then change in the same one.
pub(super) fn go(mut c: POINT) {
    if PULL.with_borrow(|p| p.is_none()) { return; }
    unsafe {
        DwmFlush();
        // it went on meanwhile
        if GetAsyncKeyState(VK_LBUTTON as i32) < 0 { GetCursorPos(&mut c); }
    }
    let Some((over, to, last)) = PULL.with_borrow(|p| p.as_ref().map(|p| {
        (p.over, pulled(&p.at, p.part, (c.x - p.from.x, c.y - p.from.y), p.min, p.max), p.last)
    })) else { return };
    let same = (to.left, to.top, to.right, to.bottom) == (last.left, last.top, last.right, last.bottom);
    unsafe {
        if same || IsHungAppWindow(over) != 0 { return; }
        PULL.with_borrow_mut(|p| if let Some(p) = p { p.last = to; });
        let more = ((to.right - to.left) - (last.right - last.left), (to.bottom - to.top) - (last.bottom - last.top));
        if let Some((before, _)) = SIZED.get() { before(over, more, (to.left != last.left, to.top != last.top)); }
        // waits until the program has it: the next step is then where the pointer is by that time, none pile up
        SetWindowPos(over, std::ptr::null_mut(), to.left, to.top, to.right - to.left, to.bottom - to.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    }
    if let Some((_, after)) = SIZED.get() { after(over); }
}

/// The button is up, or somebody else took the pointer.
pub(super) fn end() {
    let Some(p) = PULL.take() else { return };
    unsafe { if GetCapture() == p.strip { ReleaseCapture(); } }
    if let Some((_, after)) = SIZED.get() { after(p.over); }
}

/// The strip sizes `h` right now.
pub(crate) fn pulls(h: HWND) -> bool { PULL.with_borrow(|p| p.as_ref().is_some_and(|p| p.over == h)) }

#[cfg(test)]
#[test]
fn the_other_side_stays_and_the_limits_hold() {
    let r = RECT { left: 100, top: 100, right: 500, bottom: 400 };
    let at = |part, d| { let o = pulled(&r, part, d, (200, 150), (1000, 800)); (o.left, o.top, o.right, o.bottom) };
    assert_eq!(at(HTBOTTOMRIGHT, (50, -30)), (100, 100, 550, 370));
    assert_eq!(at(HTTOPLEFT, (50, -30)), (150, 70, 500, 400));
    assert_eq!((at(HTLEFT, (-20, 99)), at(HTTOP, (99, 20))), ((80, 100, 500, 400), (100, 120, 500, 400)));
    // smaller than the program wants to be: it does not start to wander
    assert_eq!((at(HTLEFT, (900, 0)), at(HTTOPRIGHT, (-900, 900))), ((300, 100, 500, 400), (100, 250, 300, 400)));
    assert_eq!(at(HTBOTTOMRIGHT, (5000, 5000)), (100, 100, 1100, 900));
}
