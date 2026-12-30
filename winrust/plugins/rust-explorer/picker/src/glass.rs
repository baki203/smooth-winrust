//! The dialog in the Glass style: round fields and buttons on the glass, the choice of the file type as a menu.
use super::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use winrust_common::{glass::{self, child, draw::{self, Look}, frame}, style::{Tone, frosted}};

/// The fields: their edit boxes lie in a pill that the window paints.
const FIELDS: [i32; 4] = [LOCATION, QUERY, NAME, NEWNAME];

/// Before the controls are made.
pub(crate) unsafe fn adopt(h: HWND) {
    frame::adopt(h, frame::Dress { glyph: "\u{E8E5}", below: true, ..Default::default() });
}

/// Once they are.
pub(crate) unsafe fn controls(h: HWND) {
    if !frosted() { return; }
    let mut c = GetWindow(h, GW_CHILD);
    while !c.is_null() {
        match GetDlgCtrlID(c) {
            id if FIELDS.contains(&id) => child::edit(c),
            // paints itself whenever its text changes, without opacity: the window writes the line instead
            STATUS => { ShowWindow(c, SW_HIDE); }
            TYPES => { SetWindowSubclass(c, Some(types), 1, 0); }
            LIST => {} // paints itself, `list`
            _ => child::buffer(c),
        }
        c = GetWindow(c, GW_HWNDNEXT);
    }
}

/// The boxes of the dialog in logical pixels, from the end of the title row; `naming` while a new folder gets its name,
/// `first` places are scrolled away. What does not fit has no size.
fn boxes(w: i32, h: i32, mode: Mode, naming: bool, first: i32) -> impl Fn(i32) -> [i32; 4] {
    let (down, main) = (if naming { 48 } else { 0 }, if mode == Mode::Folder { 176 } else { 120 });
    move |id| match id {
        BACK => [16, 0, 40, 40],
        UP => [64, 0, 40, 40],
        LOCATION => [112, 0, w - 112 - 16 - 200 - 8, 40],
        QUERY => [w - 216, 0, 200, 40],
        PLACE.. => {
            let y = 56 + (id - PLACE - first) * 44;
            if id - PLACE < first || y + 40 > h - 64 { [0; 4] } else { [16, y, 200, 40] }
        }
        NEWNAME if naming => [232, 56, w - 248, 40],
        LIST => [232, 56 + down, w - 248, h - 56 - 152 - down],
        STATUS => [248, h - 144, w - 264, 24],
        NAME if mode == Mode::Folder => [232, h - 112, w - 248, 40],
        NAME => [232, h - 112, w - 232 - 16 - 220 - 8, 40],
        TYPES => [w - 236, h - 112, 220, 40],
        NATIVE => [16, h - 56, 184, 40],
        NEW => [208, h - 56, 144, 40],
        IDCANCEL => [w - 144 - main, h - 56, 120, 40],
        IDOK => [w - 16 - main, h - 56, main, 40],
        _ => [0; 4],
    }
}

/// Puts the controls at their places; false outside Glass.
pub(crate) unsafe fn layout(h: HWND, v: &View) -> bool {
    if frame::top(h) == 0 { return false; }
    let (r, down) = (frame::content(h), frame::shift(h));
    let at = boxes(r.right * 96 / v.dpi, r.bottom * 96 / v.dpi, v.mode, shown(h, NEWNAME), v.first.get());
    for id in [BACK, UP, LOCATION, QUERY, NEWNAME, LIST, STATUS, NAME, TYPES, NATIVE, NEW, IDCANCEL, IDOK].into_iter().chain(PLACE..PLACE + v.places.len() as i32) {
        let c = GetDlgItem(h, id);
        let [x, y, wd, ht] = at(id).map(|n| v.px(n));
        // the text of a field is inside its pill
        let (x, y, wd, ht) = if FIELDS.contains(&id) { (x + v.px(16), y + (ht - v.px(22)) / 2, wd - v.px(32), v.px(22)) } else { (x, y, wd, ht) };
        if id >= PLACE { ShowWindow(c, if ht > 0 { SW_SHOWNA } else { SW_HIDE }); }
        if !c.is_null() { MoveWindow(c, x, y + down, wd.max(1), ht.max(1), 1); }
    }
    InvalidateRect(h, null(), 0);
    true
}

