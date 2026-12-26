//! A sheet of glass for a window that paints itself, with its own opacity, and knows no style: colour, saturation and
//! radius come from the caller (`plugins/glass-sheet` gives this to programs in other languages).
use super::*;
use std::cell::RefCell;

/// How the sheet looks. `radius` in logical pixels, `alpha` 1 = solid.
#[derive(Clone, Copy, PartialEq)]
pub struct Look { pub color: u32, pub alpha: f32, pub saturation: f32, pub radius: u16 }

thread_local!(static LOOKS: RefCell<Vec<(isize, Look)>> = const { RefCell::new(Vec::new()) });

/// Puts the sheet under `h`, or gives it another look. False: Windows cannot.
///
/// # Safety
/// `h` is a top-level window of the calling thread, which has a message loop.
pub unsafe fn on(h: HWND, look: Look) -> bool {
    unsafe {
        SetPropW(h, wide(MARK).as_ptr(), (RAW + look.radius as usize) as _);
        if !lay(h, look) {
            RemovePropW(h, wide(MARK).as_ptr());
            return false;
        }
        LOOKS.with_borrow_mut(|l| {
            l.retain(|l| l.0 != h as isize);
            l.push((h as isize, look));
        });
        SetWindowSubclass(h, Some(bearer), ID, 0);
        for (attr, v) in [(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND as u32), (DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE)] {
            DwmSetWindowAttribute(h, attr as u32, (&raw const v).cast(), 4);
        }
        // a window whose frame reaches into its page has a square shadow of DWM's too: a light triangle in every round corner
        frame(h, true);
        backdrop(h, None, true);
        true
    }
}

/// Takes the sheet away again.
///
/// # Safety
/// As `on`.
pub unsafe fn off(h: HWND) {
    let had = LOOKS.with_borrow_mut(|l| l.iter().position(|l| l.0 == h as isize).map(|i| l.swap_remove(i))).is_some();
    if !had { return; }
    sheet::lift(h);
    unsafe {
        RemoveWindowSubclass(h, Some(bearer), ID);
        RemovePropW(h, wide(MARK).as_ptr());
        backdrop(h, None, false);
        frame(h, false); // what the program had extended into its page before, it has to extend again
        for (attr, v) in [(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT as u32), (DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT)] {
            DwmSetWindowAttribute(h, attr as u32, (&raw const v).cast(), 4);
        }
    }
}

unsafe fn frame(h: HWND, gone: bool) {
    let policy = if gone { DWMNCRP_DISABLED } else { DWMNCRP_USEWINDOWSTYLE };
    unsafe {
        if gone { DwmExtendFrameIntoClientArea(h, &windows_sys::Win32::UI::Controls::MARGINS::default()); }
        DwmSetWindowAttribute(h, DWMWA_NCRENDERING_POLICY as u32, (&raw const policy).cast(), 4);
    }
}

fn lay(h: HWND, l: Look) -> bool {
    sheet::lay(h, Tone(l.color, if see_through() { l.alpha } else { 1.0 }), l.saturation)
}

const ID: usize = 0x67_6C64;

unsafe extern "system" fn bearer(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let r = unsafe { DefSubclassProc(h, m, wp, lp) };
    match m {
        WM_WINDOWPOSCHANGED => sheet::follow(h),
        WM_SETTINGCHANGE | WM_POWERBROADCAST | WM_THEMECHANGED | WM_DWMCOMPOSITIONCHANGED => {
            if let Some(l) = LOOKS.with_borrow(|l| l.iter().find(|l| l.0 == h as isize).map(|l| l.1)) { lay(h, l); }
        }
        WM_NCDESTROY => {
            LOOKS.with_borrow_mut(|l| l.retain(|l| l.0 != h as isize));
            sheet::lift(h);
            unsafe { RemoveWindowSubclass(h, Some(bearer), ID) };
        }
        _ => {}
    }
    r
}
