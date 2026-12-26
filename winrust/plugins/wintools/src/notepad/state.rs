use super::codec::Enc;
use crate::{draw::{self, Font}, gui::*, richedit::*, theme};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use windows_sys::Win32::Graphics::Gdi::*;
use winrust_common::{style::pal, t, tf};

#[derive(Clone)]
pub(super) struct Doc {
    pub(super) edit: isize,
    pub(super) tab: isize,
    pub(super) path: Option<PathBuf>,
    pub(super) enc: Enc,
    pub(super) lf: bool, // the file used bare \n
    // the file's bytes when it was last opened or saved here; shared, since titles and the status line clone the tab on every keystroke
    pub(super) disk: Option<Rc<[u8]>>,
    // Immutable session payload IDs currently persisted on disk; 0 means unwritten/dirty.
    pub(super) text_id: u64,
    pub(super) base_id: u64,
    pub(super) wait: Option<Wait>, // restored, but not shown yet
    pub(super) first: Rc<str>,     // the first line of a tab without a file: its name
}

/// Where the text of a restored tab is until the tab is shown for the first time (a big session opens at once this way).
#[derive(Clone)]
pub(super) enum Wait {
    Text(Rc<str>),
    Disk, // Doc::disk has it
}

/// The first line with something in it, as a tab name.
pub(super) fn first_line(s: &str) -> Rc<str> {
    s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().chars().take(40).collect::<String>().into()
}

pub(super) const SAVE_TIMER: usize = 3;
pub(super) const WM_SESSION_SYNC: u32 = WM_APP + 22;

thread_local! {
    pub(super) static DOCS: RefCell<Vec<Doc>> = const { RefCell::new(Vec::new()) };
    pub(super) static CUR: Cell<usize> = const { Cell::new(0) };
    pub(super) static FIRST: Cell<usize> = const { Cell::new(0) }; // the leftmost tab in the strip
    pub(super) static MAIN_H: Cell<isize> = const { Cell::new(0) };
    pub(super) static FIND: RefCell<(String, String)> = const { RefCell::new((String::new(), String::new())) };
    pub(super) static FACE: RefCell<Option<LOGFONTW>> = const { RefCell::new(None) };
    pub(super) static ZOOM: Cell<u32> = const { Cell::new(100) };
    pub(super) static BAR: Cell<isize> = const { Cell::new(0) }; // the menus, opened from the buttons under the tabs
    pub(super) static OWNS_SESSION: Cell<bool> = const { Cell::new(false) };
    pub(super) static RESTORING: Cell<bool> = const { Cell::new(false) };
    pub(super) static NEXT_DOC_ID: Cell<u64> = const { Cell::new(1) };
}

pub(super) fn alloc_payload_id() -> u64 {
    let mut id = NEXT_DOC_ID.get();
    loop {
        if id == 0 || id == u64::MAX {
            id = 1;
        }
        let next = if id >= u64::MAX - 1 { 1 } else { id + 1 };
        let in_use = DOCS.with_borrow(|all| all.iter().any(|d| d.text_id == id || d.base_id == id));
        if !in_use {
            NEXT_DOC_ID.set(next);
            return id;
        }
        id = next;
    }
}

pub(super) fn main_h() -> HWND {
    MAIN_H.get() as HWND
}

pub(super) fn doc() -> Doc {
    DOCS.with_borrow(|d| d[CUR.get()].clone())
}

pub(super) fn edit() -> HWND {
    DOCS.with_borrow(|d| d[CUR.get()].edit) as HWND
}

pub(super) fn modified(e: HWND) -> bool {
    send(e, EM_GETMODIFY, 0, 0) != 0
}

pub(super) fn name(d: &Doc) -> String {
    d.path.as_ref().and_then(|p| p.file_name()).map_or_else(|| if !d.first.is_empty() { d.first.to_string() } else { t!("Без имени", "Untitled", tw: "未命名", uk: "Без імені", es: "Sin título", de: "Unbenannt").into() }, |n| n.to_string_lossy().into_owned())
}

/// The first line in the edit, without copying the whole text (runs at every key).
fn first_of(e: HWND) -> Rc<str> {
    for line in 0..20 {
        let mut b = [0u16; 128];
        b[0] = 127;
        let n = send(e, EM_GETLINE, line, b.as_mut_ptr() as isize) as usize;
        let s = first_line(&String::from_utf16_lossy(&b[..n.min(127)]));
        if !s.is_empty() { return s; }
    }
    "".into()
}

