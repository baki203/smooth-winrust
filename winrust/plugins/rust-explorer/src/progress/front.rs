//! When the dialog of a job comes up, and whether it takes the keyboard.
use super::{HIDDEN_SINCE, SNAP};
use std::time::Duration;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{
    HWND_NOTOPMOST, HWND_TOPMOST, SW_SHOW, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowPos,
}};

const SHOW_AFTER_MS: u64 = 600; // a job over by then shows no window: one delete is done in a quarter of a second

/// Raises the dialog in front of the current foreground window. A plain SetForegroundWindow from a background process can
/// be refused by the foreground lock (the dialog would open at the bottom of the stack), so it briefly goes topmost and
/// back — that keeps the stacking order natural, newest window on top, without leaving it always-on-top.
/// `keys`: it also takes the keyboard. Only for a question: the file list must go on answering to Delete, F2 and the arrows.
pub(super) unsafe fn bring_to_front(h: HWND, keys: bool) {
    SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    if keys { SetForegroundWindow(h); }
}

/// Shows the waiting window once the job takes long, at once when it asks something.
pub(super) unsafe fn reveal(h: HWND) {
    let Some(since) = HIDDEN_SINCE.get() else { return };
    let asks = SNAP.with_borrow(|s| s.as_ref().is_some_and(|s| s.panel.is_some()));
    if !asks && since.elapsed() < Duration::from_millis(SHOW_AFTER_MS) { return; }
    HIDDEN_SINCE.set(None);
    winrust_common::glass::appear(h, if asks { SW_SHOW } else { SW_SHOWNOACTIVATE });
    bring_to_front(h, asks);
}
