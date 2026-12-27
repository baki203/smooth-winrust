//! The Glass style on a window: the desktop blurred behind it by Windows' own compositor, and the painted picture on top.
//!
//! Programs paint as in every other style, opaque, on `pal().bg`. `show` copies the finished picture into the window and
//! works out the opacity of every pixel from its distance to that colour (`unmix.rs`), so GDI text, icons and light
//! tones come out right without any of them knowing about glass. `frame` gives a window its own title row, `child`
//! does the same for Windows' own controls. Behind the window lies a sheet of glass (`sheet.rs`) with round corners.
//!
//! With transparency effects off, on battery saver and in high contrast the sheet is a solid one of the same colour.
use crate::style::{self, Style, Tone, frosted, pal, variant};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::{Dwm::*, Gdi::*};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[cfg(feature = "glass")]
pub mod bare;
pub mod child;
mod dialog;
pub mod draw;
pub mod frame;
mod ice;
pub mod menu;
#[cfg(feature = "glass")]
mod effect;
#[cfg(feature = "glass")]
mod sheet;
mod scroll;
mod show;
mod unmix;
#[cfg_attr(not(feature = "glass"), allow(dead_code))] // follows the sheet
mod grip;
#[cfg(feature = "glass")]
mod line;
mod back;
use back::backdrop;
mod title;
pub mod round;
pub use child::patterned;

pub use dialog::MessageBoxW;
pub use scroll::ground;
pub use show::{opaque, settle, show, show_from};

const ACCENT_OFF: u32 = 0;
const MARK: &str = "WinRustGlass"; // a window that wears the glass: its `Kind`, or RAW and the radius of a bare sheet
const RAW: usize = 0x100;

/// Logical `v` at the scale of `h`.
pub fn px(h: HWND, v: i32) -> i32 {
    let dpi = unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h) }.max(96) as i32;
    (v * dpi + 48) / 96
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// What a top-level window is: it decides how round it is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind { Window, Menu, Tip }

#[cfg(not(feature = "glass"))]
mod sheet {
    //! Programs without the compositor's part get user32's acrylic and DWM's own corners.
    use super::{HWND, Tone};
    pub(super) fn lay(_: HWND, _: Tone, _: f32) -> bool { false }
    pub(super) fn lift(_: HWND) {}
    pub(super) fn follow(_: HWND) {}
    pub(super) fn hold(_: HWND) {}
    pub(super) fn spread(_: HWND) {}
    pub(super) fn release(_: HWND) {}
    pub(super) fn has(_: HWND) -> bool { false }
    pub(super) fn works() -> bool { false }
}

/// Pictures are shown with their opacity now: the style is Glass, and either there are sheets of glass, which can be
/// solid ones, or Windows shows transparency.
pub fn live() -> bool {
    frosted() && (sheet::works() || see_through())
}

/// The radius of the corners of the top-level window `h` now, in pixels: none while it is maximized or snapped.
pub(crate) fn corner(h: HWND) -> i32 {
    if !floats(h) { return 0; }
    let mark = unsafe { GetPropW(h, wide(MARK).as_ptr()) } as usize;
    if mark >= RAW { return px(h, (mark - RAW) as i32); }
    if style::style().square() { return 0; }
    if !sheet::has(h) { return px(h, 8); } // DWM's own
    let r = style::ROUND;
    px(h, match mark { 2 => r.menu, 3 => r.tip, _ => r.window })
}

/// The window stands free on the desktop: not maximized, not snapped, not over all of a screen or of its free part.
pub(crate) fn floats(h: HWND) -> bool {
    if unsafe { IsZoomed(h) } != 0 || arranged(h) { return false; }
    let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
    unsafe {
        GetWindowRect(h, &mut r);
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
    }
    let s = m.rcWork;
    !(r.left <= s.left && r.top <= s.top && r.right >= s.right && r.bottom >= s.bottom)
}

