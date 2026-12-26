//! Gliding instead of jumping. What is on the screen already is moved there, and only the strip that comes into view is
//! painted: a frame costs the same for a big window and a small one, and it keeps up with a fast screen (`frames`).
//! `Roll` is the position for windows that paint themselves, `list` does everything for Windows' lists and trees.
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

mod list;
mod rich;
pub use list::{glide, gliding, list};
pub(crate) use list::outermost;
pub use rich::rich;

/// How long a step of the wheel takes; another one before that starts the way from where it is.
pub const MS: f32 = 140.0;

/// The part of the way done after `ms`: fast at first, soft at the end.
pub(crate) fn eased(ms: f32) -> f32 {
    1.0 - (1.0 - (ms / MS).clamp(0.0, 1.0)).powi(3)
}

/// A scroll position in pixels on its way to another.
#[derive(Default)]
pub struct Roll { from: i32, to: i32, since: Option<Instant> }

impl Roll {
    pub const fn new() -> Roll { Roll { from: 0, to: 0, since: None } }

    /// Where it is now.
    pub fn now(&self) -> i32 {
        let Some(t) = self.since else { return self.to };
        self.from + ((self.to - self.from) as f32 * eased(t.elapsed().as_secs_f32() * 1000.0)).round() as i32
    }

    pub fn to(&self) -> i32 { self.to }

    /// Sets off to `to` from where it is; at once when Windows' animation effects are off.
    pub fn go(&mut self, to: i32) {
        if to == self.to { return; }
        (self.from, self.to) = (self.now(), to);
        self.since = (crate::motion::enabled() && self.from != to).then(Instant::now);
    }

    /// Is there at once: another page, a dragged thumb.
    pub fn jump(&mut self, to: i32) { *self = Roll { from: to, to, since: None }; }

    /// Whether another frame is needed; the last one shows the end.
    pub fn moving(&mut self) -> bool {
        if self.since.is_some_and(|t| t.elapsed().as_secs_f32() * 1000.0 >= MS) { self.since = None; }
        self.since.is_some()
    }
}

/// `area` without the lowest pixels where the window's light edge and its round corners are: those stay where they are.
/// What is left out is painted anew.
unsafe fn above_edge(h: HWND, area: &RECT) -> RECT {
    unsafe {
        let root = GetAncestor(h, GA_ROOT);
        if !crate::glass::worn(root) { return *area; }
        let (mut a, mut w) = (*area, RECT::default());
        MapWindowPoints(h, root, (&raw mut a).cast(), 2);
        GetClientRect(root, &mut w);
        let less = edge(crate::glass::corner(root), a.left.min(w.right - a.right)) - (w.bottom - a.bottom);
        if less <= 0 { return *area; }
        let above = RECT { bottom: area.bottom - less, ..*area };
        InvalidateRect(h, &RECT { top: above.bottom, ..*area }, 0);
        above
    }
}

/// How high a corner of `radius` still reaches, `beside` pixels from the side; the edge itself is one pixel.
fn edge(radius: i32, beside: i32) -> i32 {
    let (r, u) = (radius as f32, (radius - beside).max(0) as f32);
    ((r - (r * r - u * u).max(0.0).sqrt()).ceil() as i32 + 1).max(1)
}

/// Moves what the window shows in `area` (client pixels) by `dy` and asks for a paint of the strip that came free.
/// False: the picture cannot be moved, as ice or grain would move along; everything in `area` has to be painted.
///
/// # Safety
/// `h` is a window of the calling thread.
pub unsafe fn shift(h: HWND, area: &RECT, dy: i32) -> bool {
    unsafe {
        list::stop(h, true);
        if dy == 0 { return true; }
        let area = &above_edge(h, area);
        if dy.abs() >= area.bottom - area.top || crate::glass::patterned() {
            InvalidateRect(h, area, 0);
            return false;
        }
        ScrollWindowEx(h, 0, dy, area, area, std::ptr::null_mut(), std::ptr::null_mut(), SW_INVALIDATE);
        true
    }
}

/// The rectangles of `h` that have to be painted, a few at most: one around all of them when there are many or when they
/// cover most of it anyway.
///
/// # Safety
/// `h` is a window of the calling thread; before its BeginPaint.
pub unsafe fn stale(h: HWND) -> Vec<RECT> {
    unsafe {
        let rgn = CreateRectRgn(0, 0, 0, 0);
        let mut out = vec![];
        if GetUpdateRgn(h, rgn, 0) > 1 {
            let n = GetRegionData(rgn, 0, std::ptr::null_mut());
            let mut b = vec![0u64; (n as usize).div_ceil(8)]; // aligned for the header
            if GetRegionData(rgn, n, b.as_mut_ptr().cast()) != 0 {
                let d = &*b.as_ptr().cast::<RGNDATA>();
                out = std::slice::from_raw_parts(d.Buffer.as_ptr().cast::<RECT>(), d.rdh.nCount as usize).to_vec();
                let size = |r: &RECT| (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
                if out.len() > 6 || out.iter().map(size).sum::<i64>() * 3 > size(&d.rdh.rcBound) * 2 { out = vec![d.rdh.rcBound]; }
            }
        }
        DeleteObject(rgn);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_step_goes_on_from_where_the_last_one_is() {
        let mut r = Roll::new();
        r.jump(100);
        assert_eq!((r.now(), r.moving()), (100, false));
        (r.from, r.to, r.since) = (100, 200, Some(Instant::now() - std::time::Duration::from_millis(40)));
        let mid = r.now();
        assert!((140..200).contains(&mid), "{mid}");
        r.go(300);
        assert!(r.now() >= mid && r.to() == 300);
        r.since = r.since.map(|t| t - std::time::Duration::from_millis(500));
        assert_eq!((r.now(), r.moving(), r.now()), (300, false, 300));
        assert_eq!((edge(28, 0), edge(28, 14), edge(28, 40), edge(0, 0)), (29, 5, 1, 1));
        assert!(eased(0.0) == 0.0 && eased(MS) == 1.0 && eased(35.0) > 0.5);
    }

    #[test]
    fn the_stale_part_is_a_few_rectangles_or_one_around_them() {
        unsafe {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.as_ptr(), std::ptr::null(), WS_POPUP, -5000, -5000, 1000, 1000, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            assert!(stale(h).is_empty(), "a hidden window has nothing to paint");
            DestroyWindow(h);
        }
    }
}
