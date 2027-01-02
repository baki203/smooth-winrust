//! rust-explorer: list view mode setup, columns, and selection helpers.

use super::group_by;
use super::load::{load, load_rows};
use super::rows::{changed_at, rows_changed_from, rows_of};
use super::sort_rows;
use crate::*;

pub(crate) fn list_view(list: HWND, drives: bool) {
    let icons = if viewmode::small() { LV_VIEW_SMALLICON } else { LV_VIEW_ICON };
    if ST.with_borrow(|st| st.grouped_icons) {
        if put(list, LVM_GETVIEW, 0, 0) != icons as isize { put(list, LVM_SETVIEW, icons as usize, 0); }
        small_columns(list);
        unsafe { ui::thumb_spacing(list); }
        return;
    }
    ui::drive_columns(list, drives);
    let thumbs = ST.with_borrow(|st| st.thumbs) && !drives;
    let mode = if thumbs { icons } else { LV_VIEW_DETAILS };
    if put(list, LVM_GETVIEW, 0, 0) != mode as isize {
        ui::row_height(list, !thumbs);
        put(list, LVM_SETVIEW, mode as usize, 0);
    }
    if thumbs { small_columns(list); }
    if thumbs { unsafe { ui::thumb_spacing(list) }; } // labels and cell height follow this folder's names
}

