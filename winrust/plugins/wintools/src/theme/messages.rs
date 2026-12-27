//! What the subclass on every top-level window answers.
use super::{bar, brush, field, paint::{draw_button, draw_menu, measure_menu}, restyle, rows};
use crate::gui::*;
use windows_sys::Win32::{Graphics::Gdi::*, UI::Shell::DefSubclassProc};
use winrust_common::style::{self, pal};

pub(super) unsafe extern "system" fn window_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == style::msg() {
        restyle(h);
        return 0;
    }
    unsafe {
        match msg {
            WM_ERASEBKGND => {
                let mut r: RECT = std::mem::zeroed();
                GetClientRect(h, &mut r);
                if glass() {
                    if WindowFromDC(wp as HDC) != h { return 1; } // a button asks for the ground of its picture, which has it already
                    // for the windows that paint nothing themselves: the bare glass with its title row and fields
                    winrust_common::glass::child::through(wp as HDC, r, r, |dc| bar::paint(h, dc));
                    return 1;
                }
                FillRect(wp as HDC, &r, brush());
                return 1;
            }
            WM_GETMINMAXINFO => {
                let r = DefSubclassProc(h, msg, wp, lp);
                let least = GetPropW(h, w("wr-least").as_ptr()) as usize as i32;
                let to = &mut (*(lp as *mut MINMAXINFO)).ptMinTrackSize;
                (to.x, to.y) = (to.x.max(least & 0xFFFF), to.y.max(least >> 16));
                return r;
            }
            // a read-only box asks as a label does
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC if msg == WM_CTLCOLOREDIT || bar::is_edit(lp as HWND) => {
                let (colour, brush) = field();
                SetTextColor(wp as HDC, winrust_common::glass::raw(pal().text));
                SetBkColor(wp as HDC, colour);
                return brush as LRESULT;
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
                SetTextColor(wp as HDC, pal().text);
                SetBkColor(wp as HDC, pal().bg);
                return brush() as LRESULT;
            }
            WM_COMMAND if lp != 0 && wp & 0xFFFF >= bar::FIRST && wp >> 16 == BN_CLICKED as usize && bar::open(h, wp & 0xFFFF) => return 0,
            // Alt or F10: the first menu, as in a menu bar
            WM_SYSCOMMAND if glass() && wp as u32 & 0xFFF0 == SC_KEYMENU && matches!(lp, 0) && bar::open(h, bar::FIRST) => return 0,
            WM_MEASUREITEM if (*(lp as *const MEASUREITEMSTRUCT)).CtlType == ODT_MENU => {
                measure_menu(h, &mut *(lp as *mut MEASUREITEMSTRUCT));
                return 1;
            }
            WM_DRAWITEM if (*(lp as *const DRAWITEMSTRUCT)).CtlType == ODT_MENU => {
                draw_menu(h, &*(lp as *const DRAWITEMSTRUCT));
                return 1;
            }
            WM_NOTIFY if (*(lp as *const NMHDR)).code == NM_CUSTOMDRAW => {
                if let Some(r) = draw_button(&*(lp as *const NMCUSTOMDRAW)) {
                    return r;
                }
                if glass() {
                    let mut name = [0u16; 16];
                    GetClassNameW((*(lp as *const NMHDR)).hwndFrom, name.as_mut_ptr(), 16);
                    match from_w(&name).to_ascii_lowercase().as_str() {
                        "syslistview32" => return rows::list(&*(lp as *const NMLVCUSTOMDRAW)),
                        "systreeview32" => return rows::tree(&*(lp as *const NMTVCUSTOMDRAW)),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        DefSubclassProc(h, msg, wp, lp)
    }
}
