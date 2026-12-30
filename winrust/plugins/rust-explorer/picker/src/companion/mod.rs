//! Our dialog in place of Windows' own in other programs. Nothing is loaded into them: one small process hears of new
//! windows (WinEvents out of context), and for every file dialog a second one lives as long as that dialog. The original stays
//! alive, unseen, gets the answer typed in and checks it as ever; whatever does not go as expected brings it back.
//!
//! rs-shell keeps the listener running while the switch in Settings is on (`winrust_common::dialogs`).
use std::{os::windows::{io::IntoRawHandle, process::CommandExt}, process::{Command, Stdio}, ptr::{null, null_mut}};
use windows_sys::{core::w, Win32::{Foundation::*, Security::*, System::{LibraryLoader::GetModuleHandleW, Threading::*}, UI::{Accessibility::*, WindowsAndMessaging::*}}};
use winrust_common::{dialogs, foreign, proc, style};

mod answer;
mod identify;
mod veil;

pub(crate) unsafe fn hide(h: HWND) -> bool { unsafe { veil::hide(h) } }

/// Keeps our dialog `h` right in front of `owner`, the window its program disabled for it: Windows does that for its own
/// dialogs only. Behind that window it was not to be found, and the program seemed to hang (30.12.2026). With a
/// minimized program it goes away too.
pub(crate) unsafe fn stay_before(h: HWND, owner: HWND) {
    unsafe {
        if owner.is_null() || IsWindow(owner) == 0 { return; }
        let gone = IsIconic(owner) != 0 || IsWindowVisible(owner) == 0;
        if gone != (IsWindowVisible(h) == 0) { ShowWindow(h, if gone { SW_HIDE } else { SW_SHOWNOACTIVATE }); }
        if gone || !behind(h, owner) { return; }
        const STILL: u32 = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        let above = GetWindow(owner, GW_HWNDPREV);
        // after a window that is always on top ours would be one as well
        if !above.is_null() && GetWindowLongW(above, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0 { SetWindowPos(h, above, 0, 0, 0, 0, STILL); }
        if behind(h, owner) {
            // not refused to a program in the background, unlike HWND_TOP
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, STILL);
            SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, STILL);
        }
    }
}

/// Whether `h` is somewhere below `owner`.
unsafe fn behind(h: HWND, owner: HWND) -> bool {
    let mut at = owner;
    while !at.is_null() {
        at = unsafe { GetWindow(at, GW_HWNDNEXT) };
        if at == h { return true; }
    }
    false
}

unsafe fn class(h: HWND) -> String {
    let mut b = [0; 64];
    let n = unsafe { GetClassNameW(h, b.as_mut_ptr(), 64) };
    String::from_utf16_lossy(&b[..n as usize])
}

unsafe fn class_is(h: HWND, name: &str) -> bool { !h.is_null() && unsafe { class(h) } == name }

/// A message to a control of the dialog, with an answer or none: a hung program must not hold us up for long.
unsafe fn ask_for(h: HWND, m: u32, wp: usize, lp: isize, ms: u32) -> Option<usize> {
    let mut r = 0;
    unsafe { (SendMessageTimeoutW(h, m, wp, lp, SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT, ms, &mut r) != 0).then_some(r) }
}

unsafe fn ask(h: HWND, m: u32, wp: usize, lp: isize) -> Option<usize> { unsafe { ask_for(h, m, wp, lp, 200) } }

/// The text from the control itself: GetWindowText only knows what Windows remembers of it.
unsafe fn text_of(h: HWND) -> Option<String> {
    let mut b = vec![0u16; 32768];
    let n = unsafe { ask(h, WM_GETTEXT, b.len(), b.as_mut_ptr() as _)? };
    String::from_utf16(&b[..n.min(b.len())]).ok()
}

/// Whether the program of `h` runs with the user's plain rights: neither as administrator nor in a sandbox.
unsafe fn plain(h: HWND) -> bool {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() { return false; }
        let mut token = null_mut();
        let ok = OpenProcessToken(p, TOKEN_QUERY, &mut token);
        CloseHandle(p);
        if ok == 0 { return false; }
        let plain = [TokenElevation, TokenIsAppContainer].iter().all(|&kind| {
            let (mut value, mut size) = (0u32, 0);
            GetTokenInformation(token, kind, &raw mut value as _, 4, &mut size) != 0 && value == 0
        });
        CloseHandle(token);
        plain
    }
}

