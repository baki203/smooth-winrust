//! WinRust's file dialog: Open for our own programs, which keep their original picker as a fallback, and Open, Save and
//! Select folder in place of the dialogs of other programs (`companion`).
#![allow(unsafe_op_in_unsafe_fn)]
pub mod companion;
mod listing;
mod names;
mod order;
mod paint;
mod places;
mod glass;
mod list;
mod list_paint;
mod run;
// what the lists of the file manager say, so that both say the same
#[path = "../../src/listing/calendar.rs"]
#[allow(dead_code)]
mod calendar;
#[path = "../../src/listing/local_form.rs"]
#[allow(dead_code)]
mod local_form;
#[path = "../../src/listing/texts.rs"]
#[allow(dead_code)]
mod texts;

use std::{cell::{Cell, RefCell}, path::{Path, PathBuf}, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*, Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use winrust_common::{style::{pal, style, ui_face, icon_face}, t};

pub(crate) const READY: u32 = WM_APP+1;
pub(crate) const ACTION: u32 = WM_APP+2;
pub(crate) const UP: i32 = 1000;
pub(crate) const LOCATION: i32 = 1001;
pub(crate) const QUERY: i32 = 1002;
pub(crate) const LIST: i32 = 1003;
pub(crate) const NAME: i32 = 1004;
pub(crate) const TYPES: i32 = 1005;
pub(crate) const STATUS: i32 = 1006;
pub(crate) const NATIVE: i32 = 1007;
pub(crate) const BACK: i32 = 1008;
pub(crate) const NEW: i32 = 1009;
pub(crate) const NEWNAME: i32 = 1020; // the field for the name of a new folder, there while one is made
pub(crate) const PLACE: i32 = 1100; // the places from here on
pub(crate) const CLASS: &str = "WinRust.OpenPicker";

pub(crate) fn w(text: &str) -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode { Open, Save, Folder }

/// What a dialog asks for.
pub(crate) struct Ask {
    pub(crate) mode: Mode,
    pub(crate) title: String,
    pub(crate) folder: Option<PathBuf>,
    /// The file types and their masks, and the one chosen.
    pub(crate) types: Vec<(String, String)>,
    pub(crate) kind: usize,
    pub(crate) name: String,
    /// The dialog of another program this one stands in for, else null.
    pub(crate) host: HWND,
}

#[derive(Debug, PartialEq)]
pub enum Choice {
    File(PathBuf),
    /// Several, only in place of another program's dialog.
    Files(Vec<PathBuf>),
    /// Save as this file, and the user agreed to replace it.
    Replace(PathBuf),
    Cancel,
    Windows,
}

pub(crate) struct View {
    pub(crate) mode: Mode,
    pub(crate) many: bool,
    pub(crate) dpi: i32,
    pub(crate) font: HFONT,
    pub(crate) glyphs: HFONT,
    pub(crate) surface: HBRUSH,
    /// The folder's own rows, and after them (from `own` on) what the search found below it.
    pub(crate) rows: RefCell<Vec<listing::Row>>,
    pub(crate) own: Cell<usize>,
    pub(crate) sort: Cell<(order::Col, bool)>,
    pub(crate) list: list::State,
    /// Something is typed in the search field.
    pub(crate) finding: Cell<bool>,
    /// A folder is being read, or the search goes on.
    pub(crate) busy: Cell<bool>,
    pub(crate) places: Vec<places::Place>,
    /// The place the dialog is at, and how many are scrolled away.
    pub(crate) place: Cell<Option<usize>>,
    pub(crate) first: Cell<i32>,
}

impl View {
    fn px(&self, x: i32) -> i32 { (x*self.dpi+48)/96 }
}

impl Drop for View {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.font);
            DeleteObject(self.glyphs);
            DeleteObject(self.surface);
        }
    }
}


mod window;
use window::*;
use run::run;

/// Keep the last folder in this UI thread only. Do not feed an explicit switch
/// to the Windows dialog back into the companion.
pub fn choose(owner: HWND, spec: &str, fallback: impl FnOnce() -> Option<PathBuf>) -> Option<PathBuf> {
    thread_local! { static LAST: RefCell<Option<PathBuf>> = const { RefCell::new(None) }; }
    let start=LAST.with_borrow(Clone::clone);
    let file=match open(owner,start.as_deref(),spec) {
        Choice::Cancel=>return None,
        Choice::File(path) | Choice::Replace(path)=>path,
        Choice::Windows | Choice::Files(_)=>{
            let prop=windows_sys::core::w!("WinRust.DirectPicker");
            let marked=!owner.is_null() && unsafe { SetPropW(owner,prop,owner) }!=0;
            let file=fallback();
            if marked { unsafe { RemovePropW(owner,prop); } }
            file?
        }
    };
    LAST.set(file.parent().map(Path::to_owned));
    Some(file)
}

// GetDpiForWindow first shipped in Windows 10 1607. The host tools still
// support earlier Windows 10 builds, so do not add a load-time dependency.
unsafe fn owner_dpi(owner: HWND) -> i32 {
    use windows_sys::{core::{s,w}, Win32::System::LibraryLoader::GetProcAddress};
    if let Some(f) = GetProcAddress(GetModuleHandleW(w!("user32.dll")), s!("GetDpiForWindow")) {
        let dpi = std::mem::transmute::<_, unsafe extern "system" fn(HWND) -> u32>(f)(owner);
        if dpi != 0 { return dpi as i32; }
    }
    let dc = GetDC(null_mut());
    let dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
    ReleaseDC(null_mut(), dc);
    dpi.max(96)
}

