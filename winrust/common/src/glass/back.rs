//! The blur behind a window that has no sheet.
use super::{ACCENT_OFF, Tone, wide};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::{Dwm::*, Gdi::{CreateRectRgn, DeleteObject}};

pub(super) fn argb(c: u32, a: f32) -> u32 {
    ((a * 255.0 + 0.5) as u32) << 24 | (c & 0x00FF_FFFF) // SetWindowCompositionAttribute takes ABGR, like a COLORREF
}

/// Without a sheet, the blur in the window itself: the acrylic of user32, which takes our own tint for every look and stays on while the window is inactive.
/// WINRUST_GLASS_BACK=system uses DWM's own acrylic instead (its tint is fixed), to compare the two on a screen.
pub(super) unsafe fn backdrop(h: HWND, tint: Option<Tone>, sheeted: bool) {
    unsafe {
        // an empty blur region only tells DWM that the picture has its own opacity
        let none = CreateRectRgn(0, 0, -1, -1);
        DwmEnableBlurBehindWindow(h, &DWM_BLURBEHIND { dwFlags: DWM_BB_ENABLE | DWM_BB_BLURREGION, fEnable: (tint.is_some() || sheeted) as i32, hRgnBlur: none, fTransitionOnMaximized: 0 });
        DeleteObject(none);
        if system_back() {
            let kind = if tint.is_some() { DWMSBT_TRANSIENTWINDOW } else { DWMSBT_AUTO };
            DwmSetWindowAttribute(h, DWMWA_SYSTEMBACKDROP_TYPE as u32, (&raw const kind).cast(), 4);
            return;
        }
        match tint {
            Some(Tone(c, a)) => accent(h, 4, argb(c, a)), // ACCENT_ENABLE_ACRYLICBLURBEHIND
            None => accent(h, ACCENT_OFF, 0),
        }
    }
}

fn system_back() -> bool {
    static SYSTEM: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SYSTEM.get_or_init(|| std::env::var("WINRUST_GLASS_BACK").is_ok_and(|v| v == "system"))
}

/// user32!SetWindowCompositionAttribute: undocumented, unchanged since Windows 10 1803. Without it the window stays solid.
unsafe fn accent(h: HWND, state: u32, color: u32) {
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    #[repr(C)]
    struct Accent { state: u32, flags: u32, color: u32, anim: u32 }
    #[repr(C)]
    struct Data { attr: u32, data: *mut Accent, size: usize }
    type Set = unsafe extern "system" fn(HWND, *mut Data) -> i32;
    unsafe {
        let Some(f) = GetProcAddress(GetModuleHandleW(wide("user32.dll").as_ptr()), c"SetWindowCompositionAttribute".as_ptr().cast()) else { return };
        let f: Set = std::mem::transmute(f);
        let mut a = Accent { state, flags: if state == ACCENT_OFF { 0 } else { 2 }, color, anim: 0 };
        f(h, &mut Data { attr: 19 /* WCA_ACCENT_POLICY */, data: &mut a, size: size_of::<Accent>() });
    }
}
