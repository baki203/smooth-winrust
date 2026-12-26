//! What is playing, from whichever app plays it.
use crate::image::{self, Pixels};
use crate::util::Worker;
use crate::Post;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;
use windows::core::*;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::*;
use windows::Storage::Streams::*;

type Session = GlobalSystemMediaTransportControlsSession;
type Manager = GlobalSystemMediaTransportControlsSessionManager;

#[derive(Clone, Debug)]
pub struct Track {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<Pixels>>,
    pub playing: bool,
    /// Seconds at the moment `at`.
    pub position: f64,
    pub duration: f64,
    pub at: Instant,
    pub can_next: bool,
    pub can_prev: bool,
    pub can_seek: bool,
    /// How many apps offer something to play.
    pub sources: usize,
}
impl Track {
    pub fn now(&self) -> f64 {
        let p = self.position + if self.playing { self.at.elapsed().as_secs_f64() } else { 0.0 };
        if self.duration > 0.0 {
            p.min(self.duration)
        } else {
            p
        }
    }
}
impl PartialEq for Track {
    fn eq(&self, o: &Self) -> bool {
        let same_cover = match (&self.cover, &o.cover) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        same_cover
            && (&self.app, &self.title, &self.artist, self.playing, self.duration, self.can_next, self.can_prev, self.can_seek, self.sources)
                == (&o.app, &o.title, &o.artist, o.playing, o.duration, o.can_next, o.can_prev, o.can_seek, o.sources)
            && (self.now() - o.now()).abs() < 1.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    /// Sessions came or went; look again.
    Sessions,
    /// Something about the current one changed.
    Changed,
    /// Title or cover changed.
    Song,
    Toggle,
    Next,
    Prev,
    Seek(f64),
    /// Follow the next app that has something to play.
    Other,
    Players,
    Preview(u64, Button),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Button {
    Previous,
    Play,
    Pause,
    Next,
}

/// Window previews need only the transport state, even for players that are not current.
#[derive(Clone, Debug, PartialEq)]
pub struct Player {
    pub key: u64,
    pub app: String,
    pub playing: bool,
    pub can_play_pause: bool,
    pub can_prev: bool,
    pub can_next: bool,
}

struct Transport {
    key: u64,
    app: String,
    session: Session,
    token: i64,
}
impl Transport {
    fn new(key: u64, session: Session, tx: &Worker<Cmd>) -> Result<Self> {
        let app = session.SourceAppUserModelId()?.to_string();
        let tx = tx.clone();
        let token = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            tx.send(Cmd::Players);
            Ok(())
        }))?;
        Ok(Self { key, app, session, token })
    }

    fn state(&self) -> Result<Player> {
        let info = self.session.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        Ok(Player {
            key: self.key,
            app: self.app.clone(),
            playing,
            can_play_pause: c.IsPlayPauseToggleEnabled()? || if playing { c.IsPauseEnabled()? } else { c.IsPlayEnabled()? },
            can_prev: c.IsPreviousEnabled()?,
            can_next: c.IsNextEnabled()?,
        })
    }

    fn press(&self, button: Button) -> Result<()> {
        let s = &self.session;
        let info = s.GetPlaybackInfo()?;
        let c = info.Controls()?;
        let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
        match button {
            Button::Previous if c.IsPreviousEnabled()? => {
                s.TrySkipPreviousAsync()?;
            }
            Button::Next if c.IsNextEnabled()? => {
                s.TrySkipNextAsync()?;
            }
            Button::Pause if playing && c.IsPauseEnabled()? => {
                s.TryPauseAsync()?;
            }
            Button::Play if !playing && c.IsPlayEnabled()? => {
                s.TryPlayAsync()?;
            }
            Button::Play | Button::Pause if playing == (button == Button::Pause) && c.IsPlayPauseToggleEnabled()? => {
                s.TryTogglePlayPauseAsync()?;
            }
            _ => {}
        }
        Ok(())
    }
}
impl Drop for Transport {
    fn drop(&mut self) {
        let _ = self.session.RemovePlaybackInfoChanged(self.token);
    }
}

const TICKS: f64 = 1e7;

/// How large a cover is kept, in pixels: as it is shown at most.
pub static COVER: AtomicU32 = AtomicU32::new(208);

fn cover(r: &IRandomAccessStreamReference) -> Option<Pixels> {
    let s = r.OpenReadAsync().ok()?.join().ok()?;
    let n = s.Size().ok()?;
    if n == 0 || n > 20_000_000 {
        return None;
    }
    let rd = DataReader::CreateDataReader(&s.GetInputStreamAt(0).ok()?).ok()?;
    rd.LoadAsync(n as u32).ok()?.join().ok()?;
    let mut b = vec![0u8; n as usize];
    rd.ReadBytes(&mut b).ok()?;
    image::decode(&b, COVER.load(Relaxed)).ok()
}

struct Watch {
    session: Session,
    tokens: [i64; 3],
}
impl Watch {
    fn new(session: Session, tx: &Worker<Cmd>) -> Result<Watch> {
        let send = |c: Cmd| {
            let tx = tx.clone();
            move || {
                tx.send(c);
                Ok(())
            }
        };
        let (a, b, c) = (send(Cmd::Song), send(Cmd::Changed), send(Cmd::Changed));
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| a()))?,
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| b()))?,
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| c()))?,
        ];
        Ok(Watch { session, tokens })
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
    }
}

