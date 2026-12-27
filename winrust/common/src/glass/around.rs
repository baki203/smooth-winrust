//! What lies around a window of another program: the smooth line and the strip to take its size by.
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// A smooth line along the edge `r` (screen pixels) of the window `h` of another program. False: Windows cannot.
#[allow(unused_variables)]
pub(crate) fn line_around(h: HWND, r: RECT, radius: i32, color: u32) -> bool {
    #[cfg(feature = "glass")]
    {
        let done = super::line::around(h, r, radius, color);
        if done { if let Some(l) = super::line::of(h) { super::grip::over(h, &r, radius, l); } } // the region takes the frame's own clear strip away
        done
    }
    #[cfg(not(feature = "glass"))]
    false
}

/// The window `h` lies at `r` now, as large as before: what lies around it goes along. False: there is nothing.
#[allow(unused_variables)]
pub(crate) fn along(h: HWND, r: &RECT) -> bool {
    #[cfg(feature = "glass")]
    {
        let own = super::line::moved(h, r.left, r.top);
        super::grip::along(h, r) || own
    }
    #[cfg(not(feature = "glass"))]
    false
}

/// Moves a window of ours and nothing else.
pub(super) fn to(h: HWND, x: i32, y: i32) {
    unsafe { SetWindowPos(h, std::ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOREDRAW) };
}

/// A strip sizes the window `h` right now: `when_sized` tells of each step, Windows' own word of it comes too late.
#[allow(unused_variables)]
pub(crate) fn pulled(h: HWND) -> bool {
    #[cfg(feature = "glass")]
    { super::pull::pulls(h) }
    #[cfg(not(feature = "glass"))]
    false
}

/// `f` hears before and after every step in which a strip sizes a window of another program.
#[allow(unused_variables)]
pub(crate) fn when_sized(f: super::pull::Around) {
    #[cfg(feature = "glass")]
    super::pull::tell(f);
}

/// Only the strip to take the size by, for a window of another program that keeps the corners Windows gives it.
#[allow(unused_variables)]
pub(crate) fn grip_around(h: HWND, r: RECT, radius: i32) {
    #[cfg(feature = "glass")]
    super::grip::over(h, &r, radius, super::grip::right_above(h, super::grip::is));
}

#[allow(unused_variables)]
pub(crate) fn line_rest(h: HWND) {
    #[cfg(feature = "glass")]
    super::line::rest(h);
}

#[allow(unused_variables)]
pub(crate) fn line_gone(h: HWND) {
    #[cfg(feature = "glass")]
    { super::line::gone(h); super::grip::lift(h); }
}
