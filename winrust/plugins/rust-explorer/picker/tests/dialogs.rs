//! Saves real files through our dialog in place of Windows' own, on a private desktop: the new dialog and the old one, with
//! programs that ask before they replace a file and ones that do not.
use std::{fs, path::{Path, PathBuf}, ptr::{null, null_mut}, thread, time::{Duration, Instant}};
use windows_sys::{core::w, Win32::{Foundation::*, System::{StationsAndDesktops::*, Threading::*}, UI::{Controls::Dialogs::*, Input::KeyboardAndMouse::{VK_RETURN, VK_RIGHT}, WindowsAndMessaging::*}}};

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

unsafe extern "system" fn hook(_: HWND, _: u32, _: WPARAM, _: LPARAM) -> usize { 0 }

/// Adds a control of the program's own to its dialog, as Edge does with a button.
unsafe fn add(h: HWND, m: u32, style: i32) -> usize {
    if m == WM_INITDIALOG {
        unsafe { CreateWindowExW(0, w!("BUTTON"), w!("Extra"), WS_CHILD | WS_VISIBLE | style as u32, 5, 5, 60, 20, GetParent(h), null_mut(), null_mut(), null()) };
    }
    0
}
unsafe extern "system" fn with_button(h: HWND, m: u32, _: WPARAM, _: LPARAM) -> usize { unsafe { add(h, m, BS_PUSHBUTTON) } }
unsafe extern "system" fn with_box(h: HWND, m: u32, _: WPARAM, _: LPARAM) -> usize { unsafe { add(h, m, BS_AUTOCHECKBOX) } }

/// A program that opens a file and names no types; `hook` adds something to its dialog.
unsafe fn open(dir: &Path, hook: LPOFNHOOKPROC, save: bool) -> Option<PathBuf> {
    let (dir, mut file) = (wide(dir.to_str().unwrap()), vec![0u16; 1024]);
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32, lpstrFile: file.as_mut_ptr(), nMaxFile: 1024, lpstrInitialDir: dir.as_ptr(),
        Flags: OFN_EXPLORER | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | if hook.is_some() { OFN_ENABLEHOOK } else { 0 }, lpfnHook: hook, ..Default::default()
    };
    if unsafe { if save { GetSaveFileNameW(&mut o) } else { GetOpenFileNameW(&mut o) } } == 0 { return None; }
    Some(PathBuf::from(String::from_utf16_lossy(&file[..file.iter().position(|&c| c == 0).unwrap()])))
}

/// A program that saves "new" where the dialog says; also gives the file type chosen.
unsafe fn save_as(dir: &Path, name: &str, flags: u32) -> Option<(PathBuf, u32)> { unsafe { save_for(null_mut(), dir, name, flags) } }

unsafe fn save_for(owner: HWND, dir: &Path, name: &str, flags: u32) -> Option<(PathBuf, u32)> {
    let (dir, filter, mut file) = (wide(dir.to_str().unwrap()), wide("Text (*.txt)\0*.txt\0Bilder (*.png)\0*.png\0"), vec![0u16; 1024]);
    file[..name.len()].copy_from_slice(&wide(name)[..name.len()]);
    let mut o = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32, hwndOwner: owner, lpstrFilter: filter.as_ptr(), nFilterIndex: 1, lpstrFile: file.as_mut_ptr(), nMaxFile: 1024,
        lpstrInitialDir: dir.as_ptr(), lpstrDefExt: w!("txt"), Flags: OFN_EXPLORER | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | flags,
        lpfnHook: if flags & OFN_ENABLEHOOK != 0 { Some(hook) } else { None }, ..Default::default()
    };
    if unsafe { GetSaveFileNameW(&mut o) } == 0 { return None; }
    let path = PathBuf::from(String::from_utf16_lossy(&file[..file.iter().position(|&c| c == 0).unwrap()]));
    fs::write(&path, "new").unwrap();
    Some((path, o.nFilterIndex))
}

fn wait(class: windows_sys::core::PCWSTR) -> HWND {
    let start = Instant::now();
    loop {
        let h = unsafe { FindWindowW(class, null()) };
        if !h.is_null() && unsafe { IsWindowVisible(h) } != 0 { return h; }
        assert!(start.elapsed().as_secs() < 10, "no window of ours");
        thread::sleep(Duration::from_millis(5));
    }
}

