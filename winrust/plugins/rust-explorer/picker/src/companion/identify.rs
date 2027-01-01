//! What a dialog of Windows' asks for, told by its controls and their ids. Words count only where nothing else does: an old
//! dialog says "Open" or "Save" on its button alone.
use super::{class, class_is, text_of};
use crate::{Mode, window::known_folder};
use std::path::{Component, Path, PathBuf, Prefix};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use windows_sys::{core::{GUID, PCWSTR, w}, Win32::{Foundation::*, System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree}, UI::{Input::KeyboardAndMouse::IsWindowEnabled, Shell::*, WindowsAndMessaging::*}}};

const NAME: i32 = 0x47C; // Open in both styles, Save in the old one
const FOLDER: i32 = 0x480;
const TYPES: i32 = 0x470;
const LOOK_IN: i32 = 0x471; // the old style's list of folders
/// Every control of the dialog's own, in either style; Help and "Open as read-only" with them.
const OWN: [i32; 17] = [IDOK, IDCANCEL, 0x40E, 0x410, 0x440, 0x441, 0x442, 0x443, 0x444, 0x445, 0x447, 0x460, 0x461, TYPES, LOOK_IN, NAME, 0x4A0];

#[derive(Clone, PartialEq)]
pub(super) struct Controls { pub(super) mode: Mode, pub(super) thread: u32, pub(super) name: HWND, pub(super) ok: HWND, pub(super) types: HWND, pub(super) labels: Vec<String> }

pub(super) struct Dialog { pub(super) controls: Controls, pub(super) kind: usize, pub(super) text: String, pub(super) folder: Option<PathBuf>, pub(super) title: String }

pub(super) enum Look { Ready(Dialog), NotYet, No }

unsafe fn child(parent: HWND, c: PCWSTR) -> HWND { unsafe { FindWindowExW(parent, null_mut(), c, null()) } }

unsafe fn children(parent: HWND) -> Vec<HWND> {
    let mut all = vec![];
    let mut c = unsafe { GetWindow(parent, GW_CHILD) };
    while !c.is_null() {
        all.push(c);
        c = unsafe { GetWindow(c, GW_HWNDNEXT) };
    }
    all
}

/// Meant to be seen; the dialog itself may not be on the screen yet.
unsafe fn on(h: HWND) -> bool { unsafe { GetWindowLongW(h, GWL_STYLE) as u32 & WS_VISIBLE != 0 } }

/// A choice the program added, like the encoding of a text: it would go unseen behind our dialog and still decide what is
/// written. A text or a button that only offers something else (Edge: "Upload from phone") decides nothing, and our dialog has
/// a way back to this one.
unsafe fn added_choice(h: HWND) -> bool {
    unsafe {
        children(h).into_iter().filter(|&c| on(c)).any(|c| {
            if OWN.contains(&GetDlgCtrlID(c)) || GetDlgCtrlID(c) == FOLDER { return false; }
            match class(c).as_str() {
                "#32770" => added_choice(c),
                "DUIViewWndClassName" | "WorkerW" | "ScrollBar" | "ToolbarWindow32" | "Static" => false,
                "Button" => !matches!(GetWindowLongW(c, GWL_STYLE) & BS_TYPEMASK, BS_PUSHBUTTON | BS_DEFPUSHBUTTON | BS_OWNERDRAW | BS_GROUPBOX),
                _ => true,
            }
        })
    }
}

/// The buttons of the old dialogs, which have the same controls for both.
fn old_mode(label: &str) -> Option<Mode> {
    let label = label.replace('&', "");
    // Japanese, Chinese and Korean put the letter in brackets at the end
    let label = label.split('(').next().unwrap_or_default().trim();
    match label {
        "Open" | "Открыть" | "Відкрити" | "Öffnen" | "Ouvrir" | "Abrir" | "Aç" | "Otevřít" | "開く" | "打开" | "開啟" | "열기" => Some(Mode::Open),
        "Save" | "Сохранить" | "Зберегти" | "Speichern" | "Enregistrer" | "Guardar" | "Salvar" | "Kaydet" | "Uložit" | "保存" | "儲存" | "저장" => Some(Mode::Save),
        _ => None,
    }
}

