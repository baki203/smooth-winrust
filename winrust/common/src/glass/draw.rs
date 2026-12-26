//! The few shapes the shared parts of the Glass style draw themselves: round fills, one line of text, a button.
//! Everything is opaque on `pal().bg`, like in the programs; `show` makes it glass.
use super::{px, wide};
use crate::style::{self, main_button, mix, pal};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::{Gdi::*, GdiPlus::*};

/// GDI+ for this process, started once; the programs that use it started it already, which does no harm.
fn gdiplus() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| unsafe {
        let (mut token, input) = (0usize, GdiplusStartupInput { GdiplusVersion: 1, ..std::mem::zeroed() });
        GdiplusStartup(&mut token, &input, std::ptr::null_mut()) == 0
    })
}

/// Fills `r` in `c` with corners of `radius` (at most half a side) and smooth edges.
///
/// # Safety
/// `dc` is a valid device context.
pub unsafe fn round(dc: HDC, r: RECT, c: u32, radius: i32) {
    unsafe { super::round::fill(dc, r, c, if style::style().square() { 0 } else { radius * 2 }) }
}

/// A smooth line through `points` (pixels), `width` wide.
///
/// # Safety
/// `dc` is a valid device context.
pub unsafe fn line(dc: HDC, points: &[(i32, i32)], c: u32, width: f32) {
    if points.len() < 2 || !gdiplus() { return; }
    unsafe {
        let (mut g, mut pen): (*mut GpGraphics, *mut GpPen) = (std::ptr::null_mut(), std::ptr::null_mut());
        if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipCreatePen1(0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | c >> 16 & 255, width, UnitPixel, &mut pen);
        GdipSetPenLineJoin(pen, LineJoinRound);
        let at: Vec<PointF> = points.iter().map(|p| PointF { X: p.0 as f32, Y: p.1 as f32 }).collect();
        GdipDrawLines(g, pen, at.as_ptr(), at.len() as i32);
        GdipDeletePen(pen);
        GdipDeleteGraphics(g);
    }
}

/// A font of the style: `size` in logical pixels at the scale of `h`. The caller deletes it.
pub fn font(h: HWND, size: i32, weight: i32, face: &str) -> HFONT {
    unsafe { CreateFontW(-px(h, size), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, style::text_quality(), 0, wide(face).as_ptr()) }
}

/// Text in `r` with `flags` of DrawText; returns its height. DT_CALCRECT only measures.
///
/// # Safety
/// `dc` is a valid device context, `h` a window for the scale.
#[allow(clippy::too_many_arguments)]
pub unsafe fn text(dc: HDC, h: HWND, s: &str, mut r: RECT, size: i32, weight: i32, color: u32, flags: u32) -> i32 {
    unsafe {
        let f = font(h, size, weight, if s.chars().all(|c| ('\u{E000}'..'\u{F900}').contains(&c)) { style::icon_face() } else { style::ui_face() });
        let old = SelectObject(dc, f);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color);
        let tall = DrawTextW(dc, wide(s).as_ptr(), -1, &mut r, flags | DT_NOPREFIX);
        SelectObject(dc, old);
        DeleteObject(f);
        tall
    }
}

/// How a button looks: the one important one, and hover and press between 0 and 1. `focus` draws a ring.
#[derive(Clone, Copy, Default)]
pub struct Look { pub main: bool, pub hover: f32, pub press: f32, pub focus: bool, pub off: bool }

/// A pill-shaped button's fill and the colour of what is on it.
pub fn button_colors(l: Look) -> (u32, u32) {
    let p = pal();
    if l.main {
        let (fill, ink) = main_button();
        return if l.off { (mix(p.bg, fill, 0.35), mix(p.bg, ink, 0.6)) } else { (mix(fill, ink, 0.08 * l.hover + 0.1 * l.press), ink) };
    }
    let fill = mix(mix(p.hover, p.active, l.hover), p.text, 0.08 * l.press);
    if l.off { (mix(p.bg, p.hover, 0.5), mix(p.bg, p.dim, 0.5)) } else { (fill, p.text) }
}

/// # Safety
/// `dc` is a valid device context, `h` a window for the scale.
pub unsafe fn button(dc: HDC, h: HWND, r: RECT, label: &str, l: Look) {
    unsafe {
        let (fill, ink) = button_colors(l);
        if l.focus {
            let out = px(h, 2);
            round(dc, r, pal().text, r.bottom - r.top);
            round(dc, RECT { left: r.left + out, top: r.top + out, right: r.right - out, bottom: r.bottom - out }, pal().bg, r.bottom - r.top);
            let two = out * 2;
            round(dc, RECT { left: r.left + two, top: r.top + two, right: r.right - two, bottom: r.bottom - two }, fill, r.bottom - r.top);
        } else {
            round(dc, r, fill, r.bottom - r.top);
        }
        text(dc, h, label, r, 15, if l.main { 600 } else { 400 }, ink, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }
}