/// Does what the arguments of this program say, if they are about the dialogs of other programs.
pub fn start() -> bool {
    let args: Vec<String> = winrust_common::launch::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [dialogs::LISTEN] => listen(),
        [dialogs::ONE, h] => if let Ok(h) = h.parse::<isize>() { unsafe { answer::serve(h as HWND) } },
        _ => return false,
    }
    true
}

thread_local! {
    /// The dialogs ours stands in for, each with the process that does it.
    static OPEN: std::cell::RefCell<Vec<(HWND, HANDLE)>> = const { std::cell::RefCell::new(Vec::new()) };
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == style::msg() && !dialogs::on() || m == WM_CLOSE { unsafe { PostQuitMessage(0) }; }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

/// Waits for file dialogs until the switch goes off. Never as administrator: ours would then be one too.
pub fn listen() {
    if proc::elevated() || dialogs::listening() { return; }
    unsafe {
        let (inst, class) = (GetModuleHandleW(null()), dialogs::CLASS);
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(self::proc), hInstance: inst, lpszClassName: class, ..std::mem::zeroed() });
        // never shown; not a message-only window, those get no broadcasts
        if CreateWindowExW(WS_EX_TOOLWINDOW, class, null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), inst, null()).is_null() { return; }
        veil::sweep();
        let hook = |e| SetWinEventHook(e, e, null_mut(), Some(came), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        let hooks = [hook(EVENT_OBJECT_CREATE), hook(EVENT_OBJECT_SHOW)];
        let mut m: MSG = std::mem::zeroed();
        'all: loop {
            let running: Vec<HANDLE> = OPEN.with_borrow(|o| o.iter().map(|o| o.1).collect());
            let r = MsgWaitForMultipleObjectsEx(running.len() as u32, running.as_ptr(), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            if r == WAIT_FAILED { break; }
            if let Some(&(h, process)) = OPEN.with_borrow(|o| o.get(r as usize).copied()).as_ref() {
                // it gave the dialog back or finished it, unless it was ended by force
                CloseHandle(process);
                veil::give_back(h);
                OPEN.with_borrow_mut(|o| o.remove(r as usize));
            }
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if m.message == WM_QUIT { break 'all; }
                DispatchMessageW(&m);
            }
        }
        for h in hooks { UnhookWinEvent(h); }
    }
}

unsafe extern "system" fn came(_: HWINEVENTHOOK, e: u32, h: HWND, object: i32, id: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW || id != 0 { return; }
    unsafe {
        // the first control that only file dialogs have tells one long before it is shown; a message box has none
        let telling = |c: HWND| class_is(c, "DUIViewWndClassName") || GetDlgCtrlID(c) == 0x47C && class_is(c, "ComboBoxEx32");
        let dialog = if e == EVENT_OBJECT_CREATE { if telling(h) { GetParent(h) } else { return } } else { h };
        if !class_is(dialog, "#32770") || veil::taken(dialog) || GetWindowLongW(dialog, GWL_STYLE) as u32 & WS_CHILD != 0 { return; }
        if e == EVENT_OBJECT_SHOW && !telling(GetDlgItem(dialog, 0x47C)) && !telling(FindWindowExW(dialog, null_mut(), w!("DUIViewWndClassName"), null())) { return; }
        // our own programs have their own way back to Windows' dialog
        if !GetPropW(GetWindow(dialog, GW_OWNER), w!("WinRust.DirectPicker")).is_null() { return; }
        // as many as one wait can watch
        if OPEN.with_borrow(Vec::len) >= 60 || foreign::left_alone(dialog) || !plain(dialog) || !veil::clear(dialog) { return; }
        let child = std::env::current_exe().and_then(|exe| Command::new(exe).args([dialogs::ONE, &(dialog as isize).to_string()])
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(0).spawn());
        match child {
            Ok(c) => OPEN.with_borrow_mut(|o| o.push((dialog, c.into_raw_handle() as HANDLE))),
            Err(_) => veil::give_back(dialog),
        }
    }
}