/// A smooth line along the edge `r` (screen pixels) of the window `h` of another program. False: Windows cannot.
#[allow(unused_variables)]
pub(crate) fn line_around(h: HWND, r: RECT, radius: i32, color: u32) -> bool {
    #[cfg(feature = "glass")]
    {
        let done = line::around(h, r, radius, color);
        if done { if let Some(l) = line::of(h) { grip::over(h, &r, radius, l); } } // the region takes the frame's own clear strip away
        done
    }
    #[cfg(not(feature = "glass"))]
    false
}

/// Only the strip to take the size by, for a window of another program that keeps the corners Windows gives it.
#[allow(unused_variables)]
pub(crate) fn grip_around(h: HWND, r: RECT, radius: i32) {
    #[cfg(feature = "glass")]
    grip::over(h, &r, radius, grip::right_above(h, grip::is));
}

#[allow(unused_variables)]
pub(crate) fn line_gone(h: HWND) {
    #[cfg(feature = "glass")]
    { line::gone(h); grip::lift(h); }
}

/// Snapped to an edge or a corner of the screen (user32's IsWindowArranged, there since Windows 10 1903).
fn arranged(h: HWND) -> bool {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    static ASK: std::sync::OnceLock<Option<unsafe extern "system" fn() -> isize>> = std::sync::OnceLock::new();
    let ask = ASK.get_or_init(|| unsafe { GetProcAddress(GetModuleHandleW(wide("user32.dll").as_ptr()), c"IsWindowArranged".as_ptr().cast()) });
    ask.is_some_and(|f| unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(HWND) -> i32>(f)(h) } != 0)
}

/// Windows' "Transparency effects" are on, and neither the battery saver nor a high contrast theme is.
pub fn see_through() -> bool {
    static ON: AtomicU8 = AtomicU8::new(2);
    static AT: AtomicU64 = AtomicU64::new(0);
    let now = unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }.max(1);
    if ON.load(Relaxed) == 2 || now.saturating_sub(AT.load(Relaxed)) >= 1000 {
        ON.store(ask() as u8, Relaxed);
        AT.store(now, Relaxed);
    }
    ON.load(Relaxed) == 1
}

fn ask() -> bool {
    use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    if crate::reg::get_dword(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "EnableTransparency") == Some(0) {
        return false;
    }
    unsafe {
        let mut power: SYSTEM_POWER_STATUS = std::mem::zeroed();
        if GetSystemPowerStatus(&mut power) != 0 && power.SystemStatusFlag == 1 {
            return false;
        }
        let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..std::mem::zeroed() };
        !(SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, (&raw mut hc).cast(), 0) != 0 && hc.dwFlags & HCF_HIGHCONTRASTON != 0)
    }
}

/// `dress_as` for a window with a frame, a dialog or a card.
///
/// # Safety
/// As `dress_as`.
pub unsafe fn dress(h: HWND) {
    unsafe { dress_as(h, Kind::Window) }
}

/// Puts the glass behind the top-level window `h`, or takes it off again after a change of style. In other styles a
/// window that never wore it is not touched.
///
/// # Safety
/// `h` is a top-level window of the calling thread.
pub unsafe fn dress_as(h: HWND, kind: Kind) {
    let mark = wide(MARK);
    unsafe {
        let had = !GetPropW(h, mark.as_ptr()).is_null();
        let set = |attr: i32, v: u32| DwmSetWindowAttribute(h, attr as u32, (&raw const v).cast(), 4);
        if !frosted() {
            if had {
                RemovePropW(h, mark.as_ptr());
                sheet::lift(h);
                backdrop(h, None, false);
                set(DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT);
                set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DEFAULT as u32); // the program sets its own again
            }
            return;
        }
        SetPropW(h, mark.as_ptr(), (kind as usize + 1) as _);
        SetWindowSubclass(h, Some(bearer), 0x67_6C63, 0);
        let tint = Tone(pal().bg, if see_through() { variant().tint().1 } else { 1.0 });
        let sheeted = sheet::lay(h, tint, variant().color);
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, !style::style().light() as u32);
        set(DWMWA_WINDOW_CORNER_PREFERENCE, if sheeted || style::style().square() { DWMWCP_DONOTROUND } else { DWMWCP_ROUND } as u32);
        set(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE); // the light edge is in the picture
        set(DWMWA_CAPTION_COLOR, pal().bg);
        set(DWMWA_TEXT_COLOR, pal().text);
        backdrop(h, (!sheeted && see_through()).then_some(tint), sheeted);
        InvalidateRect(h, std::ptr::null(), 0);
    }
}

