//! Reading a folder and searching below it, off the dialog thread.
use std::{collections::VecDeque, fs, io, os::windows::fs::MetadataExt, path::{Path, PathBuf}, sync::{Arc, atomic::{AtomicUsize, Ordering::Relaxed}, mpsc}, time::{Duration, Instant}};
use windows_sys::Win32::{Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SYSTEM}, UI::WindowsAndMessaging::PostMessageW};

use super::Mode;

/// As many hits as a search brings at most: more of them need a better word, not a longer list.
const MOST: usize = 5000;

#[derive(Clone, Debug)]
pub struct Row {
    /// Below the folder of the dialog: with its subfolders for a hit of the search.
    pub name: String,
    pub dir: bool,
    pub size: u64,
    /// Last change, as FILETIME.
    pub time: u64,
}

impl Row {
    pub fn file(&self) -> &str { self.name.rsplit('\\').next().unwrap_or(&self.name) }
    pub fn folder(&self) -> &str { self.name.rsplit_once('\\').map_or("", |p| p.0) }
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

/// The words of a search, each of which a name has to contain.
pub fn words(query: &str) -> Vec<String> { query.to_lowercase().split_whitespace().map(Into::into).collect() }

pub fn has(file: &str, words: &[String]) -> bool {
    let file = file.to_lowercase();
    words.iter().all(|w| file.contains(w))
}

/// The row of `entry` in the subfolder `below`, and whether it only points elsewhere. None: hidden, or it cannot be told.
fn row(entry: &fs::DirEntry, below: &str) -> Option<(Row, bool)> {
    let m = entry.metadata().ok()?;
    let bits = m.file_attributes();
    if bits & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0 { return None; }
    let name = entry.file_name().into_string().ok()?;
    let name = if below.is_empty() { name } else { format!("{below}\\{name}") };
    Some((Row { name, dir: bits & 16 != 0, size: m.len(), time: m.last_write_time() }, bits & FILE_ATTRIBUTE_REPARSE_POINT != 0))
}

fn scan(path: &Path, stale: impl Fn() -> bool) -> io::Result<Vec<Row>> {
    let mut rows = Vec::new();
    for entry in fs::read_dir(path)? {
        if stale() { return Err(io::ErrorKind::Interrupted.into()); }
        rows.extend(row(&entry?, "").map(|r| r.0));
    }
    Ok(rows)
}

/// The hits in the subfolder `below`, and the folders in it. Those of `path` itself are in the list already.
fn look(path: &Path, below: &str, words: &[String], stale: &(dyn Fn() -> bool + Sync)) -> (Vec<Row>, Vec<String>) {
    let (mut hits, mut folders) = (Vec::new(), Vec::new());
    for entry in fs::read_dir(path.join(below)).into_iter().flatten().flatten() {
        if stale() { break; }
        let Some((row, link)) = row(&entry, below) else { continue };
        if row.dir && !link { folders.push(row.name.clone()); }
        if !below.is_empty() && has(row.file(), words) { hits.push(row); }
    }
    (hits, folders)
}

/// What lies in the subfolders of `path` and has all `words` in its name, the nearest folders first. `send` gets it in
/// portions, the last one with `true`. Several folders are read at once: a tree can have a hundred thousand of them.
fn find(path: &Path, words: &[String], stale: &(dyn Fn() -> bool + Sync), mut send: impl FnMut(Vec<Row>, bool)) {
    let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(2, 8));
    let mut todo = VecDeque::from([String::new()]);
    let (mut found, mut total, mut since) = (Vec::new(), 0, Instant::now());
    while !todo.is_empty() && total < MOST {
        let batch: Vec<String> = todo.drain(..todo.len().min(threads * 32)).collect();
        let next = AtomicUsize::new(0);
        let work = || {
            let mut out = Vec::new();
            while let Some((i, below)) = Some(next.fetch_add(1, Relaxed)).and_then(|i| Some((i, batch.get(i)?))) {
                if stale() { break; }
                out.push((i, look(path, below, words, stale)));
            }
            out
        };
        let mut read: Vec<_> = std::thread::scope(|s| {
            let others: Vec<_> = (1..threads.min(batch.len())).map(|_| s.spawn(work)).collect();
            let mut read = work();
            for t in others { read.extend(t.join().unwrap_or_default()); }
            read
        });
        if stale() { return; }
        read.sort_unstable_by_key(|r| r.0);
        for (_, (mut hits, folders)) in read {
            hits.truncate(MOST - total);
            total += hits.len();
            found.extend(hits);
            todo.extend(folders);
        }
        if !found.is_empty() && since.elapsed() > Duration::from_millis(200) {
            send(std::mem::take(&mut found), false);
            since = Instant::now();
        }
    }
    send(found, true);
}

pub enum Result {
    Folder(PathBuf, Vec<Row>),
    File(PathBuf),
    Replace(PathBuf, PathBuf), // the file to save and the one it would replace
    /// More hits of the search; `true`: that was the last of them.
    Found(Vec<Row>, bool),
    Failed,
}