/// The mask in the brackets at the end of a file type; one without shows every file.
fn mask(label: &str) -> String {
    let spec = label.rsplit_once('(').and_then(|(_, s)| s.trim_end().strip_suffix(')')).unwrap_or(label).replace(',', ";");
    if spec.split(';').all(|m| m.trim() == "*" || m.trim().starts_with("*.")) { spec } else { "*.*".into() }
}

/// The folders the dialogs call by a name instead of a path, by the names they have in this Windows. Asked for once, while the
/// dialog is still being made: the shell takes a tenth of a second for the first answer.
pub(super) fn names() -> &'static [(String, PathBuf)] {
    static NAMES: OnceLock<Vec<(String, PathBuf)>> = OnceLock::new();
    NAMES.get_or_init(|| {
        // the user's own folder is shown under the user's full name, which only its shell item knows, and that needs COM
        unsafe { CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) };
        let all = [(FOLDERID_UsersFiles, FOLDERID_Profile), (FOLDERID_Desktop, FOLDERID_Desktop), (FOLDERID_Downloads, FOLDERID_Downloads), (FOLDERID_Documents, FOLDERID_Documents),
            (FOLDERID_Pictures, FOLDERID_Pictures), (FOLDERID_Music, FOLDERID_Music), (FOLDERID_Videos, FOLDERID_Videos)];
        all.iter().filter_map(|(item, path)| Some((shown_name(item), known_folder(path)?)))
            .flat_map(|(shown, path)| [shown, path.file_name().map(|n| n.to_string_lossy().into())].into_iter().flatten().map(move |n| (n.to_lowercase(), path.clone())).collect::<Vec<_>>())
            .collect()
    })
}

fn known(name: &str) -> Option<PathBuf> {
    let name = name.to_lowercase();
    names().iter().find(|(n, _)| *n == name).map(|(_, path)| path.clone())
}

fn shown_name(id: &GUID) -> Option<String> {
    unsafe {
        let (mut item, mut name) = (null_mut(), null_mut());
        if SHGetKnownFolderIDList(id, KF_FLAG_DONT_VERIFY as u32, null_mut(), &mut item) < 0 { return None; }
        let got = SHGetNameFromIDList(item, SIGDN_NORMALDISPLAY, &mut name);
        CoTaskMemFree(item as _);
        if got < 0 || name.is_null() { return None; }
        let n = (0..).take_while(|&i| *name.add(i) != 0).count();
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(name, n));
        CoTaskMemFree(name as _);
        Some(text)
    }
}

/// The folder in the address row, "Adresse: C:\Daten" or "Adresse: Dokumente". None: a place that is no folder.
fn directory(address: &str) -> Option<PathBuf> {
    let place = address.split_once(": ").map_or(address, |(_, s)| s).trim();
    let path = Path::new(place);
    match path.components().next() {
        Some(Component::Prefix(p)) => return (path.is_absolute() && matches!(p.kind(), Prefix::Disk(_) | Prefix::UNC(..))).then(|| path.into()),
        Some(_) => {}
        None => return None,
    }
    known(place.rsplit('\\').next()?) // a library: Bibliotheken\Dokumente
}

/// The old style's list, from its first line to the chosen one: up to a drive or a known folder the lines are a path.
fn from_list(lines: &[String]) -> Option<PathBuf> {
    let mut below = vec![];
    for line in lines.iter().rev() {
        let drive = line.rsplit_once('(').and_then(|(_, d)| d.strip_suffix(":)")).filter(|d| d.len() == 1).map(|d| PathBuf::from(format!("{d}:\\")));
        if let Some(mut path) = drive.or_else(|| known(line)) {
            path.extend(below.iter().rev());
            return path.is_dir().then_some(path);
        }
        below.push(line);
    }
    None
}

