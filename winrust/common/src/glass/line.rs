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

struct Line { over: isize, h: HWND, under: HWND, _targets: [DesktopWindowTarget; 2], root: ContainerVisual, all: ShapeVisual, shade: SpriteVisual, shape: CompositionRoundedRectangleGeometry, stroke: CompositionSpriteShape }

/// How far the shadow's window reaches beyond the edge, in pixels.
const REACH: i32 = 48;

impl Drop for Line {
    fn drop(&mut self) { unsafe { DestroyWindow(self.h); DestroyWindow(self.under) }; }
}

// not given back at the end, like the sheets
thread_local!(static LINES: RefCell<ManuallyDrop<Vec<Line>>> = const { RefCell::new(ManuallyDrop::new(Vec::new())) });

impl Line {
    fn new(over: HWND) -> Result<Line> {
        let c = maker()?;
        let h = bare_window()?;
        let under = bare_window().inspect_err(|_| unsafe { DestroyWindow(h); })?;
        let made = (|| {
            let on = |w: HWND| unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(windows::Win32::Foundation::HWND(w), false) };
            let (target, below) = (on(h)?, on(under)?);
            let (root, all, shape) = (c.CreateContainerVisual()?, c.CreateShapeVisual()?, c.CreateRoundedRectangleGeometry()?);
            let stroke = c.CreateSpriteShapeWithGeometry(&shape)?;
            stroke.SetStrokeThickness(WIDE)?;
            all.Shapes()?.Append(&stroke)?;
            root.Children()?.InsertAtTop(&all)?;
            target.SetRoot(&root)?;
            // the shape that throws the shadow has no picture of its own: nothing black can look out when it lags a step
            let shade = c.CreateSpriteVisual()?;
            let soft = c.CreateDropShadow()?;
            soft.SetOffset(Vector3 { X: 0.0, Y: 8.0, Z: 0.0 })?;
            soft.SetBlurRadius(36.0)?;
            soft.SetColor(Color { A: 112, R: 0, G: 0, B: 0 })?;
            shade.SetShadow(&soft)?;
            below.SetRoot(&shade)?;
            Ok(Line { over: over as isize, h, under, _targets: [target, below], root, all, shade, shape, stroke })
        })();
        if made.is_err() { unsafe { DestroyWindow(h); DestroyWindow(under) }; }
        made
    }

    fn place(&self, r: RECT, radius: i32, color: u32) -> Result<()> {
        let half = WIDE / 2.0;
        let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        for v in [self.root.cast::<Visual>()?, self.all.cast()?] { v.SetSize(Vector2 { X: w, Y: h })?; }
        let inset = radius as f32 * 0.5; // its square corners stay inside the round ones
        self.shade.SetOffset(Vector3 { X: REACH as f32 + inset, Y: REACH as f32 + inset, Z: 0.0 })?;
        self.shade.SetSize(Vector2 { X: (w - inset * 2.0).max(0.0), Y: (h - inset * 2.0).max(0.0) })?;
        self.shape.SetOffset(Vector2 { X: half, Y: half })?;
        self.shape.SetSize(Vector2 { X: w - WIDE, Y: h - WIDE })?;
        let round = (radius as f32 - half).max(0.0);
        self.shape.SetCornerRadius(Vector2 { X: round, Y: round })?;
        self.stroke.SetStrokeBrush(&maker()?.CreateColorBrushWithColor(Color { A: 255, R: color as u8, G: (color >> 8) as u8, B: (color >> 16) as u8 })?)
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
