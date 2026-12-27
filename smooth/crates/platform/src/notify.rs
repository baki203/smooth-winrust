//! Notifications that other apps show.
use crate::sqlite::{stamp, Db};
use crate::util::Worker;
use crate::Post;
use smooth_core::toast::{answer, face, lines, link, Face};
use std::collections::HashSet;
use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Duration;
use windows::core::*;
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::*;
use windows::Win32::System::Com::{CoAllowSetForegroundWindow, CoCreateInstance, CLSCTX_LOCAL_SERVER};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Notifications::INotificationActivationCallback;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub aumid: String,
    pub title: String,
    pub body: String,
    /// Seconds since 1970, UTC.
    pub at: i64,
    pub face: Option<Face>,
    /// Where a click leads, when the notification says so itself.
    pub link: Option<String>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// Windows does not let us read them.
    Denied,
    /// Everything there is, and which of it is new.
    All(Vec<Note>, Vec<u32>),
}
#[derive(Clone, Copy, Debug)]
pub enum Cmd {
    Look,
    /// Some program has just shown one.
    Shown,
    /// Whether we show them, so that Windows need not.
    Ours(bool),
    /// Clicked: whoever sent it opens what it is about. Before `Remove`, as programs forget what is gone.
    Clicked(u32),
    Remove(u32),
    Clear,
}

/// The list that Windows itself keeps.
fn database() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\Windows\Notifications\wpndatabase.db"))
}
/// The numbers of all there are. Asked for them, Windows takes every single one apart in this process: 2 ms each, and
/// 2 MB that stay. In its list they are the ones of this type, no more and no less. `None` as with `read`.
fn numbers(db: &Path) -> Option<Vec<u32>> {
    const ALL: &CStr = c"SELECT Id FROM Notification WHERE Type = 'toast' AND (ExpiryTime = 0 OR ExpiryTime > ?1)";
    let now = (crate::util::now() + 11_644_473_600) * 10_000_000;
    Db::open(db)?.rows(ALL, now)?.into_iter().map(|r| r.first()?.parse().ok()).collect()
}
/// Read them from the list that Windows itself keeps. The official way to the words of a notification brings
/// some builds of Windows 11 down, along with whoever asked, as soon as there are three of them. It also leaves
/// out the pictures. `None` when the list cannot be read or looks different than expected. `known` are those
/// from the last time.
fn read(ids: &[u32], known: &[Note], name: &impl Fn(&str) -> String) -> Option<Vec<Note>> {
    const ONE: &CStr = c"SELECT n.Payload, h.PrimaryId, n.ArrivalTime FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Id = ?1 ORDER BY n.ArrivalTime DESC LIMIT 1";
    let db = Db::open(&database()?)?;
    let mut out = vec![];
    for id in ids {
        let Some([xml, sender, at]) = db.rows(ONE, *id as i64)?.pop().and_then(|r| <[String; 3]>::try_from(r).ok()) else { continue };
        let mut lines = lines(&xml);
        let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
        out.push(Note {
            id: *id,
            app: known.iter().find(|n| n.aumid == sender).map_or_else(|| name(&sender), |n| n.app.clone()),
            aumid: sender,
            title,
            body: lines.join("\n"),
            at: at.parse::<i64>().unwrap_or(0) / 10_000_000 - 11_644_473_600,
            face: face(&xml),
            link: link(&xml),
        });
    }
    Some(out)
}
/// Tell the program that sent it that it was clicked, just as Windows would.
fn click(id: u32) -> Option<()> {
    const ONE: &CStr = c"SELECT n.Payload, n.Tag, h.PrimaryId FROM Notification n JOIN NotificationHandler h ON h.RecordId = n.HandlerId WHERE n.Id = ?1 LIMIT 1";
    let [xml, tag, sender] = <[String; 3]>::try_from(Db::open(&database()?)?.rows(ONE, id as i64)?.pop()?).ok()?;
    let to = crate::apps::activator(&sender)?;
    let said = answer(&xml, &tag, crate::apps::is_electron(&to));
    unsafe {
        let it: INotificationActivationCallback = CoCreateInstance(&to, None, CLSCTX_LOCAL_SERVER).ok()?;
        // Otherwise it may only blink in the taskbar.
        let _ = CoAllowSetForegroundWindow(&it, None);
        it.Activate(&HSTRING::from(sender), &HSTRING::from(said), &[]).ok()
    }
}
/// The official way, in case the other one stops working.
fn ask(n: &UserNotification) -> Result<Note> {
    // Windows does not say who sent it when the program was not installed as a package.
    let info = n.AppInfo().ok();
    let mut lines = vec![];
    for b in n.Notification()?.Visual()?.Bindings()? {
        for t in b.GetTextElements()? {
            let t = t.Text()?.to_string();
            if !t.trim().is_empty() {
                lines.push(t.trim().to_string());
            }
        }
    }
    let title = if lines.is_empty() { String::new() } else { lines.remove(0) };
    Ok(Note {
        id: n.Id()?,
        app: info.as_ref().and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|s| s.to_string()).unwrap_or_default(),
        aumid: info.and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string()).unwrap_or_default(),
        title,
        body: lines.join("\n"),
        at: n.CreationTime()?.UniversalTime / 10_000_000 - 11_644_473_600,
        face: None,
        link: None,
    })
}

