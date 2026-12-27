//! Work done away from the interface: files, network, pictures. Each job sends its result back.
use crate::helper::{Answer, Helper};
use smooth_core::agents::Agent;
use smooth_core::color::Color;
use smooth_core::date::{self, Date};
use smooth_core::feeds::{self, Town, Weather};
use smooth_core::i18n::{tr, Tongue};
use smooth_core::ics::{self, Event};
use smooth_core::removal::{Entry, Remove};
use smooth_core::stash::{is_shot, Picture, StashKind};
use smooth_core::tasks::Shortcut;
use smooth_core::usage::{self, Plan};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use smooth_platform::util::{data_dir, hwnd, thread, to_local, Worker};
use smooth_platform::Post;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{E_FAIL, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

/// Everything that arrives from other threads.
pub enum Msg {
    Key(os::keys::Key),
    Track(Option<os::media::Track>),
    Players(Vec<os::media::Player>),
    Levels([f32; os::audio::BANDS]),
    Sound(os::audio::Sound),
    Net(os::net::Net),
    Screens(Vec<os::power::Screen>),
    InUse(os::privacy::InUse),
    Notes(os::notify::Event),
    Tray(os::tray::Event),
    Windows(os::wins::Change),
    Stats(os::stats::Stats, Option<Vec<os::stats::Process>>),
    Copied(Copied),
    /// The pointer moves with something dragged out of the stash.
    Dragged,
    /// It has been let go; `true` when somebody took it.
    Taken(bool),
    Icon(String, Option<Pixels>),
    /// Nobody could say what the picture for this key is, or which apps there are (`LIST`).
    Lost(String),
    /// How the computer uses its power.
    Power(Option<os::power::Mode>, Vec<os::power::Plan>),
    /// A picture for the clipboard, by the number it has in the stash; `true` when it is to be pasted.
    Ready(u64, Option<os::clipboard::Clip>, bool),
    /// The id and the name of an app that is gone, or what went wrong.
    Uninstalled(String, String, Result<(), String>),
    Apps(Vec<os::apps::App>),
    /// Installed apps changed on this computer.
    AppsChanged,
    /// What is pinned to the Windows taskbar.
    Pins(Vec<Shortcut>),
    Name(String, String),
    Recent(Vec<(String, String)>),
    Files(String, Vec<os::files::Hit>),
    Weather(Option<Weather>),
    Towns(Vec<Town>),
    Events(Vec<Event>),
    Github(Vec<(Date, u8, u32)>),
    Limits(Vec<Plan>, Found),
    Release(crate::update::Answer),
    /// How much of the new version is here, 0–1.
    Fetched(f32),
    /// It is in place, or what went wrong.
    Updated(Result<(), String>),
    /// The threads of T3 Code, if they could be read.
    Agents(Option<Vec<Agent>>),
    /// A small picture of the desktop, its colour, and blurred ones for glass, by screen.
    Wallpaper(Pixels, Option<Color>, Vec<(isize, Pixels)>),
    Wallpapers(Vec<String>),
    ChosenIcon(String, String),
    /// Colour under the pointer while picking; `true` when it was clicked.
    Picked(Option<(Color, i32, i32, bool)>),
}

/// A way back to the interface's thread, which it wakes up.
#[derive(Clone)]
pub struct Link {
    tx: Sender<Msg>,
    host: isize,
    woken: Arc<AtomicBool>,
    helper: Helper,
}
impl Link {
    pub fn new(host: isize) -> (Link, Receiver<Msg>) {
        let (tx, rx) = channel();
        (Link { tx, host, woken: Default::default(), helper: Helper::new(work) }, rx)
    }
    pub fn send(&self, m: Msg) {
        let _ = self.tx.send(m);
        // One wake-up is enough for any number of messages.
        if !self.woken.swap(true, SeqCst) {
            unsafe {
                let _ = PostMessageW(Some(hwnd(self.host)), crate::win::WAKE, WPARAM(0), LPARAM(0));
            }
        }
    }
    /// Call before reading the messages.
    pub fn awake(&self) {
        self.woken.store(false, SeqCst);
    }
    pub fn post<T: 'static>(&self, wrap: fn(T) -> Msg) -> Post<T> {
        let me = Mutex::new(self.clone());
        Arc::new(move |v| me.lock().unwrap().send(wrap(v)))
    }
}

