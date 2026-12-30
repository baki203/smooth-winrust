//! The list of the dialog, a window that paints itself: Windows' own list box draws past the glass whenever it likes.
//! Columns to sort by, headings for the time, one or several chosen rows, typing a name to get to it.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::order::{Col, Line, starts_up};
use list_paint::{columns, paint};
use std::{cell::Cell, collections::BTreeSet, time::Instant};
use winrust_common::{glass::child, roll, style::frosted};

/// What the list tells the dialog when a title was clicked, beside LBN_SELCHANGE and LBN_DBLCLK.
pub(crate) const SORTED: u32 = 0x7001;

#[derive(Default)]
pub(crate) struct State {
    pub(crate) lines: RefCell<Vec<Line>>,
    /// The pixels scrolled away.
    pub(crate) top: Cell<i32>,
    /// The chosen rows, the one the keyboard is at and the one a range starts from, by their number in `View::rows`.
    pub(crate) chosen: RefCell<BTreeSet<usize>>,
    caret: Cell<Option<usize>>,
    anchor: Cell<Option<usize>>,
    /// Under the pointer.
    pub(crate) hot: Cell<Option<usize>>,
    pub(crate) over: Cell<Option<Col>>,
    wheel: Cell<i32>,
    typed: RefCell<String>,
    typed_at: Cell<Option<Instant>>,
}

pub(crate) fn head(v: &View) -> i32 { v.px(if frosted() { 40 } else { 30 }) }
pub(crate) fn tall(v: &View) -> i32 { v.px(if frosted() { 44 } else { 30 }).max(1) }

pub(crate) unsafe fn make(parent: HWND, v: &View) -> HWND {
    let (class, instance) = (w("WinRust.PickerList"), GetModuleHandleW(null()));
    let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: instance, lpszClassName: class.as_ptr(), hCursor: LoadCursorW(null_mut(), IDC_ARROW), ..Default::default() };
    RegisterClassW(&wc);
    let h = CreateWindowExW(0, class.as_ptr(), null(), WS_CHILD | WS_VISIBLE | WS_TABSTOP | WS_VSCROLL, 0, 0, 1, 1, parent, LIST as usize as _, instance, null());
    if !h.is_null() {
        SetWindowLongPtrW(h, GWLP_USERDATA, v as *const View as _);
        if !style().light() { SetWindowTheme(h, windows_sys::core::w!("DarkMode_Explorer"), null()); }
        if frosted() { child::bars(h); }
        bar(h, v);
    }
    h
}

/// Shows `lines`. `keep`: the same folder in another order or with more of it, so what is chosen stays.
pub(crate) unsafe fn fill(h: HWND, v: &View, lines: Vec<Line>, keep: bool) {
    let s = &v.list;
    *s.lines.borrow_mut() = lines;
    if !keep {
        s.chosen.borrow_mut().clear();
        for c in [&s.caret, &s.anchor, &s.hot] { c.set(None); }
        s.top.set(0);
    }
    s.top.set(s.top.get().clamp(0, limit(h, v)));
    bar(h, v);
    InvalidateRect(h, null(), 0);
}

/// The row the keyboard is at, if it is on the list.
pub(crate) fn current(v: &View) -> Option<usize> { v.list.caret.get().filter(|&i| line_of(v, i).is_some()) }

/// The chosen rows from top to bottom.
pub(crate) fn chosen(v: &View) -> Vec<usize> {
    let set = v.list.chosen.borrow();
    v.list.lines.borrow().iter().filter_map(|l| if let Line::Row(i) = l { set.contains(i).then_some(*i) } else { None }).collect()
}

/// Goes to the first row, for the keyboard that comes from the search field. False: there is none.
pub(crate) unsafe fn enter(h: HWND, v: &View) -> bool {
    if current(v).is_none() {
        let Some(i) = rows(v).next() else { return false };
        go(h, v, i, false, false);
    }
    SetFocus(h);
    true
}

fn rows(v: &View) -> impl DoubleEndedIterator<Item = usize> {
    v.list.lines.borrow().iter().filter_map(|l| if let Line::Row(i) = l { Some(*i) } else { None }).collect::<Vec<_>>().into_iter()
}

fn line_of(v: &View, row: usize) -> Option<usize> { v.list.lines.borrow().iter().position(|l| *l == Line::Row(row)) }

/// The pixels the rows have, and how far they can be scrolled.
unsafe fn room(h: HWND, v: &View) -> i32 {
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    (r.bottom - head(v)).max(1)
}
unsafe fn limit(h: HWND, v: &View) -> i32 { (v.list.lines.borrow().len() as i32 * tall(v) - room(h, v)).max(0) }

