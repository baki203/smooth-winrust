//! The rows of lists and trees and the choice boxes in the Glass style: pills for the selection and under the pointer.
use super::{fill, label, ui_font};
use crate::{draw, gui::*};
use std::cell::Cell;
use std::ptr::null;
use windows_sys::Win32::{Graphics::Gdi::*, UI::Shell::{DefSubclassProc, SetWindowSubclass}};
use winrust_common::{glass::child, style::pal};

thread_local!(static HOT: Cell<(isize, isize)> = const { Cell::new((0, -1)) }); // the list or tree and its row under the pointer

/// Row heights and the pointer for a list or a tree.
pub(super) fn adopt(h: HWND, list: bool) {
    unsafe {
        if list {
            // a row is as high as its tallest picture, and one more
            let il = ImageList_Create(1, px(44) - 1, ILC_COLOR32, 1, 1);
            let old = send(h, LVM_SETIMAGELIST, LVSIL_STATE as usize, il as isize);
            if old != 0 { ImageList_Destroy(old as _); }
        } else {
            send(h, TVM_SETITEMHEIGHT, px(36) as usize, 0);
            SetWindowLongW(h, GWL_STYLE, GetWindowLongW(h, GWL_STYLE) & !(TVS_HASLINES as i32));
        }
        SetWindowSubclass(h, Some(pointer), 4, list as usize);
    }
}

/// Back to Windows' rows.
pub(super) fn release(h: HWND, list: bool) {
    if list {
        let old = send(h, LVM_SETIMAGELIST, LVSIL_STATE as usize, 0);
        if old != 0 { unsafe { ImageList_Destroy(old as _) }; }
    } else {
        send(h, TVM_SETITEMHEIGHT, usize::MAX, 0);
    }
}

