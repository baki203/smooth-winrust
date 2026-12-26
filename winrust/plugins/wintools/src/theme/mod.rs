//! Paints every window in the style picked in the bar's menu (common::style), live. One subclass per top-level window,
//! so the tools themselves know nothing about colours. Message boxes and file dialogs are Windows' own and stay so.
use crate::gui::*;
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
    UI::Shell::SetWindowSubclass,
};
use winrust_common::style::{self, Style, pal};

thread_local! {
    static BG: Cell<(u32, isize)> = const { Cell::new((0, 0)) };
    static FONT: Cell<isize> = const { Cell::new(0) };
    static FIELD: Cell<(u32, isize)> = const { Cell::new((0, 0)) };
    pub(super) static MENU: RefCell<Vec<(String, bool)>> = const { RefCell::new(Vec::new()) }; // (label, checkmark gutter) of owner-drawn menu items
}

/// The interface face of the current style (for hand-painted text drawn with draw::Font).
pub fn ui_face() -> &'static str {
    face(style::style())
}

/// The interface font of the current style.
pub fn ui_font() -> HFONT {
    FONT.with(|f| {
        if f.get() == 0 {
            f.set(font(face(style::style()), 9) as isize);
        }
        f.get() as HFONT
    })
}

fn face(s: Style) -> &'static str {
    match s {
        Style::Terminal => "Consolas",
        Style::Win98 => "Tahoma",
        _ => "Segoe UI",
    }
}

/// One brush for the colour in use. Menus keep the handle, so it is replaced only when the colour changes:
/// the old one is not deleted (a handful per style switch), another window may still paint with it.
fn brush() -> HBRUSH {
    let colour = pal().bg;
    let (made_for, brush) = BG.get();
    if brush != 0 && made_for == colour {
        return brush as HBRUSH;
    }
    let brush = unsafe { CreateSolidBrush(colour) };
    BG.set((colour, brush as isize));
    brush
}

/// The darker band behind notepad's tabs; the title bar takes it too.
pub fn strip() -> u32 {
    let p = pal();
    if glass() { return p.bg; }
    crate::anim::mix(p.bg, 0, if style::style().light() { 0.06 } else { 0.3 })
}

/// Popup menus opened by hand get the window colour behind their items.
pub fn menu_bg(m: HMENU) {
    if glass() { return unsafe { winrust_common::glass::menu::clear(m) }; }
    let mut mi: MENUINFO = unsafe { std::mem::zeroed() };
    mi.cbSize = size_of::<MENUINFO>() as u32;
    mi.fMask = MIM_BACKGROUND | MIM_APPLYTOSUBMENUS;
    mi.hbrBack = brush();
    unsafe { SetMenuInfo(m, &mi) };
}

/// The colour of an edit box and its brush: on glass a field is lighter than the window by its tone.
fn field() -> (u32, HBRUSH) {
    if !glass() { return (pal().bg, brush()); }
    let colour = winrust_common::glass::field(style::variant().fill);
    if FIELD.get().1 == 0 || FIELD.get().0 != colour { FIELD.set((colour, unsafe { CreateSolidBrush(colour) } as isize)); }
    (colour, FIELD.get().1 as HBRUSH)
}

/// Opens a menu of our own rows; on glass with air above the first and below the last one.
pub fn popup(m: HMENU, flags: u32, x: i32, y: i32, owner: HWND) -> i32 {
    menu_bg(m);
    let first = MENU.with_borrow(Vec::len);
    unsafe {
        let ours = glass() && GetMenuItemCount(m) > 0;
        if ours {
            for at in [0, u32::MAX] { InsertMenuW(m, at, MF_BYPOSITION | MF_OWNERDRAW | MF_DISABLED, 0, add_menu_label(AIR) as *const u16); }
        }
        let id = TrackPopupMenu(m, flags, x, y, 0, owner, null());
        if ours {
            DeleteMenu(m, GetMenuItemCount(m) as u32 - 1, MF_BYPOSITION);
            DeleteMenu(m, 0, MF_BYPOSITION);
            forget_menu_labels(first);
        }
        id
    }
}
/// The label of the empty rows.
pub(super) const AIR: &str = "\u{1}";

