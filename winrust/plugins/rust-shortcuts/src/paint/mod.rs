use crate::state::*;
use crate::{wide, APP};
use std::mem::zeroed;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
    UI::{Controls::{SetScrollInfo, ShowScrollBar}, WindowsAndMessaging::{SB_VERT, SCROLLINFO, SIF_PAGE, SIF_POS, SIF_RANGE}},
};
use winrust_common::style::mix;

pub(crate) struct Theme {
    pub bg: u32,
    pub side: u32,
    pub card: u32,
    pub sep: u32,
    pub hover: u32,
    pub sel: u32,
    pub accent: u32,
    pub fg: u32,
    pub dim: u32,
    pub warn: u32,
    pub bad: u32,
    pub square: bool,
}

pub(crate) fn theme() -> Theme {
    let p = winrust_common::style::pal();
    let up = |t: f32| mix(p.bg, p.text, t);
    let card = winrust_common::style::card();
    if winrust_common::style::frosted() {
        let state = |i| winrust_common::style::state(i, p.text);
        return Theme { bg: p.bg, side: p.bg, card: p.hover, sep: p.line, hover: p.active, sel: p.active, accent: p.accent, fg: p.text, dim: p.dim, warn: state(0), bad: state(2), square: winrust_common::style::style().square() };
    }
    Theme {
        bg: p.bg,
        side: up(0.03),
        card,
        sep: up(0.10),
        hover: mix(card, p.text, 0.05),
        sel: up(0.10),
        accent: p.accent,
        fg: p.text,
        dim: p.dim,
        warn: winrust_common::style::WARN,
        bad: winrust_common::style::BAD,
        square: winrust_common::style::style().square(),
    }
}

pub(super) unsafe fn shape(dc: HDC, r: RECT, color: u32, d: i32) {
    if r.right <= r.left || r.bottom <= r.top {
        return;
    }
    if winrust_common::style::frosted() && d > 0 {
        let dpi = GetDeviceCaps(dc, LOGPIXELSY as i32).max(96);
        let tall = r.bottom - r.top;
        return winrust_common::glass::draw::round(dc, r, color, if tall <= 64 * dpi / 96 { tall } else { winrust_common::style::ROUND.card * dpi / 96 });
    }
    winrust_common::glass::round::fill(dc, r, color, d);
}

pub(super) unsafe fn text(dc: HDC, font: isize, s: &str, r: RECT, color: u32, flags: u32) {
    let old = SelectObject(dc, font as _);
    SetTextColor(dc, color);
    SetBkMode(dc, TRANSPARENT as i32);
    let mut rr = r;
    DrawTextW(dc, wide(s).as_ptr(), -1, &mut rr, flags | DT_NOPREFIX);
    SelectObject(dc, old);
}