/// On every window that wears the glass: its sheet follows it.
unsafe extern "system" fn bearer(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        let r = DefSubclassProc(h, m, wp, lp);
        match m {
            WM_WINDOWPOSCHANGED => sheet::follow(h),
            WM_NCDESTROY => {
                sheet::lift(h);
                RemoveWindowSubclass(h, Some(bearer), 0x67_6C63);
            }
            _ => {}
        }
        r
    }
}

/// Edit boxes get their opacity after they drew: light glass cannot be made by adding, and ice lies under the text.
fn settles() -> bool {
    style::style().light() || variant().ice[0] > 0.0
}

/// A colour for a control that draws whenever it likes (an edit box), given as it should look. On dark glass Windows adds
/// such a picture to what is behind it, so it gets just the light it has more than the glass; light glass needs the full
/// colour and `settle`.
pub fn raw(c: u32) -> u32 {
    if !live() || settles() { return c; }
    let bg = pal().bg;
    let ch = |s: u32| (c >> s & 255).saturating_sub(bg >> s & 255) << s;
    ch(0) | ch(8) | ch(16)
}

/// `raw` of a tone on the glass: the ground of an edit box.
pub fn field(t: Tone) -> u32 {
    raw(style::over(pal().bg, t))
}

/// `style::Style::Glass` is what a window shows after this message: transparency or the power source changed.
pub(crate) fn may_change(m: u32) -> bool {
    matches!(m, WM_SETTINGCHANGE | WM_POWERBROADCAST | WM_THEMECHANGED | WM_DWMCOMPOSITIONCHANGED) || m == style::msg()
}

/// Whether `h` wears the glass already.
pub fn worn(h: HWND) -> bool {
    !unsafe { GetPropW(h, wide(MARK).as_ptr()) }.is_null()
}

/// For keys of kept pictures and waiting windows: what the glass looks like now.
pub fn look() -> (Style, u32, bool) {
    (style::style(), if frosted() { (style::variant_index() as u32) << 24 | pal().bg ^ variant().meter } else { 0 }, live())
}

/// Shows the new window `h` with its picture: Windows keeps it off the screen until its first paint is done, no empty or
/// white surface comes before it. In every style.
///
/// # Safety
/// `h` is a hidden window of the calling thread that paints itself.
pub unsafe fn appear(h: HWND, show: i32) {
    unsafe { appear_after(h, show, || ()) }
}

/// `appear`; `last` still changes something before anybody sees the window.
///
/// # Safety
/// As `appear`.
pub unsafe fn appear_after(h: HWND, show: i32, last: impl FnOnce()) {
    use windows_sys::Win32::Graphics::{Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute}, Gdi::{RDW_ALLCHILDREN, RDW_UPDATENOW, RedrawWindow}};
    unsafe {
        let cloak = |on: i32| DwmSetWindowAttribute(h, DWMWA_CLOAK as u32, (&raw const on).cast(), 4);
        cloak(1);
        ShowWindow(h, show);
        RedrawWindow(h, std::ptr::null(), std::ptr::null_mut(), RDW_UPDATENOW | RDW_ALLCHILDREN);
        last();
        cloak(0);
    }
    sheet::follow(h);
}

#[cfg(test)]
#[test]
fn a_tint_is_abgr_with_its_opacity_on_top() {
    assert_eq!(back::argb(style::rgb(46, 47, 50), 0.74), 0xBD32_2F2E);
    assert_eq!(back::argb(0, 1.0), 0xFF00_0000);
}
