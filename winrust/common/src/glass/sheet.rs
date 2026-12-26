//! The sheet of glass under a window: a window of its own right below it that lets every click through. The system
//! compositor draws the blurred desktop in it with rounded, smooth corners, the tint and the soft shadow, the way the
//! Smooth taskbar does; nothing is drawn or copied here, and at rest it costs no time. The program's window lies on top
//! with its own opacity.
use super::{effect::Saturation, wide};
use crate::style::Tone;
use std::cell::{Cell, RefCell};
use std::mem::ManuallyDrop;
use std::ptr::{null, null_mut};
use windows::Graphics::Effects::{IGraphicsEffect, IGraphicsEffectSource};
use windows::UI::Color;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows_core::{Error, IUnknown, Interface, Result, h};
use windows_numerics::{Vector2, Vector3};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_EXCLUDED_FROM_PEEK, DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const REACH: i32 = 72; // how far the shadow goes, logical pixels
const CLASS: &str = "WinRustGlassSheet";

struct Sheet {
    over: isize, // the window it belongs to
    h: HWND,
    _target: DesktopWindowTarget,
    body: SpriteVisual,
    tint: SpriteVisual,
    shadow: SpriteVisual,
    shape: CompositionRoundedRectangleGeometry,
    look: Cell<(u32, u32, u32)>, // colour, opacity and saturation it was made for
    at: Cell<([i32; 4], i32, bool)>,
}

impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.h) };
    }
}

// neither is given back when the thread or the process ends: that would run under the loader's lock, and Windows does it
thread_local! {
    static SHEETS: RefCell<ManuallyDrop<Vec<Sheet>>> = const { RefCell::new(ManuallyDrop::new(Vec::new())) };
    static MAKER: RefCell<ManuallyDrop<Option<(Compositor, Option<IUnknown>)>>> = const { RefCell::new(ManuallyDrop::new(None)) };
    static FAILED: Cell<bool> = const { Cell::new(false) };
}

/// The compositor of this thread; it needs a dispatcher queue, which the ordinary message loop serves.
pub(super) fn maker() -> Result<Compositor> {
    if let Some(c) = MAKER.with_borrow(|m| m.as_ref().map(|m| m.0.clone())) { return Ok(c); }
    #[repr(C)]
    struct Options { size: u32, thread: i32, apartment: i32 }
    type Create = unsafe extern "system" fn(Options, *mut *mut std::ffi::c_void) -> i32;
    unsafe {
        // looked up here and not linked: no other style should load it at the start
        let dll = LoadLibraryExW(wide("coremessaging.dll").as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
        let create = GetProcAddress(dll, c"CreateDispatcherQueueController".as_ptr().cast()).ok_or_else(Error::from_thread)?;
        let create: Create = std::mem::transmute(create);
        windows_sys::Win32::System::Com::CoInitializeEx(null(), 2 /* COINIT_APARTMENTTHREADED */); // most programs did it already
        let mut queue = null_mut();
        let made = windows_core::HRESULT(create(Options { size: size_of::<Options>() as u32, thread: 2 /* DQTYPE_THREAD_CURRENT */, apartment: 0 }, &mut queue));
        let c = Compositor::new()?; // a thread that already has a queue gets no second one, and needs none
        let queue = made.is_ok().then(|| IUnknown::from_raw(queue));
        MAKER.set(ManuallyDrop::new(Some((c.clone(), queue))));
        Ok(c)
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_CLOSE => 0, // it goes with its window
        _ => unsafe { DefWindowProcW(h, m, wp, lp) },
    }
}

/// Another virtual desktop came to the front: Windows hides the program's window, but not a window like the sheet.
unsafe extern "system" fn cloaked(_: HWINEVENTHOOK, _: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW { follow(h); }
}

/// A window without a picture of its own, for the compositor's; every click goes through it.
pub(super) fn bare_window() -> Result<HWND> {
    thread_local!(static READY: Cell<bool> = const { Cell::new(false) });
    unsafe {
        let (inst, class) = (GetModuleHandleW(null()), wide(CLASS));
        if !READY.replace(true) {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class.as_ptr(), ..std::mem::zeroed() });
            SetWinEventHook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, null_mut(), Some(cloaked), windows_sys::Win32::System::Threading::GetCurrentProcessId(), windows_sys::Win32::System::Threading::GetCurrentThreadId(), WINEVENT_OUTOFCONTEXT);
        }
        let h = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED, class.as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), inst, null());
        if h.is_null() { return Err(Error::from_thread()); }
        SetLayeredWindowAttributes(h, 0, 255, LWA_ALPHA);
        for attr in [DWMWA_USE_HOSTBACKDROPBRUSH, DWMWA_EXCLUDED_FROM_PEEK] {
            DwmSetWindowAttribute(h, attr as u32, (&raw const TRUE).cast(), 4);
        }
        Ok(h)
    }
}
static TRUE: i32 = 1;

