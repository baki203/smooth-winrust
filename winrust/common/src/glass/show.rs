//! The finished picture of a window or a control into the window, with the opacity of every pixel.
use super::{ice::Layer, live, unmix::{Unmix, over, tinted}};
use crate::style::{self, Tone, frosted, pal, variant, variant_index};
use std::cell::RefCell;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ROWS: i32 = 64; // converted at a time: a picture of the whole window would stay in memory

struct Strip { dc: HDC, bmp: HBITMAP, bits: *mut u32, w: i32 }

type Key = (u32, usize, i32, i32, u32, bool);

#[derive(Default)]
struct Work { strip: Option<Strip>, unmix: Option<(u32, Unmix)>, layer: Option<(Key, Layer)>, solid: Vec<(isize, RECT)> }

thread_local! {
    static WORK: RefCell<Work> = RefCell::new(Work::default());
    static FOR: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
}

/// While `f` runs, a picture shown in a DC without a window belongs to `h`: a menu that fades in is drawn in memory first.
pub fn meant_for<T>(h: HWND, f: impl FnOnce() -> T) -> T {
    let before = FOR.replace(h as isize);
    let r = f();
    FOR.set(before);
    r
}

/// The part `r` of the picture being painted in `dc` is a photo or a film: it stays opaque, whatever its colours.
/// Lasts until that picture is shown.
pub fn opaque(dc: HDC, r: RECT) {
    if live() {
        // only what may be drawn now
        let (mut c, all) = (RECT::default(), r);
        let mut r = RECT::default();
        if unsafe { GetClipBox(dc, &mut c) == 0 || IntersectRect(&mut r, &all, &c) == 0 } { return; }
        WORK.with_borrow_mut(|w| {
            if w.solid.len() > 512 { w.solid.clear(); } // pictures that were never shown
            w.solid.push((dc as isize, r));
        });
    }
}

/// Copies the finished picture `r` in `src` to the same place in the window DC `to`. On glass every pixel gets its
/// opacity, and the light edge, the ice and the grain of the whole window are added; elsewhere it is a plain copy.
///
/// # Safety
/// Both are valid device contexts, `src` with a bitmap selected.
pub unsafe fn show(to: HDC, r: &RECT, src: HDC) {
    unsafe { show_from(to, r, src, r.left, r.top) }
}

/// `show` for a picture whose top left corner is at (`sx`, `sy`) in `src`.
///
/// # Safety
/// As `show`.
pub unsafe fn show_from(to: HDC, r: &RECT, src: HDC, sx: i32, sy: i32) {
    unsafe {
        let h = if frosted() { WindowFromDC(to) } else { null_mut() };
        let h = if h.is_null() && frosted() { FOR.get() as HWND } else { h };
        // a program that was not fitted for the glass has a solid window: its colours stay as they are
        if h.is_null() || !super::worn(GetAncestor(h, GA_ROOT)) {
            BitBlt(to, r.left, r.top, r.right - r.left, r.bottom - r.top, src, sx, sy, SRCCOPY);
            return;
        }
        super::title::decorate(h, src, r, sx, sy);
        let mut clip = *r;
        let mut c = RECT::default();
        if GetClipBox(to, &mut c) != 0 {
            clip = RECT { left: r.left.max(c.left), top: r.top.max(c.top), right: r.right.min(c.right), bottom: r.bottom.min(c.bottom) };
        }
        convert(h, to, clip, src, sx - r.left, sy - r.top, false);
        WORK.with_borrow_mut(|w| w.solid.retain(|s| s.0 != src as isize));
    }
}

/// What a control drew into its window by itself has no opacity yet: gives it one. Pixels that have it are left alone.
///
/// # Safety
/// `h` is a window of the calling thread.
pub unsafe fn settle(h: HWND) {
    if !live() { return; }
    unsafe {
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let dc = GetDC(h);
        convert(h, dc, r, dc, 0, 0, true);
        ReleaseDC(h, dc);
    }
}

struct Place { x: i32, y: i32, w: i32, h: i32, small: bool, radius: f32, dpi: u32, whole: bool }

/// Where the client area of `h` lies in its top-level window, and that window's size.
unsafe fn place(h: HWND) -> Place {
    unsafe {
        let root = GetAncestor(h, GA_ROOT);
        let (mut p, mut r) = (POINT::default(), RECT::default());
        MapWindowPoints(h, root, &mut p, 1);
        GetClientRect(root, &mut r);
        let style = GetWindowLongW(root, GWL_STYLE) as u32;
        let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(root).max(96);
        Place { x: p.x, y: p.y, w: r.right, h: r.bottom, small: style & WS_THICKFRAME == 0, radius: super::corner(root) as f32, dpi, whole: style & (WS_CAPTION | WS_POPUP) == 0 }
    }
}