/// What the helper does when it is asked, by the first word.
pub fn work(q: &[String]) -> Answer {
    let arg = |i: usize| q.get(i).map_or("", |s| s.as_str());
    let number = |i: usize| arg(i).parse::<i32>().unwrap_or(0);
    let words = |words| Answer { words, pictures: vec![] };
    match arg(0) {
        "picture" => {
            crate::icons::SIZE.store(number(2), SeqCst);
            Answer { words: vec![], pictures: vec![crate::icons::load(arg(1))] }
        }
        "pins" => words(os::apps::taskbar_pins().into_iter().flat_map(|p| [p.id, p.program, p.file]).collect()),
        "apps" => words(all_apps().into_iter().flat_map(app_words).collect()),
        "recent" => words(os::apps::recent(6).into_iter().flat_map(<[String; 2]>::from).collect()),
        "name" => words(vec![os::apps::sender_name(arg(1))]),
        "get" => words(match os::web::get(arg(1)) {
            Ok(text) => vec![text],
            Err(e) => vec![e.message(), e.code().0.to_string()],
        }),
        "wallpaper" => {
            let small = os::wallpaper::pixels(&os::wallpaper::current(number(1), number(2)), 320, 180);
            let blurred = (3..q.len()).step_by(4).map(|i| {
                let (x, y, w, h) = (number(i), number(i + 1), number(i + 2), number(i + 3));
                let mut p = os::wallpaper::pixels(&os::wallpaper::current(x + w / 2, y + h / 2), (w / 8).max(1) as u32, (h / 8).max(1) as u32);
                p.blur(9);
                p
            });
            Answer { words: vec![], pictures: std::iter::once(small).chain(blurred).map(Some).collect() }
        }
        _ => Answer::default(),
    }
}
/// Words that belong together, so many at a time.
fn rows<const N: usize>(words: Vec<String>) -> impl Iterator<Item = [String; N]> {
    let mut words = words.into_iter();
    std::iter::from_fn(move || words.by_ref().take(N).collect::<Vec<_>>().try_into().ok())
}
fn app_words(a: os::apps::App) -> [String; 10] {
    let only = |key| Entry { key, ..Default::default() };
    let (kind, e) = match a.remove {
        Remove::No => ("", Entry::default()),
        Remove::Package(p) => ("package", only(p)),
        Remove::Steam(n) => ("steam", only(n)),
        Remove::Entry(e) => ("entry", e),
        Remove::List => ("list", Entry::default()),
    };
    [a.id, a.name, a.target, a.place, kind.into(), e.key, e.name, e.place, e.icon, e.command]
}
fn app_of([id, name, target, place, kind, key, title, folder, icon, command]: [String; 10]) -> os::apps::App {
    let remove = match kind.as_str() {
        "package" => Remove::Package(key),
        "steam" => Remove::Steam(key),
        "entry" => Remove::Entry(Entry { key, name: title, place: folder, icon, command }),
        "list" => Remove::List,
        _ => Remove::No,
    };
    os::apps::App { id, name, target, place, remove }
}

