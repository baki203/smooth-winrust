//! Enumeration runs off the dialog thread. The list asks only for rows it paints.
use std::{fs, io, os::windows::fs::MetadataExt, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicUsize, Ordering::Relaxed}, mpsc}};
use windows_sys::Win32::{Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM}, UI::{Shell::StrCmpLogicalW, WindowsAndMessaging::PostMessageW}};

use super::Mode;

pub struct Row {
    pub name: String,
    pub dir: bool,
    pub size: u64,
    wide: Vec<u16>,
}

pub fn filters(input: &str) -> Vec<(&str, &str)> {
    let mut parts = input.split(['|', '\0']);
    let mut out = Vec::new();
    while let (Some(name), Some(spec)) = (parts.next(), parts.next()) {
        if name.is_empty() || spec.is_empty() { break; }
        out.push((name, spec));
    }
    out
}

pub fn matches(name: &str, spec: &str) -> bool {
    spec.split(';').any(|mask| {
        let mask = mask.trim();
        matches!(mask, "*" | "*.*") || mask.strip_prefix("*.").is_some_and(|ext| {
            name.len().checked_sub(ext.len()+1).and_then(|i| name.get(i..)).is_some_and(|s| s.starts_with('.') && s[1..].eq_ignore_ascii_case(ext))
        }) || name.eq_ignore_ascii_case(mask)
    })
}

fn scan(path: &Path, stale: impl Fn() -> bool) -> io::Result<Vec<Row>> {
    let mut rows = Vec::new();
    for entry in fs::read_dir(path)? {
        if stale() { return Err(io::ErrorKind::Interrupted.into()); }
        let entry = entry?;
        let Ok(m) = entry.metadata() else { continue };
        if m.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0 { continue; }
        let Ok(name) = entry.file_name().into_string() else { continue };
        let wide = name.encode_utf16().chain(Some(0)).collect();
        rows.push(Row { name, wide, dir: m.file_attributes() & 16 != 0, size: m.len() });
    }
    rows.sort_unstable_by(|a,b| b.dir.cmp(&a.dir).then_with(|| unsafe { StrCmpLogicalW(a.wide.as_ptr(), b.wide.as_ptr()) }.cmp(&0)));
    Ok(rows)
}

pub enum Result {
    Folder(PathBuf, Vec<Row>),
    File(PathBuf),
    Replace(PathBuf, PathBuf), // the file to save and the one it would replace
    Failed,
}

pub struct Reader {
    generation: Arc<AtomicUsize>,
    send: mpsc::Sender<(usize, PathBuf, Option<Mode>)>,
    receive: mpsc::Receiver<(usize, Result)>,
}

impl Reader {
    pub fn new(window: isize, masks: Vec<String>) -> io::Result<Self> {
        let (send, rx) = mpsc::channel::<(usize, PathBuf, Option<Mode>)>();
        let (tx, receive) = mpsc::channel();
        let generation = Arc::new(AtomicUsize::new(0));
        let current = generation.clone();
        std::thread::Builder::new().spawn(move || {
            while let Ok((id, path, accept)) = rx.recv() {
                let stale = || current.load(Relaxed) != id;
                if stale() { continue; }
                let done = match accept {
                    Some(Mode::Open) => path.is_file(),
                    Some(Mode::Folder) => path.is_dir(),
                    Some(Mode::Save) => !path.is_dir() && path.is_absolute() && path.parent().is_some_and(Path::is_dir),
                    None => false,
                };
                let old = if done && accept == Some(Mode::Save) { super::names::victim(&path, &masks) } else { None };
                let result = if let Some(old) = old {
                    Result::Replace(path, old)
                } else if done {
                    Result::File(path)
                } else {
                    match scan(&path, stale) {
                        Ok(rows) => Result::Folder(path, rows),
                        Err(_) => Result::Failed,
                    }
                };
                if !stale() {
                    if tx.send((id, result)).is_err() { break; }
                    unsafe { PostMessageW(window as _, super::READY, 0, 0); }
                }
            }
        })?;
        Ok(Self { generation, send, receive })
    }

    /// Reads the folder `path`; with `accept`, a path that answers the dialog comes back as the answer instead.
    pub fn request(&self, path: PathBuf, accept: Option<Mode>) -> bool {
        let id = self.generation.fetch_add(1, Relaxed)+1;
        self.send.send((id, path, accept)).is_ok()
    }

    pub fn next(&self) -> Option<Result> {
        self.receive.try_iter().find_map(|(id, r)| (id == self.generation.load(Relaxed)).then_some(r))
    }
}

impl Drop for Reader {
    fn drop(&mut self) { self.generation.fetch_add(1, Relaxed); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_and_filter_pairs() {
        assert_eq!(filters("Images|*.jpg;*.png|All|*.*|"), filters("Images\0*.jpg;*.png\0All\0*.*\0\0"));
        assert!(matches("家.JPG", "*.jpeg; *.jpg"));
        assert!(!matches("invoice.pdf.exe", "*.pdf"));
        assert!(!matches("é", "*.txt"));
        assert!(matches("README", "*.*"));
        assert!(filters("invalid|").is_empty());
    }

    #[test]
    fn stale_and_failed_requests_do_not_publish_old_rows() {
        let r = Reader::new(0, vec![]).unwrap();
        for _ in 0..64 { assert!(r.request(std::env::temp_dir(), None)); }
        assert!(r.request(PathBuf::new(), None));
        let deadline = std::time::Instant::now()+std::time::Duration::from_secs(5);
        loop {
            if let Some(item) = r.next() { assert!(matches!(item, Result::Failed)); return; }
            assert!(std::time::Instant::now()<deadline);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
    }
}
