//! Writes the session. The window only takes a copy of what has changed; turning it into bytes and the disk are the business
//! of a thread, so typing goes on. The format is `session_store`'s.
use super::codec::Enc;
use super::session::{lock_session_io, session_dir};
use super::session_store::{Payload, SaveTab, base_file, enabled_in, save_session_in, tab_file};
use super::state::*;
use crate::gui::*;
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread::JoinHandle;

/// A tab's text as it was found.
enum Text {
    Edit(Vec<u16>),
    Kept(Arc<str>), // restored and not shown yet
}

struct Tab { path: Option<PathBuf>, enc: Enc, lf: bool, modified: bool, text: Payload<Text>, disk: Payload<Arc<[u8]>> }

pub(super) struct Snapshot { dir: PathBuf, active: usize, tabs: Vec<Tab> }

thread_local!(static WRITER: RefCell<Option<JoinHandle<()>>> = const { RefCell::new(None) });

/// The last snapshot is still being written.
pub(super) fn busy() -> bool {
    WRITER.with_borrow(|w| w.as_ref().is_some_and(|w| !w.is_finished()))
}

/// Waits for it.
pub(super) fn finish() {
    if let Some(w) = WRITER.take() { let _ = w.join(); }
}

/// Only while not `busy`.
pub(super) fn start(s: Snapshot) {
    finish();
    // without a thread it is written here, as before
    let s = Arc::new(s);
    let its = s.clone();
    match std::thread::Builder::new().spawn(move || { its.write(); }) {
        Ok(w) => WRITER.set(Some(w)),
        Err(_) => { s.write(); }
    }
}

fn alloc_payload_id() -> u64 {
    let mut id = NEXT_DOC_ID.get();
    loop {
        if id == 0 || id == u64::MAX {
            id = 1;
        }
        let next = if id >= u64::MAX - 1 { 1 } else { id + 1 };
        let in_use = DOCS.with_borrow(|all| all.iter().any(|d| d.text_id == id || d.base_id == id));
        if !in_use {
            NEXT_DOC_ID.set(next);
            return id;
        }
        id = next;
    }
}

fn raw_text(e: HWND) -> Vec<u16> {
    let mut b = vec![0u16; unsafe { GetWindowTextLengthW(e) } as usize + 1];
    let n = unsafe { GetWindowTextW(e, b.as_mut_ptr(), b.len() as i32) }.max(0) as usize;
    b.truncate(n);
    b
}

/// What has to be written now. Each tab notes the number of its file: should the writing fail, that file is not there and
/// the next snapshot has the text again.
pub(super) fn snapshot() -> Option<Snapshot> {
    let dir = session_dir()?;
    if !enabled_in(&dir) { return None; }
    let docs = DOCS.with_borrow(Clone::clone);
    let tabs: Vec<Tab> = docs.iter().map(|d| {
        let e = d.edit as HWND;
        let modified = modified(e);
        let (text, text_id) = if !(modified || d.path.is_none()) {
            (Payload::Absent, 0)
        } else if d.text_id != 0 && tab_file(&dir, d.text_id).is_file() {
            (Payload::Reuse(d.text_id), d.text_id)
        } else {
            let id = alloc_payload_id();
            (Payload::Write(id, match &d.wait { Some(Wait::Text(s)) => Text::Kept(s.clone()), _ => Text::Edit(raw_text(e)) }), id)
        };
        let (disk, base_id) = match (modified && d.path.is_some(), d.disk.clone()) {
            (true, Some(_)) if d.base_id != 0 && base_file(&dir, d.base_id).is_file() => (Payload::Reuse(d.base_id), d.base_id),
            (true, Some(bytes)) => {
                let id = alloc_payload_id();
                (Payload::Write(id, bytes), id)
            }
            _ => (Payload::Absent, 0),
        };
        DOCS.with_borrow_mut(|all| if let Some(x) = all.iter_mut().find(|x| x.edit == d.edit) { (x.text_id, x.base_id) = (text_id, base_id); });
        Tab { path: d.path.clone(), enc: d.enc, lf: d.lf, modified, text, disk }
    }).collect();
    Some(Snapshot { dir, active: CUR.get().min(tabs.len().saturating_sub(1)), tabs })
}

impl Snapshot {
    /// true = it is on the disk.
    pub(super) fn write(&self) -> bool {
        let Some(_io) = lock_session_io(&self.dir) else { return false };
        if !enabled_in(&self.dir) { return false; }
        if self.tabs.is_empty() {
            super::session_store::clear_session_in(&self.dir);
            return true;
        }
        let tabs: Vec<SaveTab> = self.tabs.iter().map(|t| SaveTab {
            path: t.path.clone(), enc: t.enc, lf: t.lf, modified: t.modified,
            text: match &t.text {
                Payload::Absent => Payload::Absent,
                Payload::Reuse(id) => Payload::Reuse(*id),
                Payload::Write(id, s) => Payload::Write(*id, match s {
                    Text::Edit(u) => String::from_utf16_lossy(u).replace("\r\n", "\n").replace('\r', "\n"),
                    Text::Kept(s) => s.to_string(),
                }),
            },
            disk: match &t.disk { Payload::Absent => Payload::Absent, Payload::Reuse(id) => Payload::Reuse(*id), Payload::Write(id, b) => Payload::Write(*id, b.clone()) },
        }).collect();
        save_session_in(&self.dir, self.active, &tabs).is_ok()
    }
}
