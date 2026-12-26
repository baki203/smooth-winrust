//! A folder window made in advance. The shell, the fonts and the lists of a new one take 0.1 s to load, so the program keeps
//! one more window ready: hidden, without a folder, in a process of its own (`--standby`). A start only tells it the folder
//! (`order.rs`) and ends; the window is then like any other, and the next one is made behind it. When there is none, when it
//! was made for other settings or does not answer in time, the start opens its window itself.
#![allow(unsafe_op_in_unsafe_fn)]

mod identity;
mod order;

use super::*;
use identity::{Settings, settings, who};
use order::{Order, changes, fresh, now_ms};
use std::{cell::Cell, ffi::OsString};
use windows_sys::Win32::{Graphics::Gdi::{CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject}, System::{DataExchange::COPYDATASTRUCT, Threading::*}};

pub(crate) use order::Order as Adopted;

pub(super) const ARG: &str = "--standby";
/// A message-only window: found per desktop, seen by nobody else. The tests must not catch a start of the user's.
const CLASS: &str = if cfg!(test) { "WinRustExplorerStandbyTest" } else { "WinRustExplorerStandby" };
const MAGIC: usize = 0x5258_5342;
/// How long a start waits for the answer.
const WAIT_MS: u32 = 100;
pub(super) const TIMER: usize = 15; // of a folder window or the desktop: make the next one; of a waiting one: `rest` or `retire`

static WAITING: AtomicBool = AtomicBool::new(false);
/// This process holds a window that nobody has asked for yet.
pub(super) fn waiting() -> bool { WAITING.load(Relaxed) }

thread_local! {
    static HELPER: Cell<HWND> = const { Cell::new(ptr::null_mut()) };
    static MADE_FOR: RefCell<Option<(String, Settings)>> = const { RefCell::new(None) };
    static STALE: Cell<bool> = const { Cell::new(false) }; // a setting changed: another one takes its place
    static REHEARSING: Cell<bool> = const { Cell::new(false) }; // the window holds a folder of ours for a moment
}

/// Not for an administrator's process: its window would open folders of others with those rights, or the other way round.
/// RX_STANDBY=0 switches it off, to measure or to look for a fault.
fn allowed() -> bool { env::var_os("RX_STANDBY").is_none_or(|v| v != "0") && !winrust_common::proc::elevated() }

fn waiting_window() -> HWND { unsafe { FindWindowExW(HWND_MESSAGE, ptr::null_mut(), w(CLASS).as_ptr(), ptr::null()) } }

/// The program was started normally; "minimized", "hidden" and the like need a window of its own.
pub(super) fn started_normally() -> bool {
    let mut si: STARTUPINFOW = unsafe { std::mem::zeroed() };
    unsafe { GetStartupInfoW(&mut si) };
    si.dwFlags & STARTF_USESHOWWINDOW == 0 || matches!(i32::from(si.wShowWindow), SW_SHOWNORMAL | SW_SHOW | SW_SHOWDEFAULT)
}

/// Gives `dir` to the waiting window; false = there is none for us, the caller opens one itself.
pub(super) fn hand_over(dir: &Path, pick: Option<&str>) -> bool {
    if !allowed() { return false; }
    let to = waiting_window();
    if to.is_null() { return false; }
    let Some(who) = who() else { return false };
    let order = Order { who, sent: now_ms(), dir: dir.into(), pick: pick.map(Into::into), cwd: env::current_dir().unwrap_or_default(), vars: env::vars_os().collect() };
    let text = order.encode();
    let (mut pid, mut taken) = (0, 0usize);
    unsafe {
        GetWindowThreadProcessId(to, &mut pid);
        AllowSetForegroundWindow(pid); // we were started by a click, it was not
        let c = COPYDATASTRUCT { dwData: MAGIC, cbData: (text.len() * 2) as u32, lpData: text.as_ptr() as *mut _ };
        SendMessageTimeoutW(to, WM_COPYDATA, 0, &c as *const _ as isize, SMTO_ABORTIFHUNG | SMTO_BLOCK, WAIT_MS, &mut taken) != 0 && taken == 1
    }
}

/// `h` is shown: the next one is made once it had time to settle.
pub(super) fn soon(h: HWND, ms: u32) { unsafe { SetTimer(h, TIMER, ms, None) }; }

