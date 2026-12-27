//! A second copy of the program that asks the shell of Windows about apps and pictures. Whoever asks it, in his own
//! process, keeps what it needed for that: some 7 MB and a few threads, for as long as he lives. So the copy is started
//! when there is something to ask, and ends a few seconds after the last answer.
use smooth_platform::image::Pixels;
use smooth_platform::util::{guarded, thread};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

/// How a copy of the program is told to be the helper.
pub const HELP: &str = "--ask";
/// How long it waits for further questions. Whoever searches in Start asks again with every letter.
const STAY: Duration = Duration::from_secs(12);
/// Something it was asked about hangs: a drive that is asleep, or a program that adds itself to the shell.
const HUNG: Duration = Duration::from_secs(60);
/// Windows takes some 35 ms for one icon of a store app, hence several at once.
const HANDS: usize = 6;

/// What comes back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub words: Vec<String>,
    pub pictures: Vec<Option<Pixels>>,
}
type Question = Vec<String>;
/// Whom to tell. Whatever becomes of the question he hears of it, if only that there will be no answer (`None`).
struct Reply(Option<Box<dyn FnOnce(Option<Answer>) + Send>>);
impl Reply {
    fn give(mut self, a: Answer) {
        if let Some(tell) = self.0.take() {
            tell(Some(a));
        }
    }
}
impl Drop for Reply {
    fn drop(&mut self) {
        if let Some(tell) = self.0.take() {
            tell(None);
        }
    }
}
/// What was asked, by its number, and when.
type Waiting = Arc<Mutex<HashMap<u32, (Reply, Instant)>>>;
type Line = Sender<(Question, Reply)>;

#[derive(Clone)]
pub struct Helper {
    work: fn(&[String]) -> Answer,
    /// How long a question may take.
    pub patience: Duration,
    /// To the thread that talks to the helper, while there is one.
    line: Arc<Mutex<Option<Line>>>,
}
impl Helper {
    /// `work` answers a question. It runs in the other process, and here only if that cannot be started.
    pub fn new(work: fn(&[String]) -> Answer) -> Helper {
        Helper { work, patience: HUNG, line: Default::default() }
    }
    /// The answer arrives on another thread; `None` if the helper came to grief over it, or takes too long.
    pub fn ask(&self, question: Question, reply: impl FnOnce(Option<Answer>) + Send + 'static) {
        let mut line = self.line.lock().unwrap();
        let tx = line.get_or_insert_with(|| {
            let (tx, rx) = channel();
            let me = self.clone();
            thread("helper", move || {
                let mut left = None;
                while let Some(first) = left.take().or_else(|| me.next(&rx)) {
                    match start() {
                        Some(child) => left = talk(child, first, &rx, me.patience),
                        None => first.1.give((me.work)(&first.0)),
                    }
                }
            });
            tx
        });
        let unsent = tx.send((question, Reply(Some(Box::new(reply)))));
        // No thread, so nobody listens. The next one to ask tries again.
        if unsent.is_err() {
            *line = None;
        }
        drop(line);
        drop(unsent);
    }
    /// Hangs up when there is nothing left to ask.
    fn next(&self, rx: &Receiver<(Question, Reply)>) -> Option<(Question, Reply)> {
        let mut line = self.line.lock().unwrap();
        let next = rx.try_recv().ok();
        if next.is_none() {
            *line = None;
        }
        next
    }
}

fn start() -> Option<Child> {
    let exe = std::env::current_exe().ok()?;
    Command::new(exe).args([HELP, env!("CARGO_PKG_VERSION")]).stdin(Stdio::piped()).stdout(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0).spawn().ok()
}

/// Pass questions on until there are no more for a while. Returns one that came too late for this helper.
fn talk(mut child: Child, first: (Question, Reply), rx: &Receiver<(Question, Reply)>, patience: Duration) -> Option<(Question, Reply)> {
    let (Some(mut to), Some(mut from)) = (child.stdin.take(), child.stdout.take()) else { return None };
    let waiting = Waiting::default();
    let theirs = waiting.clone();
    thread("answers", move || {
        while let Some((n, b)) = read(&mut from) {
            let reply = theirs.lock().unwrap().remove(&n);
            if let (Some((reply, _)), Some(a)) = (reply, unpack(&b)) {
                reply.give(a);
            }
        }
        // It has ended. Nobody else is going to answer.
        let lost = std::mem::take(&mut *theirs.lock().unwrap());
        drop(lost);
    });
    let (mut next, mut n, mut left) = (Some(first), 0, None);
    loop {
        if let Some((question, reply)) = next.take() {
            n += 1;
            let asked = Answer { words: question, pictures: vec![] };
            waiting.lock().unwrap().insert(n, (reply, Instant::now()));
            if write(&mut to, n, &pack(&asked)).is_err() {
                // It ended some time ago, which has nothing to do with this question, unless it was the only one.
                left = waiting.lock().unwrap().remove(&n).filter(|_| n > 1).map(|w| (asked.words, w.0));
                break;
            }
        }
        let oldest = waiting.lock().unwrap().values().map(|w| w.1).min();
        let time = oldest.map_or(STAY, |t| patience.saturating_sub(t.elapsed()).min(STAY));
        match rx.recv_timeout(time) {
            Ok(q) => next = Some(q),
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) if oldest.is_none() => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        // Whatever it hangs on, it does not get away from it by itself.
        if waiting.lock().unwrap().values().any(|w| w.1.elapsed() >= patience) {
            let _ = child.kill();
            left = next;
            break;
        }
    }
    // Without questions it ends.
    drop(to);
    let _ = child.wait();
    let lost = std::mem::take(&mut *waiting.lock().unwrap());
    drop(lost);
    left
}

