//! The Glass style on the windows of other programs, as far as Windows itself does it from outside: its round corners, a
//! light edge, a dark title bar with the acrylic behind it. Nothing is loaded into other programs and none is started for
//! it: a thread in rs-shell, which runs all the time, hears of new windows (WinEvents, no polling) and sets the window
//! manager's own attributes. Leaving the style puts back what each window had.
//!
//! Left alone: windows without a frame of Windows', our own (they are glass already), everything over a whole screen, games
//! and what guards them, programs that do not let themselves be asked for their name, and those in `foreign-exclude.txt`.
use crate::style::{self, data_dir, frosted, mix, pal, variant};
use std::{cell::{Cell, RefCell}, path::Path, ptr::null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::{Dwm::*, Gdi::*};
use windows_sys::Win32::System::{LibraryLoader::GetModuleHandleW, Threading::*};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

mod corners;

/// What can be switched on, both off until the user does it: a file with a 1 in WinRust's data folder.
#[derive(Clone, Copy)]
pub enum Switch { Glass, Corners }

fn file(s: Switch) -> &'static str { match s { Switch::Glass => "foreign.txt", Switch::Corners => "foreign-corners.txt" } }

/// WinRust's data folder; a test has one of its own.
fn dir() -> Option<std::path::PathBuf> {
    #[cfg(test)]
    if let Some(d) = std::env::var_os("WINRUST_FOREIGN_TEST") { return Some(d.into()); }
    data_dir()
}

pub fn is_on(s: Switch) -> bool {
    dir().and_then(|d| std::fs::read_to_string(d.join(file(s))).ok()).is_some_and(|s| s.trim() == "1")
}

/// Turns it on or off; rs-shell hears of it by the style's message.
pub fn turn(s: Switch, on: bool) -> std::io::Result<()> {
    let dir = dir().ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(file(s)), if on { "1" } else { "0" })?;
    style::broadcast();
    Ok(())
}

/// Names of programs to leave alone, one a line (`game.exe`), in %ProgramData%\WinRust.
pub const EXCLUDE: &str = "foreign-exclude.txt";
/// Folders of games and the names of their guards.
const GAMES: [&str; 9] = ["\\steamapps\\", "\\riot games\\", "\\riot vanguard\\", "\\epic games\\", "\\xboxgames\\", "\\battle.net\\", "\\ea games\\", "\\ubisoft game launcher\\games\\", "\\gog galaxy\\games\\"];
const GUARDS: [&str; 5] = ["easyanticheat", "battleye", "vanguard", "faceit", "anticheat"];

/// The attributes set here that can be asked for, so that each window gets back what it had.
const KEPT: [i32; 3] = [DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWA_SYSTEMBACKDROP_TYPE];

thread_local! {
    static DRESSED: RefCell<Vec<(isize, [u32; 3])>> = const { RefCell::new(Vec::new()) };
    static CUT_HAD: RefCell<Vec<(isize, u32)>> = const { RefCell::new(Vec::new()) }; // the backdrop of windows with cut corners
}

/// Whether the program at `path` (lower case) is a game or guarded like one.
fn game(path: &str, beside: impl Fn(&str) -> bool) -> bool {
    GAMES.iter().any(|g| path.contains(g)) || GUARDS.iter().any(|g| path.contains(g)) || beside("easyanticheat") || beside("battleye")
}

fn excluded(list: &str, name: &str) -> bool {
    list.lines().any(|l| l.trim().eq_ignore_ascii_case(name))
}

/// The program of `h`, lower case; None when it cannot be asked.
fn program(h: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == 0 || pid == GetCurrentProcessId() { return None; }
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() { return None; }
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let ok = QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut n) != 0;
        CloseHandle(p);
        ok.then(|| String::from_utf16_lossy(&b[..n as usize]).to_lowercase())
    }
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// The main window of a program that draws even its title itself and wants no frame at all: it is in the taskbar, has a name and
/// can be made small or large.
fn frameless(h: HWND) -> bool {
    let (s, ex) = unsafe { (GetWindowLongW(h, GWL_STYLE) as u32, GetWindowLongW(h, GWL_EXSTYLE) as u32) };
    s & WS_CAPTION == 0 && s & (WS_MINIMIZEBOX | WS_MAXIMIZEBOX) != 0 && ex & WS_EX_APPWINDOW != 0 && ex & WS_EX_LAYERED == 0 && unsafe { GetWindowTextLengthW(h) } > 0
}

