//! Explorer processes that outlived their folder window. Windows keeps such a host (~110 MB) with a hidden window made in
//! advance for the next folder; where rust-explorer shows the folders nobody comes back to it.
use std::time::{Duration, Instant};
use windows_sys::Win32::{Foundation::{HWND, LPARAM}, UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible}};
use winrust_common::proc;

const EVERY: Duration = Duration::from_secs(60);

pub(crate) struct Leftovers { seen: Vec<u32>, last: Instant }

impl Leftovers {
    pub(crate) fn new(now: Instant) -> Self { Self { seen: Vec::new(), last: now } }

    /// Once a minute: ends the hosts that showed no window this time and the last. A window about to open, or the progress of
    /// a copy (a window too), keeps its process.
    pub(crate) fn sweep(&mut self, now: Instant) -> usize {
        if now.duration_since(self.last) < EVERY { return 0; }
        self.last = now;
        let idle = proc::list().into_iter().filter(|(p, n)| n.eq_ignore_ascii_case("explorer.exe") && proc::is_folder_host(*p) && !shows_a_window(*p)).map(|(p, _)| p).collect();
        self.due(idle).into_iter().filter(|&p| proc::kill_folder_host(p)).count()
    }

    /// Those of `idle` that were idle the last time as well.
    fn due(&mut self, idle: Vec<u32>) -> Vec<u32> {
        let due = idle.iter().copied().filter(|p| self.seen.contains(p)).collect();
        self.seen = idle;
        due
    }
}

fn shows_a_window(pid: u32) -> bool {
    unsafe extern "system" fn visit(h: HWND, pid: LPARAM) -> i32 {
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(h, &mut owner) };
        (owner != pid as u32 || unsafe { IsWindowVisible(h) } == 0) as i32
    }
    unsafe { EnumWindows(Some(visit), pid as LPARAM) == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_host_that_stays_without_a_window_is_ended() {
        let mut l = Leftovers::new(Instant::now());
        assert!(l.due(vec![7]).is_empty(), "just seen: a window may be on its way");
        assert_eq!(l.due(vec![7, 9]), [7]);
        assert!(l.due(vec![]).is_empty(), "9 shows a window again");
        assert!(l.due(vec![9]).is_empty(), "counted from the start");
        assert_eq!(l.due(vec![9]), [9]);
    }
}