pub(super) unsafe fn text_w(dc: HDC, font: isize, s: &str) -> i32 {
    let old = SelectObject(dc, font as _);
    let mut r: RECT = zeroed();
    DrawTextW(dc, wide(s).as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
    SelectObject(dc, old);
    r.right - r.left
}

pub(crate) unsafe fn frame(hwnd: HWND) {
    if winrust_common::style::frosted() { return; } // `glass::frame` does it
    let t = theme();
    let set = |attr: u32, v: u32| {
        DwmSetWindowAttribute(hwnd, attr, &v as *const u32 as *const _, 4);
    };
    set(20, !winrust_common::style::style().light() as u32);
    set(35, t.side);
    set(36, t.fg);
    set(34, t.sep);
    set(33, if t.square { 1 } else { 2 });
}

pub(crate) fn refresh_fonts() {
    let mono = winrust_common::style::style().mono();
    let glass = winrust_common::style::frosted();
    thread_local!(static GLASS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    let same = GLASS.replace(glass) == glass;
    APP.with_borrow_mut(|a| {
        if a.fonts[0] != 0 && a.fonts_dpi == a.dpi && a.mono == mono && same {
            return;
        }
        let mk = |h: f32, w: i32, face: &str| unsafe {
            CreateFontW(-((h * a.dpi as f32 / 96.0).round() as i32), 0, 0, 0, w, 0, 0, 0, 1, 0, 0, winrust_common::style::text_quality(), 0, wide(face).as_ptr()) as isize
        };
        let (face, icons) = (winrust_common::style::ui_face(), winrust_common::style::icon_face());
        let new = if glass { [mk(15.0, 400, face), mk(20.0, 600, face), mk(16.0, 400, icons), mk(13.0, 400, face), mk(15.0, 600, face), mk(13.0, 600, face)] } else { [mk(14.0, 400, face), mk(22.0, 600, face), mk(15.0, 400, icons), mk(11.5, 400, face), mk(12.0, 600, face), mk(12.5, 600, face)] };
        for f in a.fonts.into_iter().filter(|&f| f != 0) {
            unsafe { DeleteObject(f as _) };
        }
        (a.fonts, a.fonts_dpi, a.mono) = (new, a.dpi, mono);
    });
}

pub(crate) fn destroy_fonts() {
    APP.with_borrow_mut(|a| {
        for f in a.fonts.iter_mut() {
            if *f != 0 {
                unsafe { DeleteObject(*f as _) };
                *f = 0;
            }
        }
        a.fonts_dpi = 0;
    });
}


mod sections;

pub(crate) unsafe fn paint(hwnd: HWND) {
    refresh_fonts();
    let (items, info) = scroll_info(hwnd);
    // a thumb of our own on glass. Changing scrollbar visibility changes the client width and can re-enter the window proc.
    if winrust_common::style::frosted() { ShowScrollBar(hwnd, SB_VERT, 0); } else { SetScrollInfo(hwnd, SB_VERT, &info, 1); }
    winrust_common::glass::child::paint_parts(hwnd, |dc| whole(hwnd, dc, &items, &info));
}

/// The window's picture; what lies outside of `dc`'s clip is left out.
pub(crate) unsafe fn whole(hwnd: HWND, dc: HDC, items: &[Item], info: &SCROLLINFO) {
    let r = winrust_common::glass::frame::content(hwnd);
    draw(dc, &r, items);
    if !winrust_common::style::frosted() { return; }
    if let Some(at) = thumb(info, &r) { shape(dc, at, mix(theme().bg, theme().fg, 0.45), 1); }
}

/// Where the rows are, in the window's pixels.
pub(crate) unsafe fn rows_area(hwnd: HWND) -> RECT {
    let (r, down) = (winrust_common::glass::frame::content(hwnd), winrust_common::glass::frame::shift(hwnd));
    let dpi = APP.with_borrow(|a| a.dpi);
    let a = sections::rows(dpi, r.right, r.bottom);
    RECT { top: a.top + down, bottom: a.bottom + down, ..a }
}

/// What the list shows, and how far it is scrolled.
pub(crate) unsafe fn scroll_info(hwnd: HWND) -> (Vec<Item>, SCROLLINFO) {
    let rc = winrust_common::glass::frame::content(hwnd);
    APP.with_borrow_mut(|a| {
        let items = visible_items(a);
        let (page, limit) = scroll_bounds(&items, (rc.bottom as f64 * 96.0 / a.dpi as f64).round() as i32);
        a.scroll = a.scroll.clamp(0, limit);
        (items, SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_RANGE | SIF_PAGE | SIF_POS,
            nMax: limit + page - 1, nPage: page as u32, nPos: a.scroll, ..Default::default() })
    })
}

/// The thumb beside the list on glass; None while everything fits.
pub(crate) fn thumb(info: &SCROLLINFO, r: &RECT) -> Option<RECT> {
    let (full, page) = (info.nMax + 1, info.nPage as i32);
    if full <= page { return None; }
    let dpi = APP.with_borrow(|a| a.dpi);
    let p = |v: i32| v * dpi / 96;
    let (top, room) = (p(HEAD_H), r.bottom - p(HEAD_H) - p(FOOT_H));
    let tall = (room * page / full).max(p(36));
    let y = top + (room - tall) * info.nPos / (full - page).max(1);
    Some(RECT { left: r.right - p(10), top: y, right: r.right - p(4), bottom: y + tall })
}

unsafe fn draw(mem: HDC, rc: &RECT, items: &[Item]) {
    let (cw, ch) = (rc.right, rc.bottom);
    let t = theme();
    let on_accent = contrast_on(t.accent);
    let bgb = CreateSolidBrush(t.bg);
    FillRect(mem, rc, bgb);
    DeleteObject(bgb);

    APP.with_borrow(|a| {
        let cw_log = (cw as f64 * 96.0 / a.dpi as f64).round() as i32;
        let ch_log = (ch as f64 * 96.0 / a.dpi as f64).round() as i32;

        let rows = sections::rows(a.dpi, cw, ch);
        let seen = |r: RECT| RectVisible(mem, &r) != 0;
        if seen(RECT { right: rows.left, ..*rc }) { sections::draw_sidebar(mem, a, &t, on_accent, ch, ch_log); }
        if seen(RECT { left: rows.left, bottom: rows.top, ..*rc }) { sections::draw_header(mem, a, &t, items, cw_log); }
        if seen(rows) { sections::draw_list(mem, a, &t, on_accent, items, cw, ch, cw_log); }
        if seen(RECT { left: rows.left, top: rows.bottom, ..*rc }) { sections::draw_footer(mem, a, &t, cw, ch); }
    });
}