/// A normal window, with a frame of Windows' or none (`frameless`), that does not cover a screen.
fn framed(h: HWND) -> bool {
    unsafe {
        let (s, ex) = (GetWindowLongW(h, GWL_STYLE) as u32, GetWindowLongW(h, GWL_EXSTYLE) as u32);
        if IsWindowVisible(h) == 0 || s & WS_CHILD != 0 || s & WS_CAPTION != WS_CAPTION && !frameless(h) || ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0 { return false; }
        if !GetPropW(h, wide("WinRustGlass").as_ptr()).is_null() { return false; } // glass of ours, in whatever program
        let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
        GetWindowRect(h, &mut r);
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
        let a = m.rcMonitor;
        IsZoomed(h) != 0 || r.left > a.left || r.top > a.top || r.right < a.right || r.bottom < a.bottom
    }
}

fn wanted(h: HWND) -> bool { framed(h) && !left_alone(h) }

/// Whether the program of `h` is to be left alone: a game, one guarded like one, one in `foreign-exclude.txt`, or one that
/// cannot be asked. Our own process counts as one too.
pub fn left_alone(h: HWND) -> bool {
    let Some(path) = program(h) else { return true };
    let p = Path::new(&path);
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let list = dir().and_then(|d| std::fs::read_to_string(d.join(EXCLUDE)).ok()).unwrap_or_default();
    excluded(&list, &name) || game(&path, |f| p.parent().is_some_and(|d| d.join(f).exists()))
}

unsafe fn set(h: HWND, attr: i32, v: u32) -> bool {
    unsafe { DwmSetWindowAttribute(h, attr as u32, (&raw const v).cast(), 4) == 0 }
}

/// The light edge on the glass as one solid colour: the window manager's line has no opacity.
fn edge() -> u32 {
    if !frosted() { return pal().line; }
    let rim = variant().rim[0];
    mix(pal().bg, rim.0, rim.1 * 0.8)
}

fn dress(h: HWND) {
    let known = DRESSED.with_borrow(|d| d.iter().any(|d| d.0 == h as isize));
    if !known && !wanted(h) { return; }
    unsafe {
        if !known {
            let had = KEPT.map(|a| { let mut v = 0u32; DwmGetWindowAttribute(h, a as u32, (&raw mut v).cast(), 4); v });
            // refused: a window of a higher level
            if !set(h, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND as u32) { return; }
            DRESSED.with_borrow_mut(|d| {
                d.retain(|d| IsWindow(d.0 as HWND) != 0);
                d.push((h as isize, had));
            });
        }
        // behind a program that draws up to every edge nobody sees the acrylic, and it costs time at every step of a drag
        let see = crate::glass::see_through() && !corners::own_title(h);
        let cut = CUT_HAD.with_borrow(|c| c.iter().any(|c| c.0 == h as isize)); // `own_line` has the say about two of them
        for (a, v) in [
            (DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND as u32),
            (DWMWA_USE_IMMERSIVE_DARK_MODE, !style::style().light() as u32),
            (DWMWA_BORDER_COLOR, edge()),
            (DWMWA_SYSTEMBACKDROP_TYPE, if see { DWMSBT_TRANSIENTWINDOW } else { DWMSBT_AUTO } as u32),
            (DWMWA_CAPTION_COLOR, if see { DWMWA_COLOR_DEFAULT } else { pal().bg }),
            (DWMWA_TEXT_COLOR, if see { DWMWA_COLOR_DEFAULT } else { pal().text }),
        ] { if !cut || !matches!(a, DWMWA_WINDOW_CORNER_PREFERENCE | DWMWA_BORDER_COLOR | DWMWA_SYSTEMBACKDROP_TYPE) { set(h, a, v); } }
    }
}