pub fn open(owner: HWND, folder: Option<&Path>, spec: &str) -> Choice {
    let types=listing::filters(spec).into_iter().map(|(a,b)|(a.into(),b.into())).collect();
    let title=format!("{}  ·  WinRust Explorer",t!("Открыть","Open",ja:"開く",pt:"Abrir",zh:"打开", es: "Abrir", de: "Öffnen",tw:"開啟", uk: "Відкрити"));
    show(owner,&Ask { mode:Mode::Open,title,folder:folder.map(Path::to_owned),types,kind:0,name:String::new(),host:null_mut() }).0
}

/// Shows the dialog until there is an answer; also says which file type was chosen then.
/// A local dialog disables its owner for the modal loop. A dialog of another program stays enabled but hidden.
pub(crate) fn show(owner: HWND, ask: &Ask) -> (Choice, usize) {
    const WINDOWS: (Choice, usize) = (Choice::Windows,0);
    if ask.types.is_empty() && ask.mode!=Mode::Folder { return WINDOWS; }
    let external=!ask.host.is_null();
    unsafe {
        let instance=GetModuleHandleW(null());
        let class=w(CLASS);
        let wc=WNDCLASSW { lpfnWndProc:Some(wnd),hInstance:instance,lpszClassName:class.as_ptr(),
            hCursor:LoadCursorW(null_mut(),IDC_ARROW), ..Default::default() };
        if RegisterClassW(&wc)==0 && GetLastError()!=ERROR_CLASS_ALREADY_EXISTS { return WINDOWS; }
        let mut area=MONITORINFO { cbSize:size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(MonitorFromWindow(owner,MONITOR_DEFAULTTONEAREST), &mut area)==0 { return WINDOWS; }
        let r=area.rcWork;
        let dpi=owner_dpi(owner);
        let (wide,high)=if winrust_common::style::frosted() {(1040,720)} else {(920,620)};
        let width=(wide*dpi/96).min(r.right-r.left);
        let height=(high*dpi/96).min(r.bottom-r.top);
        // Cross-process ownership attaches the input queues. Keep the host free
        // to process its hide request and its own validation messages.
        // A hidden owner of our own keeps the dialog off the taskbar, where the host's was not either.
        let shy=if external { CreateWindowExW(0,windows_sys::core::w!("STATIC"),null(),WS_POPUP,0,0,0,0,null_mut(),null_mut(),instance,null()) } else { null_mut() };
        let parent=if external { shy } else { owner };
        let h=CreateWindowExW(WS_EX_DLGMODALFRAME|WS_EX_CONTROLPARENT,class.as_ptr(),w(&ask.title).as_ptr(),
            WS_POPUP|WS_CAPTION|WS_SYSMENU|WS_THICKFRAME|WS_CLIPCHILDREN,(r.left+r.right-width)/2,(r.top+r.bottom-height)/2,width,height,parent,null_mut(),instance,null());
        if h.is_null() { return WINDOWS; }
        let font=|face:&str| CreateFontW(-15*dpi/96,0,0,0,400,0,0,0,DEFAULT_CHARSET as _,0,0,CLEARTYPE_QUALITY as _,0,w(face).as_ptr());
        let view=View { mode:ask.mode,many:external && ask.mode==Mode::Open,dpi,font:font(ui_face()),glyphs:font(icon_face()),surface:CreateSolidBrush(pal().bg),rows:RefCell::default(),own:Cell::new(0),sort:Cell::new((order::Col::Time,false)),
            list:Default::default(),finding:Cell::new(false),busy:Cell::new(true),places:places::all(),place:Cell::new(None),first:Cell::new(0) };
        let dark=(!style().light()) as i32;
        DwmSetWindowAttribute(h,20,&dark as *const _ as _,4);
        SetWindowLongPtrW(h,GWLP_USERDATA,&view as *const _ as _);
        let disable=!external && !owner.is_null() && IsWindowEnabled(owner)!=0;
        if disable { EnableWindow(owner,0); }
        glass::adopt(h);
        let result=if controls(h,&view,ask) { run(h,&view,ask) } else { Choice::Windows };
        let kind=SendDlgItemMessageW(h,TYPES,CB_GETCURSEL,0,0).max(0) as usize;
        // while the foreground is ours it can be given back
        if external && GetForegroundWindow()==h { SetForegroundWindow(GetWindow(ask.host,GW_OWNER)); }
        if disable { EnableWindow(owner,1); }
        if IsWindow(h)!=0 { DestroyWindow(h); }
        if external { DestroyWindow(shy); }
        else if !parent.is_null() && IsWindow(parent)!=0 { SetActiveWindow(parent); }
        (result,kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_shortcuts_follow_registry_and_protect_text_edits() {
        use winrust_common::shortcuts::{defaults, Action, Shortcut, MOD_CONTROL, MOD_SHIFT};
        let t = defaults();
        assert_eq!(picker_shortcut(&t, 0x08, 0, true), Some(PickerKey::Up));
        assert_eq!(picker_shortcut(&t, 0x08, 0, false), None);
        assert_eq!(picker_shortcut(&t, 0x74, 0, false), Some(PickerKey::Refresh));
        assert_eq!(picker_shortcut(&t, 0x4C, MOD_CONTROL, false), Some(PickerKey::Address));
        assert_eq!(picker_shortcut(&t, 0x46, MOD_CONTROL, false), Some(PickerKey::Search));

        let mut custom = t;
        custom[Action::ExplorerSearch as usize] = Shortcut::new(MOD_CONTROL | MOD_SHIFT, 0x46);
        assert_eq!(picker_shortcut(&custom, 0x46, MOD_CONTROL, false), None);
        assert_eq!(picker_shortcut(&custom, 0x46, MOD_CONTROL | MOD_SHIFT, false), Some(PickerKey::Search));
    }
}