unsafe extern "system" fn pointer(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, list: usize) -> LRESULT {
    if glass() && matches!(msg, WM_MOUSEMOVE | WM_MOUSELEAVE) {
        let (x, y) = draw::point(lp);
        let row = if msg == WM_MOUSELEAVE { -1 } else if list != 0 {
            let mut t: LVHITTESTINFO = unsafe { std::mem::zeroed() };
            t.pt = POINT { x, y };
            unsafe { DefSubclassProc(h, LVM_HITTEST, 0, &mut t as *mut _ as isize) }
        } else {
            let mut t: TVHITTESTINFO = unsafe { std::mem::zeroed() };
            t.pt = POINT { x, y };
            unsafe { DefSubclassProc(h, TVM_HITTEST, 0, &mut t as *mut _ as isize) }
        };
        let old = HOT.replace((h as isize, row));
        if old != (h as isize, row) {
            draw::track_leave(h);
            for r in [old.1, row] {
                if let Some(r) = rect(h, list != 0, r) { unsafe { InvalidateRect(h, &r, 0) }; }
            }
        }
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

fn rect(h: HWND, list: bool, row: isize) -> Option<RECT> {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    let ok = if list {
        r.left = LVIR_BOUNDS as i32;
        row >= 0 && send(h, LVM_GETITEMRECT, row as usize, &mut r as *mut _ as isize) != 0
    } else {
        unsafe { (&raw mut r).cast::<HTREEITEM>().write_unaligned(row) };
        row > 0 && send(h, TVM_GETITEMRECT, 0, &mut r as *mut _ as isize) != 0
    };
    let mut c: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(h, &mut c) };
    // Windows cuts a row off after its last column
    ok.then_some(RECT { left: 0, right: if list { c.right.min(r.right) } else { c.right }, ..r })
}

fn pill(dc: HDC, h: HWND, r: &RECT, row: isize, on: bool) {
    let p = pal();
    fill(dc, r, p.bg);
    let hot = HOT.get() == (h as isize, row);
    if on || hot { draw::round(dc, r, 1, if on { p.active } else { p.hover }, None); }
}

/// Custom draw of a list in columns.
pub(super) fn list(c: &NMLVCUSTOMDRAW) -> LRESULT {
    let (h, dc) = (c.nmcd.hdr.hwndFrom, c.nmcd.hdc);
    if unsafe { child::only_asks(h, dc) } { return CDRF_DODEFAULT as LRESULT; }
    match c.nmcd.dwDrawStage {
        CDDS_PREPAINT => (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as LRESULT,
        CDDS_ITEMPREPAINT => {
            let row = c.nmcd.dwItemSpec;
            let Some(r) = rect(h, true, row as isize) else { return CDRF_SKIPDEFAULT as LRESULT };
            if unsafe { RectVisible(dc, &r) } == 0 { return CDRF_SKIPDEFAULT as LRESULT; } // a strip of the picture: the other rows are asked for too
            pill(dc, h, &r, row as isize, send(h, LVM_GETITEMSTATE, row, LVIS_SELECTED as isize) as u32 & LVIS_SELECTED != 0);
            unsafe { SelectObject(dc, send(h, WM_GETFONT, 0, 0) as HGDIOBJ) };
            let header = send(h, LVM_GETHEADER, 0, 0) as HWND;
            unsafe { winrust_common::dwrite::begin_text_in(dc, r) }; // one pass for all of its texts
            for col in 0..send(header, HDM_GETITEMCOUNT, 0, 0) {
                let mut at: RECT = unsafe { std::mem::zeroed() };
                send(header, HDM_GETITEMRECT, col as usize, &mut at as *mut _ as isize);
                let slide = unsafe { let mut p = POINT { x: 0, y: 0 }; MapWindowPoints(header, h, &mut p, 1); p.x };
                let mut b = [0u16; 512];
                let mut it: LVITEMW = unsafe { std::mem::zeroed() };
                (it.iSubItem, it.pszText, it.cchTextMax) = (col as i32, b.as_mut_ptr(), 511);
                send(h, LVM_GETITEMTEXTW, row, &mut it as *mut _ as isize);
                let cell = RECT { left: at.left + slide + px(if col == 0 { 16 } else { 8 }), right: at.right + slide - px(8), ..r };
                label(dc, &from_w(&b), cell, if col == 0 { pal().text } else { pal().dim }, DT_LEFT | DT_NOPREFIX | DT_END_ELLIPSIS);
            }
            unsafe { winrust_common::dwrite::finish_text_frame() };
            CDRF_SKIPDEFAULT as LRESULT
        }
        CDDS_POSTPAINT => {
            // the theme draws lines between the columns below the last row
            let mut c: RECT = unsafe { std::mem::zeroed() };
            unsafe { GetClientRect(h, &mut c) };
            let last = send(h, LVM_GETITEMCOUNT, 0, 0) - 1;
            let mut head: RECT = unsafe { std::mem::zeroed() };
            unsafe { GetClientRect(send(h, LVM_GETHEADER, 0, 0) as HWND, &mut head) };
            let top = rect(h, true, last).map_or(head.bottom, |r| r.bottom);
            if top < c.bottom { fill(dc, &RECT { top, ..c }, pal().bg); }
            CDRF_DODEFAULT as LRESULT
        }
        _ => CDRF_DODEFAULT as LRESULT,
    }
}

/// Custom draw of a tree.
pub(super) fn tree(c: &NMTVCUSTOMDRAW) -> LRESULT {
    let (h, dc) = (c.nmcd.hdr.hwndFrom, c.nmcd.hdc);
    if unsafe { child::only_asks(h, dc) } { return CDRF_DODEFAULT as LRESULT; }
    match c.nmcd.dwDrawStage {
        CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW as LRESULT,
        CDDS_ITEMPREPAINT => {
            let item = c.nmcd.dwItemSpec as isize;
            let Some(r) = rect(h, false, item) else { return CDRF_SKIPDEFAULT as LRESULT };
            let mut b = [0u16; 512];
            let mut it: TVITEMW = unsafe { std::mem::zeroed() };
            (it.mask, it.hItem, it.stateMask, it.pszText, it.cchTextMax) = (TVIF_TEXT | TVIF_STATE | TVIF_CHILDREN, item, u32::MAX, b.as_mut_ptr(), 511);
            send(h, TVM_GETITEMW, 0, &mut it as *mut _ as isize);
            pill(dc, h, &r, item, it.state & TVIS_SELECTED != 0);
            let mut at: RECT = unsafe { std::mem::zeroed() };
            unsafe { (&raw mut at).cast::<HTREEITEM>().write_unaligned(item) };
            send(h, TVM_GETITEMRECT, 1, &mut at as *mut _ as isize);
            if it.cChildren != 0 {
                let open = it.state & TVIS_EXPANDED != 0;
                draw::glyph(dc, if open { "\u{E70D}" } else { "\u{E76C}" }, RECT { left: at.left - px(20), right: at.left - px(2), ..r }, pal().dim, 6);
            }
            unsafe { SelectObject(dc, ui_font()) };
            label(dc, &from_w(&b), RECT { left: at.left + px(4), right: r.right - px(12), ..r }, pal().text, DT_LEFT | DT_NOPREFIX | DT_END_ELLIPSIS);
            CDRF_SKIPDEFAULT as LRESULT
        }
        _ => CDRF_DODEFAULT as LRESULT,
    }
}

/// A choice box: a pill with the chosen line; its list opens as a menu.
pub(super) fn combo(h: HWND) {
    send(h, CB_SETITEMHEIGHT, usize::MAX, (px(40) - 6) as isize);
    unsafe { SetWindowSubclass(h, Some(combo_proc), 5, 0) };
}

fn line(h: HWND, i: isize) -> String {
    if i < 0 { return String::new(); }
    let mut b = vec![0u16; send(h, CB_GETLBTEXTLEN, i as usize, 0).max(0) as usize + 1];
    send(h, CB_GETLBTEXT, i as usize, b.as_mut_ptr() as isize);
    from_w(&b)
}

const MOST: isize = 24; // more lines than that need Windows' list with its scrollbar

unsafe extern "system" fn combo_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        if !glass() { return DefSubclassProc(h, msg, wp, lp); }
        // asked past this procedure: it would ask itself again
        let few = || DefSubclassProc(h, CB_GETCOUNT, 0, 0) <= MOST;
        match msg {
            WM_PAINT => {
                draw::paint(h, |dc, r| {
                    fill(dc, &r, pal().bg);
                    draw::round(dc, &r, 1, if GetFocus() == h { pal().active } else { pal().hover }, None);
                    SelectObject(dc, ui_font());
                    label(dc, &line(h, send(h, CB_GETCURSEL, 0, 0)), RECT { left: r.left + px(16), right: r.right - px(36), ..r }, pal().text, DT_LEFT | DT_NOPREFIX | DT_END_ELLIPSIS);
                    draw::glyph(dc, "\u{E70D}", RECT { left: r.right - px(36), right: r.right - px(8), ..r }, pal().dim, 7);
                });
                0
            }
            WM_ERASEBKGND => 1,
            // the box gives itself the height of its text again and again
            WM_WINDOWPOSCHANGING => {
                let r = DefSubclassProc(h, msg, wp, lp);
                (*(lp as *mut WINDOWPOS)).cy = px(40);
                r
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if few() => { SetFocus(h); choose(h); 0 }
            WM_KEYDOWN if wp as u16 == VK_F4 && few() => { choose(h); 0 }
            WM_SYSKEYDOWN if wp as u16 == VK_DOWN && few() => { choose(h); 0 }
            _ => {
                let r = DefSubclassProc(h, msg, wp, lp);
                if matches!(msg, WM_SETFONT | WM_THEMECHANGED) { DefSubclassProc(h, CB_SETITEMHEIGHT, usize::MAX, (px(40) - 6) as isize); }
                if matches!(msg, CB_SETCURSEL | WM_KEYDOWN | WM_SETFOCUS | WM_KILLFOCUS | WM_MOUSEWHEEL) { InvalidateRect(h, null(), 0); }
                r
            }
        }
    }
}

fn choose(h: HWND) {
    unsafe {
        let (m, mut r) = (CreatePopupMenu(), std::mem::zeroed::<RECT>());
        let now = send(h, CB_GETCURSEL, 0, 0);
        for i in 0..send(h, CB_GETCOUNT, 0, 0) {
            AppendMenuW(m, MF_STRING | if i == now { MF_CHECKED } else { 0 }, i as usize + 1, w(&line(h, i).replace('&', "&&")).as_ptr());
        }
        GetWindowRect(h, &mut r);
        let id = winrust_common::glass::menu::track(m, TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD, r.left, r.bottom + px(8), h);
        DestroyMenu(m);
        if id > 0 && id as isize - 1 != now {
            send(h, CB_SETCURSEL, id as usize - 1, 0);
            send(GetParent(h), WM_COMMAND, GetDlgCtrlID(h) as usize & 0xFFFF | (CBN_SELCHANGE as usize) << 16, h as isize);
        }
        InvalidateRect(h, null(), 0);
    }
}
