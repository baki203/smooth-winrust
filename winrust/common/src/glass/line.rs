//! What goes around a window of another program that has a region with round corners: a window right above it with
//! nothing but a smooth line, which covers the steps of that region, and one right below it with a soft shadow. Both let
//! every click through. Windows' own shadow keeps to its corners of 8 pixels and is off for such a window.
use super::sheet::{bare_window, maker};
use std::{cell::RefCell, mem::ManuallyDrop};
use windows::UI::Color;
use windows::UI::Composition::{Desktop::DesktopWindowTarget, *};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows_core::{Interface, Result};
use windows_numerics::{Vector2, Vector3};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// How wide it is, in pixels on any screen: the region's steps are up to one pixel high.
pub(crate) const WIDE: f32 = 1.5;

/// The line is four small shapes for the corners and plain strips between them. One shape as large as the window looks the
/// same, but the window manager then mixes the whole window anew for every picture.
struct Line {
    over: isize, h: HWND, under: HWND, _targets: [DesktopWindowTarget; 2], root: ContainerVisual, shade: SpriteVisual,
    shape: CompositionRoundedRectangleGeometry, corners: [(ShapeVisual, CompositionSpriteShape); 4],
    sides: [SpriteVisual; 8], // top, bottom, left, right: the outer pixel, then the inner one
    full: CompositionColorBrush, half: CompositionColorBrush,
}

/// How far the shadow's window reaches beyond the edge, in pixels.
const REACH: i32 = 48;

impl Drop for Line {
    fn drop(&mut self) { unsafe { DestroyWindow(self.h); DestroyWindow(self.under) }; }
}

// not given back at the end, like the sheets
thread_local!(static LINES: RefCell<ManuallyDrop<Vec<Line>>> = const { RefCell::new(ManuallyDrop::new(Vec::new())) });

/// The straight parts of the line of a window of `w` x `h`, between corners of `far`: place and size, as in `Line::sides`.
fn strips(w: f32, h: f32, far: f32) -> [(f32, f32, f32, f32); 8] {
    let (long, high) = ((w - far * 2.0).max(0.0), (h - far * 2.0).max(0.0));
    let at = |d: f32| [(far, d, long, 1.0), (far, h - 1.0 - d, long, 1.0), (d, far, 1.0, high), (w - 1.0 - d, far, 1.0, high)];
    let ([a, b, c, d], [e, f, g, i]) = (at(0.0), at(1.0));
    [a, b, c, d, e, f, g, i]
}

impl Line {
    fn new(over: HWND) -> Result<Line> {
        let c = maker()?;
        let h = bare_window()?;
        let under = bare_window().inspect_err(|_| unsafe { DestroyWindow(h); })?;
        let made = (|| {
            let on = |w: HWND| unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(windows::Win32::Foundation::HWND(w), false) };
            let (target, below) = (on(h)?, on(under)?);
            let (root, shape) = (c.CreateContainerVisual()?, c.CreateRoundedRectangleGeometry()?);
            let (full, half, all) = (c.CreateColorBrush()?, c.CreateColorBrush()?, root.Children()?);
            let corner = || -> Result<_> {
                let (v, stroke) = (c.CreateShapeVisual()?, c.CreateSpriteShapeWithGeometry(&shape)?);
                stroke.SetStrokeThickness(WIDE)?;
                stroke.SetStrokeBrush(&full)?;
                v.Shapes()?.Append(&stroke)?;
                all.InsertAtTop(&v)?;
                Ok((v, stroke))
            };
            let side = |brush: &CompositionColorBrush| -> Result<_> {
                let v = c.CreateSpriteVisual()?;
                v.SetBrush(brush)?;
                all.InsertAtTop(&v)?;
                Ok(v)
            };
            let corners = [corner()?, corner()?, corner()?, corner()?];
            let sides = [side(&full)?, side(&full)?, side(&full)?, side(&full)?, side(&half)?, side(&half)?, side(&half)?, side(&half)?];
            target.SetRoot(&root)?;
            // the shape that throws the shadow has no picture of its own: nothing black can look out when it lags a step
            let shade = c.CreateSpriteVisual()?;
            let soft = c.CreateDropShadow()?;
            soft.SetOffset(Vector3 { X: 0.0, Y: 8.0, Z: 0.0 })?;
            soft.SetBlurRadius(36.0)?;
            soft.SetColor(Color { A: 112, R: 0, G: 0, B: 0 })?;
            shade.SetShadow(&soft)?;
            below.SetRoot(&shade)?;
            Ok(Line { over: over as isize, h, under, _targets: [target, below], root, shade, shape, corners, sides, full, half })
        })();
        if made.is_err() { unsafe { DestroyWindow(h); DestroyWindow(under) }; }
        made
    }

    fn place(&self, r: RECT, radius: i32, color: u32) -> Result<()> {
        let half = WIDE / 2.0;
        let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        self.root.SetSize(Vector2 { X: w, Y: h })?;
        let inset = radius as f32 * 0.5; // its square corners stay inside the round ones
        self.shade.SetOffset(Vector3 { X: REACH as f32 + inset, Y: REACH as f32 + inset, Z: 0.0 })?;
        self.shade.SetSize(Vector2 { X: (w - inset * 2.0).max(0.0), Y: (h - inset * 2.0).max(0.0) })?;
        self.shape.SetOffset(Vector2 { X: half, Y: half })?;
        self.shape.SetSize(Vector2 { X: w - WIDE, Y: h - WIDE })?;
        let round = (radius as f32 - half).max(0.0);
        self.shape.SetCornerRadius(Vector2 { X: round, Y: round })?;
        let far = radius as f32;
        for ((v, stroke), (x, y)) in self.corners.iter().zip([(0.0, 0.0), (w - far, 0.0), (0.0, h - far), (w - far, h - far)]) {
            v.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
            v.SetSize(Vector2 { X: far, Y: far })?;
            stroke.SetOffset(Vector2 { X: -x, Y: -y })?;
        }
        for (v, (x, y, w, h)) in self.sides.iter().zip(strips(w, h, far)) {
            v.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })?;
            v.SetSize(Vector2 { X: w, Y: h })?;
        }
        // the line covers the inner pixel by half
        let tone = |a| Color { A: a, R: color as u8, G: (color >> 8) as u8, B: (color >> 16) as u8 };
        self.full.SetColor(tone(255))?;
        self.half.SetColor(tone((255.0 * (WIDE - 1.0) + 0.5) as u8))
    }
}

