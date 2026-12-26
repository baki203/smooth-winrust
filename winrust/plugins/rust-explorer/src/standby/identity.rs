//! Whether the waiting window is the one this start would have made: same program, same user, same settings.
use super::super::*;
use std::ffi::OsString;

/// The program file (an update puts another one in its place), the user and the folders the settings come from.
pub(crate) fn who() -> Option<String> {
    let exe = env::current_exe().ok()?;
    let m = fs::metadata(&exe).ok()?;
    let mut who = format!("{}|{}|{}|{}", exe.to_string_lossy().to_lowercase(), m.len(), m.last_write_time(), user()?);
    for v in ["APPDATA", "LOCALAPPDATA", "ProgramData", "WINRUST_STYLE", "WINRUST_GLASS", "WINRUST_GLASS_BACK"] {
        who.push('|');
        who.push_str(&env::var_os(v).unwrap_or_default().to_string_lossy());
    }
    Some(who)
}

/// The SID of the user this process runs as, in hex: `runas /env` starts another user's process with our variables.
fn user() -> Option<String> {
    use windows_sys::Win32::{Security::{GetLengthSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser}, System::Threading::{GetCurrentProcess, OpenProcessToken}};
    unsafe {
        let (mut token, mut buf, mut n) = (ptr::null_mut(), [0u64; 16], 0u32); // TOKEN_USER and the longest SID: 84 bytes
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 { return None; }
        let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), size_of_val(&buf) as u32, &mut n) != 0;
        CloseHandle(token);
        if !ok { return None; }
        let sid = (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid;
        let bytes = std::slice::from_raw_parts(sid.cast::<u8>(), GetLengthSid(sid) as usize);
        Some(bytes.iter().map(|b| format!("{b:02x}")).collect())
    }
}

/// The files that decide how a folder window looks, with their sizes and times.
#[derive(PartialEq, Eq)]
pub(crate) struct Settings { files: Vec<(OsString, u64, u64)>, single_click: bool, see_through: bool }

pub(crate) fn settings() -> Settings {
    let own = place_file().parent().map(Path::to_path_buf);
    let marks = icons_marker().parent().map(Path::to_path_buf);
    let dirs: [(Option<PathBuf>, fn(&str) -> bool); 3] = [(winrust_common::style::data_dir(), shared), (own, of_window), (marks, of_view)];
    let mut files: Vec<_> = dirs.into_iter().filter_map(|(d, wanted)| Some((fs::read_dir(d?).ok()?, wanted)))
        .flat_map(|(entries, wanted)| entries.flatten().filter(move |e| wanted(&e.file_name().to_string_lossy())))
        .filter_map(|e| { let m = e.metadata().ok()?; Some((e.path().into_os_string(), m.len(), m.last_write_time())) }).collect();
    files.sort();
    Settings { files, single_click: single_click(), see_through: winrust_common::glass::see_through() }
}

/// %ProgramData%\WinRust: all but the note of the last update check.
fn shared(name: &str) -> bool { !name.starts_with("update-") }
/// %APPDATA%\rust-explorer: all but what every window writes and every new folder reads again.
fn of_window(name: &str) -> bool { !["window.", "folders.", "desktop-"].iter().any(|p| name.starts_with(p)) }
/// %APPDATA%\WinRust, which other programs use too.
fn of_view(name: &str) -> bool { name.starts_with("folder-") }

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;

    #[test]
    fn what_changes_all_the_time_does_not_make_a_window_stale() {
        let f = |v: &OsStr| of_window(&v.to_string_lossy());
        for name in [place_file(), place_file().with_file_name("folders.txt"), place_file().with_file_name("folders.12.tmp"), place_file().with_file_name("desktop-icons.txt")] {
            assert!(!f(name.file_name().unwrap()), "{}", name.display());
        }
        for name in [nav_file(), show_hidden_marker(), single_marker(), group_marker()] { assert!(f(name.file_name().unwrap()), "{}", name.display()); }
        for name in [thumbs_marker(), thumb_size_file(), compact_marker()] { assert!(of_view(&name.file_name().unwrap().to_string_lossy()), "{}", name.display()); }
        assert!(shared("style.txt") && shared("lang.txt") && !shared("update-state.txt"));
    }

    #[test]
    fn the_same_process_is_the_same_user_and_program() {
        let me = who().unwrap();
        assert_eq!(who().as_deref(), Some(me.as_str()));
        assert!(!me.contains('\0') && user().unwrap().starts_with("01"), "a SID starts with its revision");
    }
}
