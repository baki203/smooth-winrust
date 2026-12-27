//! The keyboard beyond the file list: Tab goes round the toolbar, the left pane and the list, the arrow keys move inside
//! the first two, Enter or Space presses, Esc returns to the list. What has the keyboard wears a ring.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::wm::WM_UI;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{IsWindowEnabled, SetFocus, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP};

thread_local! {
    static KEY: Cell<i32> = const { Cell::new(NONE) }; // the toolbar button with the keyboard
    static ROW: Cell<i32> = const { Cell::new(NONE) }; // the row of the left pane with it
}

pub(crate) fn keyed(k: i32) -> bool { k != NONE && KEY.get() == k }
pub(crate) fn keyed_row(i: usize) -> bool { ROW.get() == i as i32 }

/// The ring round what has the keyboard; `base` is the colour inside.
pub(crate) unsafe fn ring(dc: HDC, r: RECT, base: u32, rad: i32) {
    let two = sc(2);
    fill(dc, r, pal().text, rad);
    fill(dc, rc(r.left + two, r.top + two, r.right - two, r.bottom - two), base, (rad - two).max(0));
}

/// Tab and Shift+Tab, taken from the message loop. False: not ours (a name box, another window, Ctrl+Tab).
pub(crate) unsafe fn tab_key(win: HWND, msg: &MSG) -> bool {
    if msg.message != WM_KEYDOWN || msg.wParam != VK_TAB as usize || win.is_null() || IsWindowEnabled(win) == 0 { return false; }
    let mods = winrust_common::shortcuts::current_mods();
    if mods & !winrust_common::shortcuts::MOD_SHIFT != 0 { return false; }
    let (list, chrome, edit) = ST.with_borrow(|st| (st.list, st.tab, st.edit));
    let nav = NAVWND.get() as HWND;
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(nav, &mut r);
    let round: Vec<HWND> = [list, chrome, nav].into_iter().filter(|&w| w != nav || r.right > 0).collect();
    let here = if msg.hwnd == edit { chrome } else { msg.hwnd };
    let Some(i) = round.iter().position(|&w| w == here) else { return false };
    let back = mods != 0;
    // the address or search field stands in the toolbar: Tab leaves it for the list, Shift+Tab for the buttons
    let to = if msg.hwnd == edit { if back { chrome } else { list } } else { round[(i + if back { round.len() - 1 } else { 1 }) % round.len()] };
    SetFocus(to);
    true
}

/// The buttons the arrow keys reach, from left to right.
fn stops(l: &Layout) -> Vec<i32> {
    let (back, forward) = ST.with_borrow(|st| (st.hist.pos > 0 || searching(), st.hist.pos + 1 < st.hist.v.len()));
    let keys = [BACK, FWD, UP, SEARCH, NEW, RELOAD, VIEW, SIDE, MORE].into_iter().chain(CMD..CMD_END);
    let mut v: Vec<(i32, i32)> = keys.filter(|&k| (k != BACK || back) && (k != FWD || forward))
        .filter_map(|k| key_rect(l, k).filter(shown).map(|r| (r.left, k))).collect();
    v.sort_unstable();
    v.into_iter().map(|(_, k)| k).collect()
}

/// The next of `n` places from `at` (None: not among them); an arrow at the end goes round.
fn step(at: Option<usize>, n: usize, key: u16) -> Option<usize> {
    if n == 0 { return None; }
    Some(match key {
        VK_HOME => 0,
        VK_END => n - 1,
        VK_LEFT | VK_UP => at.map_or(n - 1, |i| (i + n - 1) % n),
        VK_RIGHT | VK_DOWN => at.map_or(0, |i| (i + 1) % n),
        _ => return None,
    })
}

unsafe fn to_list() { SetFocus(ST.with_borrow(|st| st.list)); }

/// The keyboard messages of the toolbar window. True: done.
pub(crate) unsafe fn chrome_keys(h: HWND, m: u32, wp: WPARAM) -> bool {
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    let all = stops(&layout(r.right, ST.with_borrow(|st| st.tabs.len())));
    let at = all.iter().position(|&k| k == KEY.get());
    match m {
        WM_SETFOCUS if at.is_none() => KEY.set(all.first().copied().unwrap_or(NONE)),
        WM_SETFOCUS => {}
        WM_KILLFOCUS => KEY.set(NONE),
        WM_KEYDOWN if wp == VK_ESCAPE as usize => to_list(),
        WM_KEYDOWN if wp == VK_RETURN as usize || wp == VK_SPACE as usize => if let Some(i) = at {
            press(all[i]);
            let (act, idx) = action(all[i], false);
            PostMessageW(GetParent(h), WM_UI, act, idx);
        },
        WM_KEYDOWN => match step(at, all.len(), wp as u16) { Some(i) => KEY.set(all[i]), None => return false },
        _ => return false,
    }
    InvalidateRect(h, ptr::null(), 0);
    true
}

/// The keyboard messages of the left pane. True: done.
pub(crate) unsafe fn nav_keys(h: HWND, m: u32, wp: WPARAM) -> bool {
    let rows = nav_rows();
    let at = rows.iter().position(|r| r.0 as i32 == ROW.get());
    match m {
        WM_SETFOCUS => {
            // begins at the folder on screen
            let cur = cur_dir();
            let here = rows.iter().filter(|r| cur.starts_with(&r.1)).max_by_key(|r| r.1.as_os_str().len()).or(rows.first());
            ROW.set(here.map_or(NONE, |r| r.0 as i32));
        }
        WM_KILLFOCUS => ROW.set(NONE),
        WM_KEYDOWN if wp == VK_ESCAPE as usize => to_list(),
        WM_KEYDOWN if wp == VK_RETURN as usize || wp == VK_SPACE as usize => { if let Some(i) = at { PostMessageW(GetParent(h), WM_UI, 20, rows[i].0 as isize); } }
        WM_KEYDOWN => match step(at, rows.len(), wp as u16) { Some(i) => ROW.set(rows[i].0 as i32), None => return false },
        _ => return false,
    }
    if let Some(r) = rows.iter().find(|r| r.0 as i32 == ROW.get()) {
        let mut cr: RECT = std::mem::zeroed();
        GetClientRect(h, &mut cr);
        let (top, bottom) = (r.2.0, r.2.1);
        nav_scroll(h, if top < 0 { top } else { (bottom - cr.bottom).max(0) });
    }
    InvalidateRect(h, ptr::null(), 0);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrows_go_round_and_other_keys_pass() {
        assert_eq!([VK_RIGHT, VK_LEFT, VK_HOME, VK_END].map(|k| step(Some(3), 4, k)), [Some(0), Some(2), Some(0), Some(3)]);
        assert_eq!((step(None, 4, VK_DOWN), step(None, 4, VK_UP)), (Some(0), Some(3)));
        assert_eq!((step(Some(1), 4, b'A' as u16), step(None, 0, VK_DOWN)), (None, None));
    }

    #[test]
    fn only_buttons_that_are_shown_and_do_something_are_reached() {
        ST.with_borrow_mut(|st| st.dir = r"C:\x".into());
        let l = layout(sc(1300), 1);
        let v = stops(&l);
        assert!(!v.contains(&BACK) && !v.contains(&FWD) && v.first() == Some(&UP));
        assert!(v.iter().all(|&k| shown(&key_rect(&l, k).unwrap())));
        let narrow = stops(&layout(sc(500), 1));
        assert!(narrow.len() < v.len() && narrow.contains(&MORE));
    }
}