pub(super) fn fill(dc: HDC, r: &RECT, colour: u32) {
    unsafe {
        let b = CreateSolidBrush(colour);
        FillRect(dc, r, b);
        DeleteObject(b);
    }
}

pub(super) fn label(dc: HDC, s: &str, r: RECT, colour: u32, format: u32) {
    unsafe {
        SetBkMode(dc, TRANSPARENT as i32);
        winrust_common::dwrite::draw_text(dc, s, r, colour, format | DT_SINGLELINE | DT_VCENTER);
    }
}

/// Call once the controls exist.
pub fn attach(main: HWND) {
    hook(main);
    apply(main);
}

/// Before a menu is set: Windows measures its items right away.
pub fn hook(main: HWND) {
    unsafe { SetWindowSubclass(main, Some(window_proc), 1, 0) };
}

pub fn add_menu_label(s: &str) -> usize {
    MENU.with_borrow_mut(|m| {
        m.push((s.to_string(), false));
        m.len() - 1
    })
}

/// Forgets the labels from `first` on, once the menu made for one use is gone.
pub fn forget_menu_labels(first: usize) {
    MENU.with_borrow_mut(|m| m.truncate(first));
}

pub fn mark_checkable_menu(menu: HMENU) {
    if menu.is_null() {
        return;
    }
    let count = unsafe { GetMenuItemCount(menu) }.max(0) as u32;
    for i in 0..count {
        let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
        info.cbSize = size_of::<MENUITEMINFOW>() as u32;
        info.fMask = MIIM_DATA;
        if unsafe { GetMenuItemInfoW(menu, i, 1, &mut info) } != 0 {
            MENU.with_borrow_mut(|m| {
                if let Some(entry) = m.get_mut(info.dwItemData) {
                    entry.1 = true;
                }
            });
        }
    }
}

/// RichEdit takes its colours through messages of its own.
pub fn colour(edit: HWND) {
    // the text lies on the glass itself, without a field around it
    let bg = if glass() { winrust_common::glass::field(style::Tone(0xFF_FFFF, 0.0)) } else { pal().bg };
    send(edit, crate::richedit::EM_SETBKGNDCOLOR, 0, bg as isize);
    text_colour(edit, winrust_common::glass::raw(pal().text));
}

/// Recolours the text of a RichEdit; that alone does not make it "modified".
pub fn text_colour(edit: HWND, colour: u32) {
    use crate::richedit::*;
    let mut f: CHARFORMATW = unsafe { std::mem::zeroed() };
    f.cbSize = size_of::<CHARFORMATW>() as u32;
    f.dwMask = CFM_COLOR;
    f.crTextColor = colour;
    let dirty = send(edit, EM_GETMODIFY, 0, 0);
    for scope in [SCF_DEFAULT, SCF_ALL] {
        send(edit, EM_SETCHARFORMAT, scope as usize, &f as *const _ as isize);
    }
    send(edit, EM_SETMODIFY, dirty as usize, 0);
}

