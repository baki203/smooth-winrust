//! What the left pane lists besides folders: drives, Linux distributions and whether a phone is there. The shell takes 0.1 s
//! to list This PC and a sleeping disk has to spin up first, so a worker asks and the pane shows what it knew until then.
use super::*;
use crate::wm;

pub(crate) struct Devices { drives: Vec<Drive>, wsl: Vec<String>, portable: bool }

static ASKED: wm::Epoch = wm::Epoch::new(); // only the last answer counts
thread_local! { pub(crate) static OTHERS: RefCell<(Vec<String>, bool)> = const { RefCell::new((Vec::new(), false)) }; } // Linux distributions, a phone is there

/// Asks for the devices anew; `wm::DEVICES` brings them to the window `h`.
pub(crate) fn ask_devices(h: HWND) {
    let (era, hw) = (ASKED.bump(), h as isize);
    let ask = move || {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
        let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
        let found = Devices { drives: drive_inventory(), wsl: wsl_distros(), portable: crate::sh::has_portable_device() };
        if com { unsafe { CoUninitialize() }; }
        let _ = wm::DEVICES.post(hw, (era, found));
    };
    let _ = std::thread::Builder::new().spawn(ask);
}

/// `wm::DEVICES`: the pane takes them; This PC is read again when its rows changed. The selection stays when they did not.
pub(crate) fn devices_found(h: HWND, (era, found): (u32, Devices)) {
    if !ASKED.is_live(era) { return; }
    let rows = |v: &[Drive]| v.iter().map(|d| (d.root.clone(), d.title.clone(), d.sys)).collect::<Vec<_>>();
    let changed = DRIVES.with_borrow(|d| rows(d) != rows(&found.drives));
    DRIVES.set(found.drives);
    OTHERS.set((found.wsl, found.portable));
    cancel_nav_drag();
    fill_nav();
    nav_dirty();
    if !showing_drives() { return; }
    if changed { reload(h); } else { unsafe { InvalidateRect(ST.with_borrow(|st| st.list), ptr::null(), 0) }; }
}