impl Sheet {
    fn new(over: HWND) -> Result<Sheet> {
        let c = maker()?;
        let h = bare_window()?;
        let made = (|| {
            let target = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(windows::Win32::Foundation::HWND(h), false)? };
            let root = c.CreateContainerVisual()?;
            let (shadow, body, tint) = (c.CreateSpriteVisual()?, c.CreateSpriteVisual()?, c.CreateSpriteVisual()?);
            // the shadow's own shape stays hidden behind the glass, which starts with the picture of the desktop
            let soft = c.CreateDropShadow()?;
            soft.SetOffset(Vector3 { X: 0.0, Y: 14.0, Z: 0.0 })?;
            soft.SetBlurRadius(56.0)?;
            soft.SetColor(Color { A: 112, R: 0, G: 0, B: 0 })?;
            shadow.SetShadow(&soft)?;
            shadow.SetBrush(&c.CreateColorBrushWithColor(Color { A: 255, R: 0, G: 0, B: 0 })?)?;
            let shape = c.CreateRoundedRectangleGeometry()?;
            body.SetClip(&c.CreateGeometricClipWithGeometry(&shape)?)?;
            body.Children()?.InsertAtTop(&tint)?;
            root.Children()?.InsertAtTop(&shadow)?;
            root.Children()?.InsertAtTop(&body)?;
            target.SetRoot(&root)?;
            Ok(Sheet { over: over as isize, h, _target: target, body, tint, shadow, shape, look: Cell::new((0, 0, 0)), at: Cell::new(([0; 4], 0, false)) })
        })();
        if made.is_err() { unsafe { DestroyWindow(h) }; }
        made
    }

    fn paint(&self, Tone(color, alpha): Tone, saturation: f32) -> Result<()> {
        let look = (color, alpha.to_bits(), saturation.to_bits());
        if self.look.replace(look) == look { return Ok(()); }
        let c = maker()?;
        let behind = CompositionEffectSourceParameter::Create(h!("behind"))?;
        let effect: IGraphicsEffect = Saturation(behind.cast::<IGraphicsEffectSource>()?, saturation).into();
        let brush = c.CreateEffectFactory(&effect)?.CreateBrush()?;
        brush.SetSourceParameter(h!("behind"), &c.CreateHostBackdropBrush()?)?;
        self.body.SetBrush(&brush)?;
        self.tint.SetBrush(&c.CreateColorBrushWithColor(Color { A: (alpha * 255.0 + 0.5) as u8, R: color as u8, G: (color >> 8) as u8, B: (color >> 16) as u8 })?)
    }

    /// Lies exactly under `r` (screen pixels) with corners of `radius`; `lifted`: with its shadow.
    fn place(&self, r: RECT, radius: i32, lifted: bool, scale: f32) -> Result<()> {
        let now = ([r.left, r.top, r.right, r.bottom], radius, lifted);
        if self.at.replace(now) == now { return Ok(()); }
        let reach = if lifted { (REACH as f32 * scale) as i32 } else { 0 };
        let (size, edge) = (Vector2 { X: (r.right - r.left) as f32, Y: (r.bottom - r.top) as f32 }, reach as f32);
        let at = Vector3 { X: edge, Y: edge, Z: 0.0 };
        self.body.SetOffset(at)?;
        self.body.SetSize(size)?;
        self.tint.SetSize(size)?;
        self.shape.SetSize(size)?;
        self.shape.SetCornerRadius(Vector2 { X: radius as f32, Y: radius as f32 })?;
        let inset = radius as f32 * 0.5; // its square corners stay inside the round ones
        self.shadow.SetOffset(Vector3 { X: edge + inset, Y: edge + inset, Z: 0.0 })?;
        self.shadow.SetSize(Vector2 { X: (size.X - inset * 2.0).max(0.0), Y: (size.Y - inset * 2.0).max(0.0) })?;
        self.shadow.SetIsVisible(lifted)?;
        unsafe { SetWindowPos(self.h, null_mut(), r.left - reach, r.top - reach, r.right - r.left + reach * 2, r.bottom - r.top + reach * 2, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
        Ok(())
    }
}

/// Gives `h` its sheet with the current look, or renews it. False: Windows cannot (before Windows 11, no compositor).
pub(super) fn lay(h: HWND, tint: Tone, saturation: f32) -> bool {
    if FAILED.get() { return false; }
    let done = SHEETS.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else { return Ok(()) };
        if !s.iter().any(|s| s.over == h as isize) { s.push(Sheet::new(h)?); }
        s.iter().find(|s| s.over == h as isize).map_or(Ok(()), |s| s.paint(tint, saturation))
    });
    if done.is_err() {
        FAILED.set(true);
        lift(h);
        return false;
    }
    follow(h);
    true
}

pub(super) fn lift(h: HWND) {
    // dropped outside the borrow: destroying a window sends messages
    let gone = SHEETS.with(|s| s.try_borrow_mut().ok().and_then(|mut s| s.iter().position(|s| s.over == h as isize).map(|i| s.swap_remove(i))));
    drop(gone);
    super::grip::lift(h);
}

pub(super) fn has(h: HWND) -> bool {
    SHEETS.with(|s| s.try_borrow().is_ok_and(|s| s.iter().any(|s| s.over == h as isize)))
}

/// Sheets can be made: no attempt failed so far.
pub(super) fn works() -> bool {
    !FAILED.get()
}

/// The window moved, changed its size, came, went or got another place in the order: so does its sheet.
pub(super) fn follow(h: HWND) {
    SHEETS.with(|s| {
        let Ok(s) = s.try_borrow() else { return };
        let Some(s) = s.iter().find(|s| s.over == h as isize) else { return };
        unsafe {
            let mut hidden = 0u32;
            windows_sys::Win32::Graphics::Dwm::DwmGetWindowAttribute(h, windows_sys::Win32::Graphics::Dwm::DWMWA_CLOAKED as u32, (&raw mut hidden).cast(), 4);
            if IsWindowVisible(h) == 0 || IsIconic(h) != 0 || hidden != 0 {
                ShowWindow(s.h, SW_HIDE);
                super::grip::hide(h);
                return;
            }
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            windows_sys::Win32::Graphics::Gdi::MapWindowPoints(h, null_mut(), (&raw mut r).cast(), 2);
            let radius = super::corner(h);
            let _ = s.place(r, radius, super::floats(h), super::px(h, 100) as f32 / 100.0);
            SetWindowPos(s.h, h, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW);
            super::grip::follow(h, &r, radius);
        }
    });
}
