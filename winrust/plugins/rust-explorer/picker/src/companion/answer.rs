//! One dialog of another program: ours in its place, and the answer typed into it.
use super::{ask, ask_for, class_is, identify::{Controls, Dialog, Look, look, names as folder_names}, text_of, veil};
use crate::{Ask, Choice, Mode, names, show, w};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows_sys::Win32::{Foundation::*, System::LibraryLoader::*, UI::{Input::KeyboardAndMouse::IsWindowEnabled, WindowsAndMessaging::*}};

enum After {
    Done,
    /// The program said no, or the user did when it asked: another try.
    Again,
    /// Nothing that was expected: the original has to go on.
    Unclear,
}

fn nap() { std::thread::sleep(Duration::from_millis(4)); }

/// Waits for the dialog to be shown and filled in.
unsafe fn ready(h: HWND) -> Option<Dialog> {
    unsafe {
        let made = Instant::now();
        folder_names();
        while GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE == 0 {
            if IsWindow(h) == 0 || made.elapsed() > Duration::from_secs(15) { return None; }
            nap();
        }
        read(h)
    }
}

unsafe fn read(h: HWND) -> Option<Dialog> {
    let start = Instant::now();
    let mut bare = None;
    loop {
        match unsafe { look(h) } {
            // no list of types: there is none, or it is still to come
            Look::Ready(d) if d.controls.mode != Mode::Folder && d.controls.types.is_null()
                && bare.get_or_insert_with(Instant::now).elapsed() < Duration::from_millis(250) => nap(),
            Look::Ready(d) => return Some(d),
            Look::No => return None,
            // on a busy computer Windows takes its time to fill it in
            Look::NotYet if start.elapsed() > Duration::from_secs(4) => return None,
            Look::NotYet => nap(),
        }
    }
}

pub(super) unsafe fn serve(h: HWND) {
    unsafe {
        if let Some(mut d) = ready(h) {
            loop {
                // a name can come with its folder, and a mask is no name
                let (folder, name) = (Path::new(&d.text).parent().filter(|p| p.is_absolute()), Path::new(&d.text).file_name().and_then(|n| n.to_str()).unwrap_or_default());
                let name = if name.contains(['*', '?']) || d.controls.mode == Mode::Folder { "" } else { name };
                let ask = Ask { mode: d.controls.mode, title: d.title.clone(), folder: folder.map(Path::to_path_buf).or_else(|| d.folder.clone()), types: d.controls.types(), kind: d.kind, name: name.into(), host: h };
                let (choice, kind) = show(h, &ask);
                let sure = matches!(choice, Choice::Replace(_));
                let paths = match choice {
                    Choice::Windows => break,
                    Choice::Cancel => {
                        PostMessageW(h, WM_COMMAND, IDCANCEL as _, 0);
                        if matches!(outcome(h, None), After::Done) { return; }
                        break;
                    }
                    Choice::File(p) | Choice::Replace(p) => vec![p],
                    Choice::Files(all) => all,
                };
                match hand(h, &d.controls, d.kind, &paths, kind, sure) {
                    After::Done => return,
                    After::Unclear => break,
                    After::Again => {}
                }
                match read(h) { Some(new) => d = new, None => break }
                if let [one] = paths.as_slice() { d.text = one.to_string_lossy().into(); }
            }
        }
        veil::give_back(h);
    }
}

