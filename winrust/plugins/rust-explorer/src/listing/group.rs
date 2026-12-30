//! rust-explorer: date buckets, type groups, headings and folding of the grouped rows.

use super::{Group, calendar::{bucket, bucket_name, bucket_refresh}, group_by, sort_rows, type_text};
use crate::*;

/// Numbers the rows' groups by type; rows of one type must follow each other.
pub(crate) fn number_types(rows: &mut [Row]) {
    let (mut n, mut last) = (-1, String::new());
    for r in rows {
        let t = type_text(&r.name, r.dir);
        if n < 0 || t != last { n += 1; last = t; }
        r.grp = n;
    }
}

/// The headings of `rows` (sorted by `by`), by group number: the date buckets, or the texts of the Type column.
pub(crate) fn group_titles(rows: &[Row], by: Option<Group>) -> Vec<String> {
    match by {
        None => vec![],
        Some(Group::Date) => (0..8).map(|b| bucket_name(b).to_string()).collect(),
        Some(Group::Type) => {
            let mut titles = Vec::new();
            for r in rows { if r.grp.max(0) as usize >= titles.len() { titles.push(type_text(&r.name, r.dir)); } }
            titles
        }
    }
}

/// Puts the heading rows (`titles`) before the first row of each group and moves the rows of folded groups into `hidden`.
/// The rows must already be sorted by group (`sort_rows(.., by)`). Without titles nothing changes.
pub(crate) fn insert_headers(rows: &mut Vec<Row>, titles: &[String], collapsed: &std::collections::BTreeSet<String>) -> Vec<Vec<Row>> {
    let mut hidden: Vec<Vec<Row>> = titles.iter().map(|_| Vec::new()).collect();
    if titles.is_empty() { return hidden; }
    bucket_refresh();
    let mut out = Vec::with_capacity(rows.len() + titles.len());
    let mut last = None;
    for mut r in rows.drain(..) {
        let b = (if r.grp >= 0 { r.grp } else { bucket(r.time) } as usize).min(titles.len() - 1);
        r.grp = b as i32;
        if last != Some(b) {
            last = Some(b);
            out.push(Row { name: format!("?{}", titles[b]), dir: false, size: 0, time: 0, icon: -1, thumb: -1, hdr: true, grp: b as i32 });
        }
        if collapsed.contains(&titles[b]) { hidden[b].push(r); } else { out.push(r); }
    }
    *rows = out;
    hidden
}

/// Moves the rows of group `b` (not its heading) out of `rows` in one pass; both keep their order.
/// One `Vec::remove` per row shifted the rest of the list each time: quadratic when a big group is folded.
fn take_group(rows: &mut Vec<Row>, b: usize) -> Vec<Row> {
    rows.extract_if(.., |r| !r.hdr && r.grp as usize == b).collect()
}

#[test]
fn take_group_moves_only_the_group_rows_and_keeps_both_orders() {
    let row = |name: &str, hdr, grp| Row { name: name.into(), dir: false, size: 0, time: 0, icon: -1, thumb: -2, hdr, grp };
    let mut rows = vec![row("Today", true, 0), row("a", false, 0), row("Old", true, 7), row("b", false, 7), row("c", false, 0), row("d", false, 7), row("e", false, -1)];
    let moved = take_group(&mut rows, 7);
    let names = |v: &[Row]| v.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(&moved), ["b", "d"]);
    assert_eq!(names(&rows), ["Today", "a", "Old", "c", "e"]);
    assert!(take_group(&mut rows, 3).is_empty());
    assert_eq!(rows.len(), 5);
}

/// Folds or unfolds the group of heading row `b` (details view): the rows move between the list and `hidden`.
pub(crate) fn toggle_collapse(h: HWND, b: usize) {
    if ST.with_borrow(|st| b >= st.groups.len() || b >= st.hidden.len()) { return; }
    let (list, n) = ST.with_borrow_mut(|st| {
        if st.collapsed.insert(st.groups[b].clone()) {
            st.hidden[b] = take_group(&mut st.rows, b);
        } else {
            st.collapsed.remove(&st.groups[b]);
            if let Some(pos) = st.rows.iter().position(|r| r.hdr && r.grp as usize == b) {
                let hidden = std::mem::take(&mut st.hidden[b]);
                st.rows.splice(pos + 1..pos + 1, hidden);
            }
        }
        (st.list, st.rows.len())
    });
    unsafe {
        let mut none: LVITEMW = std::mem::zeroed();
        none.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        put(list, LVM_SETITEMSTATE, usize::MAX, &none as *const _ as isize);
        put(list, LVM_SETITEMCOUNT, n, 2); // LVSICF_NOSCROLL
        InvalidateRect(list, ptr::null(), 0);
        ui::status_dirty(h);
        details::refresh();
    }
}

/// Folds or unfolds a group in the grouped icon list: the list view's own group is collapsed or expanded, and
/// `State.collapsed` follows so the other view and a reload agree with it.
pub(crate) fn toggle_icon_group(list: HWND, b: usize) {
    if ST.with_borrow(|st| b >= st.groups.len()) { return; }
    let folded = ST.with_borrow_mut(|st| {
        let fold = st.collapsed.insert(st.groups[b].clone());
        if !fold { st.collapsed.remove(&st.groups[b]); }
        fold
    });
    unsafe {
        let mut g: LVGROUP = std::mem::zeroed();
        g.cbSize = size_of::<LVGROUP>() as u32;
        g.mask = LVGF_STATE;
        g.iGroupId = b as i32 + 1;
        g.stateMask = LVGS_COLLAPSED;
        g.state = LVGS_COLLAPSIBLE | if folded { LVGS_COLLAPSED } else { 0 };
        put(list, LVM_SETGROUPINFO, b + 1, &g as *const _ as isize);
        let mut none: LVITEMW = std::mem::zeroed();
        none.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        put(list, LVM_SETITEMSTATE, usize::MAX, &none as *const _ as isize); // a heading click is not a file selection
        InvalidateRect(list, ptr::null(), 0);
        details::refresh();
    }
}

/// Sorts the rows for a column click, keeping folded groups folded and the rows of folded groups in the sort.
pub(crate) fn sort_and_regroup(st: &mut State, col: usize, asc: bool) -> usize {
    for v in st.hidden.iter_mut() { st.rows.append(v); }
    st.rows.retain(|r| !r.hdr);
    let by = group_by(&st.dir);
    sort_rows(&mut st.rows, col, asc, by);
    st.groups = group_titles(&st.rows, by);
    st.hidden = insert_headers(&mut st.rows, &st.groups, &st.collapsed);
    st.rows.iter_mut().for_each(|r| r.thumb = -2);
    st.rows.len()
}
