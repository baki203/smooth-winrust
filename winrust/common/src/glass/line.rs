//! The light edge around a window of another program that has a region with round corners: a window right above it with
//! nothing but a smooth line, which covers the steps of that region. It lets every click through. Outside the line, in the
//! corners the region cut off, it goes on with the shadow of Windows, which keeps to the old corners of 8 pixels.
use super::sheet::{bare_window, maker};
use std::{cell::RefCell, mem::ManuallyDrop};
use windows::UI::Color;
use windows::UI::Composition::{Desktop::DesktopWindowTarget, *};
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows_core::{Interface, Result};
use windows_numerics::Vector2;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// How wide it is, in pixels on any screen: the region's steps are up to one pixel high.
pub(crate) const WIDE: f32 = 1.5;

struct Line { over: isize, h: HWND, _target: DesktopWindowTarget, root: ContainerVisual, all: ShapeVisual, night: ShapeVisual, clip: CompositionRoundedRectangleGeometry, shape: CompositionRoundedRectangleGeometry, stroke: CompositionSpriteShape, dark: CompositionRoundedRectangleGeometry, shade: CompositionSpriteShape }

/// The corners Windows' own shadow keeps around the window.
const UNDER_ROUND: f32 = 8.0;
/// The shadow of Windows right at the edge of a dark window, measured at the top and the bottom.
const SHADOW: [u8; 2] = [24, 52]; // 9 % beside the top, 20 % beside the bottom; darker stood out as a square corner

impl Drop for Line {
    fn drop(&mut self) { unsafe { DestroyWindow(self.h) }; }
}

// not given back at the end, like the sheets
thread_local!(static LINES: RefCell<ManuallyDrop<Vec<Line>>> = const { RefCell::new(ManuallyDrop::new(Vec::new())) });

impl Line {
    fn new(over: HWND) -> Result<Line> {
        let c = maker()?;
        let h = bare_window()?;
        let made = (|| {
            let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(windows::Win32::Foundation::HWND(h), false)? };
            let (all, shape) = (c.CreateShapeVisual()?, c.CreateRoundedRectangleGeometry()?);
            let stroke = c.CreateSpriteShapeWithGeometry(&shape)?;
            stroke.SetStrokeThickness(WIDE)?;
            let dark = c.CreateRoundedRectangleGeometry()?;
            let shade = c.CreateSpriteShapeWithGeometry(&dark)?;
            let (root, night, clip) = (c.CreateContainerVisual()?, c.CreateShapeVisual()?, c.CreateRoundedRectangleGeometry()?);
            night.Shapes()?.Append(&shade)?;
            night.SetClip(&c.CreateGeometricClipWithGeometry(&clip)?)?;
            let b = c.CreateLinearGradientBrush()?;
            b.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
            b.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
            for (at, a) in [0.0, 1.0].into_iter().zip(SHADOW) { b.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, Color { A: a, R: 0, G: 0, B: 0 })?)?; }
            shade.SetStrokeBrush(&b)?;
            all.Shapes()?.Append(&stroke)?;
            root.Children()?.InsertAtTop(&night)?;
            root.Children()?.InsertAtTop(&all)?;
            target.SetRoot(&root)?;
            Ok(Line { over: over as isize, h, _target: target, root, all, night, clip, shape, stroke, dark, shade })
        })();
        if made.is_err() { unsafe { DestroyWindow(h) }; }
        made
    }

    fn place(&self, r: RECT, radius: i32, color: u32) -> Result<()> {
        let half = WIDE / 2.0;
        let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        for v in [self.root.cast::<Visual>()?, self.all.cast()?, self.night.cast()?] { v.SetSize(Vector2 { X: w, Y: h })?; }
        self.clip.SetOffset(Vector2 { X: 0.0, Y: 1.0 })?; // one row of the frame lies above the picture
        self.clip.SetSize(Vector2 { X: w, Y: h - 1.0 })?;
        self.clip.SetCornerRadius(Vector2 { X: UNDER_ROUND, Y: UNDER_ROUND })?;
        self.shape.SetOffset(Vector2 { X: half, Y: half })?;
        self.shape.SetSize(Vector2 { X: w - WIDE, Y: h - WIDE })?;
        let gap = ((radius - 8).max(1) as f32 * (2f32.sqrt() - 1.0)).ceil(); // out to Windows' own corner, along the diagonal
        self.shade.SetStrokeThickness(gap)?;
        // a wide stroke just outside the arc: only what lies in the corners is inside this window
        self.dark.SetOffset(Vector2 { X: -gap / 2.0, Y: -gap / 2.0 })?;
        self.dark.SetSize(Vector2 { X: w + gap, Y: h + gap })?;
        self.dark.SetCornerRadius(Vector2 { X: radius as f32 + gap / 2.0, Y: radius as f32 + gap / 2.0 })?;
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
        }
        true
    })
}

/// The line of `h`.
pub(super) fn of(h: HWND) -> Option<HWND> { LINES.with(|l| l.try_borrow().ok().and_then(|l| l.iter().find(|l| l.over == h as isize).map(|l| l.h))) }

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
