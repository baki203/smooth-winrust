//! The window itself jumps as ever, unseen; the rows that come into view are painted into a strip, and the picture on the
//! screen glides there with the strip following it. For Windows' lists and trees (`list`), which only know whole rows, and
//! for windows that paint themselves (`glide`).
use super::{MS, eased};
use crate::glass::{child, patterned};
use std::{cell::RefCell, ptr::{null, null_mut}, time::Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ID: usize = 0x67_6C70;
const TIMER: usize = 0x67_6C70;
const OWN: usize = 2; // the subclass's number: 0 a list, 1 a tree, 2 a window that paints itself
const MOST: i32 = 2 << 20; // bytes of the strip: more rows than that on their way are painted at once

struct Glide {
    h: isize,
    dc: HDC,
    bmp: HBITMAP,
    wide: i32,
    tall: i32,
    area: RECT, // the rows, in client pixels
    down: bool, // the rows move up
    start: i32, // the strip's rows still to come: from here, `rest` of them
    rest: i32,
    from: i32,
    since: Instant,
    later: RECT, // what the window wanted painted there meanwhile
}

impl Drop for Glide {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bmp);
        }
    }
}

thread_local!(static ALL: RefCell<Vec<Glide>> = const { RefCell::new(Vec::new()) });

/// The list or tree `h` glides under the wheel from now on, in every style. Call it after other subclasses.
///
/// # Safety
/// `h` is a SysListView32 or SysTreeView32 of the calling thread.
pub unsafe fn list(h: HWND) {
    unsafe { SetWindowSubclass(h, Some(proc), ID, is_tree(h) as usize) };
}

/// The rows in `area` (client pixels) of a window that paints itself are about to move: `change` puts them there and says
/// by how many pixels (up is negative), and the picture glides after them. `draw` paints a part of the window as WM_PAINT
/// would, into a DC with the window's coordinates. What cannot glide is painted anew.
///
/// # Safety
/// `h` is a window of the calling thread.
pub unsafe fn glide(h: HWND, area: RECT, change: impl FnOnce() -> i32, draw: impl FnOnce(HDC, RECT)) {
    unsafe {
        let can = !patterned() && crate::motion::enabled() && IsWindowVisible(h) != 0;
        if can && !gliding(h) { UpdateWindow(h); } // the picture to be moved is a whole one
        let by = change();
        if by == 0 { return; }
        let area = super::above_edge(h, &area);
        SetWindowSubclass(h, Some(proc), ID, OWN);
        // the other way: what was still to come is there first
        let turned = ALL.with_borrow(|a| a.iter().any(|g| g.h == h as isize && g.down != (by < 0)));
        if turned { stop(h, true); }
        // the lowest pixels left out just now are painted at once, before the picture moves
        if !can || !add(h, area, by, draw) {
            stop(h, false);
            InvalidateRect(h, &area, 0);
        }
    }
}

/// Whether the picture of `h` is still on its way.
pub fn gliding(h: HWND) -> bool {
    ALL.with(|a| a.try_borrow().is_ok_and(|a| a.iter().any(|g| g.h == h as isize)))
}

/// Another subclass came later: this one has to be asked first again. Does nothing for a control that does not glide.
pub(crate) unsafe fn outermost(h: HWND) {
    unsafe { if RemoveWindowSubclass(h, Some(proc), ID) != 0 { list(h); } }
}

unsafe fn is_tree(h: HWND) -> bool {
    let mut b = [0u16; 16];
    let n = unsafe { GetClassNameW(h, b.as_mut_ptr(), 16) }.max(0) as usize;
    String::from_utf16_lossy(&b[..n]).eq_ignore_ascii_case("systreeview32")
}

/// Where the rows begin and how far the first one is above that.
unsafe fn place(h: HWND, tree: bool) -> (RECT, i32) {
    unsafe {
        let mut area = RECT::default();
        GetClientRect(h, &mut area);
        if tree {
            let mut s = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_POS, ..Default::default() };
            GetScrollInfo(h, SB_VERT, &mut s);
            return (area, -s.nPos * SendMessageW(h, TVM_GETITEMHEIGHT, 0, 0) as i32);
        }
        let head = SendMessageW(h, LVM_GETHEADER, 0, 0) as HWND;
        if !head.is_null() && IsWindowVisible(head) != 0 {
            let mut r = RECT::default();
            GetClientRect(head, &mut r);
            area.top = r.bottom;
        }
        let mut r = RECT { left: LVIR_BOUNDS as i32, ..Default::default() };
        SendMessageW(h, LVM_GETITEMRECT, 0, (&raw mut r) as isize);
        (area, r.top)
    }
}