/// The picture for a key, see `icons`.
pub fn picture(link: &Link, key: String) {
    let (question, link) = (vec!["picture".into(), key.clone(), crate::icons::SIZE.load(SeqCst).to_string()], link.clone());
    link.clone().helper.ask(question, move |a| {
        link.send(match a {
            Some(a) => Msg::Icon(key, a.pictures.into_iter().next().flatten()),
            None => Msg::Lost(key),
        })
    });
}
/// What a program that sends notifications calls itself. Waits for the answer.
pub fn sender_name(link: &Link) -> impl Fn(&str) -> String + Send + use<> {
    let helper = link.helper.clone();
    move |id| {
        let (tx, rx) = channel();
        helper.ask(vec!["name".into(), id.into()], move |a| {
            let _ = tx.send(a.and_then(|a| a.words.into_iter().next()));
        });
        rx.recv().ok().flatten().unwrap_or_default()
    }
}

/// A document from the web. The helper fetches it, because whoever does keeps some 20 libraries for that, 1 MB. Waits for the
/// answer.
pub fn get(link: &Link, url: &str) -> windows::core::Result<String> {
    let (tx, rx) = channel();
    link.helper.ask(vec!["get".into(), url.into()], move |a| {
        let _ = tx.send(a.map(|a| a.words));
    });
    match rx.recv().ok().flatten().unwrap_or_default().as_slice() {
        [text] => Ok(text.clone()),
        [why, code] => Err(windows::core::Error::new(windows::core::HRESULT(code.parse().unwrap_or(E_FAIL.0)), why)),
        _ => Err(E_FAIL.into()),
    }
}

pub struct Copied {
    pub kind: StashKind,
    pub picture: Option<Picture>,
    /// A small version of a screenshot, to show at once.
    pub small: Option<Pixels>,
}

/// Reads what was copied, when told that something was. Programs may take their time to hand it over,
/// and a big picture takes a while to save.
pub fn clips(link: &Link) -> Worker<()> {
    let link = link.clone();
    let mut sequence = 0;
    // Of several in a row only the last is still there.
    Worker::new("clipboard", move |_| {
        // What we copied ourselves is already where it belongs.
        if os::clipboard::owner() == link.host {
            return;
        }
        // Asked first: the program may be gone once its picture has been read.
        let from = os::clipboard::owner_program().unwrap_or_default();
        let plain = |kind| Some(Copied { kind, picture: None, small: None });
        let c = os::clipboard::read_changed(0, &mut sequence).and_then(|c| match c {
            os::clipboard::Clip::Text(t) => plain(StashKind::Text(t)),
            os::clipboard::Clip::Files(f) => plain(StashKind::Files(f)),
            os::clipboard::Clip::Image(p) => keep_picture(&p, None, &from),
            os::clipboard::Clip::Png(b) | os::clipboard::Clip::Both(b, _) => keep_picture(&os::image::decode(&b, 0).ok()?, Some(&b), &from),
        });
        if let Some(c) = c {
            link.send(Msg::Copied(c));
        }
    })
}
/// The longer side of a picture that is looked at closely.
pub const BIG: u32 = 720;
/// Save a picture that was copied. It gets a name that says something wherever it is dragged to, in a
/// folder of its own.
fn keep_picture(p: &Pixels, png: Option<&[u8]>, from: &str) -> Option<Copied> {
    let shot = is_shot(from, os::keys::since_snip());
    let dir = data_dir().join("stash");
    // The same picture gets the same name, so copying it twice keeps it once.
    let sum = p.bgra.as_chunks::<8>().0.iter().fold(p.w as u64 * 31 + p.h as u64, |h, c| (h.rotate_left(5) ^ u64::from_le_bytes(*c)).wrapping_mul(0x517c_c1b7_2722_0a95));
    let own = dir.join(format!("{sum:016x}"));
    // Versions before 0.4 had no folders.
    let old = own.with_extension("png");
    let there = || std::fs::read_dir(&own).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "png"));
    let path = match Some(old).filter(|o| o.exists()).or_else(there) {
        Some(p) => p,
        None => {
            std::fs::create_dir_all(&own).ok()?;
            let what = if shot { tr("Screenshot") } else { tr("Picture") };
            let path = own.join(format!("{what} {}.png", date::stamp(os::util::local_now())));
            match png {
                Some(b) => smooth_core::store::write_atomic(&path, b).ok()?,
                None => os::image::save_png(&path, p).ok()?,
            }
            path
        }
    };
    let k = (BIG as f32 / p.w.max(p.h) as f32).min(1.0);
    Some(Copied {
        picture: Some(Picture { w: p.w, h: p.h, bytes: path.metadata().map_or(0, |m| m.len()), shot }),
        small: shot.then(|| p.shrink((p.w as f32 * k) as u32, (p.h as f32 * k) as u32)),
        kind: StashKind::Image(path.to_string_lossy().into_owned()),
    })
}