/// Starts the process that makes the next window, unless one is there. It inherits no handle and holds no folder.
fn start_next() {
    if !allowed() || !waiting_window().is_null() { return; }
    let Ok(exe) = env::current_exe() else { return };
    let (mut line, root) = (w(&format!("\"{}\" {ARG}", exe.display())), w(&env::var("SystemRoot").unwrap_or_else(|_| r"C:\".into())));
    unsafe {
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = size_of::<STARTUPINFOW>() as u32;
        si.dwFlags = STARTF_FORCEOFFFEEDBACK; // no busy pointer
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        if CreateProcessW(ptr::null(), line.as_mut_ptr(), ptr::null(), ptr::null(), 0, IDLE_PRIORITY_CLASS, ptr::null(), root.as_ptr(), &si, &mut pi) != 0 {
            CloseHandle(pi.hProcess);
            CloseHandle(pi.hThread);
        }
    }
}

/// `--standby`, before anything is loaded: whether one more is wanted at all.
pub(super) fn begin() -> bool {
    WAITING.store(true, Relaxed);
    let made_for = who().map(|who| (who, settings())); // first: a change from here on is seen
    MADE_FOR.set(made_for);
    allowed() && MADE_FOR.with_borrow(Option::is_some) && waiting_window().is_null()
}

/// Makes the window and paints it once where nobody sees it, then waits. None: another one was faster.
pub(super) unsafe fn host(inst: HINSTANCE, class: &[u16]) -> Option<HWND> {
    let win = opening::create(inst, class);
    rehearse(win);
    warm_input();
    ui::ask_devices(win);
    if !waiting_window().is_null() { return None; }
    listen(inst);
    SetPriorityClass(GetCurrentProcess(), NORMAL_PRIORITY_CLASS); // it uses none, but has to answer at once
    soon(win, 1500);
    Some(win)
}

/// From now on `hand_over` finds this process.
unsafe fn listen(inst: HINSTANCE) {
    let name = w(CLASS);
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(helper_proc), hInstance: inst, lpszClassName: name.as_ptr(), ..std::mem::zeroed() });
    HELPER.set(CreateWindowExW(0, name.as_ptr(), ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, 0 as _, inst, ptr::null()));
}

/// Opens a folder, paints it into memory and takes it away again: the first time is the expensive one.
unsafe fn rehearse(win: HWND) {
    REHEARSING.set(true); // the shell lets messages in: nobody may come now
    opening::place(win, saved_place(), false);
    load(win, env::var_os("SystemRoot").unwrap_or_default().into()); // always there, and on a disk that is awake
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(win, &mut cr);
    let wdc = GetDC(win);
    let (dc, bmp) = (CreateCompatibleDC(wdc), CreateCompatibleBitmap(wdc, cr.right.max(1), cr.bottom.max(1)));
    let old = SelectObject(dc, bmp);
    ui::paint_into(win, dc);
    SelectObject(dc, old);
    DeleteObject(bmp);
    DeleteDC(dc);
    ReleaseDC(win, wdc);
    opening::empty(win);
    REHEARSING.set(false);
}

/// The first focus of a thread loads the text services (IME, touch keyboard), which takes 7 ms.
unsafe fn warm_input() {
    use windows::Win32::{System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance}, UI::TextServices::{CLSID_TF_ThreadMgr, ITfThreadMgr}};
    let Ok(services) = CoCreateInstance::<_, ITfThreadMgr>(&CLSID_TF_ThreadMgr, None, CLSCTX_INPROC_SERVER) else { return };
    if services.Activate().is_ok() { std::mem::forget(services); } // for as long as the thread lives
}

/// Nobody came yet: gives the memory back, except what opening a folder needs.
unsafe fn rest(win: HWND) {
    SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    rehearse(win);
}

/// Goes without a trace; `next`: another one takes its place.
unsafe fn retire(win: HWND, next: bool) {
    DestroyWindow(HELPER.replace(ptr::null_mut()));
    if next { start_next(); }
    DestroyWindow(win);
}

unsafe extern "system" fn helper_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m != WM_COPYDATA { return DefWindowProcW(h, m, wp, lp); }
    let c = &*(lp as *const COPYDATASTRUCT);
    if c.dwData != MAGIC || c.lpData.is_null() { return 0; }
    let text: Vec<u16> = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize).as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
    Order::decode(&text).is_some_and(take) as LRESULT
}

