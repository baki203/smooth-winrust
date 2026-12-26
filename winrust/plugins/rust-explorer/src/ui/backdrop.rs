//! The style's background behind the painted parts of the window, kept as long as its size stays: every frame of a hover
//! drew it anew. GDI+ also took 8 ms for the toolbar's alone, so the soft glows are computed here.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use winrust_common::{backbuf::BackBuffer, style::{Style, style}};

/// Which part asks: each keeps the picture of its own size.
#[derive(Clone, Copy)]
pub(crate) enum Part { Chrome, Nav, Status, HeaderGap }

/// What a kept picture was drawn for: width, height, scale, style, background and accent.
type Look = (i32, i32, u32, Style, u32, u32);
thread_local! { static KEPT: [(Cell<Option<Look>>, BackBuffer); 4] = const { [const { (Cell::new(None), BackBuffer::new()) }; 4] }; }

/// The style has one colour behind everything: what lies on it can be moved.
pub(crate) fn plain(s: Style) -> bool { s.glows().is_none() && !matches!(s, Style::Road | Style::Ruby) }

/// The style's picture over `r`, which the caller filled with the window's colour; most styles have none.
pub(crate) unsafe fn backdrop(dc: HDC, r: RECT, part: Part) {
    let (wd, ht, s) = (r.right - r.left, r.bottom - r.top, style());
    if wd <= 0 || ht <= 0 || plain(s) { return; }
    KEPT.with(|kept| {
        let (look, pic) = &kept[part as usize];
        let now = (wd, ht, scale().to_bits(), s, pal().bg, pal().accent);
        let from = pic.get(dc, wd, ht);
        if from.is_null() { return winrust_common::style::backdrop(dc, r, sc(100) as f32 / 100.0); }
        if look.replace(Some(now)) != Some(now) {
            if let Some(glows) = s.glows() { put_pixels(from, wd, ht, &glow_pixels(wd, ht, pal().bg, glows)); }
            else {
                let (whole, bg) = (rc(0, 0, wd, ht), CreateSolidBrush(pal().bg));
                FillRect(from, &whole, bg);
                DeleteObject(bg);
                winrust_common::style::backdrop(from, whole, sc(100) as f32 / 100.0);
            }
        }
        BitBlt(dc, r.left, r.top, wd, ht, from, 0, 0, SRCCOPY);
    });
}

/// The picture `common::style::backdrop` makes for the tinted styles: `bg` with three soft glows, top left, right and
/// bottom, each fading out in a straight line from its middle. Rows of 0xRRGGBB, the top one first.
fn glow_pixels(wd: i32, ht: i32, bg: u32, glows: [u32; 3]) -> Vec<u32> {
    let parts = |c: u32| [(c & 255) as f32, (c >> 8 & 255) as f32, (c >> 16 & 255) as f32];
    let (w, h, base) = (wd as f32, ht as f32, parts(bg));
    let far = w.max(h) * 0.6;
    let lights = [(0.05, 0.0), (1.0, 0.3), (0.35, 1.05)].map(|(x, y)| (x * w, y * h));
    let colors = glows.map(parts);
    let mut out = Vec::with_capacity((wd * ht) as usize);
    for y in 0..ht {
        for x in 0..wd {
            let mut c = base;
            for (at, color) in lights.iter().zip(&colors) {
                let (dx, dy) = (x as f32 + 0.5 - at.0, y as f32 + 0.5 - at.1);
                let a = (1.0 - (dx * dx + dy * dy).sqrt() / far).max(0.0) * 0.34;
                for k in 0..3 { c[k] += (color[k] - c[k]) * a; }
            }
            let [r, g, b] = c.map(|v| (v + 0.5) as u32);
            out.push(r << 16 | g << 8 | b);
        }
    }
    out
}

unsafe fn put_pixels(dc: HDC, wd: i32, ht: i32, pixels: &[u32]) {
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: wd, biHeight: -ht, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
    SetDIBitsToDevice(dc, 0, 0, wd as u32, ht as u32, 0, 0, 0, ht as u32, pixels.as_ptr().cast(), &info, DIB_RGB_COLORS);
}

#[cfg(test)]
#[test]
fn the_glows_look_as_in_the_other_programs() {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    gdiplus_start();
    let (wd, ht, bg) = (400, 240, 0x0020_1008);
    let glows = Style::Lagoon.glows().unwrap();
    let ours = glow_pixels(wd, ht, bg, glows);
    // the middle of each light and a far corner, against GDI+'s own gradient of the first light alone
    let single = glow_pixels(wd, ht, bg, [glows[0], bg, bg]);
    unsafe {
        let mut bmp: *mut GpBitmap = ptr::null_mut();
        let mut g: *mut GpGraphics = ptr::null_mut();
        assert_eq!(GdipCreateBitmapFromScan0(wd, ht, 0, 0x0026_200A, ptr::null(), &mut bmp), 0); // 32bppARGB
        assert_eq!(GdipGetImageGraphicsContext(bmp.cast(), &mut g), 0);
        let argb = |c: u32, a: u32| a << 24 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255);
        GdipGraphicsClear(g, argb(bg, 255));
        let size = wd as f32 * 1.2;
        let (mut path, mut br, mut n): (*mut GpPath, *mut GpPathGradient, i32) = (ptr::null_mut(), ptr::null_mut(), 1);
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipAddPathEllipse(path, wd as f32 * 0.05 - size / 2.0, -size / 2.0, size, size);
        GdipCreatePathGradientFromPath(path, &mut br);
        GdipSetPathGradientCenterColor(br, argb(glows[0], 86)); // 0.34
        GdipSetPathGradientSurroundColorsWithCount(br, &argb(glows[0], 0), &mut n);
        GdipFillPath(g, br.cast(), path);
        for (x, y) in [(20, 2), (60, 40), (150, 100), (220, 30), (390, 230)] {
            let mut theirs = 0;
            GdipBitmapGetPixel(bmp, x, y, &mut theirs);
            let own = single[(y * wd + x) as usize];
            for s in [0, 8, 16] { assert!((own >> s & 255).abs_diff(theirs >> s & 255) <= 5, "{x},{y}: {own:06x} instead of {theirs:08x}"); }
        }
        GdipDeleteBrush(br.cast());
        GdipDeletePath(path);
        GdipDeleteGraphics(g);
        GdipDisposeImage(bmp.cast());
    }
    assert_eq!(ours.len(), (wd * ht) as usize);
    assert_ne!(ours[(72 * wd + 398) as usize], single[(72 * wd + 398) as usize], "the light on the right");
}
