//! glasblatt.dll: WinRust's sheet of glass for programs in other languages, over a plain C interface.
//!
//!     int32_t glas_an(HWND h, uint8_t r, uint8_t g, uint8_t b, uint8_t opacity, int32_t saturation_percent, int32_t radius);
//!     int32_t glas_aus(HWND h);
//!
//! 1 = done, 0 = not possible (not a top-level window of this process, its thread does not answer, Windows has no
//! compositor for it). The window has to paint with its own opacity: black without alpha shows the glass, and what
//! lies outside the round corners has to stay clear too. Any thread may call; the work is done on the window's own.
//! A second `glas_an` changes the look. The sheet follows the window by itself and goes with it.
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Mutex, mpsc};
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::{GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_PIN, GetModuleHandleExW};
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winrust_common::glass::bare::{self, Look};

/// What to do with which window: a look, or None to take the sheet away.
type Job = (isize, Option<Look>);
static WAITING: Mutex<Option<(Job, mpsc::Sender<bool>)>> = Mutex::new(None);
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn work((h, look): Job) -> bool {
    catch_unwind(|| unsafe {
        match look {
            Some(l) => bare::on(h as HWND, l),
            None => { bare::off(h as HWND); true }
        }
    }).unwrap_or(false)
}

/// Runs in the window's thread, between two messages of its loop.
unsafe extern "system" fn between(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 && wp as u32 == PM_REMOVE {
        let job = WAITING.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some((job, done)) = job { let _ = done.send(work(job)); }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) }
}

fn on_its_thread(h: HWND, look: Option<Look>) -> bool {
    unsafe {
        let mut process = 0;
        let thread = GetWindowThreadProcessId(h, &mut process);
        if thread == 0 || process != GetCurrentProcessId() || GetAncestor(h, GA_ROOT) != h { return false; }
        // Windows keeps calling into this library: it stays loaded
        let mut me = std::ptr::null_mut();
        GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN, work as *const () as *const u16, &mut me);
        let job = (h as isize, look);
        if thread == GetCurrentThreadId() { return work(job); }
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
        let (send, answer) = mpsc::channel();
        *WAITING.lock().unwrap_or_else(|e| e.into_inner()) = Some((job, send));
        let hook = SetWindowsHookExW(WH_GETMESSAGE, Some(between), std::ptr::null_mut(), thread);
        // posted, not sent: inside a sent message COM refuses some calls
        let ok = !hook.is_null() && PostMessageW(h, WM_NULL, 0, 0) != 0 && answer.recv_timeout(Duration::from_secs(5)).unwrap_or(false);
        WAITING.lock().unwrap_or_else(|e| e.into_inner()).take();
        if !hook.is_null() { UnhookWindowsHookEx(hook); }
        ok
    }
}

/// Lays the sheet under the window `h`, or changes its look.
#[unsafe(no_mangle)]
pub extern "system" fn glas_an(h: HWND, r: u8, g: u8, b: u8, opacity: u8, saturation: i32, radius: i32) -> i32 {
    let look = Look {
        color: r as u32 | (g as u32) << 8 | (b as u32) << 16,
        alpha: opacity as f32 / 255.0,
        saturation: saturation.clamp(0, 400) as f32 / 100.0,
        radius: radius.clamp(0, 200) as u16,
    };
    catch_unwind(AssertUnwindSafe(|| on_its_thread(h, Some(look)))).unwrap_or(false) as i32
}

/// Takes the sheet away from the window `h`.
#[unsafe(no_mangle)]
pub extern "system" fn glas_aus(h: HWND) -> i32 {
    catch_unwind(AssertUnwindSafe(|| on_its_thread(h, None))).unwrap_or(false) as i32
}
