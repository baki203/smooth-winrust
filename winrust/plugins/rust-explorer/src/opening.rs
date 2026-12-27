//! rust-explorer: a folder window from its creation to its first picture. Whatever that picture does not need comes after it.
#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_UPDATENOW, RedrawWindow};

/// The place of a window when none was closed yet.
fn first_place() -> winrust_common::place::Place { winrust_common::place::centered(ui::sc(1000), ui::sc(660)) }

/// The window with all its parts, hidden and without a folder.
pub(super) unsafe fn create(inst: HINSTANCE, class: &[u16]) -> HWND {
    let p = first_place();
    let win = CreateWindowExW(0, class.as_ptr(), ptr::null(), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, p.x, p.y, p.w, p.h, 0 as _, 0 as _, inst, ptr::null());
    winrust_common::icons::apply(win, 1);
    win
}

/// Puts `win` where a window was last closed, maximized again if it was (#71). `show` false: only the place, still hidden.
pub(super) unsafe fn place(win: HWND, saved: Option<(bool, RECT)>, show: bool) {
    let Some((max, r)) = saved else {
        let p = first_place(); // again: a waiting window was made when the pointer was elsewhere
        if show { ShowWindow(win, SW_SHOWNORMAL); } else { SetWindowPos(win, ptr::null_mut(), p.x, p.y, p.w, p.h, SWP_NOZORDER | SWP_NOACTIVATE); }
        return;
    };
    // the same API that saved it: rcNormalPosition is in work-area coordinates, which CreateWindow does not use
    let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
    wp.length = size_of::<WINDOWPLACEMENT>() as u32;
    wp.showCmd = if !show { SW_HIDE } else if max { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL } as u32;
    wp.rcNormalPosition = r;
    SetWindowPlacement(win, &wp);
}

/// Shows the hidden window with `dir` in it, the file `pick` selected, painted at once.
pub(super) unsafe fn open(win: HWND, dir: PathBuf, pick: Option<String>) {
    let saved = saved_place();
    place(win, saved, false); // the rows are laid out once, in the size they are shown in
    let (dpi, mut r) = (GetDpiForWindow(win) as usize, RECT::default());
    GetWindowRect(win, &mut r);
    SendMessageW(win, WM_DPICHANGED, dpi, &r as *const _ as isize); // Windows tells a visible window; nothing happens at the same DPI
    load(win, dir.clone());
    let missing = cur_dir().as_os_str().is_empty().then(|| why(&dir));
    if missing.is_some() { load(win, nearest_above(&dir)); } // the window opens on what is there, and says so below
    if let Some(name) = pick { select_row(&name); }
    // Windows keeps it off the screen until it is painted: the title stood there before the list did
    let cloak = |on: i32| DwmSetWindowAttribute(win, DWMWA_CLOAK as u32, (&raw const on).cast(), 4);
    cloak(1);
    place(win, saved, true);
    RedrawWindow(win, ptr::null(), ptr::null_mut(), RDW_UPDATENOW | RDW_ALLCHILDREN);
    cloak(0);
    // a folder opened from another app came up behind the window in front: Windows refused it the foreground (#272)
    if IsIconic(win) == 0 && GetForegroundWindow() != win { winrust_common::fg::force(win); }
    after_first_picture(win);
    if let Some(m) = missing { cannot_open(win, &dir, &m); }
}

/// What the window can do without for the moment it takes to paint: drops, the clipboard cue, being found by other apps.
unsafe fn after_first_picture(win: HWND) {
    let (list, glist, tab) = ST.with_borrow(|st| (st.main_list, st.glist, st.tab));
    clipcue::listen(win); // cut / copied files wait with a cue (#681)
    for target in [list as isize, glist as isize, ui::nav_window()] { let _ = sh::register_drop(target as _, win as isize); } // the pane's folders take drops too
    let _ = sh::register_tab_drop(tab as _, win as isize); // files dropped onto a tab go to its folder
    sh::start_thumbs(win as isize);
    SetTimer(win, 11, 1500, None); // refresh_if_changed
    ui::ask_devices(win);
    shellwin::register(win as isize);
    standby::soon(win, 400);
}

/// Takes the folder away again: the window is as `create` made it.
pub(super) unsafe fn empty(win: HWND) {
    let (list, edit) = ST.with_borrow_mut(|st| {
        st.dir.clear();
        (st.rows, st.labels, st.groups, st.hidden, st.collapsed) = Default::default();
        (st.tabs, st.active, st.hist) = (vec![Tab::new(PathBuf::new())], 0, Hist::default());
        (st.main_list, st.edit)
    });
    wm::LISTING.bump();
    put(list, LVM_SETITEMCOUNT, 0, 0);
    for h in [win, edit] { SetWindowTextW(h, w("").as_ptr()); }
}