/// WM_PAINT of the dialog: the pills of the fields.
pub(crate) unsafe fn paint(h: HWND, v: &View) {
    child::paint(h, |dc| {
        let r = frame::content(h);
        let at = boxes(r.right * 96 / v.dpi, r.bottom * 96 / v.dpi, v.mode, shown(h, NEWNAME), v.first.get());
        for id in FIELDS {
            let [x, y, wd, ht] = at(id).map(|n| v.px(n));
            if ht == 0 { continue; }
            draw::round(dc, RECT { left: x, top: y, right: x + wd, bottom: y + ht }, pal().hover, ht);
        }
        let [x, y, wd, ht] = at(STATUS).map(|n| v.px(n));
        draw::text(dc, h, &text(GetDlgItem(h, STATUS)), RECT { left: x, top: y, right: x + wd, bottom: y + ht }, 15, 400, pal().dim, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    });
}

/// The line about the folder has another text.
pub(crate) unsafe fn status_changed(h: HWND) {
    if frame::top(h) != 0 { InvalidateRect(h, null(), 0); }
}

/// The colours of an edit box in a field.
pub(crate) unsafe fn field(dc: HDC) -> HBRUSH {
    thread_local!(static BRUSH: std::cell::Cell<(u32, isize)> = const { std::cell::Cell::new((0, 0)) });
    SetTextColor(dc, glass::raw(pal().text));
    let ground = glass::field(Tone(pal().hover, 1.0));
    SetBkColor(dc, ground);
    BRUSH.with(|b| {
        if b.get().1 == 0 || b.get().0 != ground {
            let old = b.replace((ground, CreateSolidBrush(ground) as isize));
            if old.1 != 0 { DeleteObject(old.1 as _); }
        }
        b.get().1 as _
    })
}

/// WM_DRAWITEM of a button.
pub(crate) unsafe fn item(v: &View, d: &DRAWITEMSTRUCT) {
    let (dc, r, id, h) = (d.hDC, d.rcItem, d.CtlID as i32, d.hwndItem);
    // enabled or pressed, a button draws at once and past its picture
    if child::only_asks(h, dc) {
        InvalidateRect(h, null(), 0);
        return;
    }
    let has = |f| d.itemState & f != 0;
    let p = pal();
    let b = CreateSolidBrush(p.bg);
    FillRect(dc, &r, b);
    DeleteObject(b);
    let look = Look { main: id == IDOK, press: has(ODS_SELECTED) as u8 as f32, focus: has(ODS_FOCUS) && !has(ODS_NOFOCUSRECT), off: has(ODS_DISABLED), ..Default::default() };
    let label = text(h);
    if id >= PLACE {
        let here = v.place.get() == Some((id - PLACE) as usize);
        if here || look.press > 0.0 || look.focus { draw::round(dc, r, if here { p.active } else { p.hover }, r.bottom - r.top); }
        let left = r.left + v.px(16);
        let glyph = v.places.get((id - PLACE) as usize).map_or("", |p| p.glyph);
        draw::text(dc, h, glyph, RECT { left, right: left + v.px(20), ..r }, 18, 400, p.text, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        draw::text(dc, h, &label, RECT { left: left + v.px(32), right: r.right - v.px(8), ..r }, 15, 400, p.text, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    } else {
        let arrow = match id { BACK => "\u{E72B}", UP => "\u{E74A}", _ => label.as_str() };
        draw::button(dc, h, r, arrow, look);
    }
}

/// The file type: a pill, and its list as a menu.
unsafe extern "system" fn types(h: HWND, m: u32, wp: usize, lp: isize, _: usize, _: usize) -> isize {
    match m {
        WM_PAINT => {
            child::paint(h, |dc| {
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                draw::round(dc, r, if GetFocus() == h { pal().active } else { pal().hover }, r.bottom);
                let (pad, dpi) = (glass::px(h, 16), glass::px(h, 36));
                draw::text(dc, h, &line(h, SendMessageW(h, CB_GETCURSEL, 0, 0)), RECT { left: pad, right: r.right - dpi, ..r }, 15, 400, pal().text, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
                draw::text(dc, h, "\u{E70D}", RECT { left: r.right - dpi, right: r.right - glass::px(h, 8), ..r }, 10, 400, pal().dim, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
            });
            0
        }
        WM_ERASEBKGND => 1,
        // the box gives itself the height of its text again and again
        WM_WINDOWPOSCHANGING => {
            let r = DefSubclassProc(h, m, wp, lp);
            (*(lp as *mut WINDOWPOS)).cy = glass::px(h, 40);
            r
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => { SetFocus(h); choose(h); 0 }
        WM_KEYDOWN if wp as u16 == VK_F4 => { choose(h); 0 }
        WM_SYSKEYDOWN if wp as u16 == VK_DOWN => { choose(h); 0 }
        _ => {
            let r = DefSubclassProc(h, m, wp, lp);
            if matches!(m, CB_SETCURSEL | WM_KEYDOWN | WM_SETFOCUS | WM_KILLFOCUS | WM_MOUSEWHEEL) { InvalidateRect(h, null(), 0); }
            r
        }
    }
}

unsafe fn line(h: HWND, i: isize) -> String {
    let n = SendMessageW(h, CB_GETLBTEXTLEN, i as usize, 0);
    if i < 0 || n <= 0 { return String::new(); }
    let mut b = vec![0u16; n as usize + 1];
    SendMessageW(h, CB_GETLBTEXT, i as usize, b.as_mut_ptr() as isize);
    String::from_utf16_lossy(&b[..n as usize])
}

unsafe fn choose(h: HWND) {
    let (m, mut r, now) = (CreatePopupMenu(), RECT::default(), SendMessageW(h, CB_GETCURSEL, 0, 0));
    for i in 0..SendMessageW(h, CB_GETCOUNT, 0, 0) {
        AppendMenuW(m, MF_STRING | if i == now { MF_CHECKED } else { 0 }, i as usize + 1, w(&line(h, i).replace('&', "&&")).as_ptr());
    }
    GetWindowRect(h, &mut r);
    let id = glass::menu::track(m, TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD, r.left, r.bottom + glass::px(h, 8), h);
    DestroyMenu(m);
    if id > 0 && id as isize - 1 != now {
        SendMessageW(h, CB_SETCURSEL, id as usize - 1, 0);
        SendMessageW(GetParent(h), WM_COMMAND, TYPES as usize | (CBN_SELCHANGE as usize) << 16, h as isize);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_overlaps_down_to_the_smallest_window() {
        for (w, h, mode, naming) in [(640, 364, Mode::Open, false), (720, 364, Mode::Save, true), (720, 364, Mode::Folder, true), (860, 514, Mode::Save, false), (1600, 900, Mode::Folder, false)] {
            let at = boxes(w, h, mode, naming, 0);
            let mut ids = vec![BACK, UP, LOCATION, QUERY, LIST, STATUS, NAME, NATIVE, IDCANCEL, IDOK];
            if mode != Mode::Folder { ids.push(TYPES); }
            if mode != Mode::Open { ids.push(NEW); }
            if naming { ids.push(NEWNAME); }
            let all: Vec<[i32; 4]> = ids.into_iter().chain(PLACE..PLACE + 40).map(at).filter(|b| b[3] > 0).collect();
            assert!(all.len() > 14, "some places fit even then");
            for (i, a) in all.iter().enumerate() {
                assert!(a[2] > 0 && a[3] > 0 && a[0] >= 16 && a[0] + a[2] <= w - 16 && a[1] + a[3] <= h - 8, "{i} {a:?} in {w}x{h}");
                for b in &all[i + 1..] { assert!(a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1], "{a:?} {b:?} in {w}x{h}"); }
            }
        }
    }
}
