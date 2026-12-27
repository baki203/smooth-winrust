//! One thread for everything that only waits: for a folder, for a key of the registry, for windows, for a while to go by.
//! Each of these had a thread of its own, and every thread keeps some 60 KB for as long as it lives.
//! What is called here must be quick.
use crate::util::guarded;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;

enum Source {
    Dir(HANDLE),
    /// The key, the event, whether all below the key counts, and what is reported.
    Reg(HKEY, HANDLE, bool, REG_NOTIFY_FILTER),
}
impl Source {
    fn handle(&self) -> HANDLE {
        match *self {
            Source::Dir(h) | Source::Reg(_, h, ..) => h,
        }
    }
    fn arm(&self) -> bool {
        unsafe {
            match *self {
                Source::Dir(h) => FindNextChangeNotification(h).is_ok(),
                Source::Reg(key, event, below, what) => RegNotifyChangeKeyValue(key, below, what, Some(event), true).is_ok(),
            }
        }
    }
}
impl Drop for Source {
    fn drop(&mut self) {
        unsafe {
            match *self {
                Source::Dir(h) => {
                    let _ = FindCloseChangeNotification(h);
                }
                Source::Reg(key, event, ..) => {
                    // Cancel any pending notification on the key before closing its event handle.
                    let _ = RegCloseKey(key);
                    let _ = CloseHandle(event);
                }
            }
        }
    }
}

type Call = Box<dyn FnMut()>;
#[derive(Default)]
pub struct Watch {
    sources: Vec<(Source, Call)>,
    ticks: Vec<(Duration, Instant, Call)>,
}
/// Windows waits for no more at a time, and one place is for the event that says somebody has come.
const MOST: usize = 60;

impl Watch {
    /// Names of files and folders in there that come and go.
    pub fn dir(&mut self, path: &Path, subtree: bool, call: impl FnMut() + 'static) {
        let h = unsafe { FindFirstChangeNotificationW(&HSTRING::from(path.as_os_str()), subtree, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME) };
        if let Some(h) = h.ok().filter(|h| !h.is_invalid()) {
            self.add(Source::Dir(h), call);
        }
    }
    /// Keys that come and go below this one.
    pub fn keys(&mut self, root: HKEY, path: &str, call: impl FnMut() + 'static) {
        self.reg(root, path, false, REG_NOTIFY_CHANGE_NAME, call);
    }
    /// Everything about this key and all below it. Calls right away as well.
    pub fn values(&mut self, root: HKEY, path: &str, call: impl FnMut() + 'static) {
        let before = self.sources.len();
        self.reg(root, path, true, REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET, call);
        self.sources[before..].iter_mut().for_each(|s| (s.1)());
    }
    fn reg(&mut self, root: HKEY, path: &str, below: bool, what: REG_NOTIFY_FILTER, call: impl FnMut() + 'static) {
        unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_NOTIFY | KEY_READ, &mut key).is_err() {
                return;
            }
            let Ok(event) = CreateEventW(None, false, false, None) else {
                let _ = RegCloseKey(key);
                return;
            };
            let s = Source::Reg(key, event, below, what);
            if s.arm() {
                self.add(s, call);
            }
        }
    }
    fn add(&mut self, s: Source, call: impl FnMut() + 'static) {
        if self.sources.len() < MOST {
            self.sources.push((s, Box::new(call)));
        }
    }
    pub fn every(&mut self, time: Duration, call: impl FnMut() + 'static) {
        self.ticks.push((time, Instant::now() + time, Box::new(call)));
    }

    fn run(&mut self, someone: HANDLE) {
        loop {
            let new = std::mem::take(&mut *line().new.lock().unwrap());
            for f in new {
                guarded(|| f(self));
            }
            let handles: Vec<HANDLE> = std::iter::once(someone).chain(self.sources.iter().map(|s| s.0.handle())).collect();
            let next = self.ticks.iter().map(|t| t.1).min();
            let ms = next.map_or(INFINITE, |t| t.saturating_duration_since(Instant::now()).as_millis() as u32 + 1);
            let r = unsafe { MsgWaitForMultipleObjectsEx(Some(&handles), ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE) }.0 as usize;
            if (1..handles.len()).contains(&r) {
                let (s, call) = &mut self.sources[r - 1];
                // Armed before looking, or a change in between would be missed.
                let alive = s.arm();
                guarded(call);
                if !alive {
                    drop(self.sources.remove(r - 1));
                }
            } else if r == handles.len() {
                // News about windows come while messages are fetched.
                let mut m = MSG::default();
                while unsafe { PeekMessageW(&mut m, None, 0, 0, PM_REMOVE) }.as_bool() {
                    unsafe { DispatchMessageW(&m) };
                }
            } else if r == WAIT_FAILED.0 as usize {
                // A source that has gone bad would make this turn forever.
                std::thread::sleep(Duration::from_secs(1));
            }
            let now = Instant::now();
            for (time, at, call) in self.ticks.iter_mut().filter(|t| t.1 <= now) {
                *at = now + *time;
                guarded(call);
            }
        }
    }
}

