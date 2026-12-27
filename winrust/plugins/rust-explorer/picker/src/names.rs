//! File names and the masks of the file types: what a typed name becomes and which files it would replace.
use std::path::{Path, PathBuf};

/// The endings a mask names, without the dot; none for "everything".
fn endings(mask: &str) -> Vec<&str> {
    mask.split(';').filter_map(|m| m.trim().strip_prefix("*.")).filter(|e| !e.is_empty() && !e.contains('*')).collect()
}

fn ending(name: &str) -> Option<&str> { Path::new(name).extension().and_then(|e| e.to_str()) }

/// The name with the ending of its type, by Windows' rule: an ending that Windows knows stays, whatever the type.
pub(crate) fn complete(name: &str, mask: &str, known: impl Fn(&str) -> bool) -> String {
    let ends = endings(mask);
    match ends.first() {
        Some(first) if !super::listing::matches(name, mask) && !ending(name).is_some_and(known) => format!("{name}.{first}"),
        _ => name.into(),
    }
}

/// The name after another type was chosen: only an ending of the old type is exchanged.
pub(crate) fn switch(name: &str, old: &str, new: &str) -> String {
    let (Some(is), Some(first)) = (ending(name), endings(new).first().copied()) else { return name.into() };
    if !endings(old).iter().any(|e| e.eq_ignore_ascii_case(is)) || super::listing::matches(name, new) { return name.into(); }
    format!("{}.{first}", &name[..name.len() - is.len() - 1])
}

/// The file that saving as `path` would replace: that one, or one with an ending the program may still add.
pub(crate) fn victim(path: &Path, masks: &[String]) -> Option<PathBuf> {
    if path.is_file() { return Some(path.into()); }
    if ending(&path.to_string_lossy()).is_some_and(|e| masks.iter().any(|m| endings(m).iter().any(|o| o.eq_ignore_ascii_case(e)))) { return None; }
    masks.iter().flat_map(|m| endings(m)).map(|e| PathBuf::from(format!("{}.{e}", path.display()))).find(|p| p.is_file())
}

/// No other file has this name with one more ending, so a question about replacing can only mean this one.
pub(crate) fn alone(path: &Path) -> bool {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str())) else { return false };
    let longer = format!("{}.", name.to_lowercase());
    std::fs::read_dir(dir).is_ok_and(|mut all| all.all(|e| e.is_ok_and(|e| !e.file_name().to_string_lossy().to_lowercase().starts_with(&longer))))
}

/// Several names in one field, as Windows writes them: "a.txt" "b.txt". One name stays as typed.
pub(crate) fn split(value: &str) -> Vec<&str> {
    let value = value.trim();
    if !value.contains("\" ") { return vec![value.trim_matches('"')]; }
    value.split('"').map(str::trim).filter(|s| !s.is_empty()).collect()
}

pub(crate) fn join(names: &[String]) -> String {
    match names { [one] => one.clone(), _ => names.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(" ") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_gets_the_ending_of_its_type_once() {
        let known = |e: &str| e == "md";
        assert_eq!(complete("Brief", "*.txt", known), "Brief.txt");
        assert_eq!(complete("Brief.TXT", "*.txt", known), "Brief.TXT");
        assert_eq!(complete("Brief.md", "*.txt", known), "Brief.md");
        assert_eq!(complete("Rechnung 12.2026", "*.pdf;*.xps", known), "Rechnung 12.2026.pdf");
        assert_eq!(complete("README", "*.*", known), "README");
        assert_eq!(complete("README", "*", known), "README");
    }

    #[test]
    fn another_type_changes_only_its_own_ending() {
        assert_eq!(switch("a.b.txt", "*.txt", "*.png;*.jpg"), "a.b.png");
        assert_eq!(switch("a.jpg", "*.txt;*.jpg", "*.png;*.jpg"), "a.jpg");
        assert_eq!(switch("a.md", "*.txt", "*.png"), "a.md");
        assert_eq!(switch("a", "*.txt", "*.png"), "a");
        assert_eq!(switch("ä.txt", "*.txt", "*.*"), "ä.txt");
    }

    #[test]
    fn several_names_and_one() {
        assert_eq!(split("\"a b.txt\" \"c.txt\""), ["a b.txt", "c.txt"]);
        assert_eq!(split(" \"a b.txt\" "), ["a b.txt"]);
        assert_eq!(split("a b.txt"), ["a b.txt"]);
        assert_eq!(split(&join(&["x y".into(), "z".into()])), ["x y", "z"]);
    }

    #[test]
    fn finds_what_would_be_replaced() {
        let d = std::env::temp_dir().join(format!("winrust-names-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for n in ["a.txt", "b", "b.txt", "c.txt.png"] { std::fs::write(d.join(n), "x").unwrap(); }
        let masks = ["*.txt".to_string(), "*.*".to_string()];
        assert_eq!(victim(&d.join("a.txt"), &masks), Some(d.join("a.txt")));
        assert_eq!(victim(&d.join("a"), &masks), Some(d.join("a.txt")), "the program may add the ending");
        assert_eq!(victim(&d.join("c.txt"), &masks), None);
        assert!(alone(&d.join("a.txt")) && !alone(&d.join("b")) && !alone(&d.join("c.txt")) && !alone(&d.join("no").join("x")));
        std::fs::remove_dir_all(d).unwrap();
    }
}
