//! A window comes back where it was closed and as large as it was. One call after creating it: `remember`.
//! Kept per window class in %APPDATA%\WinRust\places\<class>.txt: `max|normal left top right bottom`.
use std::{mem::size_of, path::PathBuf, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect},
    UI::{Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass}, WindowsAndMessaging::*},
};

const ID: usize = 0x504C_4143;

fn class(h: HWND) -> Vec<u16> {
    let mut name = [0u16; 128];
    let n = unsafe { GetClassNameW(h, name.as_mut_ptr(), 127) }.max(0) as usize;
    name[..=n].to_vec() // with its zero
}

fn file(h: HWND) -> Option<PathBuf> {
    let name = String::from_utf16_lossy(&class(h));
    let name: String = name.chars().filter(char::is_ascii_alphanumeric).collect();
    (!name.is_empty()).then_some(PathBuf::from(std::env::var_os("APPDATA")?).join(r"WinRust\places").join(name + ".txt"))
}

fn parse(s: &str) -> Option<(bool, RECT)> {
    let mut words = s.split_whitespace();
    let max = match words.next()? { "max" => true, "normal" => false, _ => return None };
    let n: Vec<i32> = words.map(str::parse).collect::<Result<_, _>>().ok()?;
    let [left, top, right, bottom] = n[..] else { return None };
    (right - left >= 160 && bottom - top >= 120).then_some((max, RECT { left, top, right, bottom })) // not a collapsed window
}

fn placement(h: HWND) -> Option<WINDOWPLACEMENT> {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..unsafe { std::mem::zeroed() } };
    (unsafe { GetWindowPlacement(h, &mut p) } != 0).then_some(p)
}

fn save(h: HWND) {
    let (Some(p), Some(f)) = (placement(h), file(h)) else { return };
    let max = p.showCmd == SW_SHOWMAXIMIZED as u32 || p.showCmd == SW_SHOWMINIMIZED as u32 && p.flags & WPF_RESTORETOMAXIMIZED != 0;
    let r = p.rcNormalPosition;
    let _ = f.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(f, format!("{} {} {} {} {}", if max { "max" } else { "normal" }, r.left, r.top, r.right, r.bottom));
}

unsafe extern "system" fn watch(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if m == WM_DESTROY {
        save(h);
        unsafe { RemoveWindowSubclass(h, Some(watch), ID) };
    }
    unsafe { DefSubclassProc(h, m, w, l) }
}

/// Puts the new top-level window `h` where one of its class was last closed, and notes its place when it is closed. The saved
/// place is not used when its monitor is gone; a second window beside an open one goes a little to the side of it.
/// Call it before the window is shown. A window that cannot be resized keeps its own size.
pub fn remember(h: HWND) {
    unsafe {
        SetWindowSubclass(h, Some(watch), ID, 0);
        let saved = file(h).and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| parse(&s));
        let (Some((max, mut r)), Some(mut p)) = (saved, placement(h)) else { return };
        if GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_THICKFRAME == 0 {
            let now = p.rcNormalPosition;
            (r.right, r.bottom) = (r.left + now.right - now.left, r.top + now.bottom - now.top);
        }
        let name = class(h);
        let first = FindWindowExW(null_mut(), null_mut(), name.as_ptr(), std::ptr::null());
        let other = if first == h { FindWindowExW(null_mut(), h, name.as_ptr(), std::ptr::null()) } else { first };
        if !other.is_null() && IsWindowVisible(other) != 0 {
            (r.left, r.top, r.right, r.bottom) = (r.left + 32, r.top + 32, r.right + 32, r.bottom + 32);
        }
        if MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_null() { return; }
        p.rcNormalPosition = r;
        p.showCmd = if max { SW_SHOWMAXIMIZED } else if IsWindowVisible(h) != 0 { SW_SHOWNORMAL } else { SW_HIDE } as u32;
        SetWindowPlacement(h, &p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_place_is_read_back_and_junk_is_not() {
        let (max, r) = parse("max -1080 -784 -80 16").unwrap();
        assert!(max && (r.left, r.top, r.right, r.bottom) == (-1080, -784, -80, 16));
        assert!(!parse("normal 0 0 900 600").unwrap().0);
        for junk in ["", "normal", "normal 1 2 3", "big 0 0 900 600", "normal 0 0 20 20", "normal a b c d"] { assert!(parse(junk).is_none(), "{junk}"); }
    }

    #[test]
    fn a_window_is_as_large_as_the_last_one_of_its_class() {
        let class: Vec<u16> = format!("PlaceKept{}", std::process::id()).encode_utf16().chain([0]).collect();
        let make = || unsafe {
            let h = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), WS_OVERLAPPEDWINDOW, 10, 10, 400, 300, null_mut(), null_mut(), null_mut(), std::ptr::null()); // never shown
            assert!(!h.is_null());
            remember(h);
            h
        };
        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT { unsafe { DefWindowProcW(h, m, w, l) } }
        unsafe {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: class.as_ptr(), ..std::mem::zeroed() });
            let h = make();
            let path = file(h).unwrap();
            SetWindowPos(h, null_mut(), 60, 70, 777, 555, SWP_NOZORDER | SWP_NOACTIVATE);
            DestroyWindow(h);
            let h = make();
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            assert_eq!((r.right - r.left, r.bottom - r.top, IsWindowVisible(h)), (777, 555, 0));
            DestroyWindow(h);
            let _ = std::fs::remove_file(path);
        }
    }
}
