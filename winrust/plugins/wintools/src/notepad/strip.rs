//! The tabs that do not all fit: which are shown, and the ways to the others.
use super::state::*;
use crate::{gui::*, theme};

/// How wide a tab is and how many of `n` are shown in `room`: never narrower than `min`, so its name can be read.
pub(super) fn fit(n: usize, room: i32, min: i32, max: i32) -> (i32, usize) {
    let n = n.max(1);
    if room / n as i32 >= min { return ((room / n as i32).min(max), n); }
    let shown = (room / min).clamp(1, n as i32);
    (room / shown, shown as usize)
}

/// As `fit` for the window as it is: when not all are shown, the buttons to turn the strip need their place too.
pub(super) fn fitted(n: usize, cx: i32) -> (i32, usize) {
    let all = fit(n, room(cx), px(140), px(220));
    if all.1 >= n { all } else { fit(n, room(cx) - 2 * pick(36, 44), px(140), px(220)) }
}

/// The leftmost tab after a step to one side: nearly all of the shown ones make way, one stays to keep the place.
pub(super) fn turned(first: usize, shown: usize, n: usize, right: bool) -> usize {
    let step = shown.saturating_sub(1).max(1);
    if right { (first + step).min(n.saturating_sub(shown)) } else { first.saturating_sub(step) }
}

pub(super) fn turn(right: bool) {
    let n = DOCS.with_borrow(Vec::len);
    FIRST.set(turned(FIRST.get(), fitted(n, client(main_h()).0).1, n, right));
    layout();
}

/// Turns the strip so that tab `i` is in it.
pub(super) fn reveal(i: usize) {
    let (_, shown) = fitted(DOCS.with_borrow(Vec::len), client(main_h()).0);
    FIRST.set(FIRST.get().clamp((i + 1).saturating_sub(shown), i));
}

/// The menu with every tab; the picked one.
pub(super) fn pick_tab() -> Option<usize> {
    let h = main_h();
    let mut r: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(GetDlgItem(h, LIST as i32), &mut r);
        let m = CreatePopupMenu();
        let mut labels = 0;
        for (i, d) in DOCS.with_borrow(Clone::clone).iter().enumerate() {
            let label = format!("{}{}", if modified(d.edit as HWND) { "● " } else { "" }, name(d)).replace('\t', " ");
            let label = theme::add_menu_label(&label);
            if i == 0 { labels = label; }
            AppendMenuW(m, MF_OWNERDRAW | if i == CUR.get() { MF_CHECKED } else { 0 }, i + 1, label as *const u16);
        }
        theme::mark_checkable_menu(m);
        let id = theme::popup(m, TPM_RIGHTALIGN | TPM_TOPALIGN | TPM_RETURNCMD | TPM_NONOTIFY, r.right, r.bottom + pick(2, 8), h);
        DestroyMenu(m);
        theme::forget_menu_labels(labels);
        (id > 0).then(|| id as usize - 1)
    }
}