/// Our dialog once its list is there.
fn ours() -> HWND {
    let h = wait(w!("WinRust.OpenPicker"));
    while unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(GetDlgItem(h, 1003)) } == 0 { thread::sleep(Duration::from_millis(5)); }
    thread::sleep(Duration::from_millis(100));
    h
}

fn press(h: HWND, id: i32) { unsafe { PostMessageW(h, WM_COMMAND, id as _, 0) }; }

/// "No" has the keyboard in the question.
fn answer(yes: bool) {
    let h = wait(w!("WinRustGlassAsk"));
    unsafe {
        if yes { PostMessageW(h, WM_KEYDOWN, VK_RIGHT as _, 0); }
        PostMessageW(h, WM_KEYDOWN, VK_RETURN as _, 0);
        while IsWindow(h) != 0 { thread::sleep(Duration::from_millis(5)); }
    }
}

#[test]
#[ignore = "creates an isolated Windows desktop"]
fn saves_through_ours_and_never_replaces_unasked() {
    let root = std::env::temp_dir().join(format!("winrust-dialogs-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    unsafe {
        std::env::set_var("WINRUST_STYLE", "glass"); // the question is a window of ours
        let name = format!("WinRustDialogs{}", std::process::id());
        let desk = CreateDesktopW(wide(&name).as_ptr(), null(), null(), 0, GENERIC_ALL, null());
        assert!(!desk.is_null());
        let saved = GetThreadDesktop(GetCurrentThreadId());
        assert_ne!(SetThreadDesktop(desk), 0);
        let (mut on, mut p) = (wide(&name), PROCESS_INFORMATION::default());
        let si = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, lpDesktop: on.as_mut_ptr(), ..Default::default() };
        assert_ne!(CreateProcessW(wide(env!("CARGO_BIN_EXE_winrust-picker")).as_ptr(), null_mut(), null(), null(), 0, 0, null(), null(), &si, &mut p), 0);
        while FindWindowW(w!("WinRustDialogs"), null()).is_null() { thread::sleep(Duration::from_millis(10)); }
        thread::sleep(Duration::from_millis(200));
        let desk = desk as isize;
        let drive = |steps: fn()| thread::spawn(move || {
            assert_ne!(SetThreadDesktop(desk as _), 0);
            steps();
        });
        for (i, flags) in [0, OFN_OVERWRITEPROMPT, OFN_ENABLEHOOK, OFN_ENABLEHOOK | OFN_OVERWRITEPROMPT].into_iter().enumerate() {
            let free = format!("frei{i}.txt");
            let t = drive(|| press(ours(), IDOK));
            assert_eq!(save_as(&root, &free, flags), Some((root.join(&free), 1)), "a free name, {i}");
            t.join().unwrap();

            let t = drive(|| {
                let h = ours();
                SendDlgItemMessageW(h, 1005, CB_SETCURSEL, 1, 0);
                PostMessageW(h, WM_COMMAND, 1005 | (CBN_SELCHANGE as usize) << 16, 0);
                press(h, IDOK);
            });
            assert_eq!(save_as(&root, &free, flags), Some((root.join(format!("frei{i}.png")), 2)), "the other type, {i}");
            t.join().unwrap();

            let old = root.join(format!("alt{i}.txt"));
            fs::write(&old, "old").unwrap();
            let t = drive(|| {
                let h = ours();
                press(h, IDOK);
                answer(false);
                press(h, IDCANCEL);
            });
            // without its ending: the program would add it and meet the old file
            assert_eq!(save_as(&root, &format!("alt{i}"), flags), None, "{i}");
            t.join().unwrap();
            assert_eq!(fs::read_to_string(&old).unwrap(), "old", "{i}");

            // one answer is enough, whether the program asks as well or not
            let t = drive(|| {
                press(ours(), IDOK);
                answer(true);
            });
            assert_eq!(save_as(&root, &format!("alt{i}.txt"), flags), Some((old.clone(), 1)), "{i}");
            t.join().unwrap();
            assert_eq!(fs::read_to_string(&old).unwrap(), "new", "{i}");
        }
        // programs that name no types, and ones that add something of their own to the dialog
        fs::write(root.join("nur.txt"), "x").unwrap();
        let pick = || {
            let h = ours();
            SendDlgItemMessageW(h, 1004, WM_SETTEXT, 0, w!("nur.txt") as _);
            press(h, IDOK);
            let start = Instant::now();
            while IsWindow(h) != 0 { assert!(start.elapsed().as_secs() < 10); thread::sleep(Duration::from_millis(5)); }
            // the program must have its answer now: a dialog of Windows' left standing would wait for ever
            thread::sleep(Duration::from_secs(3));
            let left = FindWindowW(w!("#32770"), null());
            if !left.is_null() { PostMessageW(left, WM_COMMAND, IDCANCEL as _, 0); }
        };
        for (what, hook) in [("no types", None), ("a button", Some(with_button as _)), ("a box to tick", Some(with_box as _))] {
            let t = drive(pick);
            assert_eq!(open(&root, hook, false), Some(root.join("nur.txt")), "opening, {what}");
            t.join().unwrap();
        }
        let t = drive(|| press(ours(), IDCANCEL));
        assert_eq!(open(&root, Some(with_button), true), None, "saving, a button");
        t.join().unwrap();
        // what is ticked there decides what is written: that stays Windows' own
        let t = drive(|| {
            let start = Instant::now();
            loop {
                let h = FindWindowW(w!("#32770"), null());
                let mut alpha = 0;
                let clear = GetLayeredWindowAttributes(h, null_mut(), &mut alpha, null_mut()) != 0 && alpha == 0;
                if !h.is_null() && IsWindowVisible(h) != 0 && !clear && start.elapsed().as_millis() > 1500 {
                    assert!(FindWindowW(w!("WinRust.OpenPicker"), null()).is_null());
                    PostMessageW(h, WM_COMMAND, IDCANCEL as _, 0);
                    break;
                }
                assert!(start.elapsed().as_secs() < 10);
                thread::sleep(Duration::from_millis(20));
            }
        });
        assert_eq!(open(&root, Some(with_box), true), None, "saving, a box to tick");
        t.join().unwrap();
        // a window put before our dialog must not bury it: its program takes no input meanwhile and would seem to hang
        let owner = CreateWindowExW(0, w!("STATIC"), w!("WinRustDialogOwner"), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 0, 0, 1600, 900, null_mut(), null_mut(), null_mut(), null());
        let t = drive(|| {
            let (h, owner) = (ours(), FindWindowW(w!("STATIC"), w!("WinRustDialogOwner")));
            let soon = |what: &str, f: &dyn Fn() -> bool| {
                let start = Instant::now();
                while !f() { assert!(start.elapsed().as_secs() < 3, "{what}"); thread::sleep(Duration::from_millis(20)); }
            };
            let before = || { let mut at = h; while !at.is_null() && at != owner { at = GetWindow(at, GW_HWNDNEXT); } at == owner };
            assert!(!owner.is_null());
            soon("before its owner", &before);
            SetWindowPos(owner, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            soon("before its owner again", &before);
            ShowWindowAsync(owner, SW_MINIMIZE);
            soon("gone with its owner", &|| IsWindowVisible(h) == 0);
            ShowWindowAsync(owner, SW_RESTORE);
            soon("back with its owner", &|| IsWindowVisible(h) != 0 && before());
            press(h, IDCANCEL);
        });
        assert_eq!(save_for(owner, &root, "davor.txt", 0), None);
        t.join().unwrap();
        DestroyWindow(owner);
        PostMessageW(FindWindowW(w!("WinRustDialogs"), null()), WM_CLOSE, 0, 0);
        assert_eq!(WaitForSingleObject(p.hProcess, 5000), WAIT_OBJECT_0, "ends when it is told to");
        CloseHandle(p.hThread);
        CloseHandle(p.hProcess);
        SetThreadDesktop(saved);
        CloseDesktop(desk as _);
    }
    fs::remove_dir_all(root).unwrap();
}
