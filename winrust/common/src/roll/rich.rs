//! A rich edit box glides by itself, but in steps of 30 ms: seen as jerks on any screen. Here it gets a position for every
//! frame of the screen instead.
use super::Roll;
use std::cell::RefCell;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ID: usize = 0x67_6C71;
const EM_GETSCROLLPOS: u32 = WM_USER + 221;
const EM_SETSCROLLPOS: u32 = WM_USER + 222;

thread_local!(static ALL: RefCell<Vec<(isize, Roll)>> = const { RefCell::new(Vec::new()) });

/// The rich edit `h` glides under the wheel from now on, in every style.
///
/// # Safety
/// `h` is a rich edit of the calling thread.
pub unsafe fn rich(h: HWND) {
    unsafe { SetWindowSubclass(h, Some(proc), ID, 0) };
}

unsafe fn at(h: HWND) -> POINT {
    let mut p = POINT::default();
    unsafe { SendMessageW(h, EM_GETSCROLLPOS, 0, (&raw mut p) as isize) };
    p
}

unsafe fn go(h: HWND, y: i32) {
    unsafe {
        let p = POINT { y, ..at(h) };
        SendMessageW(h, EM_SETSCROLLPOS, 0, (&raw const p) as isize);
    }
}

/// How far the text can be scrolled.
unsafe fn limit(h: HWND) -> i32 {
    unsafe {
        let mut s = SCROLLINFO { cbSize: size_of::<SCROLLINFO>() as u32, fMask: SIF_RANGE | SIF_PAGE, ..Default::default() };
        GetScrollInfo(h, SB_VERT, &mut s);
        (s.nMax - s.nPage as i32).max(0)
    }
}

/// The wheel's way in pixels: the lines Windows is set to, of the height the text has here.
unsafe fn way(h: HWND, delta: i16) -> i32 {
    unsafe {
        let mut lines = 3u32;
        SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, (&raw mut lines).cast(), 0);
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h).max(96) as i32;
        let step = if lines == u32::MAX { r.bottom * 9 / 10 } else { lines.min(100) as i32 * 20 * dpi / 96 };
        -(delta as i32 * step / 120)
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    let find = |a: &Vec<(isize, Roll)>| a.iter().position(|r| r.0 == h as isize);
    unsafe {
        match m {
            WM_MOUSEWHEEL if GetKeyState(VK_CONTROL as i32) >= 0 && crate::motion::enabled() => {
                let (now, end) = (at(h).y, limit(h));
                let by = way(h, (wp >> 16) as i16);
                ALL.with_borrow_mut(|a| {
                    let i = find(a).unwrap_or_else(|| { a.push((h as isize, Roll::new())); a.len() - 1 });
                    if !a[i].1.moving() { a[i].1.jump(now); }
                    let to = (a[i].1.to() + by).clamp(0, end);
                    a[i].1.go(to);
                });
                crate::frames::next(h, ID);
                return 0;
            }
            WM_TIMER if wp == ID => {
                let step = ALL.with_borrow_mut(|a| find(a).map(|i| (a[i].1.now(), a[i].1.moving())));
                if let Some((y, more)) = step {
                    if y != at(h).y { go(h, y); }
                    if more { crate::frames::next(h, ID); } else { stop(h); }
                }
                return 0;
            }
            // anything else that moves the text has the last word
            WM_KEYDOWN | WM_CHAR | WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_VSCROLL | WM_SETTEXT | WM_NCLBUTTONDOWN | WM_MOUSEWHEEL | WM_NCDESTROY => stop(h),
            _ => {}
        }
        DefSubclassProc(h, m, wp, lp)
    }
}

unsafe fn stop(h: HWND) {
    let was = ALL.with_borrow_mut(|a| a.iter().position(|r| r.0 == h as isize).map(|i| a.swap_remove(i)));
    if was.is_some() { unsafe { KillTimer(h, ID) }; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::{null, null_mut};

    #[test]
    fn a_long_text_is_scrolled_to_every_pixel() {
        let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        unsafe {
            windows_sys::Win32::System::LibraryLoader::LoadLibraryW(w("Msftedit.dll").as_ptr());
            let h = CreateWindowExW(0, w("RICHEDIT50W").as_ptr(), null(), WS_POPUP | WS_VSCROLL | (ES_MULTILINE | ES_AUTOVSCROLL) as u32, 0, 0, 400, 300, null_mut(), null_mut(), null_mut(), null());
            assert!(!h.is_null());
            SendMessageW(h, WM_USER + 53, 0, 0x7FFF_FFFE); // EM_EXLIMITTEXT
            let text = w(&"eine Zeile\r\n".repeat(9000));
            SetWindowTextW(h, text.as_ptr());
            SendMessageW(h, WM_VSCROLL, SB_BOTTOM as usize, 0); // lays out all of it
            for y in [7, 1001, 60_003, 100_001] {
                go(h, y);
                assert_eq!(at(h).y, y, "bis {}", limit(h));
            }
            if !crate::motion::enabled() { return; } // Windows without animations, like the build server: nothing glides
            rich(h);
            SendMessageW(h, WM_MOUSEWHEEL, (120u32 << 16) as usize, 0);
            let (to, now) = ALL.with_borrow(|a| (a[0].1.to(), at(h).y));
            assert!(now == 100_001 && to < now - 30, "{to}");
            SendMessageW(h, WM_KEYDOWN, 0x11, 0);
            assert!(ALL.with_borrow(|a| a.is_empty()));
            DestroyWindow(h);
        }
    }
}
