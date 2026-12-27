//! Corners as round as the glass's on the windows of other programs. The window manager knows 8 pixels only, so the window
//! gets a region with larger ones from outside, and a smooth light line right above it covers the steps of that region. The
//! window manager's own line, shadow and backdrop go for as long: they would keep the old shape. The strip beside the edge to take
//! the size by is cut off too, so one of ours lies there. A window whose title bar Windows draws keeps its 8 pixels: the
//! row of buttons would be cut. It only gets the strip.
//!
//! The region goes along with every step of a move or a new size. It goes away while the window is maximized, snapped or fills
//! a screen, and it always comes off again:
//! what was cut is in a file, and what an ended WinRust left behind is put right at the next start. A window with a region
//! of its own is left alone.
use super::{dir, edge, framed, set, wanted};
use crate::glass;
use std::{cell::RefCell, ptr::null_mut};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::{Dwm::*, Gdi::*};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const RADIUS: i32 = crate::style::ROUND.window;
const LEFT: &str = "corners-cut.txt"; // what is cut now: window and process, one a line

struct Cut { h: isize, pid: u32, hook: HWINEVENTHOOK, at: RECT, plain: bool }

thread_local!(static CUTS: RefCell<Vec<Cut>> = const { RefCell::new(Vec::new()) });

fn pid_of(h: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    pid
}

fn has_region(h: HWND) -> bool {
    unsafe { GetWindowRgnBox(h, &mut RECT::default()) != RGN_ERROR }
}

/// The visible part of `h` in screen pixels: what the program draws itself. Around it Windows adds clear borders.
fn seen(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe {
        GetClientRect(h, &mut r);
        MapWindowPoints(h, null_mut(), (&raw mut r).cast(), 2);
    }
    r
}

/// What one sees of `h` with the frame of Windows.
fn frame(h: HWND) -> RECT {
    let mut s = RECT::default();
    unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut s).cast(), size_of::<RECT>() as u32) };
    s
}

/// The program draws up to every edge itself. To be asked with Windows' frame on.
pub(super) fn own_title(h: HWND) -> bool {
    let (c, s) = (seen(h), frame(h));
    [c.left - s.left, c.top - s.top, s.right - c.right, s.bottom - c.bottom].iter().all(|d| d.abs() <= 2)
}

/// On another virtual desktop, or hidden by its program that way.
fn cloaked(h: HWND) -> bool {
    let mut on = 0u32;
    unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, (&raw mut on).cast(), 4) };
    on != 0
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
        if pid != 0 && pid_of(h as HWND) == pid {
            frame_back(h as HWND);
            unsafe { SetWindowRgn(h as HWND, null_mut(), 1) };
        }
    }
    let _ = std::fs::remove_file(p);
}

/// The frame and the corners as the program had them from Windows.
pub(super) fn frame_back(h: HWND) {
    frame_drawn(h, true);
    unsafe { set(h, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT as u32) };
}

/// Windows' frame and shadow keep to corners of 8 pixels and showed as a square behind the round ones: off while cut.
pub(super) fn frame_drawn(h: HWND, on: bool) {
    unsafe { set(h, DWMWA_NCRENDERING_POLICY, if on { DWMNCRP_USEWINDOWSTYLE } else { DWMNCRP_DISABLED } as u32) };
}

/// `h` came to the front, changed its place or its size: it is cut for that, or not any more.
pub(super) fn fit(h: HWND) {
    let known = CUTS.with_borrow(|c| c.iter().find(|c| c.h == h as isize).map(|c| c.at));
    if !glass::floats(h) || !framed(h) || unsafe { IsIconic(h) } != 0 || cloaked(h) {
        if known.is_some_and(|k| k.right > k.left) { open(h); }
        return;
    }
    if known.is_none() {
        if has_region(h) || !wanted(h) { return; }
        let pid = pid_of(h);
        let hook = unsafe { SetWinEventHook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_LOCATIONCHANGE, null_mut(), Some(moved), pid, 0, WINEVENT_OUTOFCONTEXT) };
        CUTS.with_borrow_mut(|c| c.push(Cut { h: h as isize, pid, hook, at: RECT::default(), plain: !own_title(h) }));
        note();
    }
    let r = if plain(h) { frame(h) } else { seen(h) };
    let same = |a: &RECT| (a.left, a.top, a.right, a.bottom) == (r.left, r.top, r.right, r.bottom);
    let size = |a: &RECT| (a.right - a.left, a.bottom - a.top);
    let now = || CUTS.with_borrow_mut(|c| if let Some(c) = c.iter_mut().find(|c| c.h == h as isize) { c.at = r; });
    // only moved: many times a second while the pointer holds it
    if known.is_some_and(|k| size(&k) == size(&r) && !same(&k)) && glass::along(h, &r) { return now(); }
    if plain(h) {
        now();
        return glass::grip_around(h, r, glass::px(h, 8));
    }
    let pulled = glass::pulled(h);
    if !pulled { super::own_line(h, true); }
    unsafe {
        let mut w = RECT::default();
        GetWindowRect(h, &mut w);
        if known.is_none_or(|k| size(&k) != size(&r)) {
            let rgn = cut_of(h, &r, &w);
            // to be told to begin all over again at each step makes a program flicker: it hears only of what came into view
            if SetWindowRgn(h, rgn, !pulled as i32) == 0 { return forget(h); }
            if let Some(k) = known.filter(|_| pulled) { uncover(h, size(&k), size(&r)); }
        }
    }
    // some programs take the cut away again as they take their new size
    if pulled { glass::line_rest(h); keep(h, &r); } else if !glass::line_around(h, r, glass::px(h, RADIUS), edge()) { return open(h); }
    now();
}

