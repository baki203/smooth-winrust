//! The scrollbars of Windows' own lists and text boxes on glass: Windows draws its bars opaque and whenever it likes.
//! The control's window region leaves them out, and a narrow window over each shows a slim thumb instead.
use super::{px, wide};
use crate::style::{frosted, mix, pal};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{SetScrollInfo, WM_MOUSELEAVE};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "WinRustGlassScroll";

struct Bar { of: isize, down: bool, h: HWND, seen: Seen, hot: bool, grab: Option<i32> }

/// What the bar was last drawn for: its box in the parent, first and last line, lines on screen, position.
type Seen = ([i32; 4], i32, i32, i32, i32);

thread_local! {
    static BARS: RefCell<Vec<Bar>> = const { RefCell::new(Vec::new()) };
    static CUT: RefCell<Vec<(isize, [i32; 2])>> = const { RefCell::new(Vec::new()) }; // controls with a region of this size
}

fn with<R>(f: impl FnOnce(&mut Vec<Bar>) -> R) -> Option<R> {
    BARS.with(|b| b.try_borrow_mut().ok().map(|mut b| f(&mut b)))
}

fn lines(of: HWND, down: bool) -> SCROLLINFO {
    let mut i = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL, ..Default::default() };
    unsafe { GetScrollInfo(of, if down { SB_VERT } else { SB_HORZ }, &mut i) };
    i
}

/// The thumb in a track `len` long: start and length.
fn thumb(len: i32, s: &SCROLLINFO, least: i32) -> Option<(i32, i32)> {
    let (all, page) = (s.nMax as i64 - s.nMin as i64 + 1, s.nPage.max(1) as i64);
    if all <= page || len <= least { return None; }
    let h = (len as i64 * page / all).max(least as i64);
    Some((((len as i64 - h) * (s.nPos as i64 - s.nMin as i64).clamp(0, all - page) / (all - page)) as i32, h as i32))
}

/// The control lies in a field of the opaque colour `c`: its bars get the same ground.
///
/// # Safety
/// `h` is a control of the calling thread.
pub unsafe fn ground(h: HWND, c: u32) {
    unsafe { SetPropW(h, wide(GROUND).as_ptr(), (c as usize + 1) as _) };
}
const GROUND: &str = "WinRustGlassGround";

/// Brings the bars of the control `h` up to date; cheap when nothing changed. Called after its messages.
pub(super) fn update(h: HWND) {
    unsafe {
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        let known = with(|b| b.iter().any(|b| b.of == h as isize)).unwrap_or(true);
        let has = |down: bool| frosted() && style & WS_VISIBLE != 0 && style & if down { WS_VSCROLL } else { WS_HSCROLL } != 0;
        if !known && !has(true) && !has(false) { return; }
        let parent = GetParent(h);
        let mut r = RECT::default();
        GetWindowRect(h, &mut r);
        MapWindowPoints(null_mut(), parent, (&raw mut r).cast(), 2);
        let (wide_, high) = (GetSystemMetrics(SM_CXVSCROLL), GetSystemMetrics(SM_CYHSCROLL));
        let (right, bottom) = (r.right - if has(true) { wide_ } else { 0 }, r.bottom - if has(false) { high } else { 0 });
        let size = [right - r.left, bottom - r.top];
        if style & WS_VISIBLE != 0 { cut(h, (has(true) || has(false)).then_some(size)); }
        for down in [true, false] {
            if !has(down) {
                remove_one(h, down);
                continue;
            }
            let at = if down { [right, r.top, r.right, bottom] } else { [r.left, bottom, right, r.bottom] };
            let s = lines(h, down);
            let seen: Seen = (at, s.nMin, s.nMax, s.nPage as i32, s.nPos);
            if !with(|b| b.iter().any(|b| b.of == h as isize && b.down == down)).unwrap_or(true) { make(h, down, parent); }
            let Some(Some((bar, old))) = with(|b| b.iter_mut().find(|b| b.of == h as isize && b.down == down).map(|b| (b.h, std::mem::replace(&mut b.seen, seen)))) else { continue };
            if old == seen { continue; }
            if old.0 != at { SetWindowPos(bar, HWND_TOP, at[0], at[1], at[2] - at[0], at[3] - at[1], SWP_NOACTIVATE | SWP_SHOWWINDOW); }
            InvalidateRect(bar, null(), 0);
        }
    }
}

