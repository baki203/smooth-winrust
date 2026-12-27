use super::codec::{MAX, decode};
use super::session_store::{clear_session_in, enabled_in, load_session_in, set_enabled_in};
use super::state::*;
use super::tabs::{add_tab, switch};
use super::writer::{busy, finish, snapshot, start};
use super::fill;
use crate::gui::*;
use std::fs;
use std::cell::Cell;
use std::path::PathBuf;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

pub(super) struct SessionLock(HANDLE);

impl Drop for SessionLock {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

pub(super) struct SessionIoLock(HANDLE);

impl Drop for SessionIoLock {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}

fn dir_hash(dir: &std::path::Path) -> u64 {
    super::tabs::norm_key(&dir.to_string_lossy())
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

pub(super) fn lock_session_io(dir: &std::path::Path) -> Option<SessionIoLock> {
    let name = format!("Local\\WinRustNotepadSessionIo-{:016x}", dir_hash(dir));
    let h = unsafe { CreateMutexW(std::ptr::null(), 0, w(&name).as_ptr()) };
    if h.is_null() {
        return None;
    }
    let wait = unsafe { WaitForSingleObject(h, 5000) };
    if wait == WAIT_OBJECT_0 || wait == WAIT_ABANDONED {
        Some(SessionIoLock(h))
    } else {
        unsafe { CloseHandle(h) };
        None
    }
}

pub(super) fn claim_session_owner() -> Option<SessionLock> {
    let dir = session_dir()?;
    let name = format!("Local\\WinRustNotepadSession-{:016x}", dir_hash(&dir));
    let h = unsafe { CreateMutexW(std::ptr::null(), 0, w(&name).as_ptr()) };
    if h.is_null() {
        return None;
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe { CloseHandle(h) };
        return None;
    }
    Some(SessionLock(h))
}

pub(super) fn session_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("WinRust").join("notepad-session"))
}

pub(super) fn enabled() -> bool {
    session_dir().is_some_and(|d| enabled_in(&d))
}

pub(super) fn clear_session() {
    finish();
    let Some(dir) = session_dir() else { return };
    let Some(_io) = lock_session_io(&dir) else { return };
    clear_session_in(&dir);
}

/// Writes the session now and waits for it: before the window goes. true = it is on the disk.
pub(super) fn persist_session() -> bool {
    stop_timer();
    finish();
    if RESTORING.get() || !OWNS_SESSION.get() {
        return false;
    }
    snapshot().is_some_and(|s| s.write())
}

/// Writes it beside the typing. While the last one is still being written, or after it failed, the timer tries again.
pub(super) fn persist_soon() {
    stop_timer();
    if RESTORING.get() || !OWNS_SESSION.get() {
        return;
    }
    if busy() { return schedule_save(); }
    if let Some(s) = snapshot() { start(s); }
}

thread_local!(static WAITING: Cell<bool> = const { Cell::new(false) }); // the timer runs

pub(super) fn stop_timer() {
    WAITING.set(false);
    unsafe { KillTimer(main_h(), SAVE_TIMER) };
}

/// The session is written at most this much later: a timer that already runs is left alone, or typing without a pause
/// would put it off for ever.
pub(super) fn schedule_save() {
    if RESTORING.get() || !OWNS_SESSION.get() || WAITING.get() || !enabled() {
        return;
    }
    WAITING.set(true);
    unsafe { SetTimer(main_h(), SAVE_TIMER, 1500, None) };
}

pub(super) fn toggle_restore_session() {
    let Some(dir) = session_dir() else { return };
    let next = {
        let Some(_io) = lock_session_io(&dir) else { return };
        let next = !enabled_in(&dir);
        if set_enabled_in(&dir, next).is_err() {
            return;
        }
        next
    };
    if OWNS_SESSION.get() {
        if next {
            let _ = persist_session();
        } else {
            stop_timer();
        }
        return;
    }
    let class = w("wintools-notepad");
    let me = main_h();
    let mut prev: HWND = std::ptr::null_mut();
    loop {
        prev = unsafe { FindWindowExW(std::ptr::null_mut(), prev, class.as_ptr(), std::ptr::null()) };
        if prev.is_null() {
            break;
        }
        if prev != me {
            unsafe { PostMessageW(prev, WM_SESSION_SYNC, usize::from(next), 0) };
        }
    }
}

pub(super) fn on_session_sync(on: bool) {
    if !OWNS_SESSION.get() || RESTORING.get() {
        return;
    }
    if on && enabled() {
        let _ = persist_session();
    } else if !on && !enabled() {
        stop_timer();
    }
}