/// Draws the line along the edge `r` (screen pixels) of `h`, right above that window. False: Windows cannot.
pub(super) fn around(h: HWND, r: RECT, radius: i32, color: u32) -> bool {
    LINES.with(|l| {
        let Ok(mut l) = l.try_borrow_mut() else { return true };
        if !l.iter().any(|l| l.over == h as isize) {
            let Ok(new) = Line::new(h) else { return false };
            l.push(new);
        }
        let Some(l) = l.iter().find(|l| l.over == h as isize) else { return false };
        if l.place(r, radius, color).is_err() { return false; }
        unsafe {
            let after = super::grip::right_above(h, |o| o == l.h || super::grip::is(o));
            SetWindowPos(l.h, after, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW);
            SetWindowPos(l.under, h, r.left - REACH, r.top - REACH, r.right - r.left + REACH * 2, r.bottom - r.top + REACH * 2, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW);
        }
        true
    })
}

/// The line of `h`.
pub(super) fn of(h: HWND) -> Option<HWND> { LINES.with(|l| l.try_borrow().ok().and_then(|l| l.iter().find(|l| l.over == h as isize).map(|l| l.h))) }

/// `h` only moved, its upper left corner is at `x`, `y` now. False: nothing is around it.
pub(super) fn moved(h: HWND, x: i32, y: i32) -> bool {
    let both = LINES.with(|l| l.try_borrow().ok().and_then(|l| l.iter().find(|l| l.over == h as isize).map(|l| (l.h, l.under))));
    both.inspect(|&(line, under)| { super::around::to(line, x, y); super::around::to(under, x - REACH, y - REACH) }).is_some()
}

/// Out of sight while `h` is sized: it cannot keep step with a window of another program, and between the two a gap or a
/// square piece showed for single pictures. `around` brings it back.
pub(super) fn rest(h: HWND) {
    let both = LINES.with(|l| l.try_borrow().ok().and_then(|l| l.iter().find(|l| l.over == h as isize).map(|l| [l.h, l.under])));
    for w in both.into_iter().flatten() { unsafe { ShowWindow(w, SW_HIDE) }; }
}

pub(super) fn gone(h: HWND) {
    // dropped outside the borrow: destroying a window sends messages
    let old = LINES.with(|l| l.try_borrow_mut().ok().and_then(|mut l| l.iter().position(|l| l.over == h as isize).map(|i| l.swap_remove(i))));
    drop(old);
}

#[cfg(test)]
#[test]
fn the_line_is_made_and_taken_away() {
    use std::ptr::null_mut;
    unsafe {
        let class = super::wide("STATIC");
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), std::ptr::null(), WS_POPUP, -30_000, -30_000, 300, 200, null_mut(), null_mut(), null_mut(), std::ptr::null());
        if around(h, RECT { left: -30_000, top: -30_000, right: -29_700, bottom: -29_800 }, 24, 0x0080_8080) {
            assert_eq!(LINES.with(|l| l.borrow().len()), 1);
        }
        gone(h);
        assert!(LINES.with(|l| l.borrow().is_empty()));
        DestroyWindow(h);
    }
}

#[cfg(test)]
#[test]
fn the_strips_and_the_corners_leave_no_gap_and_do_not_overlap() {
    let (w, h, far) = (100, 80, 28);
    let strips = strips(w as f32, h as f32, far as f32);
    for y in 0..h {
        for x in 0..w {
            let hit = strips.iter().filter(|s| (s.0..s.0 + s.2).contains(&(x as f32)) && (s.1..s.1 + s.3).contains(&(y as f32))).count();
            let corner = (x < far || x >= w - far) && (y < far || y >= h - far);
            let edge = x.min(y).min(w - 1 - x).min(h - 1 - y) < 2;
            assert_eq!(hit, (edge && !corner) as usize, "{x} {y}");
        }
    }
}