unsafe fn convert(h: HWND, to: HDC, r: RECT, src: HDC, dx: i32, dy: i32, raw_only: bool) {
    if r.right <= r.left || r.bottom <= r.top { return; }
    let see = live();
    unsafe {
        let at = place(h);
        WORK.with_borrow_mut(|work| {
            let w = r.right - r.left;
            if work.strip.as_ref().is_none_or(|s| s.w < w) {
                if let Some(s) = work.strip.take() { DeleteDC(s.dc); DeleteObject(s.bmp); }
                work.strip = strip(to, (w + 127) / 128 * 128);
            }
            let tint = pal().bg;
            if work.unmix.as_ref().is_none_or(|u| u.0 != tint) { work.unmix = Some((tint, Unmix::new(tint))); }
            let key: Key = (tint, variant_index(), at.w, at.h, at.dpi, at.small);
            if work.layer.as_ref().is_none_or(|l| l.0 != key) { work.layer = Some((key, Layer::new(variant(), at.w, at.h, at.dpi as f32 / 96.0, at.small))); }
            let (Some(s), Some((_, unmix)), Some((_, layer))) = (&work.strip, &work.unmix, &work.layer) else {
                BitBlt(to, r.left, r.top, w, r.bottom - r.top, src, r.left + dx, r.top + dy, SRCCOPY);
                return;
            };
            let ground = tinted(tint, 255);
            let gap = (layer.gap().0 - at.x - r.left, layer.gap().1 - at.x - r.left); // of the strip
            let mut y = r.top;
            while y < r.bottom {
                let n = (r.bottom - y).min(ROWS);
                BitBlt(s.dc, 0, 0, w, n, src, r.left + dx, y + dy, SRCCOPY);
                GdiFlush();
                for k in 0..n {
                    let row = std::slice::from_raw_parts_mut(s.bits.add((k * s.w) as usize), w as usize);
                    let (wy, bare) = (at.y + y + k, layer.bare(at.y + y + k));
                    let (from, to) = if bare { (0, w as usize) } else { (gap.0.clamp(0, w) as usize, gap.1.clamp(0, w) as usize) };
                    if !raw_only { unmix.row(&mut row[from..to]); }
                    let mut last = (0u32, unmix.pixel(0)); // the same colour again and again
                    for (i, p) in row.iter_mut().enumerate().filter(|(i, _)| raw_only || !(from..to).contains(i)) {
                        if raw_only && (*p >> 24 != 0 || *p == 0) { continue; }
                        if last.0 != *p { last = (*p, unmix.pixel(*p)); }
                        *p = if bare { last.1 } else { over(last.1, layer.at(at.x + r.left + i as i32, wy)) };
                    }
                    if !raw_only {
                        for (_, o) in work.solid.iter().filter(|o| o.0 == src as isize && (o.1.top..o.1.bottom).contains(&(y + k + dy))) {
                            let (a, b) = ((o.left - dx - r.left).clamp(0, w), (o.right - dx - r.left).clamp(0, w));
                            if a < b {
                                BitBlt(s.dc, a, k, b - a, 1, src, r.left + dx + a, y + k + dy, SRCCOPY);
                                GdiFlush();
                                for p in &mut std::slice::from_raw_parts_mut(s.bits.add((k * s.w) as usize), w as usize)[a as usize..b as usize] { *p |= 0xFF00_0000; }
                            }
                        }
                    }
                    let row = std::slice::from_raw_parts_mut(s.bits.add((k * s.w) as usize), w as usize);
                    rim(row, at.x + r.left, wy, &at);
                    if see { cut(row, at.x + r.left, wy, &at); }
                    if !see { for p in row { *p = over(*p, ground); } }
                }
                BitBlt(to, r.left, y, w, n, s.dc, 0, 0, SRCCOPY);
                y += n;
            }
        });
    }
}

unsafe fn strip(like: HDC, w: i32) -> Option<Strip> {
    unsafe {
        let dc = CreateCompatibleDC(like);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -ROWS, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            return None;
        }
        SelectObject(dc, bmp);
        Some(Strip { dc, bmp, bits: bits.cast(), w })
    }
}

