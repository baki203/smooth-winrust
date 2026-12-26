//! Corners as round as the glass's on the windows of other programs. The window manager knows 8 pixels only, so the window
//! gets a region with larger ones from outside, and a smooth light line right above it covers the steps of that region. The
//! window manager's own line and backdrop go for as long: they would keep the old shape. Only with the switch on (`corners.txt` = 1), off by default.
//!
//! The region goes while the window is moved, sized, maximized, snapped or fills a screen, and it always comes off again:
//! what was cut is in a file, and what an ended WinRust left behind is put right at the next start. A window with a region
//! of its own is left alone.
use super::{dir, edge, framed, wanted};
use crate::glass;
use std::{cell::RefCell, ptr::null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::{Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute}, Gdi::*};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const RADIUS: i32 = 24;
const LEFT: &str = "corners-cut.txt"; // what is cut now: window and process, one a line

struct Cut { h: isize, pid: u32, hook: HWINEVENTHOOK, at: RECT }

thread_local!(static CUTS: RefCell<Vec<Cut>> = const { RefCell::new(Vec::new()) });

fn pid_of(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    pid
}

fn has_region(h: HWND) -> bool {
    unsafe { GetWindowRgnBox(h, &mut RECT::default()) != RGN_ERROR }
}

/// The visible part of `h` in screen pixels: Windows adds clear borders around it.
fn seen(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut r).cast(), size_of::<RECT>() as u32) != 0 { GetWindowRect(h, &mut r); }
    }
    r
}

/// How far a row at `y` below the top is cut in at each side for corners of `radius`: every pixel whose middle lies at least
/// 0.75 inside the arc stays, so that the line covers its steps from both sides.
fn inset(y: i32, radius: i32) -> i32 {
    let (r, v) = (radius as f32 - 0.75, radius as f32 - (y as f32 + 0.5));
    if v <= 0.0 { return 1; }
    if v > r { return radius; }
    ((radius as f32 - (r * r - v * v).sqrt() - 0.5).ceil() as i32).max(1)
}

/// `r` without its outer pixel and with round corners; GDI's own round region is a pixel off here and there.
unsafe fn round(r: &RECT, radius: i32) -> HRGN {
    unsafe {
        let all = CreateRectRgn(r.left + 1, r.top + radius, r.right - 1, r.bottom - radius);
        for y in 1..radius {
            let x = inset(y, radius);
            for at in [r.top + y, r.bottom - 1 - y] {
                let row = CreateRectRgn(r.left + x, at, r.right - x, at + 1);
                CombineRgn(all, all, row, RGN_OR);
                DeleteObject(row);
            }
        }
        all
    }
}

fn note() {
    let Some(p) = dir().map(|d| d.join(LEFT)) else { return };
    let all: String = CUTS.with_borrow(|c| c.iter().map(|c| format!("{} {}\n", c.h, c.pid)).collect());
    let _ = if all.is_empty() { std::fs::remove_file(p) } else { std::fs::write(p, all) };
}

/// What an earlier run could not undo.
pub(super) fn clean() {
    let Some(p) = dir().map(|d| d.join(LEFT)) else { return };
    let Ok(s) = std::fs::read_to_string(&p) else { return };
    for l in s.lines() {
        let Some((h, pid)) = l.split_once(' ').and_then(|(h, p)| Some((h.parse::<isize>().ok()?, p.parse::<u32>().ok()?))) else { continue };
        // a handle can belong to another program by now
        if pid != 0 && pid_of(h as HWND) == pid { unsafe { SetWindowRgn(h as HWND, null_mut(), 1) }; }
    }
    let _ = std::fs::remove_file(p);
}

