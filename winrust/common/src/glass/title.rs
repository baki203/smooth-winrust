//! The title row of the frame: icon, title and the round buttons on top of the program's picture.
use super::{frame::{button_rects, buttons_left, top, with}, px, wide};
use crate::style::{self, pal};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Before a picture is shown: the title row (or the piece of it in the window `h`) goes on top of what the program drew.
pub(super) unsafe fn decorate(h: HWND, dc: HDC, r: &RECT, sx: i32, sy: i32) {
    unsafe {
        let root = GetAncestor(h, GA_ROOT);
        let row = top(root);
        if row == 0 { return; }
        let mut at = POINT::default();
        MapWindowPoints(h, root, &mut at, 1);
        if at.y + r.top >= row { return; }
        let mut c = RECT::default();
        GetClientRect(root, &mut c);
        let mut old = POINT::default();
        // the window's own coordinates in the picture
        OffsetViewportOrgEx(dc, sx - r.left - at.x, sy - r.top - at.y, &mut old);
        paint(root, dc, c.right, row);
        SetViewportOrgEx(dc, old.x, old.y, std::ptr::null_mut());
    }
}

unsafe fn paint(h: HWND, dc: HDC, w: i32, row: i32) {
    let Some((d, hot, held)) = with(h, |f| (f.dress, f.hot, f.held)) else { return };
    unsafe {
        let saved = SaveDC(dc);
        SetBkMode(dc, TRANSPARENT as i32);
        for (b, r) in button_rects(h, w) {
            if hot == b {
                let (fill, press) = (pal().hover, pal().active);
                let c = if b == HTCLOSE { style::state(2, fill) } else if held == b { press } else { fill };
                super::round::fill(dc, r, c, r.bottom - r.top);
            }
            let glyph = match b { HTMINBUTTON => "\u{E921}", HTMAXBUTTON if IsZoomed(h) != 0 => "\u{E923}", HTMAXBUTTON => "\u{E922}", _ => "\u{E8BB}" };
            label(dc, h, glyph, r, 10, 400, style::icon_face(), if hot == b && b == HTCLOSE { style::rgb(23, 24, 26) } else { pal().text }, DT_CENTER);
        }
        if !d.own_title {
            let mut left = px(h, 24);
            if !d.glyph.is_empty() {
                label(dc, h, d.glyph, RECT { left, top: 0, right: left + px(h, 18), bottom: row }, 18, 400, style::icon_face(), pal().text, DT_CENTER);
                left += px(h, 30);
            }
            let mut text = [0u16; 260];
            let n = GetWindowTextW(h, text.as_mut_ptr(), text.len() as i32).max(0) as usize;
            label(dc, h, &String::from_utf16_lossy(&text[..n]), RECT { left, top: 0, right: buttons_left(h, w), bottom: row }, 16, 600, style::ui_face(), pal().text, DT_LEFT);
        }
        RestoreDC(dc, saved);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn label(dc: HDC, h: HWND, s: &str, mut r: RECT, size: i32, weight: i32, face: &str, color: u32, align: u32) {
    unsafe {
        let f = CreateFontW(-px(h, size), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, style::text_quality(), 0, wide(face).as_ptr());
        let old = SelectObject(dc, f);
        SetTextColor(dc, color);
        DrawTextW(dc, wide(s).as_ptr(), -1, &mut r, align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
        SelectObject(dc, old);
        DeleteObject(f);
    }
}
