//! Whether an Explorer may have been started since the last look. Listing all processes with their names every 3 seconds was
//! nearly all the work rs-shell did; the numbers alone cost next to nothing, and only a new number is asked for its name.
use std::collections::HashSet;
use windows_sys::Win32::System::ProcessStatus::K32EnumProcesses;

#[derive(Default)]
pub(crate) struct Newcomers { known: HashSet<u32>, again: bool }

impl Newcomers {
    /// True when one of the processes that were not there the last time is an Explorer, or it cannot be told. True once more
    /// after that: one that is only just starting does not show its command line yet.
    pub(crate) fn explorer(&mut self) -> bool {
        match pids() {
            Some(now) => self.any(now, |p| winrust_common::proc::exe_name(p).is_some_and(|n| n.eq_ignore_ascii_case("explorer.exe"))),
            None => true,
        }
    }

    /// Ask again for everything at the next look.
    pub(crate) fn forget(&mut self) { self.known.clear(); }

    fn any(&mut self, now: HashSet<u32>, is_explorer: impl Fn(u32) -> bool) -> bool {
        let found = now.difference(&self.known).any(|&p| is_explorer(p));
        self.known = now;
        std::mem::replace(&mut self.again, found) || found
    }
}

fn pids() -> Option<HashSet<u32>> {
    let mut b = vec![0u32; 4096];
    let mut n = 0;
    let ok = unsafe { K32EnumProcesses(b.as_mut_ptr(), size_of_val(&b[..]) as u32, &mut n) } != 0;
    let n = n as usize / 4;
    (ok && n < b.len()).then(|| b[..n].iter().copied().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_new_processes_are_asked_for_their_name() {
        let mut n = Newcomers::default();
        let set = |v: &[u32]| v.iter().copied().collect::<HashSet<_>>();
        assert!(n.any(set(&[1, 7]), |p| p == 7), "the first look sees all");
        assert!(n.any(set(&[1, 7]), |_| panic!("known")), "and once more");
        assert!(!n.any(set(&[1, 7]), |_| panic!("known")));
        assert!(!n.any(set(&[1, 7, 9]), |p| p == 7));
        assert!(n.any(set(&[1, 11]), |p| p == 11));
        n.forget();
        assert!(n.any(set(&[1, 11]), |p| p == 11), "asked again");
    }

    #[test]
    fn this_process_is_among_them() { assert!(pids().unwrap().contains(&std::process::id())); }
}