/// Measures the computer when asked: `Some(true)` also lists what takes the most memory, `Some(false)` processor.
pub fn stats(link: &Link) -> Worker<Option<bool>> {
    let link = link.clone();
    let mut s = os::stats::Sampler::default();
    Worker::new("stats", move |all| {
        let now = s.sample();
        let top = all.into_iter().next_back().flatten();
        link.send(Msg::Stats(now, top.map(|m| s.top(6, m))));
    })
}

/// What to do about power. Asking Windows for the mode takes 150 ms, so nobody waits for the answer.
pub enum Power {
    Look,
    Mode(os::power::Mode),
    Plan(u128),
}
static POWER: AtomicU64 = AtomicU64::new(0);
pub fn powers(link: &Link) -> Worker<(u64, Power)> {
    let link = link.clone();
    Worker::new("power", move |all| {
        let mut turn = 0;
        for (n, p) in all {
            turn = n;
            match p {
                Power::Look => {}
                Power::Mode(m) => drop(os::power::set_mode(m)),
                Power::Plan(id) => drop(os::power::set_plan(id)),
            }
        }
        let (plans, mode) = (os::power::plans(), os::power::mode());
        // Something else was chosen in the meantime. What was true before that must not come up again.
        if POWER.load(SeqCst) == turn {
            link.send(Msg::Power(mode, plans));
        }
    })
}
pub fn power(to: &Worker<(u64, Power)>, p: Power) {
    to.send((POWER.fetch_add(1, SeqCst) + 1, p));
}

/// Get a picture of the stash ready for the clipboard. Programs want it in two forms, and a large one takes 30 ms and more.
pub fn ready(link: &Link, id: u64, path: String, paste: bool) {
    let link = link.clone();
    thread("picture", move || {
        let clip = std::fs::read(path).ok().map(os::clipboard::ready);
        link.send(Msg::Ready(id, clip, paste));
    });
}

