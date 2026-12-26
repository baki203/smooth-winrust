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

/// From the round line out to Windows' own corner, along the diagonal.
const GAP: f32 = 6.6;
/// Windows' shadow reaches this far under the edge, with corners of its own there.
const UNDER: f32 = 2.0;
const UNDER_ROUND: f32 = 5.0;
/// The shadow of Windows right at the edge, measured at the top and the bottom: of the window in front and of others.
const SHADOW: [(u8, u8); 2] = [(48, 112), (26, 62)];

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
            shade.SetStrokeThickness(GAP)?;
            let (root, night, clip) = (c.CreateContainerVisual()?, c.CreateShapeVisual()?, c.CreateRoundedRectangleGeometry()?);
            night.Shapes()?.Append(&shade)?;
            night.SetClip(&c.CreateGeometricClipWithGeometry(&clip)?)?;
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
        self.clip.SetOffset(Vector2 { X: UNDER, Y: UNDER })?;
        self.clip.SetSize(Vector2 { X: w - UNDER * 2.0, Y: h - UNDER * 2.0 })?;
        self.clip.SetCornerRadius(Vector2 { X: UNDER_ROUND, Y: UNDER_ROUND })?;
        self.shape.SetOffset(Vector2 { X: half, Y: half })?;
        self.shape.SetSize(Vector2 { X: w - WIDE, Y: h - WIDE })?;
        // a wide stroke just outside the arc: only what lies in the corners is inside this window
        self.dark.SetOffset(Vector2 { X: -GAP / 2.0, Y: -GAP / 2.0 })?;
        self.dark.SetSize(Vector2 { X: w + GAP, Y: h + GAP })?;
        self.dark.SetCornerRadius(Vector2 { X: radius as f32 + GAP / 2.0, Y: radius as f32 + GAP / 2.0 })?;
        self.shaded(unsafe { GetForegroundWindow() } as isize == self.over)?;
        let round = (radius as f32 - half).max(0.0);
        self.shape.SetCornerRadius(Vector2 { X: round, Y: round })?;
        self.stroke.SetStrokeBrush(&maker()?.CreateColorBrushWithColor(Color { A: 255, R: color as u8, G: (color >> 8) as u8, B: (color >> 16) as u8 })?)
    }
}

impl Line {
    fn shaded(&self, front: bool) -> Result<()> {
        let c = maker()?;
        let (top, bottom) = SHADOW[!front as usize];
        let b = c.CreateLinearGradientBrush()?;
        b.SetStartPoint(Vector2 { X: 0.0, Y: 0.0 })?;
        b.SetEndPoint(Vector2 { X: 0.0, Y: 1.0 })?;
        for (at, a) in [(0.0, top), (1.0, bottom)] { b.ColorStops()?.Append(&c.CreateColorGradientStopWithOffsetAndColor(at, Color { A: a, R: 0, G: 0, B: 0 })?)?; }
        self.shade.SetStrokeBrush(&b)
    }
}

/// Another window came to the front: the shadows of Windows change with it.
pub(super) fn front(h: HWND) {
    LINES.with(|l| if let Ok(l) = l.try_borrow() { for l in l.iter() { let _ = l.shaded(l.over == h as isize); } });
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
            let top = |h: HWND| GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
            let mut above = GetWindow(h, GW_HWNDPREV);
            if above == l.h { above = GetWindow(above, GW_HWNDPREV); }
            // behind the last window that always stays in front only if the program's window is one of them
            let after = if above.is_null() || top(above) != top(h) { if top(h) { HWND_TOPMOST } else { HWND_TOP } } else { above };
            SetWindowPos(l.h, after, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW);
        }
        true
    })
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