/// A control on glass: painted with its opacity, without Windows' sunken edge, rows and choice boxes in our look.
pub fn on_glass(h: HWND) {
    let mut name = [0u16; 64];
    unsafe {
        GetClassNameW(h, name.as_mut_ptr(), 64);
        let (ex, edge) = (GetWindowLongW(h, GWL_EXSTYLE), WS_EX_CLIENTEDGE as i32);
        if ex & edge != 0 {
            SetWindowLongW(h, GWL_EXSTYLE, ex & !edge);
            SetWindowPos(h, null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
        use winrust_common::glass::child::{buffer, edit};
        match from_w(&name).to_ascii_lowercase().as_str() {
            "edit" | "richedit50w" => edit(h),
            "combobox" => rows::combo(h),
            "syslistview32" => { buffer(h); buffer(send(h, LVM_GETHEADER, 0, 0) as HWND); rows::adopt(h, true); }
            "systreeview32" => { buffer(h); rows::adopt(h, false); }
            "button" | "static" | "listbox" => buffer(h),
            _ => {} // paints itself through `draw::paint`
        }
    }
}

/// The text of an owner-drawn menu item.
pub fn menu_label(data: usize) -> String {
    MENU.with_borrow(|m| m.get(data).map(|m| m.0.clone())).unwrap_or_default()
}

unsafe extern "system" fn style_child(h: HWND, _: LPARAM) -> i32 {
    let p = pal();
    let mut name = [0u16; 64];
    unsafe { GetClassNameW(h, name.as_mut_ptr(), 64) };
    let class = from_w(&name).to_ascii_lowercase();
    let theme = match (class.as_str(), style::style().light()) {
        ("edit" | "combobox", false) => "DarkMode_CFD",
        (_, false) => "DarkMode_Explorer",
        _ => "Explorer",
    };
    unsafe {
        SetWindowTheme(h, w(theme).as_ptr(), null());
    }
    if glass() { on_glass(h); } else if class.starts_with("sys") { rows::release(h, class == "syslistview32"); }
    match class.as_str() {
        "richedit50w" => colour(h),
        "syslistview32" => {
            send(h, LVM_SETBKCOLOR, 0, p.bg as isize);
            send(h, LVM_SETTEXTBKCOLOR, 0, p.bg as isize);
            send(h, LVM_SETTEXTCOLOR, 0, p.text as isize);
            unsafe { SetWindowSubclass(h, Some(header_proc), 2, 0) };
        }
        "systreeview32" => {
            send(h, TVM_SETBKCOLOR, 0, p.bg as isize);
            send(h, TVM_SETTEXTCOLOR, 0, p.text as isize);
        }
        _ => {}
    }
    1
}

struct Fonts {
    old: isize,
    new: isize,
}

unsafe extern "system" fn swap_font(h: HWND, lp: LPARAM) -> i32 {
    let f = unsafe { &*(lp as *const Fonts) };
    if send(h, WM_GETFONT, 0, 0) == f.old {
        send(h, WM_SETFONT, f.new as usize, 1);
    }
    1
}

/// (Re)colours the window, its title bar, menu and controls.
fn apply(main: HWND) {
    let p = pal();
    let dark = !style::style().light() as i32;
    unsafe {
        // 20 dark title bar, 35 caption colour, 36 caption text (the last two are Windows 11 only, ignored elsewhere)
        let caption = if GetPropW(main, w("wr-strip").as_ptr()).is_null() { p.bg } else { strip() };
        if glass() { winrust_common::glass::dress(main); }
        else { for (attr, value) in [(20, dark as u32), (35, caption), (36, p.text)] {
            DwmSetWindowAttribute(main, attr, (&value as *const u32).cast(), 4);
        } }
        bar::sync(main);
        EnumChildWindows(main, Some(style_child), 0);
        let bar = GetMenu(main);
        if !bar.is_null() {
            let mut mi: MENUINFO = std::mem::zeroed();
            mi.cbSize = size_of::<MENUINFO>() as u32;
            mi.fMask = MIM_BACKGROUND | MIM_APPLYTOSUBMENUS;
            mi.hbrBack = brush();
            SetMenuInfo(bar, &mi);
            DrawMenuBar(main);
        }
        RedrawWindow(main, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
    }
}

fn restyle(main: HWND) {
    style::reload();
    let old = FONT.get();
    if old != 0 {
        FONT.set(0);
        let f = Fonts { old, new: ui_font() as isize };
        unsafe {
            EnumChildWindows(main, Some(swap_font), &f as *const Fonts as isize);
            DeleteObject(old as HFONT);
        }
    }
    apply(main);
    crate::gui::apply_icon(main);
}


mod messages;
mod paint;
mod rows;
use {messages::window_proc, paint::header_proc};
