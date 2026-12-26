//! Popup menus in the Glass style. They stay Windows' own (keyboard, screen readers, submenus); only their rows are
//! drawn here and the window around them becomes a sheet of glass. `track` stands in for TrackPopupMenuEx.
use super::{Kind, child, draw, dress_as, px, wide, worn};
use crate::style::{frosted, pal};
use std::cell::RefCell;
use std::ptr::null;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ID: usize = 0x67_6C64;
const ROW: i32 = 40;
/// Air above the first and below the last row, and beside the highlight.
pub const AIR: i32 = 8;

/// One row: its text with the shortcut after a tab, and its marks.
#[derive(Clone, Default)]
pub struct Row { pub text: String, pub checked: bool, pub radio: bool, pub off: bool, pub sub: bool, pub line: bool, pub air: bool, pub glyph: &'static str }

thread_local! {
    static ROWS: RefCell<Vec<Row>> = const { RefCell::new(Vec::new()) };
}

const TAG: usize = 0x676C_0000; // dwItemData of our rows: this and the row's place

/// Glass around every open popup menu of this thread that has none yet; call it while a row is drawn.
///
/// # Safety
/// On the thread that shows the menu.
pub unsafe fn wrap() {
    unsafe extern "system" fn each(h: HWND, _: LPARAM) -> i32 {
        let mut class = [0u16; 16];
        let n = unsafe { GetClassNameW(h, class.as_mut_ptr(), 16) }.max(0) as usize;
        match String::from_utf16_lossy(&class[..n]).as_str() {
            "#32768" if !worn(h) => unsafe { one(h) },
            "SysShadow" => unsafe { ShowWindow(h, SW_HIDE); }, // square, it would show around the round corners
            _ => {}
        }
        1
    }
    if frosted() { unsafe { EnumThreadWindows(windows_sys::Win32::System::Threading::GetCurrentThreadId(), Some(each), 0) }; }
}

/// The window that shows the menu `m`: WM_DRAWITEM names the menu, and its DC is a memory one while the menu fades in.
unsafe fn window_of(m: HMENU) -> HWND {
    struct Find(HMENU, HWND);
    unsafe extern "system" fn each(h: HWND, p: LPARAM) -> i32 {
        const MN_GETHMENU: u32 = 0x01E1;
        let f = unsafe { &mut *(p as *mut Find) };
        let mut class = [0u16; 16];
        let n = unsafe { GetClassNameW(h, class.as_mut_ptr(), 16) }.max(0) as usize;
        if String::from_utf16_lossy(&class[..n]) == "#32768" && unsafe { SendMessageW(h, MN_GETHMENU, 0, 0) } as HMENU == f.0 { f.1 = h; }
        f.1.is_null() as i32
    }
    let mut f = Find(m, std::ptr::null_mut());
    unsafe { EnumThreadWindows(windows_sys::Win32::System::Threading::GetCurrentThreadId(), Some(each), &mut f as *mut Find as LPARAM) };
    f.1
}

/// `child::through` for a menu row.
///
/// # Safety
/// `d` is the structure of a WM_DRAWITEM for a menu.
pub unsafe fn through(d: &DRAWITEMSTRUCT, draw: impl FnOnce(HDC)) {
    unsafe { super::show::meant_for(window_of(d.hwndItem as HMENU), || child::through(d.hDC, d.rcItem, d.rcItem, draw)) }
}

unsafe fn one(h: HWND) {
    unsafe {
        let (mut c, mut at, mut p) = (RECT::default(), RECT::default(), POINT::default());
        GetClientRect(h, &mut c);
        GetWindowRect(h, &mut at);
        ClientToScreen(h, &mut p);
        if c.right < 8 || c.bottom < 8 { return; }
        let (x, y) = (p.x - at.left, p.y - at.top);
        SetWindowRgn(h, CreateRectRgn(x, y, x + c.right, y + c.bottom), 1); // without Windows' own light frame
        SetClassLongPtrW(h, GCL_STYLE, GetClassLongPtrW(h, GCL_STYLE) as isize & !(CS_DROPSHADOW as isize));
        dress_as(h, Kind::Menu);
    }
}

/// Turns the rows of `m` and its submenus into ours. Rows that are drawn by somebody else already stay theirs.
unsafe fn adopt(m: HMENU) {
    unsafe {
        for i in 0..GetMenuItemCount(m).max(0) as u32 {
            let mut text = [0u16; 512];
            let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_STATE | MIIM_SUBMENU | MIIM_STRING, dwTypeData: text.as_mut_ptr(), cch: 511, ..Default::default() };
            if GetMenuItemInfoW(m, i, 1, &mut mi) == 0 { continue; }
            if !mi.hSubMenu.is_null() { adopt(mi.hSubMenu); }
            if mi.fType & MFT_OWNERDRAW != 0 { continue; }
            let row = Row {
                text: String::from_utf16_lossy(&text[..mi.cch as usize]), checked: mi.fState & MFS_CHECKED != 0, radio: mi.fType & MFT_RADIOCHECK != 0, off: mi.fState & MFS_DISABLED != 0,
                sub: !mi.hSubMenu.is_null(), line: mi.fType & MFT_SEPARATOR != 0, ..Default::default()
            };
            mi.fMask = MIIM_FTYPE | MIIM_DATA;
            mi.fType |= MFT_OWNERDRAW;
            mi.dwItemData = keep(row);
            SetMenuItemInfoW(m, i, 1, &mi);
        }
        for at in [0, u32::MAX] {
            let mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_STATE | MIIM_DATA, fType: MFT_OWNERDRAW, fState: MFS_DISABLED, dwItemData: keep(Row { air: true, off: true, ..Default::default() }), ..Default::default() };
            InsertMenuItemW(m, at, 1, &mi);
        }
        clear(m);
    }
}

