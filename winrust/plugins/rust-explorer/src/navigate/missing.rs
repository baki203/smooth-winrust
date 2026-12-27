//! A folder that cannot be opened: the user learns why. One that is gone makes way for the nearest folder above it.
use super::*;

/// Why the rows of a folder did not come.
pub(crate) struct Missing { pub(super) gone: bool, why: String }

/// Asked after the reading failed; for a slow disk away from the UI thread, like the reading itself.
pub(crate) fn why(dir: &Path) -> Missing {
    if let Some((archive, inner)) = zipx::split_zip(dir) {
        return Missing { gone: false, why: zipx::list_dir(&archive, &inner).err().unwrap_or_default() };
    }
    match crate::exact::read_dir(dir) {
        Err(e) => Missing { gone: e.kind() == std::io::ErrorKind::NotFound, why: plain(&e.to_string()) },
        Ok(_) => Missing { gone: false, why: String::new() }, // it is back
    }
}

/// `dir` itself is not there (or its drive); a folder that only refuses to be read is.
pub(crate) fn is_gone(dir: &Path) -> bool { crate::exact::symlink_metadata(dir).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound) }

/// Windows' sentence without Rust's "(os error 5)".
fn plain(e: &str) -> String { e.split(" (os error").next().unwrap_or(e).to_string() }

/// "„X“ konnte nicht geöffnet werden", the reason and the whole path.
pub(crate) fn cannot_open(h: HWND, dir: &Path, m: &Missing) {
    warn(h, &format!("{}\n\n{}\n{}", open_failed_text(Path::new(&label(&dir.to_path_buf()))), m.why, dir.display()));
}

pub(crate) fn open_failed_text(p: &Path) -> String {
    tf!("Не удалось открыть «{}»", "Couldn't open \u{201C}{}\u{201D}", ja: "「{}」を開けませんでした", pt: "Não foi possível abrir \u{201C}{}\u{201D}", zh: "无法打开「{}」", es: "No se pudo abrir «{}»", de: "„{}“ konnte nicht geöffnet werden", fr: "Impossible d’ouvrir « {} »", tr: "\u{201C}{}\u{201D} açılamadı", tw: "無法開啟「{}」", uk: "Не вдалося відкрити «{}»", p.to_string_lossy())
}

/// The nearest folder above `dir` that is there: its drive at last, or This PC when that is gone too.
pub(crate) fn nearest_above(dir: &Path) -> PathBuf {
    let mut at = dir.to_path_buf();
    while let Some(up) = up_target(&at) {
        if this_pc(&up) || unc_server(&up).is_some() || crate::exact::is_dir(&up) { return up; }
        at = up;
    }
    THIS_PC.into()
}

/// Tab `i` did not open its folder. Gone: the tab shows what is left above it. Else the user learns why. True: it shows something.
pub(super) fn tab_missing(h: HWND, i: usize, dir: &Path) -> bool {
    if !is_gone(dir) {
        cannot_open(h, dir, &why(dir));
        return false;
    }
    let up = nearest_above(dir);
    ST.with_borrow_mut(|st| st.tabs[i].set_dir(up.clone()));
    load(h, up.clone());
    cur_dir() == up
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_that_is_gone_leads_to_the_nearest_one_above() {
        let d = env::temp_dir().join(format!("rx-missing-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        assert_eq!(nearest_above(&d.join(r"x\y\z")), d);
        assert_eq!(nearest_above(&d), d.parent().unwrap());
        assert!(why(&d.join("x")).gone && !why(&d).gone);
        fs::write(d.join("a.zip"), "no archive").unwrap();
        let m = why(&d.join("a.zip"));
        assert!(!m.gone && !m.why.is_empty());
        fs::remove_dir_all(&d).unwrap();
        assert_eq!(plain("Zugriff verweigert (os error 5)"), "Zugriff verweigert");
    }
}
