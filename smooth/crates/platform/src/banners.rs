//! The banners of Windows, for as long as Smooth shows notifications itself: without this everything would be seen twice.
//! A notification still arrives, and is in every list. Beside each change stands what was there before, so it can be taken
//! back even if nothing else of Smooth is left.
use crate::util::{reg_bytes, reg_delete, reg_keys, reg_set_u32, reg_u32};
use windows::Win32::System::Registry::HKEY_CURRENT_USER as USER;

/// A key for every program that has ever sent something. A `\` in its name makes a key in a key.
pub const PROGRAMS: &str = r"Software\Microsoft\Windows\CurrentVersion\Notifications\Settings";
const SHOW: &str = "ShowBanner";
/// Ours: what `SHOW` was.
const WAS: &str = "SmoothBanner";
const ON: u32 = 1;
const NOTHING: u32 = 2;

/// Switch them off for every program there is (`true`), or put everything back as it was.
pub fn quiet(on: bool) {
    below(PROGRAMS, on);
}
fn below(path: &str, on: bool) {
    for name in reg_keys(USER, path) {
        let key = format!("{path}\\{name}");
        if on {
            silence(&key);
        } else {
            give_back(&key);
        }
        below(&key, on);
    }
}
fn silence(key: &str) {
    let show = reg_u32(USER, key, SHOW);
    // Off already, by us or by the user, or not a program at all.
    if show == Some(0) || show.is_none() && reg_bytes(USER, key, "LastNotificationAddedTime").is_none() {
        return;
    }
    // First what it was: whatever happens in between can be taken back.
    let was = if show.is_some() { ON } else { NOTHING };
    if reg_u32(USER, key, WAS).is_some() || reg_set_u32(USER, key, WAS, was).is_ok() {
        let _ = reg_set_u32(USER, key, SHOW, 0);
    }
}
fn give_back(key: &str) {
    let Some(was) = reg_u32(USER, key, WAS) else { return };
    // If it is on by now, somebody else has seen to it.
    if reg_u32(USER, key, SHOW) == Some(0) {
        if was == NOTHING {
            reg_delete(USER, key, SHOW);
        } else if reg_set_u32(USER, key, SHOW, 1).is_err() {
            return;
        }
    }
    reg_delete(USER, key, WAS);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn everything_goes_back_to_what_it_was() {
        let root = format!(r"Software\SmoothTestBanners{}", std::process::id());
        let key = |n: &str| format!("{root}\\{n}");
        let sent = |n: &str| reg_set_u32(USER, &key(n), "LastNotificationAddedTime", 7).unwrap();
        let see = |n: &str| (reg_u32(USER, &key(n), SHOW), reg_u32(USER, &key(n), WAS));
        let nested = r"{1AC1}\Shell\v1.0\shell.exe";
        for n in ["New", "On", "Off", nested] {
            sent(n);
        }
        reg_set_u32(USER, &key("On"), SHOW, 1).unwrap();
        reg_set_u32(USER, &key("Off"), SHOW, 0).unwrap();
        reg_set_u32(USER, &key("Never"), "Enabled", 0).unwrap();

        // Twice, as every change of ours is reported as well.
        for _ in 0..2 {
            below(&root, true);
            assert_eq!([see("New"), see("On"), see(nested)], [(Some(0), Some(NOTHING)), (Some(0), Some(ON)), (Some(0), Some(NOTHING))]);
            // The user's own choice, one that has never sent anything, and a key that only holds others.
            assert_eq!([see("Off"), see("Never"), see("{1AC1}")], [(Some(0), None), (None, None), (None, None)]);
        }
        // One that comes later, and one that was switched on in the settings of Windows.
        sent("Late");
        reg_set_u32(USER, &key("New"), SHOW, 1).unwrap();
        below(&root, true);
        assert_eq!([see("Late"), see("New")], [(Some(0), Some(NOTHING)); 2]);

        // As if it had been stopped halfway through a change.
        sent("Half");
        reg_set_u32(USER, &key("Half"), WAS, NOTHING).unwrap();
        for _ in 0..2 {
            below(&root, false);
            assert_eq!([see("New"), see("On"), see("Off"), see("Late"), see("Half"), see(nested)], [(None, None), (Some(1), None), (Some(0), None), (None, None), (None, None), (None, None)]);
        }
        crate::util::reg_delete_tree(USER, &root);
        assert!(reg_keys(USER, &root).is_empty());
    }
}