/// Stands for the list of apps where something could not be found out.
pub const LIST: &str = "";
static APPS: AtomicU64 = AtomicU64::new(0);
pub fn apps(link: &Link) {
    let turn = APPS.fetch_add(1, SeqCst) + 1;
    // Quick to read, so the bar does not wait for the list of apps to have its pins.
    let to = link.clone();
    link.helper.ask(vec!["pins".into()], move |a| {
        if let Some(a) = a {
            to.send(Msg::Pins(rows(a.words).map(|[id, program, file]| Shortcut { id, program, file }).collect()));
        }
    });
    let to = link.clone();
    link.helper.ask(vec!["apps".into()], move |a| {
        // A newer scan has started in the meantime.
        if APPS.load(SeqCst) == turn {
            to.send(match a {
                Some(a) => Msg::Apps(rows(a.words).map(app_of).collect()),
                None => Msg::Lost(LIST.into()),
            });
        }
    });
}
fn all_apps() -> Vec<os::apps::App> {
    let mut v = os::apps::installed();
    for g in os::apps::steam() {
        // Steam puts shortcuts of its own into the Start menu.
        if !v.iter().any(|a| a.name == g.name) {
            v.push(g);
        }
    }
    v.sort_by_key(|a| a.name.chars().flat_map(|c| smooth_core::search::fold(c).to_lowercase()).collect::<String>());
    v
}
/// Remove an app, and tell when it is gone. An uninstaller asks questions and starts others to do the
/// work, so what counts is the list of Windows. After ten minutes nobody waits any more.
pub fn uninstall(link: &Link, a: os::apps::App) {
    let link = link.clone();
    thread("uninstall", move || {
        let there = || match &a.remove {
            Remove::Entry(e) => os::apps::listed(e),
            Remove::Steam(_) => os::apps::steam().iter().any(|g| g.id == a.id),
            _ => false,
        };
        let done = match os::apps::uninstall(&a.remove) {
            Ok(false) => return,
            Ok(true) => {
                let mut turns = 0;
                while there() {
                    turns += 1;
                    if turns > 300 {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
                Ok(())
            }
            Err(e) => Err(e),
        };
        link.send(Msg::Uninstalled(a.id, a.name, done));
    });
}
pub fn describe(link: &Link, exe: String) {
    let link = link.clone();
    thread("name", move || {
        let name = os::wins::describe(&exe);
        link.send(Msg::Name(exe, name));
    });
}
pub fn recent(link: &Link) {
    let to = link.clone();
    link.helper.ask(vec!["recent".into()], move |a| {
        if let Some(a) = a {
            to.send(Msg::Recent(rows(a.words).map(|[name, path]| (name, path)).collect()));
        }
    });
}
pub fn wallpapers(link: &Link) {
    let link = link.clone();
    thread("wallpapers", move || link.send(Msg::Wallpapers(os::wallpaper::choices(60))));
}

static QUERY: AtomicU64 = AtomicU64::new(0);
pub fn files(link: &Link, query: String) {
    let link = link.clone();
    let turn = QUERY.fetch_add(1, SeqCst) + 1;
    thread("files", move || {
        const MAX: usize = 8;
        // Something else may be typed in the meantime.
        let current = || QUERY.load(SeqCst) == turn;
        let mut hits = os::files::search(&query, MAX).unwrap_or_default();
        if current() {
            link.send(Msg::Files(query.clone(), hits.clone()));
        }
        if hits.len() < MAX && current() {
            let more = os::files::elsewhere(&query, MAX - hits.len());
            if !more.is_empty() && current() {
                hits.extend(more);
                link.send(Msg::Files(query, hits));
            }
        }
    });
}

pub fn weather(link: &Link, t: &Town) {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.3}&longitude={:.3}&current=temperature_2m,apparent_temperature,relative_humidity_2m,wind_speed_10m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=7",
        t.lat, t.lon
    );
    let link = link.clone();
    thread("weather", move || link.send(Msg::Weather(get(&link, &url).ok().and_then(|j| feeds::weather(&j)))));
}
pub fn towns(link: &Link, name: &str) {
    let lang = match smooth_core::i18n::tongue() {
        Tongue::English => "en",
        Tongue::Polish => "pl",
        Tongue::German => "de",
    };
    let url = format!("https://geocoding-api.open-meteo.com/v1/search?count=6&language={lang}&name={}", smooth_core::search::encode(name));
    let link = link.clone();
    thread("towns", move || link.send(Msg::Towns(get(&link, &url).map(|j| feeds::towns(&j)).unwrap_or_default())));
}
/// Calendars from last year to next year; a calendar that cannot be fetched keeps its last copy.
pub fn calendars(link: &Link, urls: Vec<String>) {
    let link = link.clone();
    thread("calendars", move || {
        let today = Date::of(os::util::local_now());
        let dir = data_dir().join("calendars");
        let _ = std::fs::create_dir_all(&dir);
        let mut all = vec![];
        for u in &urls {
            let copy = dir.join(format!("{:016x}.ics", hash(u)));
            let text = match get(&link, u) {
                Ok(t) if t.contains("BEGIN:VCALENDAR") => {
                    let _ = smooth_core::store::write_atomic(&copy, t.as_bytes());
                    t
                }
                _ => std::fs::read_to_string(&copy).unwrap_or_default(),
            };
            all.extend(ics::events(&text, today.add(-60), today.add(370), &to_local));
        }
        all.sort_by_key(|e| e.start);
        link.send(Msg::Events(all));
    });
}
fn hash(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}
pub fn github(link: &Link, user: &str) {
    if user.is_empty() || !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return;
    }
    let url = format!("https://github.com/users/{user}/contributions");
    let link = link.clone();
    thread("github", move || {
        if let Ok(t) = get(&link, &url) {
            link.send(Msg::Github(feeds::contributions(&t)));
        }
    });
}