/// While the corners are cut nothing of the window manager's frame may be seen but its shadow, all of it keeps to the whole
/// rectangle: no line, no backdrop, and no row of the title bar's colour above the round corners.
fn own_line(h: HWND, cut: bool) {
    unsafe {
        if cut {
            CUT_HAD.with_borrow_mut(|c| if !c.iter().any(|c| c.0 == h as isize) {
                // what it had before any of this
                let before = DRESSED.with_borrow(|d| d.iter().find(|d| d.0 == h as isize).map(|d| d.1[2])).unwrap_or_else(|| {
                    let mut v = 0u32;
                    DwmGetWindowAttribute(h, DWMWA_SYSTEMBACKDROP_TYPE as u32, (&raw mut v).cast(), 4);
                    v
                });
                c.push((h as isize, before));
                // told at once, so that what the program does about it is done before the cut; drawn only once it is cut
                corners::frame_drawn(h, false);
                SetWindowPos(h, null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOREDRAW | SWP_FRAMECHANGED);
            });
            set(h, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE as u32);
            set(h, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE);
            // told to round them, Windows draws its shadow of 8 pixels even with the frame off
            set(h, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND as u32);
            corners::frame_drawn(h, false); // some of them turn it on again
            return;
        }
        let Some((_, before)) = CUT_HAD.with_borrow_mut(|c| c.iter().position(|c| c.0 == h as isize).map(|i| c.swap_remove(i))) else { return };
        corners::frame_back(h);
        set(h, DWMWA_SYSTEMBACKDROP_TYPE, before);
        set(h, DWMWA_BORDER_COLOR, DWMWA_COLOR_DEFAULT);
        if NOW.get().0 { dress(h); }
    }
}

/// Programs like Discord give their line another colour when they come to the front or go from it. Others, made with pywebview,
/// take their backdrop again at each change of a setting of Windows: it showed as a grey square behind the round corners.
fn lines_away() {
    let all = CUT_HAD.with_borrow(|c| c.iter().map(|c| c.0).collect::<Vec<_>>());
    for h in all { for (a, v) in [(DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE), (DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE as u32)] { unsafe { set(h as HWND, a, v) }; } }
}

/// Every window gets back what it had before.
fn undress_all() {
    for (h, had) in DRESSED.take() {
        let h = h as HWND;
        unsafe {
            if IsWindow(h) == 0 { continue; }
            for (a, v) in KEPT.into_iter().zip(had) { set(h, a, v); }
            for a in [DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR] { set(h, a, DWMWA_COLOR_DEFAULT); }
        }
    }
}

unsafe extern "system" fn each(h: HWND, _: LPARAM) -> i32 {
    came(h);
    1
}

/// `h` came to the front or was already there.
fn came(h: HWND) {
    let (glass, corners) = NOW.get();
    if glass { dress(h); }
    if corners { corners::fit(h); }
}

/// When to look at the window in front again.
const LATER: [(usize, u32); 2] = [(1, 250), (2, 1500)];

fn later() {
    for (id, ms) in LATER { unsafe { SetTimer(OWN.get() as HWND, id, ms, None) }; }
}

thread_local! {
    static OWN: Cell<isize> = const { Cell::new(0) }; // the window that hears of the style
    static NOW: Cell<(bool, bool)> = const { Cell::new((false, false)) }; // the frames, the corners
    static HOOKS: RefCell<Vec<HWINEVENTHOOK>> = const { RefCell::new(Vec::new()) };
}

/// The switches or the style changed. With both off nothing listens and no window is looked at.
fn all() {
    let now @ (glass, corners) = (frosted() && is_on(Switch::Glass), is_on(Switch::Corners));
    NOW.set(now);
    if !glass { undress_all(); }
    if !corners { corners::open_all(); }
    listen(glass || corners);
    if glass || corners { unsafe { EnumWindows(Some(each), 0) }; }
}

fn listen(on: bool) {
    HOOKS.with_borrow_mut(|h| unsafe {
        if on == !h.is_empty() { return; }
        for h in h.drain(..) { UnhookWinEvent(h); }
        if !on { return; }
        for (a, b) in [(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND), (EVENT_SYSTEM_MOVESIZESTART, EVENT_SYSTEM_MOVESIZEEND), (EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZEEND), (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED)] {
            h.push(SetWinEventHook(a, b, null_mut(), Some(event), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS));
        }
    });
}