/// The text of a file, how it was stored and its bytes.
pub(super) fn read(p: &std::path::Path) -> Option<(String, super::codec::Enc, bool, Vec<u8>)> {
    if fs::metadata(p).ok()?.len() > MAX { return None; }
    let bytes = fs::read(p).ok()?;
    let (s, enc) = decode(&bytes)?;
    let lf = s.contains('\n') && !s.contains("\r\n");
    Some((s, enc, lf, bytes))
}

/// Puts the text of a restored tab into its edit, the first time the tab is shown. A missing file is looked for each time.
pub(super) fn show(i: usize) {
    let Some(d) = DOCS.with_borrow(|all| all.get(i).cloned()) else { return };
    let e = d.edit as HWND;
    let mut found = None;
    let s = match &d.wait {
        None => return,
        Some(Wait::Text(s)) => s.to_string(),
        Some(Wait::Disk) => d.disk.as_deref().and_then(decode).map(|(s, _)| s).unwrap_or_default(),
        Some(Wait::Gone) if modified(e) => return,
        Some(Wait::Gone) => match d.path.as_deref().and_then(read) {
            Some((s, enc, lf, bytes)) => { found = Some((enc, lf, bytes)); s }
            None => return,
        },
    };
    let dirty = modified(e);
    let before = RESTORING.replace(true); // filling is not editing
    fill::whole(e, &s);
    RESTORING.set(before);
    send(e, EM_EMPTYUNDOBUFFER, 0, 0);
    send(e, EM_SETMODIFY, dirty as usize, 0);
    DOCS.with_borrow_mut(|all| if let Some(x) = all.iter_mut().find(|x| x.edit == d.edit) {
        (x.wait, x.text_id) = (None, d.text_id);
        if let Some((enc, lf, bytes)) = found { (x.enc, x.lf, x.disk) = (enc, lf, Some(bytes.into())); }
    });
}

fn push_restored_tab(text: Option<String>, is_mod: bool, path: Option<PathBuf>, enc: super::codec::Enc, lf: bool, disk: Option<Vec<u8>>, text_id: u64, base_id: u64) {
    add_tab();
    DOCS.with_borrow_mut(|all| {
        let Some(d) = all.last_mut() else { return };
        send(d.edit as HWND, EM_SETMODIFY, is_mod as usize, 0);
        d.first = first_line(text.as_deref().unwrap_or_default());
        d.wait = Some(match text { Some(s) => Wait::Text(s.into()), None if disk.is_some() => Wait::Disk, None => Wait::Gone });
        (d.path, d.enc, d.lf, d.disk, d.text_id, d.base_id) = (path, enc, lf, disk.map(Into::into), text_id, base_id);
    });
}

pub(super) fn restore_session() -> bool {
    let Some(dir) = session_dir() else { return false };
    if !OWNS_SESSION.get() {
        return false;
    }
    let Some(saved) = (|| {
        let _io = lock_session_io(&dir)?;
        if !enabled_in(&dir) {
            return None;
        }
        load_session_in(&dir)
    })() else {
        return false;
    };
    struct RestoreGuard;
    impl Drop for RestoreGuard {
        fn drop(&mut self) {
            RESTORING.set(false);
        }
    }
    RESTORING.set(true);
    let _guard = RestoreGuard;
    let max_id = saved.tabs.iter().flat_map(|t| [t.text_id, t.base_id]).filter(|&id| id < u64::MAX - 1_000_000).max().unwrap_or(0);
    NEXT_DOC_ID.set(NEXT_DOC_ID.get().max(max_id.saturating_add(1)));
    let mut restored_active = 0usize;
    for (idx, t) in saved.tabs.into_iter().enumerate() {
        if !t.modified {
            let Some(p) = t.path else {
                push_restored_tab(Some(t.text.unwrap_or_default()), false, None, t.enc, t.lf, None, t.text_id, 0);
                if idx == saved.active { restored_active = DOCS.with_borrow(Vec::len) - 1; }
                continue;
            };
            // a file that is gone, on a drive that is not there: its tab stays in its place and says so
            match read(&p) {
                Some((_, enc, lf, bytes)) => push_restored_tab(None, false, Some(p), enc, lf, Some(bytes), 0, 0),
                None => push_restored_tab(None, false, Some(p), t.enc, t.lf, None, 0, 0),
            }
        } else {
            push_restored_tab(Some(t.text.unwrap_or_default()), true, t.path, t.enc, t.lf, t.disk, t.text_id, t.base_id);
        }
        if idx == saved.active { restored_active = DOCS.with_borrow(Vec::len) - 1; }
    }
    let count = DOCS.with_borrow(Vec::len);
    if count == 0 {
        return false;
    }
    switch(restored_active.min(count - 1));
    true
}