enum Job { Go(PathBuf, Option<Mode>), Find(PathBuf, Vec<String>) }

pub struct Reader {
    generation: Arc<AtomicUsize>,
    send: mpsc::Sender<(usize, Job)>,
    receive: mpsc::Receiver<(usize, Result)>,
}

impl Reader {
    pub fn new(window: isize, masks: Vec<String>) -> io::Result<Self> {
        let (send, rx) = mpsc::channel::<(usize, Job)>();
        let (tx, receive) = mpsc::channel();
        let generation = Arc::new(AtomicUsize::new(0));
        let current = generation.clone();
        std::thread::Builder::new().spawn(move || {
            while let Ok((id, job)) = rx.recv() {
                let stale = || current.load(Relaxed) != id;
                if stale() { continue; }
                let tell = |result| {
                    if !stale() && tx.send((id, result)).is_ok() { unsafe { PostMessageW(window as _, super::READY, 0, 0); } }
                };
                match job {
                    Job::Go(path, accept) => tell(go(path, accept, &masks, stale)),
                    Job::Find(path, words) => find(&path, &words, &stale, |rows, last| tell(Result::Found(rows, last))),
                }
            }
        })?;
        Ok(Self { generation, send, receive })
    }

    fn ask(&self, job: Job) -> bool {
        let id = self.generation.fetch_add(1, Relaxed)+1;
        self.send.send((id, job)).is_ok()
    }

    /// Reads the folder `path`; with `accept`, a path that answers the dialog comes back as the answer instead.
    pub fn request(&self, path: PathBuf, accept: Option<Mode>) -> bool { self.ask(Job::Go(path, accept)) }

    /// Searches the subfolders of `path`. Like a request it ends whatever was going on.
    pub fn find(&self, path: PathBuf, words: Vec<String>) -> bool { self.ask(Job::Find(path, words)) }

    pub fn stop(&self) { self.generation.fetch_add(1, Relaxed); }

    pub fn next(&self) -> Option<Result> {
        self.receive.try_iter().find_map(|(id, r)| (id == self.generation.load(Relaxed)).then_some(r))
    }
}

fn go(path: PathBuf, accept: Option<Mode>, masks: &[String], stale: impl Fn() -> bool) -> Result {
    let done = match accept {
        Some(Mode::Open) => path.is_file(),
        Some(Mode::Folder) => path.is_dir(),
        Some(Mode::Save) => !path.is_dir() && path.is_absolute() && path.parent().is_some_and(Path::is_dir),
        None => false,
    };
    let old = if done && accept == Some(Mode::Save) { super::names::victim(&path, masks) } else { None };
    if let Some(old) = old { return Result::Replace(path, old); }
    if done { return Result::File(path); }
    match scan(&path, stale) {
        Ok(rows) => Result::Folder(path, rows),
        Err(_) => Result::Failed,
    }
}

impl Drop for Reader {
    fn drop(&mut self) { self.stop(); }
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
        let deadline = Instant::now()+Duration::from_secs(5);
        loop {
            if let Some(item) = r.next() { assert!(matches!(item, Result::Failed)); return; }
            assert!(Instant::now()<deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_search_finds_every_word_in_subfolders_and_nothing_twice() {
        let d = std::env::temp_dir().join(format!("winrust-find-{}", std::process::id()));
        fs::create_dir_all(d.join("a").join("tief")).unwrap();
        for f in ["Rechnung Mai.pdf", r"a\RECHNUNG Juni.pdf", r"a\tief\rechnung mai alt.pdf", r"a\Brief.pdf"] { fs::write(d.join(f), "x").unwrap(); }
        let run = |q: &str, stale: bool| {
            let (mut all, mut ends) = (vec![], 0);
            find(&d, &words(q), &|| stale, |rows, last| { all.extend(rows); ends += last as i32; });
            (all.iter().map(|r: &Row| r.name.clone()).collect::<Vec<_>>(), ends)
        };
        assert_eq!(run("rechnung", false), (vec![r"a\RECHNUNG Juni.pdf".into(), r"a\tief\rechnung mai alt.pdf".into()], 1), "the folder's own file is in the list already");
        assert_eq!(run(" Mai  rech ", false).0, [r"a\tief\rechnung mai alt.pdf"]);
        assert_eq!(run("gibt es nicht", false), (vec![], 1), "an empty search ends as well");
        assert_eq!(run("rechnung", true), (vec![], 0), "a new search ends the old one");
        fs::remove_dir_all(d).unwrap();
    }

    #[test]
    #[ignore = "reads the folder in FIND_IN and says how long a search takes"]
    fn how_long_a_search_takes() {
        let (at, mut n) = (Instant::now(), 0);
        find(Path::new(&std::env::var("FIND_IN").unwrap()), &words("rechnung"), &|| at.elapsed().as_secs() > 45, |r, last| { n += r.len(); println!("{} ms: {n} {last}", at.elapsed().as_millis()); });
    }
}
