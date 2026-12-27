//! The frame of a window in the Glass style: the client area takes the title row's place, icon, title and the three round
//! buttons are part of the picture, and Windows still treats them as its own (snap layouts, system menu, dragging,
//! double click). In every other style the window keeps Windows' frame and nothing here acts.
use super::{dress, grip, may_change, px, sheet};
use crate::style::frosted;
use std::cell::RefCell;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Logical sizes: the title row, a round button, the gap between two and to the right edge.
pub const TITLE: i32 = 56;
const BUTTON: i32 = 40;
const GAP: i32 = 8;
const ID: usize = 0x67_6C61;
const BUTTONS: [u32; 3] = [HTMINBUTTON, HTMAXBUTTON, HTCLOSE];

/// The program's own control at a client point in the title row (tabs, a search box); the rest of the row moves the window.
pub type Taken = fn(HWND, POINT) -> bool;

/// What `adopt` is told about a window.
#[derive(Clone, Copy, Default)]
pub struct Dress {
    /// The symbol before the title (Segoe Fluent Icons).
    pub glyph: &'static str,
    /// The program draws the row itself, all but the buttons (`buttons`).
    pub own_title: bool,
    pub taken: Option<Taken>,
    /// The program knows nothing of the row: its page begins below it, in coordinates of its own (`content`).
    pub below: bool,
}

/// The dragging of the window: none, its loop runs, this edge (WMSZ_*) is dragged in it.
#[derive(Clone, Copy, PartialEq)]
enum Drag { No, Held, Edge(u32) }

pub(super) struct Framed { h: isize, pub(super) dress: Dress, on: bool, drag: Drag, quiet: bool, pub(super) paints: bool, pub(super) hot: u32, pub(super) held: u32 }

thread_local! { static FRAMED: RefCell<Vec<Framed>> = const { RefCell::new(Vec::new()) }; }

pub(super) fn with<R>(h: HWND, f: impl FnOnce(&mut Framed) -> R) -> Option<R> {
    FRAMED.with(|v| v.try_borrow_mut().ok()?.iter_mut().find(|w| w.h == h as isize).map(f))
}

/// The top-level window `h` follows the Glass style from now on, also after a change of style. Call it once, when the
/// window exists and before it is shown.
///
/// # Safety
/// `h` is a top-level window of the calling thread.
pub unsafe fn adopt(h: HWND, dress: Dress) {
    FRAMED.with_borrow_mut(|v| {
        v.retain(|w| w.h != h as isize);
        v.push(Framed { h: h as isize, dress, on: false, drag: Drag::No, quiet: false, paints: false, hot: 0, held: 0 });
    });
    unsafe {
        SetWindowSubclass(h, Some(proc), ID, 0);
        refresh(h);
    }
}

/// The height of the title row the program has to leave free at the top of the client area: 0 outside Glass.
pub fn top(h: HWND) -> i32 {
    if with(h, |w| w.on).unwrap_or(false) { px(h, TITLE) } else { 0 }
}

unsafe fn paint_all(h: HWND, now: u32) { unsafe { RedrawWindow(h, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | now) }; }

/// What Windows keeps of the picture for a step of the dragged edge `e`: the part at the edges that stand still.
fn kept(e: u32) -> u32 {
    let (left, top) = (matches!(e, WMSZ_LEFT | WMSZ_TOPLEFT | WMSZ_BOTTOMLEFT), matches!(e, WMSZ_TOP | WMSZ_TOPLEFT | WMSZ_TOPRIGHT));
    (if left { WVR_ALIGNRIGHT } else { WVR_ALIGNLEFT }) | (if top { WVR_ALIGNBOTTOM } else { WVR_ALIGNTOP })
}

fn below(h: HWND) -> bool { with(h, |w| w.dress.below).unwrap_or(false) }

/// How far the program's own coordinates lie below the client area's: the title row with `Dress::below`, else 0.
pub fn shift(h: HWND) -> i32 { if below(h) { top(h) } else { 0 } }

/// The page of `h` in the program's own coordinates: the client area without the title row (`Dress::below`).
pub fn content(h: HWND) -> RECT {
    let mut r = RECT::default();
    unsafe { GetClientRect(h, &mut r) };
    r.bottom = (r.bottom - shift(h)).max(0);
    r
}