/// Before the control becomes smaller (its WM_WINDOWPOSCHANGING): its region goes first, or Windows' own dark bar, which it
/// leaves out, showed in the strip between the new edge and the old one.
pub(super) unsafe fn ahead(h: HWND, lp: LPARAM) {
    let p = unsafe { &*(lp as *const WINDOWPOS) };
    let Some([w, ht]) = CUT.with(|c| c.try_borrow().ok().and_then(|c| c.iter().find(|c| c.0 == h as isize).map(|c| c.1))) else { return };
    if p.flags & SWP_NOSIZE != 0 { return; }
    let (mut r, style) = (RECT::default(), unsafe { GetWindowLongW(h, GWL_STYLE) } as u32);
    let bar = |on: u32, size| if style & on != 0 { unsafe { GetSystemMetrics(size) } } else { 0 };
    unsafe { GetWindowRect(h, &mut r) };
    let size = [w.min(p.cx - bar(WS_VSCROLL, SM_CXVSCROLL)).max(0), ht.min(p.cy - bar(WS_HSCROLL, SM_CYHSCROLL)).max(0)];
    if (p.cx < r.right - r.left || p.cy < r.bottom - r.top) && size != [w, ht] { unsafe { cut(h, Some(size)) }; }
}

unsafe fn make(of: HWND, down: bool, parent: HWND) {
    unsafe {
        let class = wide(CLASS);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: GetModuleHandleW(null()), lpszClassName: class.as_ptr(), hCursor: LoadCursorW(null_mut(), IDC_ARROW), ..std::mem::zeroed() });
        let bar = CreateWindowExW(0, class.as_ptr(), null(), WS_CHILD | WS_CLIPSIBLINGS, 0, 0, 0, 0, parent, null_mut(), GetModuleHandleW(null()), null());
        if !bar.is_null() { with(|b| b.push(Bar { of: of as isize, down, h: bar, seen: ([0; 4], 0, 0, 0, 0), hot: false, grab: None })); }
    }
}

/// Leaves only `size` of the control visible, or all of it again.
unsafe fn cut(h: HWND, size: Option<[i32; 2]>) {
    let changed = CUT.with(|c| c.try_borrow_mut().is_ok_and(|mut c| {
        let i = c.iter().position(|c| c.0 == h as isize);
        if i.map(|i| c[i].1) == size { return false; }
        if let Some(i) = i { c.swap_remove(i); }
        if let Some(size) = size { c.push((h as isize, size)); }
        true
    }));
    if changed { unsafe { SetWindowRgn(h, size.map_or(null_mut(), |[w, ht]| CreateRectRgn(0, 0, w, ht)), 1) }; }
}

fn remove_one(h: HWND, down: bool) {
    let bar = with(|b| b.iter().position(|b| b.of == h as isize && b.down == down).map(|i| b.swap_remove(i))).flatten();
    if let Some(bar) = bar { unsafe { DestroyWindow(bar.h) }; }
}

/// The control ends.
pub(super) fn remove(h: HWND) {
    remove_one(h, true);
    remove_one(h, false);
    CUT.with(|c| if let Ok(mut c) = c.try_borrow_mut() { c.retain(|c| c.0 != h as isize) });
}

/// The length of the track in the bar, without the air at both ends.
unsafe fn track(h: HWND, down: bool) -> (i32, i32, i32) {
    let mut r = RECT::default();
    unsafe { GetClientRect(h, &mut r) };
    let (across, along) = if down { (r.right, r.bottom) } else { (r.bottom, r.right) };
    let pad = px(h, 8);
    (across, pad, (along - pad * 2).max(0))
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let Some(Some((of, hot, grab, down))) = with(|b| b.iter().find(|b| b.h == h).map(|b| (b.of as HWND, b.hot, b.grab, b.down))) else { return DefWindowProcW(h, m, wp, lp) };
        let set = |hot: bool, grab: Option<i32>| {
            with(|b| if let Some(b) = b.iter_mut().find(|b| b.h == h) { (b.hot, b.grab) = (hot, grab); });
            InvalidateRect(h, null(), 0);
        };
        let y = if down { (lp >> 16) as i16 as i32 } else { lp as i16 as i32 }; // along the bar
        let (w, pad, len) = track(h, down);
        let at = || thumb(len, &lines(of, down), px(h, 32)).map(|(t, l)| (t + pad, l));
        match m {
            WM_NCHITTEST if super::frame::passes(h, lp) => return HTTRANSPARENT as LRESULT,
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                super::child::paint(h, |dc| {
                    let set = GetPropW(of, wide(GROUND).as_ptr()) as usize;
                    let bg = if set == 0 { pal().bg } else { set as u32 - 1 };
                    if set != 0 {
                        let (mut all, b) = (RECT::default(), CreateSolidBrush(bg));
                        GetClientRect(h, &mut all);
                        FillRect(dc, &all, b);
                        DeleteObject(b);
                    }
                    let Some((top, tall)) = at() else { return };
                    let thick = px(h, if hot || grab.is_some() { 8 } else { 6 });
                    let color = mix(bg, pal().text, if grab.is_some() { 0.6 } else if hot { 0.45 } else { 0.3 });
                    let left = (w - thick) / 2;
                    let (b, p) = (CreateSolidBrush(color), SelectObject(dc, GetStockObject(NULL_PEN)));
                    let old = SelectObject(dc, b);
                    if down { RoundRect(dc, left, top, left + thick + 1, top + tall + 1, thick, thick) } else { RoundRect(dc, top, left, top + tall + 1, left + thick + 1, thick, thick) };
                    SelectObject(dc, old);
                    SelectObject(dc, p);
                    DeleteObject(b);
                });
            }
            WM_MOUSEMOVE => {
                if let Some(grab) = grab {
                    let s = lines(of, down);
                    if let Some((_, tall)) = at() {
                        let (room, run) = ((len - tall).max(1) as i64, (s.nMax - s.nMin + 1 - s.nPage as i32).max(0) as i64);
                        go(of, down, s.nMin + ((y - grab - pad).clamp(0, room as i32) as i64 * run / room) as i32);
                    }
                } else if !hot {
                    set(true, None);
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    TrackMouseEvent(&mut t);
                }
            }
            WM_MOUSELEAVE => set(false, grab),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                if let Some((top, tall)) = at() {
                    if (top..top + tall).contains(&y) {
                        SetCapture(h);
                        set(true, Some(y - top));
                    } else {
                        SendMessageW(of, if down { WM_VSCROLL } else { WM_HSCROLL }, if y < top { SB_PAGEUP } else { SB_PAGEDOWN } as usize, 0);
                    }
                }
            }
            WM_LBUTTONUP | WM_CAPTURECHANGED if grab.is_some() => {
                set(hot, None);
                if m == WM_LBUTTONUP { ReleaseCapture(); }
                SendMessageW(of, if down { WM_VSCROLL } else { WM_HSCROLL }, SB_ENDSCROLL as usize, 0);
            }
            WM_MOUSEWHEEL => return SendMessageW(of, m, wp, lp),
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        0
    }
}