/// Where the status line command leaves what Claude Code told it.
pub fn claude_file() -> PathBuf {
    data_dir().join("claude.json")
}
fn age(p: &std::path::Path) -> Option<i64> {
    Some(p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64)
}
/// What the search for limits came upon.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// Accounts T3 Code knows; `None` when it is not on this PC.
    pub t3: Option<usize>,
    /// Accounts in each source of one's own.
    pub own: Vec<usize>,
}

/// Where T3 Code keeps the state of its providers, one file for each.
fn t3_files() -> Option<Vec<PathBuf>> {
    let dir = std::fs::read_dir(os::agents::root()?.join("caches")).ok()?;
    let mut v: Vec<_> = dir.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    v.sort();
    Some(v)
}
pub fn agents(link: &Link) {
    let link = link.clone();
    thread("agents", move || {
        let rows = os::agents::root().and_then(|r| os::agents::read(&r));
        link.send(Msg::Agents(rows.map(|r| smooth_core::agents::agents(&r))));
    });
}
/// Reads the limits the tools left on this computer, and whatever else the settings name.
pub fn limits(link: &Link, cfg: &smooth_core::config::Ai) {
    let (link, cfg) = (link.clone(), cfg.clone());
    thread("limits", move || {
        let f = claude_file();
        let mut all: Vec<Plan> = std::fs::read_to_string(&f).ok().and_then(|t| usage::claude(&t, age(&f)?)).into_iter().collect();
        if cfg.codex {
            all.extend(codex());
        }
        let files = t3_files();
        let mut t3: Vec<Plan> = files.iter().flatten().filter_map(|f| usage::t3(&std::fs::read_to_string(f).ok()?)).collect();
        // It reads all accounts together, so one that stayed behind was removed there.
        let newest = t3.iter().map(|p| p.seen).max().unwrap_or(0);
        t3.retain(|p| p.seen > newest - 86400);
        let mut found = Found { t3: files.map(|_| t3.len()), own: vec![] };
        if cfg.t3 {
            all.extend(t3);
        }
        for s in &cfg.sources {
            let own = match s.starts_with("https://") {
                true => usage::own(&fetched(&link, s), s, os::util::now()),
                false => std::fs::read_to_string(s).map(|t| usage::own(&t, s, age(s.as_ref()).unwrap_or(0))).unwrap_or_default(),
            };
            found.own.push(own.len());
            all.extend(own);
        }
        all = usage::merge(all);
        // Claude and Codex first, accounts of one service together.
        let maker: Vec<String> = all.iter().map(|p| p.maker.clone()).collect();
        all.sort_by_key(|p| match p.id.as_str() {
            "claude" => 0,
            "codex" => 1,
            _ => 2 + maker.iter().position(|m| *m == p.maker).unwrap_or(0),
        });
        link.send(Msg::Limits(all, found));
    });
}
/// A page, asked for at most every five minutes.
fn fetched(link: &Link, url: &str) -> String {
    static KEPT: Mutex<Vec<(String, Instant, String)>> = Mutex::new(vec![]);
    let mut kept = KEPT.lock().unwrap();
    if let Some(k) = kept.iter().find(|k| k.0 == url && k.1.elapsed().as_secs() < 290) {
        return k.2.clone();
    }
    let text = get(link, url).unwrap_or_default();
    kept.retain(|k| k.0 != url);
    kept.push((url.into(), Instant::now(), text.clone()));
    text
}
fn codex() -> Option<Plan> {
    use std::io::{Read, Seek, SeekFrom};
    let root = PathBuf::from(std::env::var_os("USERPROFILE")?).join(r".codex\sessions");
    // Year, month, day: the newest folders are the last ones by name.
    let newest = |p: &PathBuf| {
        let mut v: Vec<PathBuf> = std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v.reverse();
        v
    };
    let days = newest(&root).into_iter().take(2).flat_map(|y| newest(&y).into_iter().take(2)).flat_map(|m| newest(&m).into_iter().take(4));
    let mut files: Vec<_> = days.take(6).flat_map(|d| newest(&d)).filter_map(|f| Some((age(&f)?, f))).collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    files.iter().take(5).find_map(|(at, f)| {
        // The limits are repeated all the time, so the end of the file is enough.
        let mut f = std::fs::File::open(f).ok()?;
        let len = f.metadata().ok()?.len();
        f.seek(SeekFrom::Start(len.saturating_sub(512 << 10))).ok()?;
        let mut b = vec![];
        f.read_to_end(&mut b).ok()?;
        usage::codex(&String::from_utf8_lossy(&b), *at)
    })
}