pub(super) fn titles() {
    DOCS.with_borrow_mut(|all| if let Some(d) = all.get_mut(CUR.get()).filter(|d| d.path.is_none() && d.wait.is_none()) { d.first = first_of(d.edit as HWND); });
    let docs = DOCS.with_borrow(Clone::clone);
    for d in &docs {
        let label = format!("{}{}", if modified(d.edit as HWND) { "● " } else { "" }, name(d));
        if text(d.tab as HWND) != label {
            set_text(d.tab as HWND, &label);
        }
    }
    let d = doc();
    let title = format!("{}{} — {}", if modified(d.edit as HWND) { "*" } else { "" }, name(&d), t!("Блокнот", "Notepad", tw: "記事本", uk: "Блокнот", es: "Bloc de notas", de: "Editor"));
    set_text(main_h(), &title);
    status_redraw();
}

pub(super) fn apply_font(e: HWND) {
    let f = FACE.with_borrow(|f| *f);
    let font = f.map_or_else(|| crate::gui::font("Consolas", 11), |lf| unsafe { CreateFontIndirectW(&lf) });
    let dirty = send(e, EM_GETMODIFY, 0, 0);
    // WM_SETFONT replaces RichEdit's default character format: the colour must be set again after it.
    crate::look_order::apply(
        || {
            send(e, WM_SETFONT, font as usize, 1);
            send(e, EM_SETZOOM, ZOOM.get() as usize, 100);
        },
        || crate::theme::colour(e),
    );
    send(e, EM_SETMODIFY, dirty as usize, 0);
}

// tabs on top, then the menu row, the text, the status line
const STRIP: i32 = 42;
const ROW: i32 = 34;
const STATUS: i32 = 28;
/// Their heights in pixels. On glass the tabs stand in the window's title row and the menus are pills of 40.
pub(super) fn strip_h() -> i32 { pick(STRIP, 56) }
fn row_h() -> i32 { pick(ROW, 48) }
fn status_h() -> i32 { pick(STATUS, 40) }

/// The room for tabs in a window `cx` wide, beside the two round buttons and the window's own.
fn room(cx: i32) -> i32 {
    if glass() { winrust_common::glass::frame::buttons_left(main_h(), cx) - px(12) - 2 * px(44) } else { cx - 2 * px(36) - px(16) }
}

/// The controls in the title row; the rest of it moves the window.
pub(super) fn title_taken(h: HWND, p: POINT) -> bool {
    let c = unsafe { ChildWindowFromPointEx(h, p, CWP_SKIPINVISIBLE) };
    !c.is_null() && c != h
}
pub(super) const MENUS: usize = 91; // 91..=93

pub(super) const LIST: usize = 94; // the button that lists every tab, there when they do not all fit

/// How wide a tab is and how many of `n` are shown in `room`: never narrower than `min`, so its name can be read.
pub(super) fn fit(n: usize, room: i32, min: i32, max: i32) -> (i32, usize) {
    let n = n.max(1);
    if room / n as i32 >= min { return ((room / n as i32).min(max), n); }
    let shown = (room / min).clamp(1, n as i32);
    (room / shown, shown as usize)
}