unsafe fn bar(h: HWND, v: &View) {
    let i = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_RANGE | SIF_PAGE | SIF_POS, nMax: (v.list.lines.borrow().len() as i32 * tall(v) - 1).max(0), nPage: room(h, v) as u32, nPos: v.list.top.get(), ..Default::default() };
    SetScrollInfo(h, SB_VERT, &i, 1);
}

unsafe fn scroll(h: HWND, v: &View, to: i32, soft: bool) {
    let mut area = RECT::default();
    GetClientRect(h, &mut area);
    area.top = head(v);
    let change = || {
        let before = v.list.top.replace(to.clamp(0, limit(h, v)));
        bar(h, v);
        before - v.list.top.get()
    };
    if soft { roll::glide(h, area, change, |to, part| child::part(h, to, part, |dc| paint(h, v, dc))); } else { roll::shift(h, &area, change()); }
}

/// Scrolls as little as shows the row `i`, with the heading above it when it is the first below one.
unsafe fn show(h: HWND, v: &View, i: usize) {
    let Some(n) = line_of(v, i) else { return };
    let (tall, top, room) = (tall(v), v.list.top.get(), room(h, v));
    let from = if n > 0 && matches!(v.list.lines.borrow()[n - 1], Line::Head(_)) { n - 1 } else { n } as i32 * tall;
    let to = (n as i32 + 1) * tall;
    if from < top { scroll(h, v, from, false); } else if to > top + room { scroll(h, v, to - room, false); }
}

unsafe fn tell(h: HWND, code: u32) { SendMessageW(GetParent(h), WM_COMMAND, LIST as usize | (code as usize) << 16, h as _); }

/// Puts the keyboard at the row `i` and chooses it: alone, up to there (`range`), or beside the others (`add`).
unsafe fn go(h: HWND, v: &View, i: usize, range: bool, add: bool) {
    let s = &v.list;
    s.caret.set(Some(i));
    let from = s.anchor.get().filter(|_| range && v.many).and_then(|a| line_of(v, a));
    let mut set = s.chosen.borrow_mut();
    if let (Some(a), Some(b)) = (from, line_of(v, i)) {
        *set = s.lines.borrow()[a.min(b)..=a.max(b)].iter().filter_map(|l| if let Line::Row(i) = l { Some(*i) } else { None }).collect();
    } else {
        s.anchor.set(Some(i));
        if add && v.many { if !set.remove(&i) { set.insert(i); } } else { *set = BTreeSet::from([i]); }
    }
    drop(set);
    show(h, v, i);
    InvalidateRect(h, null(), 0);
    tell(h, LBN_SELCHANGE);
}

fn held(key: u16) -> bool { unsafe { GetKeyState(key as i32) < 0 } }

unsafe fn key(h: HWND, v: &View, vk: u16) -> bool {
    let all: Vec<usize> = rows(v).collect();
    if all.is_empty() { return false; }
    if vk == b'A' as u16 && held(VK_CONTROL) && v.many {
        *v.list.chosen.borrow_mut() = all.iter().copied().collect();
        if v.list.caret.get().is_none() { v.list.caret.set(all.first().copied()); }
        InvalidateRect(h, null(), 0);
        tell(h, LBN_SELCHANGE);
        return true;
    }
    let at = v.list.caret.get().and_then(|c| all.iter().position(|&i| i == c));
    let (last, page) = (all.len() - 1, (room(h, v) / tall(v) - 1).max(1) as usize);
    let to = match (vk, at) {
        (VK_HOME, _) => 0,
        (VK_END, _) => last,
        (VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT, None) => 0,
        (VK_UP, Some(n)) => n.saturating_sub(1),
        (VK_DOWN, Some(n)) => (n + 1).min(last),
        (VK_PRIOR, Some(n)) => n.saturating_sub(page),
        (VK_NEXT, Some(n)) => (n + page).min(last),
        _ => return false,
    };
    go(h, v, all[to], held(VK_SHIFT), false);
    true
}

/// A name being typed goes to the next row that starts with it.
unsafe fn typed(h: HWND, v: &View, c: char) {
    let s = &v.list;
    let fresh = s.typed_at.replace(Some(Instant::now())).is_none_or(|t| t.elapsed().as_millis() > 1000);
    let word = {
        let mut t = s.typed.borrow_mut();
        if fresh { t.clear(); }
        t.extend(c.to_lowercase());
        t.clone()
    };
    let all: Vec<usize> = rows(v).collect();
    let at = s.caret.get().and_then(|c| all.iter().position(|&i| i == c));
    let from = at.map_or(0, |n| if fresh { n + 1 } else { n });
    let hit = {
        let rows = v.rows.borrow();
        (0..all.len()).map(|n| all[(from + n) % all.len()]).find(|&i| rows[i].file().to_lowercase().starts_with(&word))
    };
    if let Some(i) = hit { go(h, v, i, false, false); }
}