/// Types the answer in and presses the button; every step is read back before the next.
unsafe fn hand(h: HWND, c: &Controls, was: usize, paths: &[PathBuf], kind: usize, sure: bool) -> After {
    unsafe {
        if !matches!(look(h), Look::Ready(d) if d.controls == *c) { return After::Unclear; }
        // the type first: it may change the ending of the name
        if kind != was && !c.types.is_null() {
            let tell = |what: u32| ask_for(GetParent(c.types), WM_COMMAND, GetDlgCtrlID(c.types) as usize & 0xFFFF | (what as usize) << 16, c.types as _, 3000).is_some();
            // what a key in the list of types sends
            let told = ask_for(c.types, CB_SETCURSEL, kind, 0, 1000) == Some(kind) && tell(CBN_SELENDOK) && tell(CBN_SELCHANGE);
            if !told || ask(c.types, CB_GETCURSEL, 0, 0) != Some(kind) { return After::Unclear; }
        }
        let all: Option<Vec<String>> = paths.iter().map(|p| p.to_str().map(Into::into)).collect();
        let Some(value) = all.map(|all| names::join(&all)) else { return After::Unclear };
        if ask_for(c.name, WM_SETTEXT, 0, w(&value).as_ptr() as _, 1000) != Some(1) || text_of(c.name).as_deref() != Some(value.as_str()) { return After::Unclear; }
        if GetDlgItem(h, IDOK) != c.ok || GetWindowThreadProcessId(c.ok, null_mut()) != c.thread { return After::Unclear; }
        // posted: the program may ask something before it answers
        if PostMessageW(c.ok, BM_CLICK, 0, 0) == 0 { return After::Unclear; }
        outcome(h, paths.first().filter(|p| sure && c.mode == Mode::Save && names::alone(p)))
    }
}

/// Watches what the program makes of it. `sure`: the user already agreed to replace this file.
unsafe fn outcome(h: HWND, mut sure: Option<&PathBuf>) -> After {
    unsafe {
        let mut since = Instant::now();
        let mut asked = false;
        while IsWindow(h) != 0 {
            let box_ = GetWindow(h, GW_ENABLEDPOPUP);
            if IsWindowEnabled(h) == 0 || !box_.is_null() && box_ != h && IsWindowVisible(box_) != 0 {
                if let Some(yes) = sure.and_then(|_| replaces(h, box_)) {
                    sure = None;
                    PostMessageW(yes, BM_CLICK, 0, 0);
                    (asked, since) = (false, Instant::now());
                    // until it is gone it is still the same question
                    while IsWindow(box_) != 0 && since.elapsed() < Duration::from_secs(2) { nap(); }
                } else { (asked, since) = (true, Instant::now()); }
            } else if ask(h, WM_NULL, 0, 0).is_none() {
                since = Instant::now(); // busy, with a slow drive for one
            } else if since.elapsed() > Duration::from_millis(if asked { 400 } else { 2500 }) {
                return if asked { After::Again } else { After::Unclear };
            }
            nap();
        }
        After::Done
    }
}

/// The "Yes" of `b` if it is Windows' question about replacing a file and nothing else. The question itself cannot be read, but
/// only it has this title, and "No" as its default: the one about saving elsewhere has another title and default.
unsafe fn replaces(h: HWND, b: HWND) -> Option<HWND> {
    unsafe {
        if b == h || !class_is(b, "#32770") || GetWindow(b, GW_OWNER) != h || GetWindowThreadProcessId(b, null_mut()) != GetWindowThreadProcessId(h, null_mut()) { return None; }
        let mut title = [0u16; 128];
        let module = LoadLibraryExW(windows_sys::core::w!("comdlg32.dll"), null_mut(), LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE);
        let n = LoadStringW(module, 435, title.as_mut_ptr(), 128);
        FreeLibrary(module);
        if n <= 0 || text_of(b)? != String::from_utf16_lossy(&title[..n as usize]) { return None; }
        let mut buttons = vec![];
        let (view, mut sink) = (FindWindowExW(b, null_mut(), windows_sys::core::w!("DirectUIHWND"), std::ptr::null()), null_mut());
        loop {
            sink = FindWindowExW(view, sink, windows_sys::core::w!("CtrlNotifySink"), std::ptr::null());
            if sink.is_null() || view.is_null() { break; }
            let c = FindWindowExW(sink, null_mut(), windows_sys::core::w!("Button"), std::ptr::null());
            if !c.is_null() && IsWindowVisible(c) != 0 { buttons.push((c, GetWindowLongW(c, GWL_STYLE) & 0xF == BS_DEFPUSHBUTTON)); }
        }
        match buttons.as_slice() { [(yes, false), (_, true)] => Some(*yes), _ => None }
    }
}
