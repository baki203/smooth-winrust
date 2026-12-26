//! Threads that wait for a search instead of being started for each one: starting eight took longer than the search itself.
use std::{
    panic::{AssertUnwindSafe, catch_unwind, resume_unwind},
    sync::{Condvar, Mutex, MutexGuard, OnceLock, atomic::{AtomicUsize, Ordering::Relaxed}},
    thread,
};

type Job = &'static (dyn Fn() + Sync);

#[derive(Default)]
struct State {
    job: Option<Job>,
    round: u64,
    busy: usize,
    broke: bool,
}

struct Pool {
    state: Mutex<State>,
    start: Condvar,
    done: Condvar,
    /// One search at a time has the threads; another one that comes meanwhile does its work alone.
    owner: Mutex<()>,
    threads: usize,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> { m.lock().unwrap_or_else(|e| e.into_inner()) }

fn pool() -> &'static Pool {
    static POOL: OnceLock<&'static Pool> = OnceLock::new();
    POOL.get_or_init(|| {
        let threads = thread::available_parallelism().map_or(1, |n| n.get()).min(16) - 1;
        let p: &'static Pool = Box::leak(Box::new(Pool { state: Mutex::default(), start: Condvar::new(), done: Condvar::new(), owner: Mutex::new(()), threads }));
        for _ in 0..threads {
            let _ = thread::Builder::new().stack_size(256 << 10).spawn(move || worker(p));
        }
        p
    })
}

fn worker(p: &Pool) {
    let mut seen = 0;
    let mut s = lock(&p.state);
    loop {
        // late for a round that is over: its job is gone, wait for the next
        while s.round == seen || s.job.is_none() {
            seen = s.round;
            s = p.start.wait(s).unwrap_or_else(|e| e.into_inner());
        }
        seen = s.round;
        let Some(job) = s.job else { continue };
        s.busy += 1;
        drop(s);
        let ok = catch_unwind(AssertUnwindSafe(job)).is_ok();
        s = lock(&p.state);
        s.busy -= 1;
        s.broke |= !ok;
        if s.busy == 0 { p.done.notify_all(); }
    }
}

/// Calls `f(0)` to `f(parts - 1)`, in any order and on many threads, and returns when all are done.
pub(crate) fn run(parts: usize, f: impl Fn(usize) + Sync) {
    let next = AtomicUsize::new(0);
    let work = || {
        loop {
            let i = next.fetch_add(1, Relaxed);
            if i >= parts { return; }
            f(i);
        }
    };
    let p = pool();
    let owner = if parts > 1 && p.threads > 0 { p.owner.try_lock().ok() } else { None };
    if owner.is_none() { return work(); }
    let job: &(dyn Fn() + Sync) = &work;
    // SAFETY: only the lifetime changes. No thread holds the job when this function ends, also when `f` panics: it is taken
    // back below and `busy` counts the threads that still run it.
    let job: Job = unsafe { std::mem::transmute::<&(dyn Fn() + Sync), Job>(job) };
    {
        let mut s = lock(&p.state);
        (s.job, s.broke) = (Some(job), false);
        s.round += 1;
    }
    p.start.notify_all();
    let mine = catch_unwind(AssertUnwindSafe(work));
    let mut s = lock(&p.state);
    s.job = None;
    while s.busy > 0 { s = p.done.wait(s).unwrap_or_else(|e| e.into_inner()); }
    let broke = s.broke;
    drop(s);
    drop(owner);
    if let Err(e) = mine { resume_unwind(e); }
    assert!(!broke, "a search thread panicked");
}

/// `f` over all parts, results in order.
pub(crate) fn map<T: Send>(parts: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let out: Vec<Mutex<Option<T>>> = (0..parts).map(|_| Mutex::new(None)).collect();
    run(parts, |i| *lock(&out[i]) = Some(f(i)));
    out.into_iter().filter_map(|m| m.into_inner().unwrap_or_else(|e| e.into_inner())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_is_done_once_also_from_many_callers() {
        thread::scope(|s| {
            for k in 0..6 {
                s.spawn(move || for n in [0, 1, 2, 7, 500] {
                    assert_eq!(map(n, |i| i * k), (0..n).map(|i| i * k).collect::<Vec<_>>());
                });
            }
        });
    }

    #[test]
    fn a_panic_reaches_the_caller_and_the_threads_live_on() {
        for _ in 0..20 {
            assert!(catch_unwind(|| run(100, |i| assert!(i != 57))).is_err());
            assert_eq!(map(100, |i| i).len(), 100);
        }
    }
}