/// The wheel: the list jumps, the picture sets off. None: Windows' own way.
unsafe fn wheel(h: HWND, wp: WPARAM, lp: LPARAM, tree: bool) -> Option<LRESULT> {
    unsafe {
        if patterned() || !crate::motion::enabled() || IsWindowVisible(h) == 0 || GetKeyState(VK_CONTROL as i32) < 0 || GetKeyState(VK_SHIFT as i32) < 0 { return None; }
        let (area, before) = place(h, tree);
        let mut r = 0;
        glide(h, area, || {
            // unseen: past the control's own handling this takes its visible bit, else it would move the pixels itself
            DefWindowProcW(h, WM_SETREDRAW, 0, 0);
            r = DefSubclassProc(h, WM_MOUSEWHEEL, wp, lp);
            DefWindowProcW(h, WM_SETREDRAW, 1, 0);
            RedrawWindow(h, null(), null_mut(), RDW_VALIDATE | RDW_ALLCHILDREN | RDW_NOFRAME);
            place(h, tree).1 - before
        }, |dc, part| child::picture_of(h, dc, part));
        SetWindowSubclass(h, Some(proc), ID, tree as usize);
        Some(r)
    }
}

/// Paints the rows that `by` pixels bring into view and lets the picture go there.
unsafe fn add(h: HWND, area: RECT, by: i32, draw: impl FnOnce(HDC, RECT)) -> bool {
    let (wide, high, more, down) = (area.right - area.left, area.bottom - area.top, by.abs(), by < 0);
    if wide <= 0 || more >= high { return false; }
    let same = |a: &RECT| (a.left, a.top, a.right, a.bottom) == (area.left, area.top, area.right, area.bottom);
    if ALL.with_borrow(|a| a.iter().any(|g| g.h == h as isize && (g.down != down || !same(&g.area)))) {
        return false;
    }
    let tall = (MOST / 4 / wide).min(high);
    let room = ALL.with_borrow_mut(|all| unsafe {
        let i = match all.iter().position(|g| g.h == h as isize) {
            Some(i) => i,
            None => {
                let dc = CreateCompatibleDC(null_mut());
                let mut bi: BITMAPINFO = std::mem::zeroed();
                bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide, biHeight: -tall.max(1), biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
                let mut bits = null_mut();
                let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                if bmp.is_null() { DeleteDC(dc); return None; }
                SelectObject(dc, bmp);
                all.push(Glide { h: h as isize, dc, bmp, wide, tall, area, down, start: if down { 0 } else { tall }, rest: 0, from: 0, since: Instant::now(), later: RECT::default() });
                all.len() - 1
            }
        };
        let g = &mut all[i];
        if g.rest + more > g.tall { return None; }
        // room before (up) or after (down) the rows still to come
        let to = if down { 0 } else { g.tall - g.rest };
        if (down && g.start + g.rest + more > g.tall) || (!down && g.start < more) {
            BitBlt(g.dc, 0, to, g.wide, g.rest, g.dc, 0, g.start, SRCCOPY);
            g.start = to;
        }
        Some((g.dc, if down { g.start + g.rest } else { g.start - more }))
    });
    let Some((dc, at)) = room else { return false };
    // not borrowed: the list may ask for paints of its own while it draws, and those have to wait too
    unsafe {
        let part = if down { RECT { top: area.bottom - more, ..area } } else { RECT { bottom: area.top + more, ..area } };
        SetViewportOrgEx(dc, -area.left, at - part.top, null_mut());
        IntersectClipRect(dc, part.left, part.top, part.right, part.bottom);
        draw(dc, part);
        SelectClipRgn(dc, null_mut());
        SetViewportOrgEx(dc, 0, 0, null_mut());
    }
    ALL.with_borrow_mut(|all| unsafe {
        let Some(g) = all.iter_mut().find(|g| g.h == h as isize) else { return false };
        if !down { g.start = at; }
        g.rest += more;
        // what waits to be painted moved too
        if g.later.bottom > g.later.top {
            let (was, mut moved) = (g.later, g.later);
            OffsetRect(&mut moved, 0, by);
            UnionRect(&mut g.later, &was, &moved);
        }
        (g.from, g.since) = (g.rest, Instant::now());
        crate::frames::next(h, TIMER);
        true
    })
}