unsafe extern "system" fn event(_: HWINEVENTHOOK, e: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW || child != 0 { return; }
    came(h);
    if e == EVENT_SYSTEM_FOREGROUND {
        if NOW.get().1 { lines_away(); }
        // they may be later than this, and a window that was just made is not done yet: some programs take their time
        later();
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == style::msg() || m == WM_SETTINGCHANGE {
        if m == style::msg() { style::reload(); }
        all();
        later(); // the programs hear of it too, and some answer only after this
        return 0;
    }
    if m == WM_TIMER {
        unsafe { KillTimer(h, wp) };
        if NOW.get().1 { corners::again(); }
        came(unsafe { GetForegroundWindow() });
        if NOW.get().1 { lines_away(); }
        return 0;
    }
    if m == WM_ENDSESSION && wp != 0 {
        corners::open_all();
        undress_all();
    }
    unsafe { DefWindowProcW(h, m, wp, lp) }
}

/// Starts the watch in a thread of its own; it sleeps until a window comes to the front or the style changes.
pub fn start() {
    let _ = std::thread::Builder::new().stack_size(128 * 1024).spawn(|| unsafe {
        let (inst, class) = (GetModuleHandleW(std::ptr::null()), wide("WinRustForeign"));
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() });
        // never shown; not a message-only window, those get no broadcasts
        let own = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), inst, std::ptr::null());
        if own.is_null() { return; }
        OWN.set(own as isize);
        corners::clean();
        crate::glass::when_sized((corners::before, corners::fit));
        all();
        let mut m: MSG = std::mem::zeroed();
        while crate::msg::next(&mut m) { DispatchMessageW(&m); }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_and_their_guards_are_left_alone() {
        let no = |_: &str| false;
        for p in [r"d:\steamapps\common\x\x.exe", r"c:\riot games\valorant\live\valorant.exe", r"c:\program files\riot vanguard\vgtray.exe", r"c:\x\easyanticheat\eac.exe"] { assert!(game(p, no), "{p}"); }
        for p in [r"c:\windows\system32\notepad.exe", r"c:\program files\bravesoftware\brave.exe"] { assert!(!game(p, no), "{p}"); }
        assert!(game(r"c:\spiele\y.exe", |f| f == "battleye"));
        assert!(excluded("Editor.exe\r\n other.exe \r\n", "editor.exe") && excluded("a\n other.exe ", "OTHER.EXE") && !excluded("", "x.exe"));
    }

    /// Dresses the windows of its desktop until it is ended; for a look at the hidden one only: WINRUST_STYLE=glass
    /// cargo test foreign_watch -- --ignored
    #[test]
    #[ignore = "changes the windows of other programs"]
    fn foreign_watch() {
        assert!(std::env::var_os("WINRUST_FOREIGN_TEST").is_some(), "not on the user's desktop");
        start();
        std::thread::sleep(std::time::Duration::from_secs(70));
    }

    #[test]
    fn a_backdrop_a_program_takes_again_goes_away() {
        unsafe {
            let h = CreateWindowExW(0, wide("STATIC").as_ptr(), wide("x").as_ptr(), WS_OVERLAPPEDWINDOW, 0, 0, 100, 100, null_mut(), null_mut(), null_mut(), std::ptr::null());
            let now = || { let mut v = 9u32; DwmGetWindowAttribute(h, DWMWA_SYSTEMBACKDROP_TYPE as u32, (&raw mut v).cast(), 4); v };
            if set(h, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW as u32) { // not before Windows 11 22H2
                CUT_HAD.with_borrow_mut(|c| c.push((h as isize, 0)));
                assert_eq!(now(), DWMSBT_MAINWINDOW as u32);
                lines_away();
                assert_eq!(now(), DWMSBT_NONE as u32);
                CUT_HAD.take();
            }
            DestroyWindow(h);
        }
    }

    #[test]
    fn a_hidden_window_and_one_of_ours_are_not_touched() {
        unsafe {
            let h = CreateWindowExW(0, wide("STATIC").as_ptr(), wide("x").as_ptr(), WS_OVERLAPPEDWINDOW, 0, 0, 100, 100, null_mut(), null_mut(), null_mut(), std::ptr::null());
            assert!(!framed(h) && program(h).is_none());
            DestroyWindow(h);
        }
    }
}
