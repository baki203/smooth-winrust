//! Notifications as cards in the corner of the main screen: which there are, what belongs together, and for how long.
use smooth_platform::notify::Note;
use std::time::{Duration, Instant};

/// How many are to be seen at a time. Of the rest it only says how many there are.
pub const SHOWN: usize = 3;
/// How long they stay after the pointer has left them.
const LINGER: Duration = Duration::from_secs(2);
/// How often to look whether somebody is back.
const AWAY: Duration = Duration::from_secs(2);

#[derive(Clone, Debug)]
pub struct Card {
    /// Never 0, and small enough for the numbers in `uia`.
    pub key: u16,
    /// Of one conversation, the oldest first.
    pub notes: Vec<Note>,
    since: Instant,
    until: Instant,
    /// Nobody was there when its time was up.
    kept: bool,
}
impl Card {
    pub fn last(&self) -> &Note {
        self.notes.last().unwrap()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Cards {
    /// The newest first.
    pub list: Vec<Card>,
    key: u16,
}
impl Cards {
    pub fn shown(&self) -> &[Card] {
        &self.list[..self.list.len().min(SHOWN)]
    }
    pub fn more(&self) -> usize {
        self.list.len().saturating_sub(SHOWN)
    }
    pub fn get(&self, key: u16) -> Option<&Card> {
        self.list.iter().find(|c| c.key == key)
    }
    pub fn add(&mut self, n: Note, now: Instant, stay: Duration) {
        let same = |c: &Card| !n.title.is_empty() && c.last().aumid == n.aumid && c.last().title == n.title;
        let mut c = match self.list.iter().position(same) {
            Some(i) => self.list.remove(i),
            None => {
                self.key = self.key % 999 + 1;
                Card { key: self.key, notes: vec![], since: now, until: now, kept: false }
            }
        };
        (c.since, c.until, c.kept) = (now, now + stay, false);
        c.notes.push(n);
        self.list.insert(0, c);
    }
    /// A program may take a message back and send another in its place. The last words of a card stay, whatever becomes of them.
    pub fn known(&mut self, all: &[Note]) {
        for c in &mut self.list {
            let there = |n: &Note| n.id == 0 || all.iter().any(|a| a.id == n.id);
            if c.notes.iter().any(there) {
                c.notes.retain(there);
            }
        }
    }
    pub fn remove(&mut self, key: u16) -> Vec<Note> {
        self.list.iter().position(|c| c.key == key).map_or(vec![], |i| self.list.remove(i).notes)
    }
    /// This one was dealt with elsewhere.
    pub fn forget(&mut self, id: u32) {
        self.list.iter_mut().for_each(|c| c.notes.retain(|n| n.id != id || id == 0));
        self.list.retain(|c| !c.notes.is_empty());
    }
    /// Let those go whose time is up. `pointed`: the pointer is on one of them. `idle`: how long nobody has touched
    /// anything. Whether something changed.
    pub fn tick(&mut self, now: Instant, pointed: bool, idle: Duration, stay: Duration) -> bool {
        let was = self.list.len();
        self.list.retain_mut(|c| {
            if c.until > now {
                return true;
            }
            // Not a key and not a move since it came: perhaps nobody has seen it.
            let away = idle >= now - c.since;
            if pointed {
                c.until = now + LINGER;
            } else if away {
                (c.until, c.kept) = (now + AWAY, true);
            } else if std::mem::take(&mut c.kept) {
                c.until = now + stay;
            } else {
                return false;
            }
            true
        });
        self.list.len() != was
    }
    /// The screen is on again: all of them have their time before them.
    pub fn renew(&mut self, now: Instant, stay: Duration) {
        self.list.iter_mut().for_each(|c| c.until = now + stay);
    }
    pub fn next(&self) -> Option<Instant> {
        self.list.iter().map(|c| c.until).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const STAY: Duration = Duration::from_secs(6);
    const HERE: Duration = Duration::ZERO;
    fn note(id: u32, title: &str) -> Note {
        Note { id, app: "Chat".into(), aumid: "chat".into(), title: title.into(), body: format!("words {id}"), at: 0, face: None, link: None }
    }
    fn ids(c: &Cards) -> Vec<Vec<u32>> {
        c.list.iter().map(|c| c.notes.iter().map(|n| n.id).collect()).collect()
    }
    #[test]
    fn one_conversation_is_one_card() {
        let (mut c, now) = (Cards::default(), Instant::now());
        for (id, who) in [(1, "Ola"), (2, "Ola"), (3, "Sam"), (4, "Ola"), (5, ""), (6, "")] {
            c.add(note(id, who), now, STAY);
        }
        // The one that has grown is the newest again. Without a title nobody knows what belongs together.
        assert_eq!(ids(&c), [vec![6], vec![5], vec![1, 2, 4], vec![3]]);
        assert_eq!((c.shown().len(), c.more()), (3, 1));
        let mut other = note(7, "Ola");
        other.aumid = "mail".into();
        c.add(other, now, STAY);
        assert_eq!((c.list.len(), c.more()), (5, 2));
        let key = c.list[3].key;
        assert_eq!(c.remove(key).len(), 3);
        c.forget(3);
        assert_eq!(ids(&c), [[7], [6], [5]]);
    }
    #[test]
    fn what_was_replaced_is_gone_but_never_all_of_it() {
        let (mut c, now) = (Cards::default(), Instant::now());
        c.add(note(1, "Ola"), now, STAY);
        c.add(note(2, "Ola"), now, STAY);
        c.known(&[note(2, "Ola")]);
        assert_eq!(ids(&c), [[2]]);
        c.known(&[]);
        assert_eq!(ids(&c), [[2]]);
    }
    #[test]
    fn they_leave_by_themselves_but_not_unseen() {
        let (mut c, t) = (Cards::default(), Instant::now());
        let at = |s: u64| t + Duration::from_secs(s);
        c.add(note(1, "Ola"), t, STAY);
        assert_eq!(c.next(), Some(at(6)));
        assert!(!c.tick(at(5), false, HERE, STAY));
        // Under the pointer it stays, and a little longer.
        assert!(!c.tick(at(6), true, HERE, STAY) && c.next() == Some(at(8)));
        assert!(c.tick(at(8), false, HERE, STAY) && c.list.is_empty() && c.next().is_none());
        // Nobody there: it waits, and then has all of its time.
        c.add(note(2, "Ola"), at(10), STAY);
        for s in [16, 18, 20] {
            assert!(!c.tick(at(s), false, Duration::from_secs(s), STAY));
        }
        assert!(!c.tick(at(22), false, Duration::from_secs(1), STAY) && c.next() == Some(at(28)));
        assert!(c.tick(at(28), false, Duration::from_secs(7), STAY));
        // A new message gives the card its time back.
        c.add(note(3, "Sam"), at(30), STAY);
        c.add(note(4, "Sam"), at(34), STAY);
        assert!(!c.tick(at(36), false, HERE, STAY) && c.tick(at(40), false, HERE, STAY));
        // The screen was off for hours.
        c.add(note(5, "Sam"), at(50), STAY);
        c.renew(at(9000), STAY);
        assert!(!c.tick(at(9001), false, HERE, STAY) && c.tick(at(9006), false, HERE, STAY));
    }
    #[test]
    fn numbers_stay_small() {
        let mut c = Cards::default();
        for i in 0..3000 {
            c.add(note(i, &i.to_string()), Instant::now(), STAY);
            c.list.truncate(5);
            assert!((1..1000).contains(&c.list[0].key));
        }
    }
}