/// One frame: the picture moves on, `all` of the way or as far as the time says. True: there is more to come.
unsafe fn step(h: HWND, all_of_it: bool) -> bool {
    ALL.with_borrow_mut(|all| unsafe {
        let Some(g) = all.iter_mut().find(|g| g.h == h as isize) else { return false };
        let ms = g.since.elapsed().as_secs_f32() * 1000.0;
        let left = if all_of_it || ms >= MS { 0 } else { (g.from as f32 * (1.0 - eased(ms))).round() as i32 };
        let by = g.rest - left;
        if by > 0 {
            let (dc, a) = (GetDC(h), g.area);
            let high = a.bottom - a.top;
            if g.down {
                BitBlt(dc, a.left, a.top, g.wide, high - by, dc, a.left, a.top + by, SRCCOPY);
                BitBlt(dc, a.left, a.bottom - by, g.wide, by, g.dc, 0, g.start, SRCCOPY);
                g.start += by;
            } else {
                BitBlt(dc, a.left, a.top + by, g.wide, high - by, dc, a.left, a.top, SRCCOPY);
                BitBlt(dc, a.left, a.top, g.wide, by, g.dc, 0, g.start + g.rest - by, SRCCOPY);
            }
            ReleaseDC(h, dc);
            g.rest = left;
        }
        left > 0
    })
}

/// Ends the glide: at its end (`shown`), or because everything is painted anew.
pub(super) unsafe fn stop(h: HWND, shown: bool) {
    unsafe {
        if shown { step(h, true); }
        let gone = ALL.with_borrow_mut(|a| a.iter().position(|g| g.h == h as isize).map(|i| a.swap_remove(i)));
        let Some(g) = gone else { return };
        KillTimer(h, TIMER);
        if g.later.bottom > g.later.top { InvalidateRect(h, &g.later, 0); }
        // another row is under the pointer now
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        if WindowFromPoint(p) == h {
            ScreenToClient(h, &mut p);
            PostMessageW(h, WM_MOUSEMOVE, 0, (p.y as isize) << 16 | p.x as isize & 0xFFFF);
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, tree: usize) -> LRESULT {
    unsafe {
        if m == WM_MOUSEWHEEL && tree != OWN {
            if let Some(r) = wheel(h, wp, lp, tree != 0) { return r; }
        }
        if gliding(h) {
            match m {
                WM_TIMER if wp == TIMER => {
                    if step(h, false) { crate::frames::next(h, TIMER) } else { stop(h, true) }
                    return 0;
                }
                // the window draws where its rows are already: that waits until the picture is there too
                WM_PAINT if wp == 0 => {
                    let mut r = RECT::default();
                    GetUpdateRect(h, &mut r, 0);
                    ALL.with_borrow_mut(|a| if let Some(g) = a.iter_mut().find(|g| g.h == h as isize) {
                        let (was, all) = (g.later, r);
                        if IntersectRect(&mut r, &all, &g.area) != 0 { UnionRect(&mut g.later, &was, &r); }
                        ValidateRect(h, &g.area);
                    });
                    if GetUpdateRect(h, null_mut(), 0) == 0 { return 0; }
                }
                WM_MOUSEMOVE => return 0,
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONDBLCLK | WM_KEYDOWN | WM_CHAR | WM_SIZE | WM_VSCROLL | WM_HSCROLL | WM_SETREDRAW | WM_SHOWWINDOW
                | WM_THEMECHANGED | WM_NCDESTROY | LVM_SCROLL | LVM_ENSUREVISIBLE | LVM_SETITEMCOUNT | LVM_SETVIEW | LVM_DELETEALLITEMS | LVM_INSERTITEMW | LVM_DELETEITEM | LVM_SORTITEMS
                | LVM_SETCOLUMNWIDTH | TVM_EXPAND | TVM_ENSUREVISIBLE | TVM_INSERTITEMW | TVM_DELETEITEM => stop(h, m != WM_NCDESTROY),
                WM_MOUSEWHEEL if tree != OWN => stop(h, true), // not taken above: with Ctrl or Shift
                _ => {}
            }
        }
        DefSubclassProc(h, m, wp, lp)
    }
}
