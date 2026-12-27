//! Back and Forward: the trail of visited folders, also over folders that are gone or locked by now.
use super::*;

/// Back / forward along the visited-folder trail. Back from search results returns to the folder they were searched in.
pub(crate) fn nav(h: HWND, back: bool) {
    if back && ui::searching() { return leave_search(h); }
    STEP_BACK.store(back, Relaxed);
    let to = ST.with_borrow_mut(|st| if back { st.hist.back() } else { st.hist.forward() });
    if let Some(p) = to { go_trail(h, p); }
}

static STEP_BACK: AtomicBool = AtomicBool::new(false);
/// Whether the last step along the trail went back.
fn last_step() -> bool { STEP_BACK.load(Relaxed) }

fn go_trail(h: HWND, p: PathBuf) {
    NAV.store(true, Relaxed);
    go(h, p.clone());
    NAV.store(false, Relaxed);
    scrolls::restore(&p); // a folder still being read: `reader::opened` does it
}

/// The folder behind the search results (or the recent files) again, scrolled as it was.
pub(crate) fn leave_search(h: HWND) {
    let dir = cur_dir();
    load(h, dir.clone());
    scrolls::restore(&dir);
}

/// `dir` did not open. `trail`: Back or Forward led there (`last_step`). A folder that is gone leaves the trail, and the next one on it opens.
pub(crate) fn not_opened(h: HWND, dir: PathBuf, m: Missing, trail: bool) {
    if trail {
        let (cur, back) = (cur_dir(), last_step());
        if m.gone {
            if let Some(next) = ST.with_borrow_mut(|st| st.hist.drop_dead(&cur, back)) { go_trail(h, next); }
            return;
        }
        ST.with_borrow_mut(|st| st.hist.stay(&cur, back));
    }
    cannot_open(h, &dir, &m);
}

impl Hist {
    /// The step did not work out: back to the entry of `cur`, the folder on screen. `back`: the way the step went.
    fn stay(&mut self, cur: &Path, back: bool) {
        let here = if back { (self.pos..self.v.len()).find(|&i| self.v[i] == cur) } else { (0..self.pos.min(self.v.len())).rev().find(|&i| self.v[i] == cur) };
        if let Some(i) = here { self.pos = i; }
    }

    /// Takes the folder at `pos` off the trail and steps on to the one behind it; None: there is none, `cur` stays.
    fn drop_dead(&mut self, cur: &Path, back: bool) -> Option<PathBuf> {
        let dead = self.pos;
        if dead >= self.v.len() { return None; }
        self.v.remove(dead);
        self.v.dedup(); // from a folder over the dead one to the same folder
        if back && dead > 0 {
            self.pos = dead - 1;
            return if self.v[dead - 1] == cur { self.back() } else { Some(self.v[dead - 1].clone()) };
        }
        if !back && dead < self.v.len() {
            self.pos = dead;
            return Some(self.v[dead].clone());
        }
        self.stay(cur, back);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trail(names: &[&str], pos: usize) -> Hist { Hist { v: names.iter().map(PathBuf::from).collect(), pos } }
    fn left(h: &Hist) -> (Vec<&str>, usize) { (h.v.iter().map(|p| p.to_str().unwrap()).collect(), h.pos) }

    #[test]
    fn back_and_forward_step_over_a_folder_that_is_gone() {
        let step = |names: &[&str], pos, cur: &str, back| {
            let mut h = trail(names, pos);
            let to = h.drop_dead(Path::new(cur), back).map(|p| p.to_string_lossy().into_owned());
            let (v, pos) = left(&h);
            (to, v.join(" "), pos)
        };
        assert_eq!(step(&["a", "x", "c"], 1, "c", true), (Some("a".into()), "a c".into(), 0));
        assert_eq!(step(&["a", "x", "c"], 1, "a", false), (Some("c".into()), "a c".into(), 1));
        assert_eq!(step(&["x", "c"], 0, "c", true), (None, "c".into(), 0), "nothing before it");
        assert_eq!(step(&["a", "x"], 1, "a", false), (None, "a".into(), 0), "nothing after it");
        assert_eq!(step(&["b", "a", "x", "a"], 2, "a", true), (Some("b".into()), "b a".into(), 0), "a, x, up to a again");
        assert_eq!(step(&["a", "x", "a", "b"], 1, "a", false), (Some("b".into()), "a b".into(), 1));
        assert_eq!(step(&["a", "x", "a"], 1, "a", true), (None, "a".into(), 0));
    }

    #[test]
    fn a_locked_folder_stays_on_the_trail() {
        for (back, pos) in [(true, 2), (false, 0)] {
            let mut h = trail(&["a", "locked", "a"], 1);
            h.stay(Path::new("a"), back);
            assert_eq!(left(&h), (vec!["a", "locked", "a"], pos));
        }
    }
}
