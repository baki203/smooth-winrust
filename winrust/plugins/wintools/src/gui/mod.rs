//! The few Win32 wrappers every tool here needs: a window, native controls, a list, a tree, dialogs.
//! Rule for callers: never hold a RefCell borrow across a call here that can pump or send messages.
use crate::theme::{self, ui_font};
use std::ptr::{null, null_mut};
pub use windows_sys::Win32::{
    Foundation::*,
    UI::{Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::HiDpi::GetDpiForSystem,
};

/// Resource id of this tool's icon (app.rc), set once by main.
pub static ICON: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

pub fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn from_w(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())])
}

/// The date as this user's Windows writes it.
pub fn short_date(t: &SYSTEMTIME) -> String {
    use windows_sys::Win32::Globalization::{DATE_SHORTDATE, GetDateFormatEx};
    let mut b = [0u16; 80];
    let n = unsafe { GetDateFormatEx(null(), DATE_SHORTDATE, t, null(), b.as_mut_ptr(), b.len() as i32, null()) };
    if n > 1 { from_w(&b) } else { format!("{}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay) }
}

/// Logical (96 dpi) pixels to physical.
pub fn px(v: i32) -> i32 {
    v * unsafe { GetDpiForSystem() } as i32 / 96
}

pub fn send(h: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe { SendMessageW(h, msg, wp, lp) }
}

pub fn text(h: HWND) -> String {
    let n = unsafe { GetWindowTextLengthW(h) } as usize;
    let mut b = vec![0u16; n + 1];
    unsafe { GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32) };
    from_w(&b)
}

pub fn set_text(h: HWND, s: &str) {
    unsafe { SetWindowTextW(h, w(s).as_ptr()) };
}

pub fn msg_box(owner: HWND, s: &str, flags: u32) -> i32 {
    unsafe { winrust_common::glass::MessageBoxW(owner, w(s).as_ptr(), w("WinRust").as_ptr(), flags) }
}

pub fn info(owner: HWND, s: &str) {
    msg_box(owner, s, MB_ICONINFORMATION);
}

pub fn confirm(owner: HWND, s: &str) -> bool {
    msg_box(owner, s, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES
}

pub fn os_error(owner: HWND, what: &str, code: u32) {
    info(owner, &format!("{what}: {}", std::io::Error::from_raw_os_error(code as i32)));
}

/// The Glass style is on: 40 px high round controls, 15 px text, the window's own title row.
pub fn glass() -> bool {
    winrust_common::style::frosted()
}

/// A size in logical pixels: `new` in the Glass style, `old` elsewhere.
pub fn pick(old: i32, new: i32) -> i32 {
    px(if glass() { new } else { old })
}

/// The height of `pt` points in pixels; small text is 15 px on glass.
pub fn font_px(pt: i32) -> i32 {
    if glass() && pt <= 10 { px(15) } else { px(pt * 96 / 72) }
}

pub fn font(face: &str, pt: i32) -> HFONT {
    unsafe { CreateFontW(-font_px(pt), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET as u32, 0, 0, winrust_common::style::text_quality(), 0, w(face).as_ptr()) }
}

pub type Proc = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

/// A top-level window of `width` x `height` logical pixels; controls are made in WM_CREATE.
pub fn window(class: &str, title: &str, width: i32, height: i32, proc: Proc, style: u32, ex: u32) -> HWND {
    unsafe {
        let icc = INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES | ICC_TREEVIEW_CLASSES | ICC_BAR_CLASSES };
        InitCommonControlsEx(&icc);
        let class = w(class);
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: class.as_ptr(),
            hIcon: LoadIconW(GetModuleHandleW(null()), ICON.load(std::sync::atomic::Ordering::Relaxed) as *const u16),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as usize as HBRUSH,
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let p = winrust_common::place::centered(px(width), px(height + if glass() && style & WS_THICKFRAME != 0 { 80 } else { 0 }));
        let h = CreateWindowExW(ex, class.as_ptr(), w(title).as_ptr(), style, p.x, p.y, p.w, p.h, null_mut(), null_mut(), wc.hInstance, null());
        assert!(!h.is_null(), "window was not created");
        apply_icon(h);
        frame(h);
        if style & WS_THICKFRAME != 0 { least(h, 520, 340); }
        if style & WS_POPUP == 0 { winrust_common::place_kept::remember(h); }
        h
    }
}

/// The window gets no smaller than this (logical pixels, without the glass's title row and menus); `theme` answers Windows.
pub fn least(h: HWND, width: i32, height: i32) {
    let height = height + if glass() { 80 } else { 0 };
    unsafe { SetPropW(h, w("wr-least").as_ptr(), (px(width) | px(height) << 16) as usize as HANDLE) };
}

/// The title row of the Glass style over the page of a window; the notepad has its tabs in it (`notepad`).
fn frame(h: HWND) {
    use winrust_common::glass::frame::{Dress, adopt};
    let glyph = ["\u{E70F}", "\u{E8EF}", "\u{E943}", "\u{E7C3}", "\u{E772}", "\u{EDA2}", "\u{E8D6}", "\u{EA8F}"].get(ICON.load(std::sync::atomic::Ordering::Relaxed).wrapping_sub(1)).copied().unwrap_or("");
    unsafe { adopt(h, Dress { glyph, below: true, ..Default::default() }) };
}

/// (tool, Russian name, English name); the position + 1 is the icon resource id (app.rc).
const TOOLS: [(&str, &str, &str); 8] = [
    ("notepad", "Блокнот WinRust", "WinRust Notepad"),
    ("calc", "Калькулятор WinRust", "WinRust Calculator"),
    ("regedit", "Редактор реестра WinRust", "WinRust Registry Editor"),
    ("events", "Просмотр событий WinRust", "WinRust Event Viewer"),
    ("devices", "Диспетчер устройств WinRust", "WinRust Device Manager"),
    ("disks", "Управление дисками WinRust", "WinRust Disk Management"),
    ("player", "Плеер WinRust", "WinRust Player"),
    ("notify", "Уведомления WinRust", "WinRust Notifications"),
];

/// Sets a text property of a window's property store (PKEY_AppUserModel_* ids: 3 icon, 4 name, 5 app id).
unsafe fn set_prop(store: &windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore, pid: u32, text: &str) {
    let key = windows::Win32::Foundation::PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid };
    let pv = windows::Win32::System::Com::StructuredStorage::PROPVARIANT::from(text);
    let _ = unsafe { store.SetValue(&key, &pv) };
}