fn cut_of(h: HWND, r: &RECT, w: &RECT) -> HRGN {
    unsafe { round(&RECT { left: r.left - w.left, top: r.top - w.top, right: r.right - w.left, bottom: r.bottom - w.top }, glass::px(h, RADIUS)) }
}

/// Windows' frame goes away a moment after the cut, and a program may answer that with a region of its own: look again.
pub(super) fn again() {
    let cut = CUTS.with_borrow(|c| c.iter().filter(|c| !c.plain && c.at.right > c.at.left).map(|c| (c.h as HWND, c.at)).collect::<Vec<_>>());
    for (h, r) in cut { keep(h, &r); }
}

/// The cut of `h`, which lies at `r`, once more if it is not there any more.
fn keep(h: HWND, r: &RECT) {
    unsafe {
        let (mut w, has) = (RECT::default(), CreateRectRgn(0, 0, 0, 0));
        GetWindowRect(h, &mut w);
        let want = cut_of(h, r, &w);
        // the same one again would only make the program draw itself for nothing
        if GetWindowRgn(h, has) != RGN_ERROR && EqualRgn(has, want) != 0 { DeleteObject(want); } else { SetWindowRgn(h, want, 1); }
        DeleteObject(has);
    }
}

/// A strip is about to make `h` larger by `more`, `goes`: at its left or its top side. The cut belongs to the upper left corner of
/// the window. So at the right and the bottom it shrinks first, and nothing shows the square corner; where the other sides go,
/// it grows first, and nothing is missing at the far edge.
pub(super) fn before(h: HWND, more: (i32, i32), goes: (bool, bool)) {
    if plain(h) || !CUTS.with_borrow(|c| c.iter().any(|c| c.h == h as isize && c.at.right > c.at.left)) { return; }
    let by = |d: i32, far: bool| if far { d.max(0) } else { d.min(0) };
    let (x, y) = (by(more.0, goes.0), by(more.1, goes.1));
    if (x, y) == (0, 0) { return; }
    let (r, mut w) = (seen(h), RECT::default());
    unsafe {
        GetWindowRect(h, &mut w);
        SetWindowRgn(h, round(&RECT { left: r.left - w.left, top: r.top - w.top, right: r.right - w.left + x, bottom: r.bottom - w.top + y }, glass::px(h, RADIUS)), 0);
    }
}

/// The cut let more of `h` be seen after it grew from `old` to `new`: a strip at the right, one at the bottom, and what the old
/// corners hid. Windows itself tells a program only of what the cut showed at that moment.
fn uncover(h: HWND, old: (i32, i32), new: (i32, i32)) {
    let far = glass::px(h, RADIUS);
    for (grew, r) in [
        (new.0 > old.0, RECT { left: old.0 - far, top: 0, right: new.0, bottom: new.1 }),
        (new.1 > old.1, RECT { left: 0, top: old.1 - far, right: new.0, bottom: new.1 }),
    ] {
        if grew { unsafe { RedrawWindow(h, &r, null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN) }; }
    }
}

/// It keeps the corners of Windows.
fn plain(h: HWND) -> bool { CUTS.with_borrow(|c| c.iter().any(|c| c.h == h as isize && c.plain)) }

/// The whole window again, for as long as it fills the screen.
fn open(h: HWND) {
    glass::line_gone(h);
    if !plain(h) {
        super::own_line(h, false);
        unsafe { SetWindowRgn(h, null_mut(), 1) };
    }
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
        EVENT_OBJECT_SHOW => fit(h),
        EVENT_OBJECT_LOCATIONCHANGE if !glass::pulled(h) => fit(h),
        _ => {}
    }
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