/// Scrolls the control to line `pos`: lists take the way from where they are, the others their bar's position.
unsafe fn go(of: HWND, down: bool, pos: i32) {
    unsafe {
        let mut class = [0u16; 32];
        let n = GetClassNameW(of, class.as_mut_ptr(), 32).max(0) as usize;
        let name = String::from_utf16_lossy(&class[..n]).to_lowercase();
        if name.starts_with("richedit") {
            let mut at = POINT::default();
            SendMessageW(of, WM_USER + 221, 0, &raw mut at as isize); // EM_GETSCROLLPOS
            if down { at.y = pos } else { at.x = pos }
            SendMessageW(of, WM_USER + 222, 0, &raw const at as isize); // EM_SETSCROLLPOS
        } else if name == "edit" && down {
            let first = SendMessageW(of, 0x00CE, 0, 0) as i32; // EM_GETFIRSTVISIBLELINE
            SendMessageW(of, 0x00B6, 0, (pos - first) as isize); // EM_LINESCROLL
        } else if name == "syslistview32" {
            // a list with rows counts them, a view of pictures counts pixels: LVM_SCROLL takes pixels
            let mut r = RECT::default();
            let rows = SendMessageW(of, 0x1000 + 143, 0, 0) == 1; // LVM_GETVIEW == LV_VIEW_DETAILS
            let line = if rows && SendMessageW(of, 0x1000 + 14, 0, &raw mut r as isize) != 0 { (r.bottom - r.top).max(1) } else { 1 }; // LVM_GETITEMRECT
            let way = pos - lines(of, down).nPos;
            if down { SendMessageW(of, 0x1000 + 20, 0, (way * line) as isize) } else { SendMessageW(of, 0x1000 + 20, way as usize, 0) };
        } else {
            let s = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_POS, nPos: pos, ..Default::default() };
            SetScrollInfo(of, if down { SB_VERT } else { SB_HORZ }, &s, 0);
            SendMessageW(of, if down { WM_VSCROLL } else { WM_HSCROLL }, (pos as u16 as usize) << 16 | SB_THUMBPOSITION as usize, 0);
        }
        update(of);
    }
}

#[cfg(test)]
#[test]
fn the_thumb_reaches_both_ends_and_goes_when_everything_fits() {
    let s = |pos| SCROLLINFO { nMin: 0, nMax: 99, nPage: 10, nPos: pos, ..Default::default() };
    assert_eq!(thumb(500, &s(0), 32), Some((0, 50)));
    assert_eq!(thumb(500, &s(90), 32), Some((450, 50)));
    assert_eq!(thumb(500, &s(99), 32), Some((450, 50)), "past the end stays at the end");
    assert_eq!(thumb(500, &SCROLLINFO { nMax: 9, nPage: 10, ..Default::default() }, 32), None);
    assert_eq!(thumb(100, &SCROLLINFO { nMax: 99_999, nPage: 1, ..Default::default() }, 32).unwrap().1, 32);
}