/// The helper itself: answers until nobody asks any more.
pub fn serve(version: &str, work: fn(&[String]) -> Answer) {
    // While an update is put in place the program that asks is still the old one, with words of its own.
    if version != env!("CARGO_PKG_VERSION") {
        return;
    }
    let (tx, rx) = channel::<(u32, Question)>();
    let (rx, out) = (Arc::new(Mutex::new(rx)), Arc::new(Mutex::new(std::io::stdout())));
    let (busy, end) = channel::<()>();
    for _ in 0..HANDS {
        let (rx, out, busy) = (rx.clone(), out.clone(), busy.clone());
        thread("hand", move || {
            let _busy = busy;
            loop {
                let Ok((n, q)) = rx.lock().unwrap().recv() else { return };
                // Nothing at all: it went wrong.
                let a = guarded(|| work(&q)).map_or(vec![], |a| pack(&a));
                if write(&mut *out.lock().unwrap(), n, &a).is_err() {
                    return;
                }
            }
        });
    }
    drop(busy);
    let mut from = std::io::stdin().lock();
    while let Some((n, b)) = read(&mut from) {
        let _ = tx.send((n, unpack(&b).unwrap_or_default().words));
    }
    drop(tx);
    // Whoever asked is content or gone, so nothing is worth waiting for longer.
    let _ = end.recv_timeout(STAY);
}

fn write(to: &mut impl Write, n: u32, b: &[u8]) -> std::io::Result<()> {
    let mut head = [0; 8];
    head[..4].copy_from_slice(&n.to_le_bytes());
    head[4..].copy_from_slice(&(b.len() as u32).to_le_bytes());
    to.write_all(&head)?;
    to.write_all(b)?;
    to.flush()
}
fn read(from: &mut impl Read) -> Option<(u32, Vec<u8>)> {
    let (mut n, mut len) = ([0; 4], [0; 4]);
    from.read_exact(&mut n).ok()?;
    from.read_exact(&mut len).ok()?;
    let mut b = vec![0; u32::from_le_bytes(len) as usize];
    from.read_exact(&mut b).ok()?;
    Some((u32::from_le_bytes(n), b))
}

fn pack(a: &Answer) -> Vec<u8> {
    let mut b = vec![];
    let number = |b: &mut Vec<u8>, n: usize| b.extend((n as u32).to_le_bytes());
    number(&mut b, a.words.len());
    for w in &a.words {
        number(&mut b, w.len());
        b.extend(w.as_bytes());
    }
    for p in &a.pictures {
        let (w, h, bgra) = p.as_ref().map_or((0, 0, &[][..]), |p| (p.w, p.h, &p.bgra));
        number(&mut b, w as usize);
        number(&mut b, h as usize);
        b.extend(bgra);
    }
    b
}
fn unpack(mut b: &[u8]) -> Option<Answer> {
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (a, rest) = b.split_at_checked(n)?;
        *b = rest;
        Some(a)
    }
    fn number(b: &mut &[u8]) -> Option<usize> {
        Some(u32::from_le_bytes(take(b, 4)?.try_into().ok()?) as usize)
    }
    let mut a = Answer::default();
    for _ in 0..number(&mut b)? {
        let n = number(&mut b)?;
        a.words.push(String::from_utf8(take(&mut b, n)?.to_vec()).ok()?);
    }
    while !b.is_empty() {
        let (w, h) = (number(&mut b)?, number(&mut b)?);
        let bgra = take(&mut b, w.checked_mul(h)?.checked_mul(4)?)?.to_vec();
        a.pictures.push((w > 0).then_some(Pixels { w: w as u32, h: h as u32, bgra }));
    }
    Some(a)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn answers_arrive_as_they_were_sent() {
        let p = Pixels { w: 2, h: 1, bgra: (0..8).collect() };
        for a in [
            Answer::default(),
            Answer { words: vec!["zażółć".into(), String::new()], pictures: vec![] },
            Answer { words: vec!["x".into()], pictures: vec![Some(p.clone()), None, Some(p.clone())] },
        ] {
            let mut b = vec![];
            write(&mut b, 7, &pack(&a)).unwrap();
            let (n, body) = read(&mut &b[..]).unwrap();
            assert_eq!((n, unpack(&body)), (7, Some(a)));
            assert!(read(&mut &b[..b.len() - 1]).is_none(), "cut off");
        }
        let whole = pack(&Answer { words: vec!["ab".into()], pictures: vec![Some(p)] });
        for n in 1..whole.len() {
            // Only the end of the words is a place where it could end.
            assert_eq!(unpack(&whole[..n]).is_some(), n == 10, "{n}");
        }
    }
}