unsafe fn lines(combo: HWND, upto: usize) -> Option<Vec<String>> {
    (0..upto).map(|i| unsafe {
        let n = super::ask(combo, CB_GETLBTEXTLEN, i, 0)?;
        let mut b = vec![0u16; n.min(4096) + 1];
        if n > 4096 || super::ask(combo, CB_GETLBTEXT, i, b.as_mut_ptr() as _)? != n { return None; }
        Some(String::from_utf16_lossy(&b[..n]))
    }).collect()
}

/// The list of file types is a plain drop-down, the names typed before are not.
unsafe fn dropdown(c: HWND) -> bool { unsafe { GetWindowLongW(c, GWL_STYLE) as u32 & 3 == CBS_DROPDOWNLIST as u32 } }

pub(super) unsafe fn look(h: HWND) -> Look {
    unsafe {
        if !class_is(h, "#32770") { return Look::No; }
        match read(h) {
            Some(d) if d.controls.mode == Mode::Save && added_choice(h) => Look::No,
            Some(d) => Look::Ready(d),
            None => Look::NotYet,
        }
    }
}

unsafe fn read(h: HWND) -> Option<Dialog> {
    unsafe {
        let (ok, view, combo, folder) = (GetDlgItem(h, IDOK), child(h, w!("DUIViewWndClassName")), GetDlgItem(h, NAME), GetDlgItem(h, FOLDER));
        if !class_is(ok, "Button") || !class_is(GetDlgItem(h, IDCANCEL), "Button") || IsWindowEnabled(h) == 0 { return None; }
        let (mut name, mut types) = (null_mut(), GetDlgItem(h, TYPES));
        let mode = if view.is_null() {
            old_mode(&text_of(ok)?)?
        } else if !combo.is_null() {
            Mode::Open
        } else if class_is(folder, "Edit") {
            name = folder;
            Mode::Folder
        } else {
            for sink in children(child(view, w!("DirectUIHWND"))) {
                let c = child(sink, w!("ComboBox"));
                if c.is_null() || !on(sink) { continue; }
                let edit = child(c, w!("Edit"));
                if GetDlgCtrlID(edit) == 0x3E9 && name.is_null() { name = edit; } else if edit.is_null() && dropdown(c) && types.is_null() { types = c; }
            }
            Mode::Save
        };
        if name.is_null() { name = child(child(combo, w!("ComboBox")), w!("Edit")); }
        if name.is_null() || IsWindowEnabled(name) == 0 { return None; }
        // a program that names no types gets a dialog without their list
        let (labels, kind) = if mode == Mode::Folder || types.is_null() { (vec![], 0) } else {
            if !class_is(types, "ComboBox") { return None; }
            (lines(types, super::ask(types, CB_GETCOUNT, 0, 0)?.min(500))?, super::ask(types, CB_GETCURSEL, 0, 0)?)
        };
        // without types there is one row that shows everything, and nothing is chosen in their list (-1)
        let kind = if labels.is_empty() { 0 } else { kind };
        if !labels.is_empty() && kind >= labels.len() { return None; }
        let folder = if view.is_null() {
            let list = GetDlgItem(h, LOOK_IN);
            let at = super::ask(list, CB_GETCURSEL, 0, 0)?;
            if at > 500 { return None; } // nothing chosen yet
            from_list(&lines(list, at + 1)?)
        } else {
            let mut crumb = h;
            for c in [w!("WorkerW"), w!("ReBarWindow32"), w!("Address Band Root"), w!("msctls_progress32"), w!("Breadcrumb Parent"), w!("ToolbarWindow32")] {
                crumb = child(crumb, c);
                if crumb.is_null() { return None; }
            }
            directory(&text_of(crumb).filter(|s| !s.is_empty())?)
        };
        let controls = Controls { mode, thread: GetWindowThreadProcessId(h, null_mut()), name, ok, types, labels };
        Some(Dialog { controls, kind, text: text_of(name)?, folder, title: text_of(h)? })
    }
}