/// The ground Windows fills the menu with: black without opacity is clear on glass.
///
/// # Safety
/// `m` is a menu.
pub unsafe fn clear(m: HMENU) {
    let info = MENUINFO { cbSize: size_of::<MENUINFO>() as u32, fMask: MIM_BACKGROUND | MIM_APPLYTOSUBMENUS, hbrBack: unsafe { GetStockObject(BLACK_BRUSH) }, ..Default::default() };
    unsafe { SetMenuInfo(m, &info) };
}

fn keep(row: Row) -> usize {
    ROWS.with_borrow_mut(|r| { r.push(row); TAG + r.len() - 1 })
}

/// TrackPopupMenuEx with the rows and the window of the Glass style.
///
/// # Safety
/// As TrackPopupMenuEx; `owner` is a window of the calling thread. The menu is meant to be destroyed afterwards.
pub unsafe fn track(menu: HMENU, flags: u32, x: i32, y: i32, owner: HWND) -> i32 {
    unsafe {
        if !frosted() { return TrackPopupMenuEx(menu, flags, x, y, owner, null()); }
        adopt(menu);
        SetWindowSubclass(owner, Some(proc), ID, 0);
        let id = TrackPopupMenuEx(menu, flags & !TPM_NONOTIFY, x, y, owner, null()); // our rows are drawn through messages
        RemoveWindowSubclass(owner, Some(proc), ID);
        ROWS.with_borrow_mut(Vec::clear);
        id
    }
}

fn row_of(ctl: u32, data: usize) -> Option<Row> {
    (ctl == ODT_MENU && data >= TAG).then(|| ROWS.with_borrow(|r| r.get(data - TAG).cloned())).flatten()
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        match m {
            WM_MEASUREITEM => {
                let mi = &mut *(lp as *mut MEASUREITEMSTRUCT);
                if let Some(r) = row_of(mi.CtlType, mi.itemData) {
                    (mi.itemWidth, mi.itemHeight) = size(h, &r);
                    return 1;
                }
            }
            WM_DRAWITEM => {
                let d = &*(lp as *const DRAWITEMSTRUCT);
                if let Some(r) = row_of(d.CtlType, d.itemData) {
                    paint(h, d, &r);
                    return 1;
                }
            }
            WM_MENUCHAR => {
                if let Some(r) = find(lp as HMENU, wp as u16) { return r; }
            }
            _ => {}
        }
        DefSubclassProc(h, m, wp, lp)
    }
}

/// The row whose underlined letter was pressed.
unsafe fn find(m: HMENU, key: u16) -> Option<LRESULT> {
    let key = char::from_u32(key as u32)?.to_lowercase().next()?;
    for i in 0..unsafe { GetMenuItemCount(m) }.max(0) as u32 {
        let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_DATA, ..Default::default() };
        if unsafe { GetMenuItemInfoW(m, i, 1, &mut mi) } == 0 { continue; }
        let Some(r) = row_of(ODT_MENU, mi.dwItemData) else { continue };
        if !r.off && mnemonic(&r.text) == Some(key) { return Some((i | MNC_EXECUTE << 16) as LRESULT); }
    }
    None
}

fn mnemonic(text: &str) -> Option<char> {
    let mut c = text.chars();
    while let Some(x) = c.next() {
        if x == '&' {
            let y = c.next()?;
            if y != '&' { return y.to_lowercase().next(); }
        }
    }
    None
}

fn plain(text: &str) -> String {
    text.replace("&&", "\u{1}").replace('&', "").replace('\u{1}', "&")
}

