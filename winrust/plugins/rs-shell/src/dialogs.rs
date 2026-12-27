//! Keeps the listener for other programs' file dialogs (`rust-explorer --dialogs`) running while its switch is on. Off, it
//! ends by itself.
use crate::restarts::{PAUSE, Restarts};
use crate::shell::{find_explorer_exe, log};
use crate::quiet;
use std::time::{Duration, Instant};
use winrust_common::dialogs;

pub(crate) struct Dialogs { starts: Restarts, rest: Instant }

impl Dialogs {
    pub(crate) fn new(now: Instant) -> Self { Self { starts: Restarts::new(now), rest: now } }

    /// Called every few seconds.
    pub(crate) fn keep(&mut self) {
        let now = Instant::now();
        if now < self.rest || !dialogs::on() || dialogs::listening() { return; }
        if !self.starts.allow(now) {
            log("file dialogs: the listener keeps ending, left alone for 5 minutes");
            self.rest = now + PAUSE;
            return;
        }
        self.rest = now + Duration::from_secs(10); // its window is not there at once, least of all at sign-in
        if let Some(exe) = find_explorer_exe() { log(&format!("file dialogs: listener -> {:?}", quiet(exe).arg(dialogs::LISTEN).spawn().map(|_| ()))); }
    }
}