/// What is at (`x`, `y`): a column's title, a row, or nothing.
unsafe fn at(h: HWND, v: &View, lp: LPARAM) -> (Option<Col>, Option<usize>) {
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    let mut r = RECT::default();
    GetClientRect(h, &mut r);
    if y < head(v) { return (columns(v, r.right).into_iter().find(|c| (c.1..c.2).contains(&x)).map(|c| c.0), None); }
    let n = ((y - head(v) + v.list.top.get()) / tall(v)) as usize;
    (None, v.list.lines.borrow().get(n).and_then(|l| if let Line::Row(i) = l { Some(*i) } else { None }))
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let state = GetWindowLongPtrW(h, GWLP_USERDATA) as *const View;
    if state.is_null() { return DefWindowProcW(h, m, wp, lp); }
    let v = &*state;
    let s = &v.list;
    match m {
        WM_NCDESTROY => { SetWindowLongPtrW(h, GWLP_USERDATA, 0); return DefWindowProcW(h, m, wp, lp); }
        WM_ERASEBKGND => return 1,
        WM_PAINT => child::paint_parts(h, |dc| paint(h, v, dc)),
        WM_SIZE => {
            s.top.set(s.top.get().clamp(0, limit(h, v)));
            bar(h, v);
            InvalidateRect(h, null(), 0);
        }
        WM_GETDLGCODE => return (DLGC_WANTARROWS | DLGC_WANTCHARS) as LRESULT,
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            SetFocus(h);
            match at(h, v, lp) {
                (Some(col), _) => {
                    let (now, up) = v.sort.get();
                    v.sort.set((col, if col == now { !up } else { starts_up(col) }));
                    tell(h, SORTED);
                }
                (_, Some(_)) if m == WM_LBUTTONDBLCLK && !held(VK_CONTROL) && !held(VK_SHIFT) => tell(h, LBN_DBLCLK),
                (_, Some(i)) => go(h, v, i, held(VK_SHIFT), held(VK_CONTROL)),
                _ => {}
            }
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let (over, hot) = if m == WM_MOUSEMOVE { at(h, v, lp) } else { (None, None) };
            if m == WM_MOUSEMOVE {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                TrackMouseEvent(&mut t);
            }
            let (a, b) = (s.over.replace(over), s.hot.replace(hot));
            if a != over || b != hot { InvalidateRect(h, null(), 0); }
        }
        WM_MOUSEWHEEL => {
            let turned = s.wheel.get() + (wp >> 16) as i16 as i32;
            let mut lines = 3u32;
            SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, &raw mut lines as _, 0);
            let step = if lines > 100 { room(h, v) } else { lines as i32 * tall(v) };
            s.wheel.set(turned % 120);
            if turned / 120 != 0 { scroll(h, v, s.top.get() - turned / 120 * step, true); }
        }
        WM_VSCROLL => {
            let mut i = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_ALL, ..Default::default() };
            GetScrollInfo(h, SB_VERT, &mut i);
            let (top, page) = (s.top.get(), room(h, v));
            let to = match (wp & 0xFFFF) as i32 {
                SB_LINEUP => top - tall(v),
                SB_LINEDOWN => top + tall(v),
                SB_PAGEUP => top - page,
                SB_PAGEDOWN => top + page,
                SB_THUMBTRACK | SB_THUMBPOSITION => i.nTrackPos, // the message has 16 bits only
                SB_TOP => 0,
                SB_BOTTOM => i32::MAX / 2,
                _ => return 0,
            };
            scroll(h, v, to, false);
        }
        WM_KEYDOWN => if !key(h, v, wp as u16) { return DefWindowProcW(h, m, wp, lp); },
        WM_CHAR => if let Some(c) = char::from_u32(wp as u32).filter(|c| !c.is_control() && (*c != ' ' || !s.typed.borrow().is_empty())) { typed(h, v, c); },
        // what a list box answers, for tools that drive the dialog
        LB_GETCOUNT => return rows(v).count() as LRESULT,
        LB_SETCURSEL => { if let Some(i) = rows(v).nth(wp) { go(h, v, i, false, false); } return wp as LRESULT; }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}
