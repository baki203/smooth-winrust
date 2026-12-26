//! Notifications that other apps show.
use crate::sqlite::{stamp, Db};
use crate::Post;
use smooth_core::toast::{face, lines, link, Face};
use std::collections::HashSet;
use std::ffi::CStr;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;
use windows::core::*;
use windows::UI::Notifications::Management::*;
use windows::UI::Notifications::*;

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

/// `name`: what a sender calls itself, by its id.
pub fn start(post: Post<Event>, name: impl Fn(&str) -> String + Send + 'static) -> Sender<Cmd> {
    let (tx, rx) = channel();
    crate::util::thread("notifications", move || {
        let Ok(l) = UserNotificationListener::Current() else { return post(Event::Denied) };
        let allowed = |s: Result<UserNotificationListenerAccessStatus>| s.is_ok_and(|s| s == UserNotificationListenerAccessStatus::Allowed);
        if !allowed(l.GetAccessStatus()) && !allowed(l.RequestAccessAsync().and_then(|a| a.join())) {
            post(Event::Denied);
        }
        let mut last: Vec<Note> = vec![];
        // What there was at the last look, words or not.
        let (mut looked, mut late): (Vec<u32>, u32) = (vec![], 0);
        let mut seen: Option<HashSet<u32>> = None;
        let all = || l.GetNotificationsAsync(NotificationKinds::Toast).and_then(|a| a.join());
        let db = database();
        // When the list had last been written to at the last look, and how many turns ago that was.
        let (mut written, mut turns) = (None, 0);
        loop {
            // The change event only works for packaged apps, so see every now and then whether anything was written.
            match rx.recv_timeout(Duration::from_millis(1500)) {
                // Windows writes that down as well.
                Ok(Cmd::Remove(id)) => {
                    let _ = l.RemoveNotification(id);
                    continue;
                }
                Ok(Cmd::Clear) => {
                    let _ = l.ClearNotifications();
                    continue;
                }
                Ok(Cmd::Look) => written = None,
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
            let now = db.as_deref().and_then(stamp);
            turns += 1;
            // One that has run out is not always written down, so look once a minute all the same.
            if now.is_some() && now == written && late == 0 && turns < 40 {
                continue;
            }
            if !allowed(l.GetAccessStatus()) {
                continue;
            }
            let official = || Some(all().ok()?.into_iter().filter_map(|n| n.Id().ok()).collect());
            let Some(ids) = db.as_deref().and_then(numbers).or_else(official) else { continue };
            (written, turns) = (now, 0);
            if seen.is_some() && ids.len() == looked.len() && ids.iter().all(|i| looked.contains(i)) {
                continue;
            }
            let mut now = match read(&ids, &last, &name) {
                Some(v) => v,
                None if late < 5 => {
                    late += 1;
                    continue;
                }
                None => match all() {
                    Ok(v) => v.into_iter().filter_map(|n| ask(&n).ok()).collect(),
                    Err(_) => continue,
                },
            };
            // One that is not written down yet is there the next time. If it never is, that is that.
            late = if now.len() < ids.len() && late < 5 { late + 1 } else { 0 };
            looked = if late == 0 { ids } else { vec![] };
            now.retain(|n| !n.title.is_empty() || !n.body.is_empty());
            now.sort_by_key(|n| std::cmp::Reverse(n.at));
            let ids: HashSet<u32> = now.iter().map(|n| n.id).collect();
            // What was there before we started is not news.
            let new = seen.as_ref().map_or(vec![], |s| ids.difference(s).copied().collect());
            seen = Some(ids);
            if now != last {
                last = now.clone();
                post(Event::All(now, new));
            }
        }
    });
    tx
}