/// The light edge of the window: one bright line along its rounded border, strongest at the top and the bottom.
fn rim(row: &mut [u32], x0: i32, y: i32, at: &Place) {
    if at.w < 4 || at.h < 4 || at.whole { return; } // a picture over the whole screen has no edge
    let Tone(c, a) = rim_tone(y as f32 / at.h as f32);
    let mut mark = |x: i32, cover: f32| {
        if let Some(p) = usize::try_from(x - x0).ok().and_then(|i| row.get_mut(i)) {
            if cover > 0.0 { *p = over(tinted(c, (a * cover * 255.0 + 0.5) as u32), *p); }
        }
    };
    let deep = at.radius.ceil() as i32;
    if y.min(at.h - 1 - y) < deep {
        // a corner: how much of the line's width passes through each pixel
        let v = at.radius - (y.min(at.h - 1 - y) as f32 + 0.5);
        for i in 0..deep {
            let u = at.radius - (i as f32 + 0.5);
            let from_edge = at.radius - (u * u + v * v).sqrt();
            let cover = 1.0 - (from_edge - 0.5).abs();
            mark(i, cover);
            mark(at.w - 1 - i, cover);
        }
    } else {
        mark(0, 1.0);
        mark(at.w - 1, 1.0);
    }
    if y == 0 || y == at.h - 1 {
        for x in deep.max(x0)..(at.w - deep).min(x0 + row_len(x0, at)) { mark(x, 1.0); }
    }
}

/// Outside the rounded corners there is nothing, on their edge a part of it.
fn cut(row: &mut [u32], x0: i32, y: i32, at: &Place) {
    let deep = at.radius.ceil() as i32;
    let near = y.min(at.h - 1 - y);
    if near >= deep || near < 0 { return; }
    let v = at.radius - (near as f32 + 0.5);
    for i in 0..deep.min(at.w / 2) {
        let u = at.radius - (i as f32 + 0.5);
        let k = ((at.radius - (u * u + v * v).sqrt() + 0.5).clamp(0.0, 1.0) * 256.0) as u32;
        if k == 256 { continue; }
        for x in [i, at.w - 1 - i] {
            if let Some(p) = usize::try_from(x - x0).ok().and_then(|i| row.get_mut(i)) {
                let ch = |s: u32| (((*p >> s & 255) * k) >> 8) << s;
                *p = ch(24) | ch(16) | ch(8) | ch(0);
            }
        }
    }
}

fn row_len(x0: i32, at: &Place) -> i32 { at.w - x0 }

/// The edge's light at `t` (0 at the top, 1 at the bottom): bright, nearly gone from a fifth on, brighter again below.
fn rim_tone(t: f32) -> Tone {
    let [top, bottom] = variant().rim;
    let (soft, white) = ((0.07, 0.05), style::rgb(255, 255, 255));
    let between = |a: Tone, b: Tone, k: f32| Tone(style::mix(a.0, b.0, k), a.1 + (b.1 - a.1) * k);
    if t < 0.22 { between(top, Tone(white, soft.0), t / 0.22) }
    else if t < 0.72 { Tone(white, soft.0 + (soft.1 - soft.0) * (t - 0.22) / 0.5) }
    else { between(Tone(white, soft.1), bottom, (t - 0.72) / 0.28) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::Style;

    #[test]
    fn the_edge_follows_the_rounded_border_once() {
        let at = Place { x: 0, y: 0, w: 60, h: 40, small: false, radius: 8.0, dpi: 96, whole: false };
        let picture: Vec<Vec<u32>> = (0..40).map(|y| { let mut row = vec![0; 60]; rim(&mut row, 0, y, &at); row }).collect();
        assert_eq!(picture[0][0], 0, "outside the rounding");
        assert!(picture[0][30] >> 24 > picture[20][0] >> 24, "brighter at the top than at the side");
        assert!(picture[20][0] != 0 && picture[20][1] == 0 && picture[20][59] != 0);
        assert!(picture[39][30] >> 24 > picture[20][0] >> 24);
        assert!((0..8).all(|y| (0..8).any(|x| picture[y][x] != 0)), "no gap in the corner");
        // a control in the middle of the window sees none of it, one at its left edge only its piece
        let mut row = vec![0; 20];
        rim(&mut row, 20, 20, &at);
        assert!(row.iter().all(|&p| p == 0));
        rim(&mut row, 50, 0, &at);
        assert!(row[0] != 0 && row[19] == 0);
    }

    #[test]
    fn glass_is_only_for_the_glass_style() {
        assert_eq!(frosted(), style::style() == Style::Glass);
    }
}
