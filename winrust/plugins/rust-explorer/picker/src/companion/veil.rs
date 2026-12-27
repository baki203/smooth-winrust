//! Taking a dialog of another program off the screen and giving it back. A mark on the window says what was done to it, so
//! whoever finds it can undo it: the process that did it, the one that watches it, or the next one after a crash.
use windows_sys::{core::{PCWSTR, w}, Win32::{Foundation::*, Graphics::Gdi::InvalidateRect, UI::WindowsAndMessaging::*}};

const MARK: PCWSTR = w!("WinRust.Dialog");
const CLEAR: usize = 1; // made transparent
const AWAY: usize = 2; // hidden
const LEFT: usize = 4; // stays Windows' own

unsafe fn mark(h: HWND) -> usize { unsafe { GetPropW(h, MARK) as usize } }

/// Known already: ours stands in for it, or it is left to Windows.
pub(super) unsafe fn taken(h: HWND) -> bool { unsafe { mark(h) != 0 } }

/// Makes `h` invisible before its first picture. False: Windows does not let us, the program is of a higher level.
pub(super) unsafe fn clear(h: HWND) -> bool {
    unsafe {
        let ex = GetWindowLongW(h, GWL_EXSTYLE);
        if ex as u32 & WS_EX_LAYERED != 0 || SetPropW(h, MARK, CLEAR as _) == 0 { return false; }
        SetWindowLongW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED as i32);
        if SetLayeredWindowAttributes(h, 0, 0, LWA_ALPHA) != 0 { return true; }
        give_back(h);
        false
    }
}

/// Hides `h` as soon as its program gets to it, while that goes on waiting for the dialog.
pub(super) unsafe fn hide(h: HWND) -> bool {
    unsafe { mark(h) & CLEAR != 0 && SetPropW(h, MARK, (CLEAR | AWAY) as _) != 0 && ShowWindowAsync(h, SW_HIDE) != 0 }
}

/// Puts the dialog back as it was; it is not taken a second time.
pub(super) unsafe fn give_back(h: HWND) {
    unsafe {
        let had = mark(h);
        if had & (CLEAR | AWAY) == 0 { return; }
        SetPropW(h, MARK, LEFT as _);
        SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
        SetWindowLongW(h, GWL_EXSTYLE, GetWindowLongW(h, GWL_EXSTYLE) & !(WS_EX_LAYERED as i32));
        if had & AWAY != 0 { ShowWindowAsync(h, SW_SHOW); }
        InvalidateRect(h, std::ptr::null(), 1);
        SetForegroundWindow(h);
    }
}

unsafe extern "system" fn each(h: HWND, _: LPARAM) -> i32 {
    unsafe { give_back(h) };
    1
}

/// Dialogs that processes ended by force left behind.
pub(super) fn sweep() { unsafe { EnumWindows(Some(each), 0) }; }

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::{null, null_mut};

    #[test]
    #[ignore = "creates an isolated Windows desktop"]
    fn only_a_marked_window_comes_back() {
        use windows_sys::Win32::System::{StationsAndDesktops::*, Threading::GetCurrentThreadId};
        unsafe {
            let name: Vec<u16> = format!("WinRustVeil{}\0", std::process::id()).encode_utf16().collect();
            let desktop = CreateDesktopW(name.as_ptr(), null(), null(), 0, GENERIC_ALL, null());
            let saved = GetThreadDesktop(GetCurrentThreadId());
            assert!(!desktop.is_null() && SetThreadDesktop(desktop) != 0);
            let h = CreateWindowExW(0, w!("STATIC"), null(), WS_POPUP | WS_VISIBLE, 0, 0, 32, 32, null_mut(), null_mut(), null_mut(), null());
            assert!(!h.is_null() && !hide(h), "not made clear before");
            let pump = || { let mut m = MSG::default(); while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&m); } };
            assert!(clear(h) && taken(h) && hide(h));
            pump();
            assert_eq!(IsWindowVisible(h), 0);
            sweep();
            pump();
            assert!(IsWindowVisible(h) != 0 && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_LAYERED == 0 && taken(h));
            ShowWindow(h, SW_HIDE);
            sweep();
            assert_eq!(IsWindowVisible(h), 0, "hidden by the program itself since");
            DestroyWindow(h);
            SetThreadDesktop(saved);
            CloseDesktop(desktop);
        }
    }
}
