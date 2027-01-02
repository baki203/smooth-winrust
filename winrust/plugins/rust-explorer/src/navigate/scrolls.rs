//! Back and Forward return to where the folder was scrolled, with the same rows chosen.
use super::*;
use super::tabs::{active_list, restore_tab_scroll, tab_scroll};

thread_local! { static SCROLLS: RefCell<std::collections::HashMap<PathBuf, (TabScroll, Kept)>> = RefCell::new(std::collections::HashMap::new()); }

/// Where the folder about to be left is scrolled to, and what is chosen in it.
pub(crate) fn remember_scroll() {
    if let Some(s) = tab_scroll() { SCROLLS.with_borrow_mut(|m| { m.insert(cur_dir(), (s, Kept::of_list())); }); }
}

pub(crate) fn restore(dir: &Path) {
    let Some((scroll, kept)) = SCROLLS.with_borrow(|m| m.get(dir).cloned()).filter(|_| cur_dir() == dir) else { return };
    if let Some(list) = active_list() {
        if put(list, LVM_GETNEXTITEM, usize::MAX, (LVNI_SELECTED | LVNI_FOCUSED) as isize) < 0 && put(list, LVM_GETSELECTEDCOUNT, 0, 0) == 0 { kept.put_back(); } // else the folder we came up from is chosen
        restore_tab_scroll(list, scroll);
    }
}
