//! rs-shell keeps the bar, the desktop and the file dialogs running, but nothing kept rs-shell: on 31.12.2026 another program
//! ended it together with its scheduled task, and Windows' own dialogs came back until somebody noticed. The bar has a task of
//! its own, so it looks after rs-shell.
use std::{path::Path, time::{Duration, Instant}};
use windows_sys::{Win32::UI::WindowsAndMessaging::FindWindowW, core::w};

/// Gone this long, it is not a restart by the updater or the sign-in, which take seconds.
const GONE: Duration = Duration::from_secs(30);
/// After a start it gets this long before the next one: one that keeps ending is not started over and over.
const REST: Duration = Duration::from_secs(300);
const EXE: &str = r"C:\Program Files\rust-explorer\rs-shell.exe";

#[derive(Default)]
struct Guard { missing: Option<Instant>, started: Option<Instant> }

impl Guard {
    /// Whether to start it now, given whether it is `up`.
    fn due(&mut self, up: bool, now: Instant) -> bool {
        if up { self.missing = None; return false; }
        let since = *self.missing.get_or_insert(now);
        if now - since < GONE || self.started.is_some_and(|s| now - s < REST) { return false; }
        self.started = Some(now);
        true
    }
}

/// Called with the bar's slow tick. Only where WinRust is the shell: next to Explorer nobody misses rs-shell.
pub(crate) fn look() {
    thread_local!(static GUARD: std::cell::RefCell<Guard> = std::cell::RefCell::default());
    let up = unsafe { !FindWindowW(w!("rs_shell_msg"), std::ptr::null()).is_null() };
    if !GUARD.with_borrow_mut(|g| g.due(up, Instant::now())) { return; }
    let replaces = winrust_common::reg::get_dword(r"HKCU\Software\rs-shell", "ReplaceExplorer") == Some(1);
    if !replaces || !Path::new(EXE).is_file() { return; }
    // the task may have been switched off as well: then the next sign-in would come without a shell too
    if !winrust_common::launch::task::revive("rs-overlay") { winrust_common::launch::executable_args(Path::new(EXE), &["--overlay"]); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_that_stays_away_is_started_and_one_that_keeps_ending_is_left_alone() {
        let (mut g, t) = (Guard::default(), Instant::now());
        let at = |s| t + Duration::from_secs(s);
        assert!(!g.due(false, at(0)) && !g.due(false, at(20)), "an update restarts it by itself");
        assert!(!g.due(true, at(25)) && !g.due(false, at(40)), "back again: counted anew");
        assert!(g.due(false, at(70)));
        assert!(!g.due(false, at(75)) && !g.due(false, at(300)), "one start, then a rest");
        assert!(g.due(false, at(371)));
    }
}