fn read(s: &Session, song: &(String, String, Option<Arc<Pixels>>), sources: usize) -> Result<Track> {
    let i = s.GetPlaybackInfo()?;
    let c = i.Controls()?;
    let t = s.GetTimelineProperties()?;
    let playing = i.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let end = t.EndTime()?.Duration as f64 / TICKS - t.StartTime()?.Duration as f64 / TICKS;
    // The position is as old as its timestamp says.
    let stamp = t.LastUpdatedTime()?.UniversalTime as f64 / TICKS - 11_644_473_600.0;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let age = if playing && stamp > 1e9 { (now - stamp).clamp(0.0, 6.0 * 3600.0) } else { 0.0 };
    Ok(Track {
        app: s.SourceAppUserModelId()?.to_string(),
        title: song.0.clone(),
        artist: song.1.clone(),
        cover: song.2.clone(),
        playing,
        position: (t.Position()?.Duration as f64 / TICKS + age).max(0.0),
        duration: end.max(0.0),
        at: Instant::now(),
        can_next: c.IsNextEnabled()?,
        can_prev: c.IsPreviousEnabled()?,
        can_seek: c.IsPlaybackPositionEnabled()? && end > 0.0,
        sources,
    })
}

struct Players {
    m: Manager,
    watch: Option<Watch>,
    picked: Option<String>,
    song: (String, String, Option<Arc<Pixels>>),
    last: Option<Track>,
    transports: Vec<Transport>,
    players: Vec<Player>,
    sequence: u64,
    all: Vec<Session>,
    post: Post<Option<Track>>,
    post_players: Post<Vec<Player>>,
}
impl Players {
    fn new(me: &Worker<Cmd>, post: Post<Option<Track>>, post_players: Post<Vec<Player>>) -> Option<Players> {
        let m = Manager::RequestAsync().and_then(|a| a.join()).ok()?;
        let tx = me.clone();
        let _ = m.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            tx.send(Cmd::Sessions);
            Ok(())
        }));
        let tx = me.clone();
        let _ = m.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            tx.send(Cmd::Sessions);
            Ok(())
        }));
        Some(Players { m, watch: None, picked: None, song: Default::default(), last: None, transports: vec![], players: vec![], sequence: 0, all: vec![], post, post_players })
    }
    fn turn(&mut self, me: &Worker<Cmd>, mut cmd: Cmd) {
        if cmd == Cmd::Sessions {
            self.all = self.m.GetSessions().map(|v| v.into_iter().collect()).unwrap_or_default();
            // A stale preview click must never control a replacement session.
            let transport = |s: &Session| {
                self.sequence += 1;
                Transport::new(self.sequence, s.clone(), me).ok()
            };
            self.transports = self.all.iter().filter_map(transport).collect();
        }
        if let Cmd::Preview(key, button) = cmd {
            if let Some(p) = self.transports.iter().find(|p| p.key == key) {
                let _ = p.press(button);
            }
        }
        if matches!(cmd, Cmd::Sessions | Cmd::Players) {
            let next: Vec<_> = self.transports.iter().filter_map(|p| p.state().ok()).collect();
            if self.players != next {
                self.players = next;
                (self.post_players)(self.players.clone());
            }
        }
        let name = |s: &Session| s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
        if cmd == Cmd::Other && self.all.len() > 1 {
            let at = self.watch.as_ref().and_then(|w| self.all.iter().position(|s| name(s) == name(&w.session))).unwrap_or(0);
            self.picked = Some(name(&self.all[(at + 1) % self.all.len()]));
        }
        if matches!(cmd, Cmd::Sessions | Cmd::Other) || self.watch.is_none() {
            let chosen = self.picked.as_ref().and_then(|p| self.all.iter().find(|s| name(s) == *p).cloned()).or_else(|| self.m.GetCurrentSession().ok());
            let same = matches!((&self.watch, &chosen), (Some(w), Some(c)) if w.session == *c);
            if !same {
                self.watch = chosen.and_then(|c| Watch::new(c, me).ok());
                cmd = Cmd::Song;
            }
        }
        if let Some(w) = &self.watch {
            let s = &w.session;
            let _ = match cmd {
                Cmd::Toggle => s.TryTogglePlayPauseAsync().map(|_| ()),
                Cmd::Next => s.TrySkipNextAsync().map(|_| ()),
                Cmd::Prev => s.TrySkipPreviousAsync().map(|_| ()),
                Cmd::Seek(t) => s.TryChangePlaybackPositionAsync((t * TICKS) as i64).map(|_| ()),
                _ => Ok(()),
            };
            if cmd == Cmd::Song {
                if let Ok(p) = s.TryGetMediaPropertiesAsync().and_then(|a| a.join()) {
                    let title = p.Title().map(|t| t.to_string()).unwrap_or_default();
                    let artist = p.Artist().map(|t| t.to_string()).unwrap_or_default();
                    let new = p.Thumbnail().ok().and_then(|t| cover(&t));
                    // Keep the same picture object when nothing changed, so nothing is redrawn.
                    let keep = self.song.0 == title && self.song.1 == artist && self.song.2.as_deref() == new.as_ref();
                    if !keep {
                        self.song = (title, artist, new.map(Arc::new));
                    }
                }
            }
        } else {
            self.song = Default::default();
        }
        let now = self.watch.as_ref().and_then(|w| read(&w.session, &self.song, self.all.len()).ok()).filter(|t| !t.title.is_empty());
        if now != self.last {
            self.last = now.clone();
            (self.post)(now);
        }
    }
}

pub fn start(post: Post<Option<Track>>, post_players: Post<Vec<Player>>) -> Worker<Cmd> {
    let mut players = None;
    let w = Worker::staying("media", move |me, all| {
        if players.is_none() {
            players = Players::new(me, post.clone(), post_players.clone());
        }
        let p = players.as_mut()?;
        for (i, c) in all.iter().enumerate() {
            // Players announce every change several times over.
            if *c != Cmd::Changed || i + 1 == all.len() {
                p.turn(me, *c);
            }
        }
        None
    });
    w.send(Cmd::Sessions);
    w
}
