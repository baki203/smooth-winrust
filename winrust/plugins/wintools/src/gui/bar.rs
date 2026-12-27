//! What a window has in the Glass style instead of Windows' menu bar and sunken fields: a row of pills that open the same
//! menus, and round fields the window draws behind its edit boxes. The tools go on with `client` and `place`.
use super::*;
use std::cell::RefCell;

/// The air around the page and the height of the row of menus, logical pixels.
const AIR: i32 = 16;
const ROW: i32 = 48;
/// The ids of the pills.
pub const FIRST: usize = 0xE100;

struct Bar { main: isize, menu: isize, pills: Vec<isize> }

thread_local! {
    static BARS: RefCell<Vec<Bar>> = const { RefCell::new(Vec::new()) };
    static FIELDS: RefCell<Vec<(isize, isize, RECT)>> = const { RefCell::new(Vec::new()) }; // edit, its parent, the field
}

/// The menu bar of `h`, wherever it is now.
pub fn menu_of(h: HWND) -> HMENU {
    let own = BARS.with_borrow(|b| b.iter().find(|b| b.main == h as isize).map(|b| b.menu as HMENU));
    own.unwrap_or_else(|| unsafe { GetMenu(h) })
}

/// The page's place in the client area of `h`: left, top, right and bottom inset, only for windows with a menu.
pub fn inset(h: HWND) -> [i32; 4] {
    if glass() && BARS.with_borrow(|b| b.iter().any(|b| b.main == h as isize)) { [px(AIR), px(ROW), px(AIR), px(AIR)] } else { [0; 4] }
}

/// After the style was read: the menu bar becomes the row of pills, or Windows' own again.
pub fn sync(h: HWND) {
    unsafe {
        let menu = GetMenu(h);
        if glass() && !menu.is_null() {
            let pills = (0..GetMenuItemCount(menu).max(0)).map(|i| {
                let mut it: MENUITEMINFOW = std::mem::zeroed();
                (it.cbSize, it.fMask) = (size_of::<MENUITEMINFOW>() as u32, MIIM_DATA);
                GetMenuItemInfoW(menu, i as u32, 1, &mut it);
                let label = theme::menu_label(it.dwItemData);
                let pill = ctl(h, "BUTTON", &label, 0, 0, FIRST + i as usize);
                set_kind(pill, KIND_FLAT);
                pill as isize
            }).collect::<Vec<_>>();
            SetMenu(h, null_mut());
            let mut x = px(AIR);
            for (i, &p) in pills.iter().enumerate() {
                let wide = px(48) + px(9) * text(p as HWND).chars().count() as i32;
                MoveWindow(p as HWND, x, winrust_common::glass::frame::shift(h), wide, px(40), 1);
                SetWindowLongPtrW(p as HWND, GWLP_ID, (FIRST + i) as isize);
                x += wide + px(8);
            }
            BARS.with_borrow_mut(|b| b.push(Bar { main: h as isize, menu: menu as isize, pills }));
        } else if !glass() {
            let gone = BARS.with_borrow_mut(|b| b.iter().position(|b| b.main == h as isize).map(|i| b.swap_remove(i)));
            let Some(bar) = gone else { return };
            for p in bar.pills { DestroyWindow(p as HWND); }
            SetMenu(h, bar.menu as HMENU);
        } else {
            return;
        }
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        send(h, WM_SIZE, SIZE_RESTORED as usize, (r.bottom << 16 | r.right & 0xFFFF) as isize);
    }
}

/// Opens the menu of pill `id`; false: it is not one of them.
pub fn open(h: HWND, id: usize) -> bool {
    let found = BARS.with_borrow(|b| b.iter().find(|b| b.main == h as isize).and_then(|b| Some((*b.pills.get(id.wrapping_sub(FIRST))?, b.menu))));
    let Some((pill, menu)) = found else { return false };
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(pill as HWND, &mut r);
        theme::popup(GetSubMenu(menu as HMENU, (id - FIRST) as i32), TPM_LEFTALIGN | TPM_TOPALIGN, r.left, r.bottom + px(8), h);
    }
    true
}

/// Puts the edit box `e` into the round field `r` (client pixels of its parent) and remembers the field for `paint`.
pub fn field(e: HWND, r: RECT) {
    let parent = unsafe { GetParent(e) };
    FIELDS.with_borrow_mut(|f| {
        f.retain(|f| f.0 != e as isize && unsafe { IsWindow(f.0 as HWND) } != 0);
        f.push((e as isize, parent as isize, r));
    });
    unsafe { winrust_common::glass::ground(e, winrust_common::style::pal().hover) };
    let many = unsafe { GetWindowLongW(e, GWL_STYLE) } & ES_MULTILINE != 0;
    let (dx, dy) = (px(16), if many { px(16) } else { ((r.bottom - r.top - line_height(e)) / 2).max(0) });
    let (left, top) = (r.left + dx, r.top + dy);
    move_to(e, RECT { left, top, right: left + (r.right - r.left - if many { dx + px(8) } else { dx * 2 }).max(0), bottom: top + (r.bottom - r.top - dy * 2).max(0) });
    unsafe { InvalidateRect(parent, &r, 1) };
}

fn line_height(e: HWND) -> i32 {
    unsafe {
        let dc = GetDC(e);
        let old = SelectObject(dc, send(e, WM_GETFONT, 0, 0) as HGDIOBJ);
        let mut m: TEXTMETRICW = std::mem::zeroed();
        GetTextMetricsW(dc, &mut m);
        SelectObject(dc, old);
        ReleaseDC(e, dc);
        m.tmHeight + px(2)
    }
}

/// The fields of `h`, behind its edit boxes.
pub fn paint(h: HWND, dc: HDC) {
    let fill = winrust_common::style::pal().hover;
    for (e, _, r) in FIELDS.with_borrow(|f| f.iter().filter(|f| f.1 == h as isize).copied().collect::<Vec<_>>()) {
        if unsafe { GetWindowLongW(e as HWND, GWL_STYLE) } as u32 & WS_VISIBLE != 0 { crate::draw::round(dc, &r, 1, fill, None); }
    }
}

/// Whether `h` is an edit box of Windows' own.
pub fn is_edit(h: HWND) -> bool {
    let mut b = [0u16; 8];
    unsafe { GetClassNameW(h, b.as_mut_ptr(), 8) };
    from_w(&b).eq_ignore_ascii_case("edit")
}
