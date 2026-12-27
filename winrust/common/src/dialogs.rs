//! Our file dialog in other programs (`rust-explorer/picker`): its switch in Settings, off until the user turns it on, and how
//! rs-shell keeps the process that does it running.
use crate::style;
use windows_sys::Win32::UI::WindowsAndMessaging::FindWindowW;
use windows_sys::core::{PCWSTR, w};

const FILE: &str = "dialogs.txt"; // in WinRust's data folder: 1 or 0
/// Arguments of rust-explorer.exe: wait for file dialogs, and stand in for one of them.
pub const LISTEN: &str = "--dialogs";
pub const ONE: &str = "--dialog";
/// The hidden window of the process that waits.
pub const CLASS: PCWSTR = w!("WinRustDialogs");

pub fn on() -> bool {
    style::data_dir().and_then(|d| std::fs::read_to_string(d.join(FILE)).ok()).is_some_and(|s| s.trim() == "1")
}

/// Turns it on or off: the process ends by the style's message, and rs-shell starts it within seconds.
pub fn turn(on: bool) -> std::io::Result<()> {
    let dir = style::data_dir().ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join(FILE), if on { "1" } else { "0" })?;
    style::broadcast();
    Ok(())
}

pub fn listening() -> bool { unsafe { !FindWindowW(CLASS, std::ptr::null()).is_null() } }