type Join = Box<dyn FnOnce(&mut Watch) + Send>;
struct Line {
    new: Mutex<Vec<Join>>,
    event: isize,
}
fn line() -> &'static Line {
    static LINE: OnceLock<Line> = OnceLock::new();
    LINE.get_or_init(|| {
        let event = unsafe { CreateEventW(None, false, false, None) }.map_or(0, |e| e.0 as isize);
        crate::util::thread("watch", move || Watch::default().run(HANDLE(event as _)));
        Line { new: Default::default(), event }
    })
}
/// Have something watched. `f` runs on the thread that does it, which is where hooks for news about windows belong as well.
pub fn join(f: impl FnOnce(&mut Watch) + Send + 'static) {
    let l = line();
    l.new.lock().unwrap().push(Box::new(f));
    unsafe {
        let _ = SetEvent(HANDLE(l.event as _));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    #[test]
    fn a_call_that_panics_takes_nobody_along() {
        let (tx, rx) = channel();
        let t = tx.clone();
        let mut calls = 0;
        join(move |w| {
            w.every(Duration::from_millis(20), move || {
                calls += 1;
                let _ = t.send(calls);
                assert_ne!(calls, 2, "on purpose");
            });
        });
        join(|_| panic!("on purpose"));
        join(move |_| tx.send(0).unwrap());
        let got: Vec<i32> = (0..6).map(|_| rx.recv_timeout(Duration::from_secs(5)).unwrap()).collect();
        assert!(got.contains(&0) && got.contains(&5), "{got:?}");
    }
    #[test]
    fn one_thread_hears_of_everything() {
        let dir = std::env::temp_dir().join(format!("smooth-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let key = format!(r"Software\SmoothTest{}", std::process::id());
        crate::util::reg_set_u32(HKEY_CURRENT_USER, &key, "n", 0).unwrap();
        let (tx, rx) = channel();
        let (d, k) = (dir.clone(), key.clone());
        join(move |w| {
            let say = |what: &'static str| {
                let tx = tx.clone();
                move || {
                    let _ = tx.send(what);
                }
            };
            w.dir(&d, true, say("dir"));
            w.values(HKEY_CURRENT_USER, &k, say("value"));
            w.keys(HKEY_CURRENT_USER, &k, say("key"));
            w.every(Duration::from_millis(400), say("tick"));
            let _ = tx.send("ready");
        });
        let next = |not: &str| loop {
            let s = rx.recv_timeout(Duration::from_secs(3)).unwrap();
            if s != "tick" && s != not {
                return s;
            }
        };
        assert_eq!((next(""), next("")), ("value", "ready"), "it begins with a look");
        let file = dir.join("demo.lnk");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(next(""), "dir", "adding a shortcut");
        std::fs::remove_file(&file).unwrap();
        assert_eq!(next(""), "dir", "removing it");
        for n in 1..3 {
            crate::util::reg_set_u32(HKEY_CURRENT_USER, &key, "n", n).unwrap();
            assert_eq!(next("dir"), "value", "again and again");
        }
        crate::util::reg_set_u32(HKEY_CURRENT_USER, &format!(r"{key}\below"), "n", 0).unwrap();
        assert!((0..5).any(|_| next("dir") == "key"));
        assert!((0..50).any(|_| rx.recv_timeout(Duration::from_secs(1)) == Ok("tick")));
        crate::util::reg_delete_tree(HKEY_CURRENT_USER, &key);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