/// How wide and high a row is, in pixels at the scale of `h`.
///
/// # Safety
/// `h` is a window.
pub unsafe fn size(h: HWND, r: &Row) -> (u32, u32) {
    if r.air { return (0, px(h, AIR) as u32); }
    if r.line { return (0, px(h, 9) as u32); }
    unsafe {
        let dc = GetDC(h);
        let f = draw::font(h, 15, 400, crate::style::ui_face());
        let old = SelectObject(dc, f);
        let wide_of = |s: &str| { let w = wide(s); let mut z = windows_sys::Win32::Foundation::SIZE::default(); GetTextExtentPoint32W(dc, w.as_ptr(), w.len() as i32 - 1, &mut z); z.cx };
        let text = plain(&r.text);
        let (name, key) = text.split_once('\t').unwrap_or((&text, ""));
        let w = wide_of(name) + if key.is_empty() { 0 } else { px(h, 24) + wide_of(key) };
        SelectObject(dc, old);
        DeleteObject(f);
        ReleaseDC(h, dc);
        ((w + px(h, 92)) as u32, px(h, ROW) as u32)
    }
}

/// Draws a row for WM_DRAWITEM, and glass around its menu.
///
/// # Safety
/// `d` is the message's structure, `h` the window that got it.
pub unsafe fn paint(h: HWND, d: &DRAWITEMSTRUCT, r: &Row) {
    unsafe {
        wrap();
        let hot = d.itemState & ODS_SELECTED != 0 && !r.off;
        through(d, |dc| row(dc, h, d.rcItem, r, hot));
        if r.sub { ExcludeClipRect(d.hDC, d.rcItem.left, d.rcItem.top, d.rcItem.right, d.rcItem.bottom); } // or Windows adds its own arrow
    }
}

unsafe fn row(dc: HDC, h: HWND, b: RECT, r: &Row, hot: bool) {
    let p = |v: i32| px(h, v);
    unsafe {
        if r.air { return; }
        if r.line {
            let y = (b.top + b.bottom) / 2;
            draw::round(dc, RECT { left: b.left + p(24), top: y, right: b.right - p(24), bottom: y + 1 }, pal().line, 0);
            return;
        }
        if hot { draw::round(dc, RECT { left: b.left + p(AIR), right: b.right - p(AIR), ..b }, pal().active, b.bottom - b.top); }
        let ink = if r.off { crate::style::mix(pal().bg, pal().dim, 0.55) } else { pal().text };
        let flags = DT_VCENTER | DT_SINGLELINE;
        let mark = if r.radio && r.checked { "\u{E915}" } else if r.checked { "\u{E73E}" } else { r.glyph };
        if !mark.is_empty() { draw::text(dc, h, mark, RECT { left: b.left + p(20), right: b.left + p(44), ..b }, 16, 400, ink, flags | DT_CENTER); }
        let text = plain(&r.text);
        let (name, key) = text.split_once('\t').unwrap_or((&text, ""));
        let inner = RECT { left: b.left + p(52), right: b.right - p(24), ..b };
        draw::text(dc, h, name, inner, 15, 400, ink, flags | DT_LEFT | DT_END_ELLIPSIS);
        if r.sub { draw::text(dc, h, "\u{E76C}", RECT { left: b.right - p(44), right: b.right - p(20), ..b }, 12, 400, pal().dim, flags | DT_CENTER); }
        else if !key.is_empty() { draw::text(dc, h, key, inner, 15, 400, pal().dim, flags | DT_RIGHT); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_are_found_and_not_shown() {
        assert_eq!((mnemonic("&Öffnen\tStrg+O"), mnemonic("A && &B"), mnemonic("Ohne")), (Some('ö'), Some('b'), None));
        assert_eq!(plain("&Datei && mehr\tStrg+&D"), "Datei & mehr\tStrg+D");
    }

    #[test]
    fn every_row_and_submenu_becomes_ours_once_with_air_at_both_ends() {
        unsafe {
            let (m, s) = (CreatePopupMenu(), CreatePopupMenu());
            AppendMenuW(s, MF_STRING | MF_CHECKED, 7, wide("Hoch").as_ptr());
            AppendMenuW(m, MF_STRING, 1, wide("Beenden\tEntf").as_ptr());
            AppendMenuW(m, MF_SEPARATOR, 0, null());
            AppendMenuW(m, MF_POPUP, s as usize, wide("Tempo").as_ptr());
            adopt(m);
            assert_eq!((GetMenuItemCount(m), GetMenuItemCount(s)), (5, 3));
            assert_eq!((GetMenuItemID(m, 1), GetMenuItemID(s, 1)), (1, 7), "the commands stay");
            let rows: Vec<Row> = ROWS.with_borrow(|r| r.clone());
            assert!(rows.iter().any(|r| r.checked && r.text == "Hoch") && rows.iter().any(|r| r.line) && rows.iter().any(|r| r.sub));
            assert_eq!(rows.iter().filter(|r| r.air).count(), 4);
            ROWS.with_borrow_mut(Vec::clear);
            DestroyMenu(m);
        }
    }
}