type Name = Box<dyn Fn(&str) -> String + Send>;
struct Reader {
    l: UserNotificationListener,
    name: Name,
    db: Option<PathBuf>,
    last: Vec<Note>,
    /// What there was at the last look, words or not.
    looked: Vec<u32>,
    late: u32,
    seen: Option<HashSet<u32>>,
}
fn allowed(s: Result<UserNotificationListenerAccessStatus>) -> bool {
    s.is_ok_and(|s| s == UserNotificationListenerAccessStatus::Allowed)
}
impl Reader {
    fn new(name: Name, post: &Post<Event>) -> Option<Reader> {
        let Ok(l) = UserNotificationListener::Current() else {
            post(Event::Denied);
            return None;
        };
        if !allowed(l.GetAccessStatus()) && !allowed(l.RequestAccessAsync().and_then(|a| a.join())) {
            post(Event::Denied);
        }
        Some(Reader { l, name, db: database(), last: vec![], looked: vec![], late: 0, seen: None })
    }
    /// `None`: look again soon, whether anything is written or not.
    fn look(&mut self, post: &Post<Event>) -> Option<()> {
        if !allowed(self.l.GetAccessStatus()) {
            return None;
        }
        let all = || self.l.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.join());
        let official = || Some(all().ok()?.into_iter().filter_map(|n| n.Id().ok()).collect());
        let ids = self.db.as_deref().and_then(numbers).or_else(official)?;
        if self.seen.is_some() && ids.len() == self.looked.len() && ids.iter().all(|i| self.looked.contains(i)) {
            return Some(());
        }
        let mut now = match read(&ids, &self.last, &self.name) {
            Some(v) => v,
            None if self.late < 5 => {
                self.late += 1;
                return None;
            }
            None => all().ok()?.into_iter().filter_map(|n| ask(&n).ok()).collect(),
        };
        // One that is not written down yet is there the next time. If it never is, that is that.
        self.late = if now.len() < ids.len() && self.late < 5 { self.late + 1 } else { 0 };
        self.looked = if self.late == 0 { ids } else { vec![] };
        now.retain(|n| !n.title.is_empty() || !n.body.is_empty());
        now.sort_by_key(|n| std::cmp::Reverse(n.at));
        let ids: HashSet<u32> = now.iter().map(|n| n.id).collect();
        // What was there before we started is not news.
        let new = self.seen.as_ref().map_or(vec![], |s| ids.difference(s).copied().collect());
        self.seen = Some(ids);
        if now != self.last {
            self.last = now.clone();
            post(Event::All(now, new));
        }
        (self.late == 0).then_some(())
    }
}

