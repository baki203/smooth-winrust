//! The programs of WinRust that stand in for parts of Windows. Where one is installed, Smooth shows and starts it, and the part
//! of Windows it replaces is not offered any more.
use std::path::PathBuf;

/// The folder below Program Files, as ids of apps spell it.
const PROGRAM_FILES: &str = "{6D809377-6AF0-444B-8957-A3773F02200E}";

const FILES: &str = r"rust-explorer\rust-explorer.exe";
const SETTINGS: &str = r"rust-settings\rust-settings.exe";
const TASKS: &str = r"rtaskmgr\rtaskmgr-win32.exe";
const TOOLS: &str = r"wintools\wintools.exe";

/// A program, and what of Windows it replaces: the start of an app's id, or the end of the program behind it.
const PARTS: [(&str, &[&str]); 4] =
    [(FILES, &["Microsoft.Windows.Explorer"]), (SETTINGS, &["windows.immersivecontrolpanel_"]), (TASKS, &[r"\system32\taskmgr.exe"]), (r"photoview\photoview.exe", &["Microsoft.Windows.Photos_"])];
/// The tools share one program. Their windows, and so their apps, are called `WinRust.` and the name of the tool.
const EACH: [(&str, &str); 4] = [("notepad", "Microsoft.WindowsNotepad_"), ("calc", "Microsoft.WindowsCalculator_"), ("player", "Microsoft.Windows.MediaPlayer32"), ("regedit", r"\regedit.exe")];
const TOOL: &str = "WinRust.";

fn installed(part: &str) -> Option<PathBuf> {
    // Written there by an administrator only, so nobody else can put a program in its place.
    let exe = PathBuf::from(std::env::var_os("ProgramFiles")?).join(part);
    exe.is_file().then_some(exe)
}

fn is(id: &str, target: &str, what: &str) -> bool {
    let starts = |s: &str| s.get(..what.len()).is_some_and(|p| p.eq_ignore_ascii_case(what));
    let ends = |s: &str| s.len() >= what.len() && s.get(s.len() - what.len()..).is_some_and(|p| p.eq_ignore_ascii_case(what));
    if what.starts_with('\\') {
        ends(target) || ends(id)
    } else {
        starts(id)
    }
}
/// The program that replaces an app, and the id of the app that it is.
fn part_for(id: &str, target: &str) -> Option<(&'static str, String)> {
    if let Some((part, _)) = PARTS.iter().find(|(_, of)| of.iter().any(|w| is(id, target, w))) {
        return Some((part, format!("{PROGRAM_FILES}\\{part}")));
    }
    EACH.iter().find(|(_, of)| is(id, target, of)).map(|(tool, _)| (TOOLS, format!("{TOOL}{tool}")))
}

/// Whether something installed stands in for this app of Windows.
pub fn replaced(id: &str, target: &str) -> bool {
    part_for(id, target).is_some_and(|p| installed(p.0).is_some())
}
/// The id of the app that stands in for a pinned one.
pub fn stand_in(id: &str, target: &str) -> Option<String> {
    let (part, own) = part_for(id, target)?;
    installed(part).map(|_| own)
}

/// The tools in the Start menu: id, name and shortcut. Windows lists shortcuts to one program under names of its own making.
pub fn tools() -> Vec<(String, String, String)> {
    let Some(exe) = installed(TOOLS) else { return vec![] };
    let Some(menu) = std::env::var_os("ProgramData").map(|d| PathBuf::from(d).join(r"Microsoft\Windows\Start Menu\Programs")) else { return vec![] };
    let files = std::fs::read_dir(menu).into_iter().flatten().flatten().map(|f| f.path());
    let links = files.filter(|f| f.extension().is_some_and(|e| e == "lnk") && f.file_stem().is_some_and(|n| n.to_string_lossy().starts_with("WinRust ")));
    links
        .filter_map(|f| {
            let path = f.to_string_lossy().into_owned();
            let (target, tool) = crate::apps::link(&path)?;
            (target.eq_ignore_ascii_case(&exe.to_string_lossy()) && !tool.is_empty()).then(|| (format!("{TOOL}{tool}"), crate::util::file_stem(&path), path))
        })
        .collect()
}
/// The shortcut behind the id of a tool.
pub fn shortcut(id: &str) -> Option<String> {
    id.starts_with(TOOL).then(tools)?.into_iter().find(|t| t.0 == id).map(|t| t.2)
}

/// The page of WinRust's settings for an `ms-settings:` address. `None`: it has no such page, and Windows has to show its own.
fn page(address: &str) -> Option<&str> {
    const KNOWN: [&str; 21] = [
        "",
        "display",
        "nightlight",
        "sound",
        "bluetooth",
        "network",
        "network-wifi",
        "network-status",
        "personalization",
        "personalization-background",
        "personalization-colors",
        "appsfeatures",
        "defaultapps",
        "windowsupdate",
        "powersleep",
        "storagesense",
        "about",
        "batterysaver",
        "network-vpn",
        "network-proxy",
        "themes",
    ];
    let page = address.strip_prefix("ms-settings:")?;
    KNOWN.contains(&page).then_some(address)
}

/// What to start instead of `target`: a program and its arguments.
pub fn instead_of(target: &str) -> Option<(String, String)> {
    if target == "ms-settings:startupapps" {
        // Its task manager answers to the name of the one of Windows, and has that page.
        return installed(TASKS).map(|_| ("taskmgr.exe".into(), "/0 /startup".into()));
    }
    let (part, args) = if let Some(p) = page(target) {
        (SETTINGS, p)
    } else if target == "ms-screenclip:" {
        (r"topbar\topbar.exe", "--clip")
    } else {
        return None;
    };
    installed(part).map(|exe| (exe.to_string_lossy().into_owned(), args.into()))
}
/// The file manager that shows a file in its folder.
pub fn files() -> Option<String> {
    installed(FILES).map(|exe| exe.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parts_of_windows_are_told_from_other_apps() {
        let part = |id, target| part_for(id, target).map(|p| p.0);
        assert_eq!(part("Microsoft.Windows.Explorer", ""), Some(FILES));
        assert_eq!(part("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", ""), Some(SETTINGS));
        assert_eq!(part("Microsoft.AutoGenerated.{5F445B32}", r"C:\Windows\System32\Taskmgr.exe"), Some(TASKS));
        assert_eq!(part_for(r"{F38BF404-1D43-42F2-9305-67DE0B28FC23}\regedit.exe", ""), Some((TOOLS, "WinRust.regedit".into())));
        assert_eq!(part_for("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", ""), Some((TOOLS, "WinRust.notepad".into())));
        for (id, target) in [("Brave", r"C:\Program Files\Brave\brave.exe"), (r"{6D80}\rust-explorer\rust-explorer.exe", r"C:\Program Files\rust-explorer\rust-explorer.exe"), ("", "")] {
            assert_eq!(part_for(id, target), None, "{id}");
        }
    }
    #[test]
    fn only_pages_that_exist_leave_the_settings_of_windows() {
        assert_eq!(page("ms-settings:sound"), Some("ms-settings:sound"));
        assert_eq!(page("ms-settings:"), Some("ms-settings:"));
        assert_eq!(page("ms-settings:printers"), None);
        assert_eq!(page("https://example.com"), None);
        assert!(instead_of(r"C:\Users").is_none());
    }
}