/// Whether this window goes to `order`; the work is done after the answer.
fn take(order: Order) -> bool {
    let win = ST.with_borrow(|st| unsafe { GetAncestor(st.main_list, GA_ROOT) });
    if !waiting() || STALE.get() || REHEARSING.get() { return false; }
    if MADE_FOR.with_borrow(|m| m.as_ref().is_none_or(|(who, made)| *who != order.who || *made != settings())) {
        STALE.set(true);
        unsafe { PostMessageW(win, WM_CLOSE, 0, 0) }; // the window that is opened instead makes the next one
        return false;
    }
    if !fresh(order.sent, now_ms()) { return false; } // last: after a long rest the checks above can take a while
    WAITING.store(false, Relaxed); // once only
    let taken = wm::ADOPT.post(win as isize, order).is_ok();
    WAITING.store(!taken, Relaxed);
    taken
}

unsafe fn adopt(win: HWND, order: Order) {
    DestroyWindow(HELPER.replace(ptr::null_mut()));
    KillTimer(win, TIMER);
    let have: Vec<(OsString, OsString)> = env::vars_os().collect();
    let (set, gone) = changes(&have, &order.vars);
    for (k, v) in set { env::set_var(k, v); }
    for k in gone { env::remove_var(k); }
    let _ = env::set_current_dir(&order.cwd);
    opening::open(win, order.dir, order.pick);
}

/// The messages of a folder window or the desktop that belong to this module.
pub(super) unsafe fn message(h: HWND, m: u32, wp: WPARAM) -> Option<LRESULT> {
    match m {
        wm::WM_ADOPT => adopt(h, wm::ADOPT.take(wp)),
        WM_TIMER if wp == TIMER => {
            KillTimer(h, TIMER);
            if !waiting() { start_next() } else if STALE.get() { retire(h, true) } else { rest(h) }
        }
        _ => {
            // a new look or language: the texts and sizes in here are the old ones. Several come in a row, so not at once
            if waiting() && m == winrust_common::style::msg() { STALE.set(true); soon(h, 3000); }
            return None;
        }
    }
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{sync::mpsc::{Receiver, Sender, channel}, thread, time::{Duration, Instant}};

    /// A waiting process, played by a thread: made for `who`; `awake` false: it does not look at its messages.
    /// Returns the orders it gets, and what ends it.
    fn waits(who: String, awake: bool) -> (Receiver<Order>, Sender<()>, thread::JoinHandle<()>) {
        let ((ready, up), (got, orders), (end, ended)) = (channel(), channel(), channel());
        let t = thread::spawn(move || unsafe {
            let inst = GetModuleHandleW(ptr::null());
            let win = CreateWindowExW(0, w("STATIC").as_ptr(), ptr::null(), WS_POPUP, 0, 0, 0, 0, 0 as _, 0 as _, inst, ptr::null()); // never shown
            ST.with_borrow_mut(|st| st.main_list = win);
            MADE_FOR.set(Some((who, settings())));
            WAITING.store(true, Relaxed);
            listen(inst);
            ready.send(()).unwrap();
            let mut m = std::mem::zeroed();
            while ended.recv_timeout(Duration::from_millis(2)).is_err() {
                while awake && PeekMessageW(&mut m, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if m.message == wm::WM_ADOPT { got.send(wm::ADOPT.take(m.wParam)).unwrap(); } else { DispatchMessageW(&m); }
                }
            }
            DestroyWindow(HELPER.get());
            DestroyWindow(win);
            WAITING.store(false, Relaxed);
        });
        up.recv().unwrap();
        (orders, end, t)
    }

    #[test]
    fn a_start_is_taken_once_or_goes_on_alone() {
        if !allowed() { return; } // an administrator's process hands nothing over
        let dir = Path::new(r"C:\Ordner ü");
        assert!(!hand_over(dir, None), "nobody waits");

        let (orders, end, t) = waits(who().unwrap(), true);
        assert!(hand_over(dir, Some("a.txt")));
        let o = orders.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!((o.dir.as_path(), o.pick.as_deref(), o.cwd), (dir, Some("a.txt"), env::current_dir().unwrap()));
        assert!(!hand_over(dir, None), "it is a window of the user's now");
        end.send(()).unwrap();
        t.join().unwrap();

        let (orders, end, t) = waits("another program".into(), true);
        assert!(!hand_over(dir, None) && !hand_over(dir, None));
        assert!(orders.try_recv().is_err());
        end.send(()).unwrap();
        t.join().unwrap();

        let (orders, end, t) = waits(who().unwrap(), false);
        let asked = Instant::now();
        assert!(!hand_over(dir, None), "it does not answer");
        assert!(asked.elapsed() < Duration::from_secs(2));
        end.send(()).unwrap();
        t.join().unwrap();
        assert!(orders.try_recv().is_err(), "and does not open a second window later");
    }
}