fn store(h: HWND) -> Option<windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore> {
    use windows::Win32::{Foundation::HWND as WHWND, UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow}};
    unsafe { SHGetPropertyStoreForWindow::<IPropertyStore>(WHWND(h)).ok() }
}

/// The taskbar shows this window as its own app (AppUserModelID, name, icon), not as wintools.exe.
fn set_identity(h: HWND) {
    let id = ICON.load(std::sync::atomic::Ordering::Relaxed);
    let Some(&(tool, ru, en)) = TOOLS.get(id.wrapping_sub(1)) else { return };
    let name = winrust_common::tables::extra(en, winrust_common::t!(ru, en));
    if let Some(s) = store(h) {
        unsafe {
            set_prop(&s, 5, &format!("WinRust.{tool}"));
            set_prop(&s, 4, name);
            let _ = s.Commit();
        }
    }
}

/// PKEY_AppUserModel_RelaunchIconResource: the tool's own icon for the taskbar, also after a style change.
fn set_relaunch_icon(h: HWND, id: u16) {
    let Some(exe) = std::env::current_exe().ok() else { return };
    if let Some(s) = store(h) {
        unsafe {
            set_prop(&s, 3, &format!("{},-{}", exe.display(), winrust_common::icons::resource(id)));
            let _ = s.Commit();
        }
    }
}

/// The tool's icon in the current style (at creation and on a style change).
pub fn apply_icon(h: HWND) {
    let id = ICON.load(std::sync::atomic::Ordering::Relaxed) as u16;
    winrust_common::icons::apply(h, id);
    set_relaunch_icon(h, id);
}