/// `h` came to the front, changed its place or its size: it is cut for that, or not any more.
pub(super) fn fit(h: HWND) {
    let known = CUTS.with_borrow(|c| c.iter().find(|c| c.h == h as isize).map(|c| c.at));
    if !glass::floats(h) || !framed(h) || unsafe { IsIconic(h) } != 0 {
        if known.is_some_and(|k| k.right > k.left) { open(h); }
        return;
    }
    if known.is_none() {
        if has_region(h) || !wanted(h) { return; }
        let pid = pid_of(h);
        let hook = unsafe { SetWinEventHook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_LOCATIONCHANGE, null_mut(), Some(moved), pid, 0, WINEVENT_OUTOFCONTEXT) };
        CUTS.with_borrow_mut(|c| c.push(Cut { h: h as isize, pid, hook, at: RECT::default() }));
        note();
    }
    let r = seen(h);
    let same = |a: &RECT| (a.left, a.top, a.right, a.bottom) == (r.left, r.top, r.right, r.bottom);
    let size = |a: &RECT| (a.right - a.left, a.bottom - a.top);
    unsafe {
        let mut w = RECT::default();
        GetWindowRect(h, &mut w);
        if known.is_none_or(|k| size(&k) != size(&r)) {
            let rgn = round(&RECT { left: r.left - w.left, top: r.top - w.top, right: r.right - w.left, bottom: r.bottom - w.top }, glass::px(h, RADIUS));
            if SetWindowRgn(h, rgn, 1) == 0 { return forget(h); }
        }
    }
    super::own_line(h, true);
    if !glass::line_around(h, r, glass::px(h, RADIUS), edge()) { return open(h); }
    if !known.is_some_and(|k| same(&k)) { CUTS.with_borrow_mut(|c| if let Some(c) = c.iter_mut().find(|c| c.h == h as isize) { c.at = r; }); }
}

/// The whole window again, for as long as it is moved or fills the screen.
fn open(h: HWND) {
    glass::line_gone(h);
    super::own_line(h, false);
    unsafe { SetWindowRgn(h, null_mut(), 1) };
    CUTS.with_borrow_mut(|c| if let Some(c) = c.iter_mut().find(|c| c.h == h as isize) { c.at = RECT::default(); });
}

fn forget(h: HWND) {
    let gone = CUTS.with_borrow_mut(|c| c.iter().position(|c| c.h == h as isize).map(|i| c.swap_remove(i)));
    let Some(c) = gone else { return };
    glass::line_gone(h);
    if !c.hook.is_null() { unsafe { UnhookWinEvent(c.hook) }; }
    note();
}

/// Every window gets its corners back.
pub(super) fn open_all() {
    for h in CUTS.with_borrow(|c| c.iter().map(|c| c.h).collect::<Vec<_>>()) {
        if unsafe { IsWindow(h as HWND) } != 0 { open(h as HWND); }
        forget(h as HWND);
    }
}

/// One of the windows of a program with a cut one.
unsafe extern "system" fn moved(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW || child != 0 || !CUTS.with_borrow(|c| c.iter().any(|c| c.h == h as isize)) { return; }
    match event {
        EVENT_OBJECT_DESTROY => forget(h),
        EVENT_OBJECT_HIDE => glass::line_gone(h),
        EVENT_OBJECT_SHOW | EVENT_OBJECT_LOCATIONCHANGE if !HELD.with(|k| k.get() == h as isize) => fit(h),
        _ => {}
    }
}

thread_local!(static HELD: std::cell::Cell<isize> = const { std::cell::Cell::new(0) }); // the window the pointer moves now

/// The pointer takes a window by its title or its edge, or lets go of it.
pub(super) fn held(h: HWND, start: bool) {
    if !CUTS.with_borrow(|c| c.iter().any(|c| c.h == h as isize)) { return; }
    HELD.with(|k| k.set(if start { h as isize } else { 0 }));
    if start { open(h) } else { fit(h) }
}

#[cfg(test)]
#[test]
fn the_steps_stay_under_the_line() {
    // of each pixel at the border of the region: how far its middle is from the edge
    let radius = 24;
    for y in 1..radius {
        let x = inset(y, radius);
        let deep = |x: i32| radius as f32 - ((radius as f32 - x as f32 - 0.5).powi(2) + (radius as f32 - y as f32 - 0.5).powi(2)).sqrt();
        if x < radius { assert!(deep(x) >= 0.74, "{y}: {}", deep(x)); }
        if x > 1 { assert!(deep(x - 1) < 0.76, "{y}: {}", deep(x - 1)); }
    }
    assert_eq!((inset(23, 24), inset(100, 24)), (1, 1));
}
