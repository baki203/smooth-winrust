use crate::*;
use crate::exact as fs;
use super::{HistoryEvent, UndoAction, record, record_unsupported};

pub(crate) fn shell_paste(h: HWND, cut: bool, paths: &[PathBuf], dir: &Path) -> bool {
    let clash = dir.starts_with(sh::PORTABLE) || jobs::clashes(paths, dir);
    let selected;
    let paths = if !cut && clash && dir.is_absolute() {
        if let Some(taken) = copy_conflicts::local(paths, dir) {
            match copy_conflicts::prompt(h, paths, dir, &taken) {
                Ok(Some(keep)) if !keep.is_empty() => {
                    selected = keep.into_iter().map(|i| paths[i].clone()).collect::<Vec<_>>();
                    // Windows may rename or skip a late collision. Keep the original batch's conservative Undo behavior.
                    &selected[..]
                }
                Ok(_) => return false,
                Err(e) => { warn(h, &e); return false; }
            }
        } else { paths } // a mixed tree or unknown metadata: keep Windows' original conflict/recovery UI
    } else { paths };
    let plan: Vec<(PathBuf, PathBuf)> = if clash {
        Vec::new()
    } else {
        paths.iter().filter_map(|p| p.file_name().map(|n| (p.clone(), dir.join(n)))).collect()
    };
    let outcome = sh::fileop(h, if cut { sh::Op::Move } else { sh::Op::Copy }, paths, &dir.to_path_buf());
    let done = matches!(outcome, sh::Outcome::Done);
    match outcome {
        sh::Outcome::Done => {
            if plan.len() == paths.len() && plan.iter().all(|(src, dst)| !pins::same_path(src, dst) && fs::symlink_metadata(dst).is_ok()) {
                if cut { record(UndoAction::Move(plan)); }
                else { record(UndoAction::Copy(plan)); }
            } else {
                record_unsupported();
            }
        }
        sh::Outcome::Cancelled => {} // the user cancelled the shell prompt: nothing happened, nothing to record
        sh::Outcome::Failed(_) => {
            // The shell reports its own failure, but it may have completed part of the batch before failing.
            if plan.iter().any(|(src, dst)| fs::symlink_metadata(dst).is_ok() || (cut && fs::symlink_metadata(src).is_err())) {
                record_unsupported();
            }
        }
    }
    done
}

/// Moves items into a folder through the shell and records the undo (drag onto a folder icon, a tab, ...).
pub(crate) fn move_to(h: HWND, paths: &[PathBuf], dir: &Path) {
    shell_paste(h, true, paths, dir);
}

/// Delete to the Recycle Bin through the shell. The progress sink reports the recycle-bin items created by this
/// operation, so there is no full "scan every drive before and after" on the UI thread.
/// true = all of it was deleted; false = the shell failed or the user cancelled. Blocks: only for a drop, which has to
/// tell its source what happened; everything else uses `delete_in_background`.
pub(crate) fn delete_to_bin(h: HWND, paths: &[PathBuf], _dir: &Path) -> bool {
    let Some(asked) = ask_delete::confirm(h, paths) else { return false };
    let (done, history) = recycle_paths(h, paths, asked);
    match history {
        Some(HistoryEvent::Action(action)) => record(action),
        Some(HistoryEvent::Unsupported) => record_unsupported(),
        None => {}
    }
    done
}

/// Return the actual result to the drag source while retaining partial successes for Undo.
fn recycle_paths(h: HWND, paths: &[PathBuf], asked: bool) -> (bool, Option<HistoryEvent>) {
    let r = jobs::recycle_modal(h as isize, paths, asked);
    if let sh::Outcome::Failed(e) = &r.outcome { warn(h, e); }
    let history = if !r.fresh.is_empty() {
        Some(HistoryEvent::Action(UndoAction::Recycle(r.fresh)))
    } else if !r.deleted.is_empty() || (matches!(r.outcome, sh::Outcome::Done) && paths.iter().any(|p| fs::symlink_metadata(p).is_err())) {
        Some(HistoryEvent::Unsupported) // went somewhere we cannot put back (a phone, a permanent delete)
    } else {
        None
    };
    (matches!(r.outcome, sh::Outcome::Done), history)
}

/// Delete to the Recycle Bin on a background thread with the progress dialog: pause, resume and cancel reach the
/// shell through the operation's progress sink; WM_JOB records the undo and reloads.
pub(crate) fn delete_in_background(h: HWND, paths: &[PathBuf]) {
    let Some(asked) = ask_delete::confirm(h, paths) else { return };
    DELETES.with_borrow_mut(|q| q.push((paths.to_vec(), asked)));
    if next_deletes(h) { take_out(h, paths); } // gone at once, as the user sees it; what could not be deleted comes back with WM_JOB
}

thread_local! {
    /// Deletes waiting for the running job, and whether the user was asked: one job runs at a time.
    static DELETES: std::cell::RefCell<Vec<(Vec<PathBuf>, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The waiting deletes that go into one job: all that were confirmed in the same way as the first.
fn take_deletes(q: &mut Vec<(Vec<PathBuf>, bool)>) -> Option<(Vec<PathBuf>, bool)> {
    let asked = q.first()?.1;
    Some((q.extract_if(.., |d| d.1 == asked).flat_map(|d| d.0).collect(), asked))
}

/// Starts the waiting deletes unless a job is running; its WM_JOB calls this again. False = they could not be started.
pub(crate) fn next_deletes(h: HWND) -> bool {
    if jobs::busy() { return true; }
    let Some((paths, asked)) = DELETES.with_borrow_mut(take_deletes) else { return true };
    let started = jobs::recycle_delete(h as isize, paths, asked);
    if !started { super::run::warn_busy(h); }
    started
}

#[cfg(test)]
#[test]
fn waiting_deletes_go_into_one_job_unless_they_were_confirmed_differently() {
    let p = |n: &str| vec![PathBuf::from(n)];
    let mut q = vec![(p("a"), true), (p("b"), false), (p("c"), true)];
    assert_eq!(take_deletes(&mut q), Some((vec!["a".into(), "c".into()], true)));
    assert_eq!(take_deletes(&mut q), Some((p("b"), false)));
    assert_eq!(take_deletes(&mut q), None);
}

/// The last window closed while files are still being deleted: the process stays until they are done.
pub(crate) fn wait_for_deletes() {
    jobs::set_paused(false);
    loop {
        while jobs::busy() {
            // The message loop has exited. A new conflict can no longer get a reply.
            if jobs::progress().is_some_and(|p| p.notice.is_some()) { jobs::cancel(); }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        next_deletes(ptr::null_mut());
        if !jobs::busy() { return; }
    }
}

