//! The places at the left: the user's folder, what is pinned in the file manager, and the drives.
use std::path::{Path, PathBuf};
use windows_sys::Win32::{Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives}, UI::Shell::*};
use winrust_common::t;

pub(crate) struct Place { pub(crate) path: PathBuf, pub(crate) label: String, pub(crate) glyph: &'static str }

/// More would never fit, and every one is a button.
pub(crate) const MOST: usize = 60;

pub(crate) fn home() -> PathBuf {
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\"))
}

fn known() -> Vec<Place> {
    [
        (&FOLDERID_Desktop, t!("Рабочий стол","Desktop",ja:"デスクトップ",pt:"Área de trabalho",zh:"桌面", es: "Escritorio",tw:"桌面", uk: "Робочий стіл"), "\u{e7f4}"),
        (&FOLDERID_Downloads, t!("Загрузки","Downloads",ja:"ダウンロード",pt:"Downloads",zh:"下载", es: "Descargas",tw:"下載", uk: "Завантаження"), "\u{e896}"),
        (&FOLDERID_Documents, t!("Документы","Documents",ja:"ドキュメント",pt:"Documentos",zh:"文档", es: "Documentos", de: "Dokumente",tw:"文件", uk: "Документи"), "\u{e8a5}"),
        (&FOLDERID_Pictures, t!("Изображения","Pictures",ja:"画像",pt:"Imagens",zh:"图片", es: "Imágenes", de: "Bilder",tw:"圖片", uk: "Зображення"), "\u{eb9f}"),
        (&FOLDERID_Music, t!("Музыка","Music",ja:"ミュージック",pt:"Música",zh:"音乐", es: "Música", de: "Musik",tw:"音樂", uk: "Музика"), "\u{e8d6}"),
        (&FOLDERID_Videos, t!("Видео","Videos",ja:"ビデオ",pt:"Vídeos",zh:"视频", es: "Vídeos",tw:"影片", uk: "Відео"), "\u{e714}"),
    ].into_iter().filter_map(|(id, label, glyph)| Some(Place { path: crate::window::known_folder(id)?, label: label.into(), glyph })).collect()
}

fn same(a: &Path, b: &Path) -> bool { a.as_os_str().to_string_lossy().trim_end_matches('\\').eq_ignore_ascii_case(b.as_os_str().to_string_lossy().trim_end_matches('\\')) }

/// The places for the file manager's list `pins` (`rust-explorer/src/pins.rs`): with its heading the list says it all, an
/// older one or none comes after the known folders.
fn from_pins(pins: &str, mut known: Vec<Place>) -> Vec<Place> {
    let mut lines = pins.trim_start_matches('\u{feff}').lines().map(str::trim).peekable();
    let whole = lines.peek().is_some_and(|l| l.starts_with("# WinRust Quick access"));
    let mut out = if whole { vec![] } else { known.drain(..known.len().min(4)).collect::<Vec<_>>() };
    for line in lines.filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let path = PathBuf::from(line);
        if !path.is_absolute() || out.iter().any(|p| same(&p.path, &path)) { continue; }
        if let Some(i) = known.iter().position(|k| same(&k.path, &path)) { out.push(known.remove(i)); continue; }
        let label = path.file_name().map_or_else(|| line.to_string(), |n| n.to_string_lossy().into_owned());
        out.push(Place { path, label, glyph: "\u{e718}" });
    }
    out
}

fn drives() -> Vec<Place> {
    let bits = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| bits >> i & 1 != 0).filter_map(|i| {
        let letter = (b'A' + i) as char;
        let root = format!("{letter}:\\");
        // 2 removable, 3 fixed, 4 network
        if !(2..=4).contains(&unsafe { GetDriveTypeW(crate::w(&root).as_ptr()) }) { return None; }
        let label = format!("{} {letter}:", t!("Диск","Drive",ja:"ドライブ",pt:"Unidade",zh:"驱动器", es: "Unidad", de: "Laufwerk",tw:"磁碟機", uk: "Диск"));
        Some(Place { path: root.into(), label, glyph: "\u{eda2}" })
    }).collect()
}

pub(crate) fn all() -> Vec<Place> {
    let pins = std::env::var_os("APPDATA").and_then(|a| std::fs::read_to_string(PathBuf::from(a).join(r"WinRust\rust-explorer-pins.txt")).ok()).unwrap_or_default();
    let start = Place { path: home(), label: t!("Главная","Home",ja:"ホーム",pt:"Início",zh:"主页", es: "Inicio", de: "Start",tw:"首頁", uk: "Головна").into(), glyph: "\u{e80f}" };
    let mut out: Vec<Place> = [start].into_iter().chain(from_pins(&pins, known())).chain(drives()).collect();
    out.truncate(MOST);
    out
}

/// Which place the folder `at` is.
pub(crate) fn find(all: &[Place], at: &Path) -> Option<usize> { all.iter().position(|p| same(&p.path, at)) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pins_of_the_file_manager_come_in_its_order() {
        let known = || ["Desktop", "Downloads", "Documents", "Pictures", "Music"].map(|n| Place { path: format!(r"C:\u\{n}").into(), label: format!("<{n}>"), glyph: "" }).into_iter().collect::<Vec<_>>();
        let labels = |pins: &str| from_pins(pins, known()).into_iter().map(|p| p.label).collect::<Vec<_>>();
        assert_eq!(labels(""), ["<Desktop>", "<Downloads>", "<Documents>", "<Pictures>"]);
        assert_eq!(labels("D:\\Projekte\r\nC:\\u\\downloads\r\n"), ["<Desktop>", "<Downloads>", "<Documents>", "<Pictures>", "Projekte"]);
        assert_eq!(labels("# WinRust Quick access v1\r\nC:\\u\\Music\r\nD:\\Mein Ordner\r\nrel\\ativ\r\nC:\\u\\Desktop\\\r\n"), ["<Music>", "Mein Ordner", "<Desktop>"]);
        assert_eq!(find(&from_pins("", known()), Path::new(r"c:\U\documents\")), Some(2));
    }
}