/// "Small icons" stand in columns as wide as Explorer's. The list view goes back to its own guess, which cuts every name after a
/// few letters, when it gets a new size or row count: `list_sub` calls this again before it paints.
pub(crate) fn small_columns(list: HWND) {
    thread_local!(static BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    let wide = ui::sc(232) as isize;
    if put(list, LVM_GETVIEW, 0, 0) != LV_VIEW_SMALLICON as isize || put(list, LVM_GETITEMSPACING, 1, 0) & 0xFFFF == wide || BUSY.replace(true) { return; }
    put(list, LVM_SETCOLUMNWIDTH, usize::MAX, wide); // -1: the columns of this view
    // only a fresh count makes the virtual list place its rows by the new width: it drew a few of them, some astray
    if list == ST.with_borrow(|st| st.main_list) { put(list, LVM_SETITEMCOUNT, put(list, LVM_GETITEMCOUNT, 0, 0) as usize, 0); }
    unsafe { InvalidateRect(list, ptr::null(), 0) };
    BUSY.set(false);
}

pub(crate) fn reload(h: HWND) { load(h, cur_dir()); }

/// After a job: reads the folder again, and shows it again only if its rows are not the ones on screen.
pub(crate) fn refresh(h: HWND) {
    let dir = cur_dir();
    if desk() || this_pc(&dir) || in_zip() || sh::is_portable(&dir) { return reload(h); }
    let seen = changed_at(&dir);
    match rows_of(&dir) {
        Some(rows) if rows_changed_from(&dir, &rows) => load_rows(h, dir, seen, rows),
        Some(_) => { SEEN_CHANGE.set(seen); unsafe { ui::status_dirty(h) }; }
        None => reload(h),
    }
}

/// Takes the rows of `paths` out of the folder on screen, before the disk has done it.
pub(crate) fn take_out(h: HWND, paths: &[PathBuf]) {
    let dir = cur_dir();
    if desk() || ui::searching() || this_pc(&dir) || in_zip() { return; }
    let gone: std::collections::HashSet<&Path> = paths.iter().map(PathBuf::as_path).collect();
    let (shown, mut rows) = ST.with_borrow(|st| {
        let all = || st.rows.iter().filter(|r| !r.hdr).chain(st.hidden.iter().flatten());
        (all().count(), all().filter(|r| !gone.contains(crate::exact::row_path(&dir, &r.name).as_path())).cloned().collect::<Vec<_>>())
    });
    if rows.len() == shown { return; }
    for r in rows.iter_mut().filter(|r| r.icon < 0) { r.icon = -1; } // an icon under way is asked for again: it comes back by row number
    sort_rows(&mut rows, SORT_COL.load(Relaxed), SORT_ASC.load(Relaxed), group_by(&dir));
    load_rows(h, dir, SEEN_CHANGE.get(), rows);
}

/// What is chosen in the list: the names of the selected rows, and the row the keyboard is on. Names, because a reload moves rows.
#[derive(Clone, Default)]
pub(crate) struct Kept { chosen: std::collections::HashSet<String>, focus: Option<(String, usize)> }

impl Kept {
    pub(crate) fn of_list() -> Self {
        ST.with_borrow(|st| {
            let (mut chosen, mut i) = (std::collections::HashSet::new(), -1isize);
            loop {
                i = put(st.list, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize);
                let Some(r) = usize::try_from(i).ok().and_then(|i| st.rows.get(i)) else { break };
                if !r.hdr { chosen.insert(r.name.clone()); }
            }
            let at = usize::try_from(put(st.list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize)).ok();
            Self { chosen, focus: at.and_then(|i| Some((st.rows.get(i)?.name.clone(), i))) }
        })
    }

    /// Where the keyboard goes on: the same row, or the one that took its place when it is gone, as in Explorer.
    fn focus_in(&self, rows: &[Row]) -> Option<usize> {
        let (name, at) = self.focus.as_ref()?;
        rows.iter().position(|r| r.name == *name).or_else(|| {
            let at = (*at).min(rows.len().checked_sub(1)?);
            (at..rows.len()).chain((0..at).rev()).find(|&i| !rows[i].hdr)
        })
    }

    /// Chooses the same rows again, without scrolling. The list must have nothing chosen.
    pub(crate) fn put_back(&self) {
        let (list, focus, chosen) = ST.with_borrow(|st| {
            let chosen: Vec<usize> = if self.chosen.is_empty() { vec![] } else { st.rows.iter().enumerate().filter(|(_, r)| !r.hdr && self.chosen.contains(&r.name)).map(|(i, _)| i).collect() };
            (st.list, self.focus_in(&st.rows), chosen)
        });
        let set = |i: usize, state: u32| {
            let mut it: LVITEMW = unsafe { std::mem::zeroed() };
            (it.stateMask, it.state) = (state, state);
            put(list, LVM_SETITEMSTATE, i, &it as *const _ as isize);
        };
        for i in chosen { set(i, LVIS_SELECTED); }
        if let Some(i) = focus { set(i, LVIS_FOCUSED); }
    }
}

#[test]
fn the_keyboard_stays_where_a_deleted_row_was() {
    let row = |name: &str, hdr| Row { name: name.into(), dir: false, size: 0, time: 0, icon: -1, thumb: -2, hdr, grp: 0 };
    let kept = |name: &str, at| Kept { focus: Some((name.into(), at)), ..Default::default() };
    let rows = [row("?Today", true), row("a", false), row("c", false)];
    assert_eq!(kept("b", 2).focus_in(&rows), Some(2), "the next row moved up");
    assert_eq!(kept("z", 3).focus_in(&rows), Some(2), "the last one went: the one above");
    assert_eq!(kept("x", 0).focus_in(&rows), Some(1), "never a heading");
    assert_eq!(kept("c", 9).focus_in(&rows), Some(2), "still there: where it is now");
    assert_eq!(kept("a", 0).focus_in(&[]), None);
    assert_eq!(Kept::default().focus_in(&rows), None);
}

/// (list, current dir, full paths of the selected rows)
pub(crate) fn selected() -> (HWND, PathBuf, Vec<PathBuf>) {
    ST.with_borrow(|st| {
        // Drive roots are destinations, not ordinary rows you can cut, rename or delete.
        if this_pc(&st.dir) && !ui::searching() { return (st.list, st.dir.clone(), Vec::new()); }
        let (mut sel, mut i) = (vec![], -1isize);
        loop {
            i = put(st.list, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize);
            let Some(r) = usize::try_from(i).ok().and_then(|i| st.rows.get(i)) else { break };
            if !r.hdr && r.name != BIN { sel.push(crate::exact::row_path(&st.dir, &r.name)); } // the bin is no file: not deleted, copied or dragged
        }
        (st.list, st.dir.clone(), sel)
    })
}

/// Preserve display order, including the first selected row that F5 scrolls into view.
pub(super) fn selection_indices(dir: &Path, rows: &[Row], paths: &[PathBuf]) -> Vec<usize> {
    if paths.is_empty() { return Vec::new(); }
    let wanted: std::collections::HashSet<_> = paths.iter().map(PathBuf::as_path).collect();
    rows.iter().enumerate().filter(|(_, r)| !r.hdr && wanted.contains(crate::exact::row_path(dir, &r.name).as_path())).map(|(i, _)| i).collect()
}

/// Selects the rows whose full paths are in `paths` (as after a reload that cleared the selection) and scrolls the first
/// into view: F5 keeps a renamed file selected on screen.
pub(crate) unsafe fn select_paths(paths: &[PathBuf]) {
    unsafe { apply_selection(paths, false); }
}

/// Tab restoration is exact even if no selected path survives; ordinary refresh keeps its fallback.
pub(crate) unsafe fn apply_selection(paths: &[PathBuf], clear_on_miss: bool) {
    let (list, first) = unsafe { set_selection(paths, clear_on_miss) };
    if let Some(first) = first { put(list, LVM_ENSUREVISIBLE, first, 0); }
}

/// The selection alone, without scrolling to it: (list, first selected row).
pub(crate) unsafe fn set_selection(paths: &[PathBuf], clear_on_miss: bool) -> (HWND, Option<usize>) {
    let (list, hits) = ST.with_borrow(|st| (st.list, selection_indices(&st.dir, &st.rows, paths)));
    if hits.is_empty() && !clear_on_miss { return (list, None); }
    unsafe {
        let mut none: LVITEMW = std::mem::zeroed();
        none.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        put(list, LVM_SETITEMSTATE, usize::MAX, &none as *const _ as isize);
        for (n, &i) in hits.iter().enumerate() {
            let mut it: LVITEMW = std::mem::zeroed();
            it.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
            it.state = LVIS_SELECTED | if n == 0 { LVIS_FOCUSED } else { 0 };
            put(list, LVM_SETITEMSTATE, i, &it as *const _ as isize);
        }
    }
    (list, hits.first().copied())
}

#[test]
fn restoring_selection_uses_row_order_and_ignores_headers_and_missing_paths() {
    let dir = Path::new(r"C:\folder");
    let row = |name: &str, hdr| Row { name: name.into(), dir: false, size: 0, time: 0, icon: -1, thumb: -2, hdr, grp: 0 };
    let rows = [row("a", true), row("b", false), row("a", false), row("c", false)];
    let paths = ["a", "gone", "a", "b"].map(|name| dir.join(name));
    assert_eq!(selection_indices(dir, &rows, &paths), vec![1, 2]);
    assert!(selection_indices(dir, &rows, &[]).is_empty());
    assert!(selection_indices(Path::new(r"C:\other"), &rows, &paths).is_empty());
}