/// Turns the strip so that tab `i` is in it.
pub(super) fn reveal(i: usize) {
    let (_, shown) = fit(DOCS.with_borrow(Vec::len), room(client(main_h()).0), px(140), px(220));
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

pub(super) fn layout() {
    let h = main_h();
    let (cx, cy) = client(h);
    let docs = DOCS.with_borrow(Clone::clone);
    let (strip, row, status) = (strip_h(), row_h(), status_h());
    let plus = pick(36, 44);
    let (left, gap, low) = (pick(8, 12), pick(2, 8), if glass() { strip - px(16) } else { strip - px(8) });
    let (width, shown) = fit(docs.len(), room(cx), px(140), px(220));
    let first = FIRST.get().min(docs.len().saturating_sub(shown));
    FIRST.set(first);
    for (i, d) in docs.iter().enumerate() {
        let on = (first..first + shown).contains(&i);
        if on { place(d.tab as HWND, left + (i - first) as i32 * width, px(8), width - gap, low); }
        unsafe { ShowWindow(d.tab as HWND, if on { SW_SHOWNA } else { SW_HIDE }) };
        // the others get their size when they are shown
        if i == CUR.get() { place(d.edit as HWND, pick(0, 10), strip + row + 1, cx - 2 * pick(0, 10), cy - strip - row - 1 - status); }
    }
    let end = pick(10, 12) + shown.min(docs.len()) as i32 * width;
    let (top, size) = if glass() { (px(8), low) } else { (px(10), strip - px(14)) };
    place(unsafe { GetDlgItem(h, 90) }, end, top, plus - px(4), size);
    let list = unsafe { GetDlgItem(h, LIST as i32) };
    place(list, end + plus, top, plus - px(4), size);
    unsafe { ShowWindow(list, if shown < docs.len() { SW_SHOWNA } else { SW_HIDE }) };
    let mut x = px(24);
    for i in 0..3 {
        let b = unsafe { GetDlgItem(h, (MENUS + i) as i32) };
        if glass() {
            let wide = px(48) + px(9) * text(b).chars().count() as i32;
            place(b, x, strip, wide, px(40));
            x += wide + px(8);
        } else {
            place(b, px(6) + i as i32 * px(72), strip + px(3), px(68), row - px(6));
        }
    }
    unsafe { InvalidateRect(h, std::ptr::null(), 0) };
}

pub(super) fn drop_menu(i: usize) {
    let h = main_h();
    let mut r: RECT = unsafe { std::mem::zeroed() };
    unsafe {
        GetWindowRect(GetDlgItem(h, (MENUS + i) as i32), &mut r);
        let sub = GetSubMenu(BAR.get() as HMENU, i as i32);
        theme::popup(sub, TPM_LEFTALIGN | TPM_TOPALIGN, r.left, r.bottom + pick(2, 8), h);
    }
}

/// (line and column, length, zoom, line ends, encoding) of the current tab.
pub(super) fn status_parts() -> Option<[String; 5]> {
    let d = DOCS.with_borrow(|v| v.get(CUR.get()).cloned())?;
    let e = d.edit as HWND;
    let mut sel: CHARRANGE = unsafe { std::mem::zeroed() };
    send(e, EM_EXGETSEL, 0, &mut sel as *mut _ as isize);
    let line = send(e, EM_EXLINEFROMCHAR, 0, sel.cpMax as isize);
    let col = sel.cpMax as isize - send(e, EM_LINEINDEX, line as usize, 0);
    let mut q: GETTEXTLENGTHEX = unsafe { std::mem::zeroed() };
    (q.flags, q.codepage) = (GTL_NUMCHARS | GTL_PRECISE, 1200);
    let n = send(e, EM_GETTEXTLENGTHEX, &q as *const _ as usize, 0);
    let enc = match d.enc {
        Enc::Utf8 => "UTF-8",
        Enc::Utf8Bom => "UTF-8 BOM",
        Enc::Utf16Le => "UTF-16 LE",
        Enc::Utf16Be => "UTF-16 BE",
        Enc::Ansi => "ANSI",
    };
    let eol = if d.lf { "Unix (LF)" } else { "Windows (CRLF)" };
    Some([tf!("Стр {}, стлб {}", "Ln {}, Col {}", tw: "第 {} 行，第 {} 欄", uk: "Ряд {}, стп {}", es: "Lín {}, Col {}", de: "Z {}, S {}", line + 1, col + 1), tf!("Символов: {n}", "{n} characters", tw: "{n} 個字元", uk: "Символів: {n}", es: "{n} caracteres", de: "{n} Zeichen"), format!("{}%", ZOOM.get()), eol.into(), enc.into()])
}

pub(super) fn status_redraw() {
    let h = main_h();
    let (cx, cy) = client(h);
    unsafe { InvalidateRect(h, &RECT { left: 0, top: cy - status_h(), right: cx, bottom: cy }, 0) };
}

pub(super) fn paint(h: HWND) {
    let parts = status_parts();
    draw::paint(h, |dc, r| {
        let p = pal();
        draw::fill(dc, &r, p.bg);
        let s = RECT { top: r.bottom - status_h(), ..r };
        if !glass() {
            draw::fill(dc, &RECT { bottom: strip_h(), ..r }, theme::strip());
            let y = strip_h() + row_h();
            draw::fill(dc, &RECT { top: y, bottom: y + 1, ..r }, p.line);
            draw::fill(dc, &RECT { bottom: s.top + 1, ..s }, p.line);
        }
        let Some([pos, count, zoom, eol, enc]) = parts else { return };
        let f = Font::new("Segoe UI", 9, 400);
        let one = DT_SINGLELINE | DT_VCENTER;
        let mut x = pick(16, 24);
        for part in [pos, count] {
            let w = draw::width(dc, &part, &f);
            draw::text(dc, &part, RECT { left: x, right: x + w + px(2), ..s }, p.dim, &f, DT_LEFT | one);
            x += w + px(32);
        }
        let mut x = s.right - pick(16, 24);
        for (i, part) in [enc, eol, zoom].iter().enumerate() {
            let w = draw::width(dc, part, &f);
            draw::text(dc, part, RECT { left: x - w - px(2), right: x, ..s }, p.dim, &f, DT_RIGHT | one);
            x -= w + px(16);
            if i < 2 && !glass() {
                draw::fill(dc, &RECT { left: x, right: x + 1, top: s.top + px(8), bottom: s.bottom - px(7) }, p.line);
                x -= px(16);
            }
        }
    });
}