/// `name`: what a sender calls itself, by its id.
pub fn start(post: Post<Event>, name: impl Fn(&str) -> String + Send + 'static) -> Worker<Cmd> {
    let (mut name, mut reader) = (Some(Box::new(name) as Name), None);
    let again = Arc::new(AtomicBool::new(true));
    let soon = again.clone();
    let mut ours = None;
    let w = Worker::new("notifications", move |all| {
        if let Some(n) = name.take() {
            reader = Reader::new(n, &post);
        }
        let Some(r) = &mut reader else { return };
        for c in &all {
            // Windows writes both down as well.
            match c {
                Cmd::Clicked(id) => {
                    // A program that hangs must not hold up the rest.
                    let (id, (done, wait)) = (*id, std::sync::mpsc::channel());
                    if crate::util::thread("notification-click", move || {
                        click(id);
                        let _ = done.send(());
                    }) {
                        let _ = wait.recv_timeout(Duration::from_secs(2));
                    }
                }
                Cmd::Remove(id) => drop(r.l.RemoveNotification(*id)),
                Cmd::Clear => drop(r.l.ClearNotifications()),
                Cmd::Ours(on) => ours = Some(*on),
                Cmd::Look | Cmd::Shown => {}
            }
        }
        let asked = all.iter().any(|c| matches!(c, Cmd::Ours(_)));
        if let Some(on) = ours.filter(|on| asked || *on && all.iter().any(|c| matches!(c, Cmd::Shown))) {
            // Without a look at them we have nothing to show instead.
            crate::banners::quiet(on && allowed(r.l.GetAccessStatus()));
        }
        if all.iter().any(|c| matches!(c, Cmd::Look | Cmd::Shown)) && r.look(&post).is_none() {
            soon.store(true, Relaxed);
        }
    });
    // The change event only works for packaged apps, so see every now and then whether anything was written.
    let (me, db) = (w.clone(), database());
    crate::watch::join(move |w| {
        // Windows notes there when a program has last shown one, some 20 ms after it has written it down. Should the list
        // not be ready by then, there is the next turn.
        let (now, soon) = (me.clone(), again.clone());
        w.values(HKEY_CURRENT_USER, crate::banners::PROGRAMS, move || {
            soon.store(true, Relaxed);
            now.send(Cmd::Shown);
        });
        // When the list had last been written to at the last look, and how many turns ago that was.
        let (mut written, mut turns) = (None, 0);
        w.every(Duration::from_millis(1500), move || {
            let now = db.as_deref().and_then(stamp);
            turns += 1;
            // One that has run out is not always written down, so look once a minute all the same.
            if again.swap(false, Relaxed) || now.is_none() || now != written || turns >= 40 {
                (written, turns) = (now, 0);
                me.send(Cmd::Look);
            }
        });
    });
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "says who hears of a click on this PC, and how long finding out takes"]
    fn who_hears_of_a_click() {
        let (done, wait) = std::sync::mpsc::channel();
        crate::util::thread("test-click", move || {
            for id in std::env::var("SMOOTH_SENDERS").unwrap_or_default().split(';') {
                let t = std::time::Instant::now();
                let to = crate::apps::activator(id);
                println!("{id}: {to:?}, Electron {:?}, {:?}", to.as_ref().map(crate::apps::is_electron), t.elapsed());
            }
            done.send(()).unwrap();
        });
        wait.recv().unwrap();
    }
    #[test]
    #[ignore = "reads the notifications of whoever runs it, and says how long that takes"]
    fn how_long_a_look_takes() {
        let db = database().unwrap();
        for _ in 0..5 {
            let t = std::time::Instant::now();
            let ids = numbers(&db).unwrap();
            let n = read(&ids, &[], &|_| String::new()).unwrap().len();
            println!("{n} notifications in {:?}", t.elapsed());
        }
    }
}
