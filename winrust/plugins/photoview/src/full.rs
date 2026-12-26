//! The picture over the whole screen (F11, Enter, double click).
use crate::{APP, render::cancel_hq, title};
use std::ptr::null;
use windows_sys::Win32::{Foundation::HWND, Graphics::Gdi::InvalidateRect, UI::WindowsAndMessaging::*};

thread_local! { static FULL: std::cell::Cell<Option<(isize, WINDOWPLACEMENT)>> = const { std::cell::Cell::new(None) }; }

pub(crate) fn is_full() -> bool { FULL.get().is_some() }

/// The picture over the whole screen, without title, taskbar or bar (Smooth hides for such a window), and back again.
pub(crate) fn full(hwnd: HWND) {
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    unsafe {
        cancel_hq(hwnd);
        if let Some((style, place)) = FULL.take() {
            SetWindowLongPtrW(hwnd, GWL_STYLE, style | WS_VISIBLE as isize);
            SetWindowPlacement(hwnd, &place);
            SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
        } else {
            let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..std::mem::zeroed() };
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            if GetWindowPlacement(hwnd, &mut place) == 0 || GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut m) == 0 { return; }
            let style = GetWindowLongPtrW(hwnd, GWL_STYLE);
            FULL.set(Some((style, place)));
            SetWindowLongPtrW(hwnd, GWL_STYLE, style & !((WS_OVERLAPPEDWINDOW | WS_MAXIMIZE) as isize));
            let r = m.rcMonitor;
            SetWindowPos(hwnd, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED);
        }
        winrust_common::glass::frame::refresh(hwnd);
        APP.with_borrow_mut(|a| (a.zoom, a.off, a.immediate_hq) = (None, (0.0, 0.0), true));
        InvalidateRect(hwnd, null(), 0);
    }
    title(hwnd);
}