/// Shows the window and pumps messages. `keys`: (Ctrl held, virtual key, command id) sent to the window as WM_COMMAND.
pub fn run(main: HWND, keys: &[(bool, u16, usize)]) {
    set_identity(main);
    theme::attach(main);
    crate::anim::open(main);
    unsafe {
        winrust_common::glass::appear(main, SW_SHOW);
        let mut m: MSG = std::mem::zeroed();
        while winrust_common::msg::next(&mut m) {
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0 && GetKeyState(VK_MENU as i32) >= 0; // AltGr is Ctrl+Alt: it types letters
            if m.message == WM_KEYDOWN && GetAncestor(m.hwnd, GA_ROOT) == main {
                if let Some(k) = keys.iter().find(|k| k.0 == ctrl && k.1 as usize == m.wParam) {
                    send(main, WM_COMMAND, k.2, 0);
                    continue;
                }
            }
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

pub fn ctl(parent: HWND, class: &str, label: &str, style: u32, ex: u32, id: usize) -> HWND {
    unsafe {
        let h = CreateWindowExW(ex, w(class).as_ptr(), w(label).as_ptr(), WS_CHILD | WS_VISIBLE | style, 0, 0, 0, 0, parent, id as HMENU, GetModuleHandleW(null()), null());
        send(h, WM_SETFONT, ui_font() as usize, 1);
        if glass() { theme::on_glass(h); }
        h
    }
}

pub fn place(h: HWND, x: i32, y: i32, cx: i32, cy: i32) {
    let parent = unsafe { GetParent(h) };
    let [left, top, ..] = bar::inset(parent);
    let (x, y) = (x + left, y + top + winrust_common::glass::frame::shift(parent));
    if glass() && bar::is_edit(h) { return bar::field(h, RECT { left: x, top: y, right: x + cx.max(0), bottom: y + cy.max(0) }); }
    move_to(h, RECT { left: x, top: y, right: x + cx.max(0), bottom: y + cy.max(0) });
}

/// Puts the control `h` at `r` (client pixels of its parent). MoveWindow would paint it and the parent below it at once, for each
/// of forty keys; so all of them are painted once, when they have their places.
pub fn move_to(h: HWND, r: RECT) {
    unsafe {
        let (parent, mut old): (HWND, RECT) = (GetParent(h), std::mem::zeroed());
        GetWindowRect(h, &mut old);
        MapWindowPoints(null_mut(), parent, (&raw mut old).cast(), 2);
        if (old.left, old.top, old.right, old.bottom) == (r.left, r.top, r.right, r.bottom) { return; }
        SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW | SWP_NOCOPYBITS);
        InvalidateRect(parent, &old, 1);
        RedrawWindow(h, null(), null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_ALLCHILDREN);
    }
}

pub fn client(h: HWND) -> (i32, i32) {
    let (r, [left, top, right, bottom]) = (winrust_common::glass::frame::content(h), bar::inset(h));
    ((r.right - left - right).max(0), (r.bottom - top - bottom).max(0))
}

pub type Item<'a> = (usize, &'a str); // command id and label; id 0 = separator

pub fn menu(h: HWND, items: &[(&str, &[Item])]) {
    theme::hook(h);
    unsafe {
        let bar = CreateMenu();
        for (title, sub) in items {
            let m = CreatePopupMenu();
            for &(id, label) in *sub {
                let kind = MF_OWNERDRAW | if id == 0 { MF_SEPARATOR } else { 0 };
                AppendMenuW(m, kind, id, theme::add_menu_label(label) as *const u16);
            }
            AppendMenuW(bar, MF_POPUP | MF_OWNERDRAW, m as usize, theme::add_menu_label(title) as *const u16);
        }
        SetMenu(h, bar);
    }
}


pub mod bar;
mod controls;
mod dialogs;

pub use controls::*;
pub use dialogs::*;

pub const MAIN: u32 = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;

/// How theme paints a push button.
pub const KIND_TAB: usize = 1;
pub const KIND_FLAT: usize = 2;
pub const KIND_FLAT_STRIP: usize = 3; // flat, on the darker tab strip
pub const KIND_ACCENT: usize = 4;

pub fn set_kind(button: HWND, kind: usize) {
    unsafe { SetPropW(button, w("wr-kind").as_ptr(), kind as HANDLE) };
}

/// Restarts this tool as administrator and closes the current window.
pub fn elevate(main: HWND, tool: &str) {
    let Ok(exe) = std::env::current_exe() else { return };
    let (verb, exe, tool) = (w("runas"), w(&exe.display().to_string()), w(tool));
    let code = unsafe { windows_sys::Win32::UI::Shell::ShellExecuteW(main, verb.as_ptr(), exe.as_ptr(), tool.as_ptr(), null(), SW_SHOW) };
    if code as isize > 32 {
        unsafe { DestroyWindow(main) };
    }
}