/// `screens`: the ones that need a blurred picture, as id, x, y, width, height.
pub fn wallpaper(link: &Link, main: (i32, i32), screens: Vec<(isize, i32, i32, i32, i32)>) {
    let numbers = [main.0, main.1].into_iter().chain(screens.iter().flat_map(|s| [s.1, s.2, s.3, s.4]));
    let question = std::iter::once("wallpaper".to_string()).chain(numbers.map(|n| n.to_string())).collect();
    let to = link.clone();
    link.helper.ask(question, move |a| {
        let mut p = a.into_iter().flat_map(|a| a.pictures).flatten();
        let Some(small) = p.next() else { return };
        let accent = smooth_core::color::accent(&small.rgba());
        // The island for it is 74 units wide.
        to.send(Msg::Wallpaper(small.shrink(160, 90), accent, screens.iter().map(|s| s.0).zip(p).collect()));
    });
}

/// Let the user choose a picture for an app.
pub fn choose_icon(link: &Link, id: String) {
    let link = link.clone();
    thread("icon", move || {
        if let Some(p) = crate::pick::file() {
            link.send(Msg::ChosenIcon(id, p));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_goes_wrong_in_the_helper_comes_back_as_it_was() {
        // Nothing is fetched unencrypted, so this never leaves the computer.
        let a = work(&["get".into(), "http://localhost/".into()]);
        assert_eq!(a.words.get(1), Some(&windows::Win32::Foundation::E_INVALIDARG.0.to_string()));
        let missing = windows::core::Error::from_hresult(windows::core::HRESULT("-2145844844".parse().unwrap()));
        assert!(os::web::missing(&missing));
    }
    #[test]
    fn apps_come_back_from_the_helper_as_they_went() {
        let e = Entry { key: "2Mail".into(), name: "Mail 2".into(), place: r"C:\Mail".into(), icon: r"C:\Mail\m.exe,0".into(), command: "msi".into() };
        let all = [Remove::No, Remove::Package("P_1".into()), Remove::Steam("440".into()), Remove::Entry(e), Remove::List];
        let apps = all.map(|remove| os::apps::App { id: "i".into(), name: "ł".into(), target: r"C:\t.exe".into(), place: String::new(), remove });
        let words: Vec<String> = apps.iter().cloned().flat_map(app_words).collect();
        assert_eq!(rows(words.clone()).map(app_of).collect::<Vec<_>>(), apps);
        assert_eq!(rows::<10>(words[..19].to_vec()).count(), 1, "half an app is none");
    }
}