impl Controls {
    /// The file types with their masks for our dialog.
    pub(super) fn types(&self) -> Vec<(String, String)> {
        if self.labels.is_empty() { return vec![("*.*".into(), "*.*".into())]; }
        self.labels.iter().map(|l| (l.clone(), mask(l))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_a_path_or_a_known_folder_in_any_language() {
        assert!(!names().is_empty()); // starts COM
        let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
        assert_eq!(directory(&format!("Address: {}", profile.file_name().unwrap().to_string_lossy())), Some(profile.clone()));
        assert_eq!(directory(&format!("Adresse: {}", shown_name(&FOLDERID_UsersFiles).unwrap())), Some(profile), "the user's full name");
        for (id, says) in [(FOLDERID_Documents, "Adresse: "), (FOLDERID_Downloads, "Indirizzo: "), (FOLDERID_Pictures, "アドレス: ")] {
            assert_eq!(directory(&format!("{says}{}", shown_name(&id).unwrap())), known_folder(&id));
        }
        assert_eq!(directory("Address: Downloads"), directory("Address: DOWNLOADS"));
        assert_eq!(directory(r"Adresse: D:\Work"), Some(PathBuf::from(r"D:\Work")));
        assert_eq!(directory(r"Adresse: C:\"), Some(PathBuf::from(r"C:\")));
        assert_eq!(directory(r"Address: \\server\share\a"), Some(PathBuf::from(r"\\server\share\a")));
        assert_eq!(directory(&format!(r"Adresse: Bibliotheken\{}", shown_name(&FOLDERID_Documents).unwrap())), known_folder(&FOLDERID_Documents));
        for no in ["Address: This PC", "Adresse: Dieser PC", "Address: ..", "Address: D:foo", r"Address: \\?\C:\x", "Address: ", ""] { assert_eq!(directory(no), None, "{no}"); }
    }

    #[test]
    fn the_old_list_of_folders_is_a_path_from_its_drive_on() {
        let windows = PathBuf::from(std::env::var_os("SystemRoot").unwrap());
        let drive = windows.to_string_lossy()[..1].to_string();
        let list = |last: &str| ["Zuletzt verwendet".into(), "Desktop".into(), "Dieser PC".into(), format!("System ({drive}:)"), last.into(), "System32".into()];
        assert_eq!(from_list(&list(windows.file_name().unwrap().to_str().unwrap())), Some(windows.join("System32")));
        assert_eq!(from_list(&list("no such folder")), None);
        assert_eq!(from_list(&["Zuletzt verwendet".into()]), None);
    }

    #[test]
    fn labels_of_old_dialogs() {
        for l in ["&Open", "Ö&ffnen", "開く(&O)", "打开(&O)"] { assert_eq!(old_mode(l), Some(Mode::Open), "{l}"); }
        for l in ["&Save", "&Speichern", "保存(&S)", "&Enregistrer"] { assert_eq!(old_mode(l), Some(Mode::Save), "{l}"); }
        for l in ["OK", "Save and open", "Drucken", ""] { assert_eq!(old_mode(l), None, "{l}"); }
    }

    #[test]
    fn masks_of_the_types() {
        assert_eq!(mask("Images (*.png;*.jpg)"), "*.png;*.jpg");
        assert_eq!(mask("Bilder (*.png, *.jpg)"), "*.png; *.jpg");
        assert_eq!(mask("*.srt"), "*.srt");
        for all in ["Alle Dateien (*.*)", "Alle Dateien", "PNG-Bild (.png)", "Text (UTF-8)"] { assert_eq!(mask(all), "*.*", "{all}"); }
    }
}
