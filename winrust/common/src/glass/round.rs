//! Round shapes with smooth edges without GDI+, which copies the picture out and back for each of them: a window full of
//! pills and cards is made of plain fills and of the four corners of a circle, kept for the next shape of its size.
use std::{cell::RefCell, ptr::null_mut};
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::*;

const KEPT: usize = 24; // circles: a pill's takes 6 kB

struct Circle { d: i32, c: u32, dc: HDC, bmp: HBITMAP }

impl Drop for Circle {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bmp);
        }
    }
}

thread_local!(static CIRCLES: RefCell<Vec<Circle>> = const { RefCell::new(Vec::new()) });

/// The picture of a circle `d` wide in `c`, with the colours multiplied by the opacity.
fn dots(d: i32, c: u32) -> impl Iterator<Item = u32> {
    let mid = d as f32 / 2.0;
    (0..d * d).map(move |i| {
        let (x, y) = ((i % d) as f32 + 0.5 - mid, (i / d) as f32 + 0.5 - mid);
        super::unmix::tinted(c, ((mid - (x * x + y * y).sqrt() + 0.5).clamp(0.0, 1.0) * 255.0 + 0.5) as u32)
    })
}

unsafe fn circle(like: HDC, d: i32, c: u32) -> Option<Circle> {
    unsafe {
        let dc = CreateCompatibleDC(like);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: d, biHeight: -d, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            return None;
        }
        for (to, p) in std::slice::from_raw_parts_mut(bits.cast::<u32>(), (d * d) as usize).iter_mut().zip(dots(d, c)) { *to = p; }
        SelectObject(dc, bmp);
        Some(Circle { d, c, dc, bmp })
    }
}

/// Fills `r` in `c` (a COLORREF); its corners are those of a circle `d` wide, at most as wide as `r`. 0: sharp ones.
///
/// # Safety
/// `dc` is a valid device context.
pub unsafe fn fill(dc: HDC, r: RECT, c: u32, d: i32) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let d = d.min(w).min(h).max(0);
    if w <= 0 || h <= 0 { return; }
    unsafe {
        if RectVisible(dc, &r) == 0 { return; }
        let b = CreateSolidBrush(c);
        if d < 2 {
            FillRect(dc, &r, b);
            DeleteObject(b);
            return;
        }
        let (near, far) = ((d + 1) / 2, d / 2);
        FillRect(dc, &RECT { top: r.top + near, bottom: r.bottom - far, ..r }, b);
        for (top, bottom) in [(r.top, r.top + near), (r.bottom - far, r.bottom)] {
            FillRect(dc, &RECT { left: r.left + near, right: r.right - far, top, bottom }, b);
        }
        DeleteObject(b);
        CIRCLES.with_borrow_mut(|all| {
            match all.iter().position(|k| (k.d, k.c) == (d, c)) {
                Some(i) => all[..=i].rotate_right(1), // the last ones used in front
                None => {
                    let Some(new) = circle(dc, d, c) else { return };
                    all.truncate(KEPT - 1);
                    all.insert(0, new);
                }
            }
            let how = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            for (x, sx, w) in [(r.left, 0, near), (r.right - far, near, far)] {
                for (y, sy, h) in [(r.top, 0, near), (r.bottom - far, near, far)] { GdiAlphaBlend(dc, x, y, w, h, all[0].dc, sx, sy, w, h, how); }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_round_shape_is_full_inside_and_clear_at_its_corners() {
        unsafe {
            let screen = GetDC(null_mut());
            let (dc, bmp) = (CreateCompatibleDC(screen), CreateCompatibleBitmap(screen, 60, 60));
            let old = SelectObject(dc, bmp);
            for (r, d) in [(RECT { left: 5, top: 5, right: 46, bottom: 26 }, 21), (RECT { left: 5, top: 5, right: 25, bottom: 25 }, 90), (RECT { left: 0, top: 0, right: 60, bottom: 60 }, 24)] {
                PatBlt(dc, 0, 0, 60, 60, BLACKNESS);
                fill(dc, r, 0x0030_80FF, d);
                assert_eq!(GetPixel(dc, (r.left + r.right) / 2, (r.top + r.bottom) / 2), 0x0030_80FF);
                for (x, y) in [(r.left, r.top), (r.right - 1, r.top), (r.left, r.bottom - 1), (r.right - 1, r.bottom - 1)] { assert_eq!(GetPixel(dc, x, y), 0, "{d}"); }
                // the middle of each side is solid, and nothing lies outside
                assert_eq!(GetPixel(dc, (r.left + r.right) / 2, (r.top + r.bottom) / 2 - 3), 0x0030_80FF);
                if r.right < 60 { assert_eq!(GetPixel(dc, r.right, 12), 0); }
            }
            assert!(CIRCLES.with_borrow(|c| c.len()) >= 3);
            SelectObject(dc, old);
            DeleteObject(bmp);
            DeleteDC(dc);
            ReleaseDC(null_mut(), screen);
        }
    }
}