/// Style, transparency or the look changed, or the window went to full screen (no caption) and back: the frame is taken on
/// or off, everything is painted again.
///
/// # Safety
/// On the thread of `h`.
pub unsafe fn refresh(h: HWND) {
    unsafe {
        let before = content(h);
        let captioned = GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION;
        let on = frosted() && captioned;
        let changed = with(h, |w| std::mem::replace(&mut w.on, on) != on).unwrap_or(false);
        dress(h);
        if changed {
            SetWindowPos(h, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
            let (mut r, mut w) = (RECT::default(), RECT::default());
            GetClientRect(h, &mut r);
            GetWindowRect(h, &mut w);
            // a window that cannot be resized was made for its page: keep the page's size
            let (wider, taller) = (before.right - content(h).right, before.bottom - content(h).bottom);
            if below(h) && (wider, taller) != (0, 0) && before.bottom > 0 && GetWindowLongW(h, GWL_STYLE) as u32 & WS_THICKFRAME == 0 {
                SetWindowPos(h, std::ptr::null_mut(), 0, 0, w.right - w.left + wider, w.bottom - w.top + taller, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
                GetClientRect(h, &mut r);
            }
            if r.right > 0 { SendMessageW(h, WM_SIZE, SIZE_RESTORED as usize, (r.bottom << 16 | r.right & 0xFFFF) as isize); }
        }
    }
}

pub(super) fn button_rects(h: HWND, w: i32) -> impl Iterator<Item = (u32, RECT)> {
    let style = unsafe { GetWindowLongW(h, GWL_STYLE) } as u32;
    let shown = move |b: &u32| match *b { HTMINBUTTON => style & WS_MINIMIZEBOX != 0, HTMAXBUTTON => style & WS_MAXIMIZEBOX != 0, _ => style & WS_SYSMENU != 0 };
    let (s, g) = (px(h, BUTTON), px(h, GAP));
    BUTTONS.into_iter().rev().filter(shown).enumerate().map(move |(i, b)| {
        let right = w - g - i as i32 * (s + g);
        (b, RECT { left: right - s, top: g, right, bottom: g + s })
    })
}

/// Where the round buttons begin: nothing else may stand to the right of it (client pixels).
pub fn buttons_left(h: HWND, w: i32) -> i32 {
    button_rects(h, w).map(|(_, r)| r.left).min().unwrap_or(w) - px(h, GAP)
}

fn within(r: &RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

/// What the client point `p` is for Windows; None: the page below the title row or a control in it.
fn hit(h: HWND, p: POINT, w: i32, ht: i32) -> Option<u32> {
    let style = unsafe { GetWindowLongW(h, GWL_STYLE) } as u32;
    if style & WS_THICKFRAME != 0 && unsafe { IsZoomed(h) } == 0 {
        if let Some((part, deep)) = grip::zone(p, w, ht, super::corner(h), |v| px(h, v)) {
            // the inner half of a corner's band runs along buttons and tabs: those come first
            if deep < grip::first(h) || !(over_button(h, w, p) || taken(h, p)) { return Some(part); }
        }
    }
    if p.y < 0 || p.y >= px(h, TITLE) { return None; }
    if let Some((b, _)) = button_rects(h, w).find(|(_, r)| within(r, p)) { return Some(b); }
    if taken(h, p) { None } else { Some(HTCAPTION) }
}

fn taken(h: HWND, p: POINT) -> bool {
    p.y >= 0 && p.y < px(h, TITLE) && with(h, |f| f.dress.taken).flatten().is_some_and(|t| t(h, p))
}

/// On the round picture of a button, not only in the square around it.
fn over_button(h: HWND, w: i32, p: POINT) -> bool {
    button_rects(h, w).any(|(_, r)| {
        let (x, y, d) = (2 * p.x + 1 - r.left - r.right, 2 * p.y + 1 - r.top - r.bottom, r.right - r.left);
        x * x + y * y <= d * d
    })
}

/// For a child window that covers part of the title row: its WM_NCHITTEST must let the frame's parts through to the
/// window (HTTRANSPARENT).
///
/// # Safety
/// `child` is a window of the calling thread, `lp` the message's.
pub unsafe fn passes(child: HWND, lp: LPARAM) -> bool {
    unsafe {
        let root = GetAncestor(child, GA_ROOT);
        if top(root) == 0 { return false; }
        let (mut p, mut r) = (POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 }, RECT::default());
        ScreenToClient(root, &mut p);
        GetClientRect(root, &mut r);
        hit(root, p, r.right, r.bottom).is_some()
    }
}

unsafe fn title_changed(h: HWND) {
    unsafe {
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        r.bottom = px(h, TITLE);
        RedrawWindow(h, &r, std::ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN);
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        if may_change(m) {
            let r = DefSubclassProc(h, m, wp, lp); // the program reads the new style first
            refresh(h);
            if frosted() { RedrawWindow(h, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME); }
            return r;
        }
        if m == WM_NCDESTROY {
            RemoveWindowSubclass(h, Some(proc), ID);
            FRAMED.with(|v| if let Ok(mut v) = v.try_borrow_mut() { v.retain(|w| w.h != h as isize) });
        }
        if top(h) == 0 {
            let r = DefSubclassProc(h, m, wp, lp);
            if m == WM_STYLECHANGED && wp as i32 == GWL_STYLE && frosted() { refresh(h); } // the caption is back
            return r;
        }
        let set = |hot: u32, held: u32| {
            if with(h, |w| std::mem::replace(&mut (w.hot, w.held), (hot, held)) != (hot, held) && { (w.hot, w.held) = (hot, held); true }).unwrap_or(false) { title_changed(h); }
        };
        let state = || with(h, |w| (w.hot, w.held)).unwrap_or((0, 0));
        let button = BUTTONS.contains(&(wp as u32));
        match m {
            WM_NCCALCSIZE => {
                let r = &mut *(lp as *mut RECT); // the first of NCCALCSIZE_PARAMS too
                let edge = GetSystemMetrics(SM_CYSIZEFRAME) + GetSystemMetrics(SM_CXPADDEDBORDER);
                let zoomed = IsZoomed(h) != 0;
                if sheet::has(h) {
                    // no frame of Windows' at all: the picture reaches the window's edges, and DWM adds no square shadow.
                    // A maximized window hangs over the screen's edges by its border
                    if zoomed { *r = RECT { left: r.left + edge, top: r.top + edge, right: r.right - edge, bottom: r.bottom - edge }; }
                    return with(h, |w| if let Drag::Edge(e) = w.drag { kept(e) } else { 0 }).filter(|_| wp != 0).unwrap_or(0) as LRESULT;
                }
                let above = r.top;
                let res = DefWindowProcW(h, m, wp, lp);
                r.top = above + if zoomed { edge } else { 0 };
                return res;
            }
            WM_NCHITTEST => {
                let res = DefWindowProcW(h, m, wp, lp);
                if res != HTCLIENT as LRESULT { return res; }
                let (mut p, mut r) = (POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 }, RECT::default());
                ScreenToClient(h, &mut p);
                GetClientRect(h, &mut r);
                if let Some(part) = hit(h, p, r.right, r.bottom) { return part as LRESULT; }
            }
            WM_ENTERSIZEMOVE => { with(h, |w| w.drag = Drag::Held); sheet::hold(h); }
            WM_SIZING => if with(h, |w| std::mem::replace(&mut w.drag, Drag::Edge(wp as u32)) == Drag::Held).unwrap_or(false) { sheet::spread(h); },
            WM_EXITSIZEMOVE => { with(h, |w| w.drag = Drag::No); sheet::release(h); }
            0x88 /* WM_SYNCPAINT */ if with(h, |w| matches!(w.drag, Drag::Edge(_))).unwrap_or(false) => return 0, // WM_SIZE did it
            // its WM_PAINT makes all of the picture, the class's colour would show before it
            WM_ERASEBKGND if with(h, |w| w.paints || w.quiet).unwrap_or(false) && WindowFromDC(wp as HDC) == h => return 1,
            WM_NCACTIVATE => return DefWindowProcW(h, m, wp, -1), // no repaint of the old frame
            WM_NCMOUSEMOVE => {
                set(if button { wp as u32 } else { 0 }, state().1);
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
                if button { return 0; }
            }
            WM_NCMOUSELEAVE | WM_MOUSELEAVE => set(0, 0),
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if button => {
                set(wp as u32, wp as u32); // Windows' own handling would draw its old buttons over the picture
                return 0;
            }
            WM_NCLBUTTONUP if button => {
                let held = state().1;
                set(wp as u32, 0);
                if held == wp as u32 {
                    let cmd = match held { HTMINBUTTON => SC_MINIMIZE, HTMAXBUTTON if IsZoomed(h) != 0 => SC_RESTORE, HTMAXBUTTON => SC_MAXIMIZE, _ => SC_CLOSE };
                    PostMessageW(h, WM_SYSCOMMAND, cmd as usize, 0);
                }
                return 0;
            }
            WM_SIZE => {
                let lower = (lp >> 16 & 0xFFFF) - shift(h) as isize;
                // Each control the program moves would have the ground behind it painted at once; all of it is painted below
                with(h, |w| w.quiet = true);
                let r = DefSubclassProc(h, m, wp, lower.max(0) << 16 | lp & 0xFFFF);
                with(h, |w| w.quiet = false);
                // the edge and the corners moved; while it is dragged each step is painted before the pointer's next message
                paint_all(h, if with(h, |w| matches!(w.drag, Drag::Edge(_))).unwrap_or(false) { RDW_UPDATENOW } else { 0 });
                return r;
            }
            // a film or a folder over the whole screen: the window loses its caption, and the title row with it
            WM_STYLECHANGED if wp as i32 == GWL_STYLE => {
                let r = DefSubclassProc(h, m, wp, lp);
                refresh(h);
                return r;
            }
            WM_SETTEXT => {
                let r = DefSubclassProc(h, m, wp, lp);
                title_changed(h);
                return r;
            }
            // the pointer in the page's coordinates (the wheel comes in the screen's)
            WM_MOUSEMOVE..=WM_MBUTTONDBLCLK | WM_XBUTTONDOWN..=WM_XBUTTONDBLCLK if below(h) => {
                let y = (lp >> 16) as i16 as i32 - shift(h);
                return DefSubclassProc(h, m, wp, (y as i16 as u16 as isize) << 16 | lp & 0xFFFF);
            }
            _ => {}
        }
        DefSubclassProc(h, m, wp, lp)
    }
}
