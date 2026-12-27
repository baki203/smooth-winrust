//! Windows' own controls on glass. They paint without opacity, which Windows would add to the light behind them.
use super::{live, scroll, settle, show};
pub use super::show::meant_for;
use crate::style::{self, frosted};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const ID: usize = 0x67_6C62;

/// A list, tree, header, button or label: its picture goes through a buffer and `show`. Does nothing outside Glass.
/// May be called again for the same control.
///
/// # Safety
/// `h` is a control of the calling thread.
pub unsafe fn buffer(h: HWND) {
    unsafe {
        SetWindowSubclass(h, Some(buffered), ID, 0);
        crate::roll::outermost(h);
    }
}

/// A window that paints itself and has scrollbars of Windows' own: they become the glass's slim ones.
///
/// # Safety
/// `h` is a child window of the calling thread.
pub unsafe fn bars(h: HWND) {
    unsafe { SetWindowSubclass(h, Some(barred), ID, 0) };
}

unsafe extern "system" fn barred(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if m == WM_WINDOWPOSCHANGING { unsafe { scroll::ahead(h, lp) }; }
    let r = unsafe { DefSubclassProc(h, m, wp, lp) };
    match m {
        WM_NCDESTROY => scroll::remove(h),
        WM_SIZE | WM_WINDOWPOSCHANGED | WM_PAINT | WM_VSCROLL | WM_HSCROLL | WM_MOUSEWHEEL | WM_SHOWWINDOW | WM_STYLECHANGED => scroll::update(h),
        _ => {}
    }
    r
}

/// An edit box: it also draws between two WM_PAINTs. On dark glass its colours (`glass::field`) are made for that; on
/// light glass what it drew gets its opacity right after each message.
///
/// # Safety
/// `h` is a control of the calling thread.
pub unsafe fn edit(h: HWND) {
    unsafe { SetWindowSubclass(h, Some(settled), ID, 0) };
}

unsafe extern "system" fn buffered(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if m == WM_WINDOWPOSCHANGING { unsafe { scroll::ahead(h, lp) }; }
    let r = unsafe { buffered_message(h, m, wp, lp) };
    match m {
        WM_NCDESTROY => scroll::remove(h),
        WM_NCHITTEST | WM_SETCURSOR | WM_GETDLGCODE | WM_ERASEBKGND => {}
        _ => scroll::update(h),
    }
    r
}

unsafe fn buffered_message(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if !frosted() { return DefSubclassProc(h, m, wp, lp); }
        match m {
            WM_PAINT if wp == 0 => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let to = BeginPaint(h, &mut ps);
                let mut r = RECT::default();
                GetClientRect(h, &mut r);
                if ps.rcPaint.right > ps.rcPaint.left && ps.rcPaint.bottom > ps.rcPaint.top { picture(h, to, r, ps.rcPaint); }
                EndPaint(h, &ps);
                0
            }
            WM_NCHITTEST if super::frame::passes(h, lp) => HTTRANSPARENT as LRESULT,
            WM_ERASEBKGND if WindowFromDC(wp as HDC) == h => 1, // part of the picture
            // what a scroll moves carries the ice, the grain and the window's edge along
            WM_VSCROLL | WM_HSCROLL | WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_KEYDOWN if patterned() => {
                let r = DefSubclassProc(h, m, wp, lp);
                InvalidateRect(h, std::ptr::null(), 0);
                r
            }
            _ => DefSubclassProc(h, m, wp, lp),
        }
    }
}

/// A list asks its painter for colours and fonts with its own window as the target (a hit test does): nothing may be
/// drawn then, the picture is only made in the buffer.
///
/// # Safety
/// `dc` is the DC of a custom draw notification of the control `h`.
pub unsafe fn only_asks(h: HWND, dc: HDC) -> bool {
    frosted() && unsafe { WindowFromDC(dc) } == h
}

/// Ice or grain lies under the picture: what moves must not take it along.
pub fn patterned() -> bool {
    if !frosted() { return false; }
    let v = style::variant();
    v.grain > 0.0 || v.ice[0] > 0.0
}

/// The part `part` of the control `h` into `to`, a DC of a picture with the control's coordinates.
pub(crate) unsafe fn picture_of(h: HWND, to: HDC, part: RECT) {
    let mut r = RECT::default();
    unsafe { GetClientRect(h, &mut r) };
    super::show::meant_for(h, || unsafe { picture(h, to, r, part) });
}

unsafe fn picture(h: HWND, to: HDC, r: RECT, part: RECT) {
    unsafe {
        // a list's header is a window of its own on top of it
        let mut c = GetWindow(h, GW_CHILD);
        while !c.is_null() {
            let mut b = RECT::default();
            GetWindowRect(c, &mut b);
            MapWindowPoints(std::ptr::null_mut(), h, (&raw mut b).cast(), 2);
            if IsWindowVisible(c) != 0 { ExcludeClipRect(to, b.left, b.top, b.right, b.bottom); }
            c = GetWindow(c, GW_HWNDNEXT);
        }
        through(to, r, part, |dc| {
            SendMessageW(h, WM_ERASEBKGND, dc as usize, 0);
            DefSubclassProc(h, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
        });
    }
}

/// WM_PAINT of a window whose picture `draw` makes straight into the DC it gets: on glass that is a buffer, already
/// filled with the window's colour, elsewhere the window itself.
///
/// # Safety
/// Only during WM_PAINT of `h`, a window of the calling thread.
pub unsafe fn paint(h: HWND, draw: impl FnOnce(HDC)) {
    unsafe {
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        super::frame::with(h, |w| w.paints = true);
        let to = BeginPaint(h, &mut ps);
        if frosted() {
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            if ps.rcPaint.right > ps.rcPaint.left && ps.rcPaint.bottom > ps.rcPaint.top {
                let down = super::frame::shift(h);
                through(to, r, ps.rcPaint, |dc| {
                    OffsetViewportOrgEx(dc, 0, down, std::ptr::null_mut());
                    draw(dc);
                    OffsetViewportOrgEx(dc, 0, -down, std::ptr::null_mut());
                });
            }
        } else {
            draw(to);
        }
        EndPaint(h, &ps);
    }
}

/// WM_PAINT for a window that moves its picture when it scrolls (`roll::shift`): `draw` makes the whole of it, in a
/// buffer cut to one of the parts that have to be painted, once for each of them. In every style.
///
/// # Safety
/// As `paint`.
pub unsafe fn paint_parts(h: HWND, mut draw: impl FnMut(HDC)) {
    unsafe {
        let parts = crate::roll::stale(h);
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let to = BeginPaint(h, &mut ps);
        for p in parts { part(h, to, p, &mut draw); }
        EndPaint(h, &ps);
    }
}

/// `glass::show` for the part `p` of the window `h`, whose picture is `src`; `to` may be a strip on its way there.
///
/// # Safety
/// `h` is a window of the calling thread, `to` and `src` DCs with its coordinates.
pub unsafe fn show_part(h: HWND, to: HDC, p: &RECT, src: HDC) {
    super::show::meant_for(h, || unsafe { show(to, p, src) });
}

/// One part of such a window into `to`: its own DC, or a strip that is on its way there.
///
/// # Safety
/// `h` is a window of the calling thread, `to` a DC with its coordinates.
pub unsafe fn part(h: HWND, to: HDC, p: RECT, draw: impl FnOnce(HDC)) {
    unsafe {
        let (mut r, down) = (RECT::default(), super::frame::shift(h));
        GetClientRect(h, &mut r);
        super::show::meant_for(h, || through(to, r, p, |dc| {
            OffsetViewportOrgEx(dc, 0, down, std::ptr::null_mut());
            draw(dc);
            OffsetViewportOrgEx(dc, 0, -down, std::ptr::null_mut());
        }));
    }
}

/// Makes the part `part` of the picture `r` with `draw` in a buffer filled with the window's colour and shows it in `to`.
///
/// # Safety
/// `to` is a valid device context.
pub unsafe fn through(to: HDC, r: RECT, part: RECT, draw: impl FnOnce(HDC)) {
    unsafe {
        let dc = CreateCompatibleDC(to);
        let (w, ht) = (part.right - part.left, part.bottom - part.top);
        let bmp = CreateCompatibleBitmap(to, w, ht);
        let old = SelectObject(dc, bmp);
        SetViewportOrgEx(dc, -part.left, -part.top, std::ptr::null_mut());
        let b = CreateSolidBrush(style::pal().bg);
        FillRect(dc, &r, b);
        DeleteObject(b);
        IntersectClipRect(dc, part.left, part.top, part.right, part.bottom);
        draw(dc);
        SelectClipRgn(dc, std::ptr::null_mut());
        show(to, &part, dc);
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
    }
}

/// Windows draws the caret by turning the pixels over: on clear glass that is white, which light glass swallows. A caret
/// made of a picture with nothing but opacity turns clear into black. The control makes its own again and again, so this
/// follows its messages.
unsafe fn dark_caret(h: HWND) {
    unsafe {
        let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        if GetGUIThreadInfo(windows_sys::Win32::System::Threading::GetCurrentThreadId(), &mut g) == 0 || g.hwndCaret != h { return; }
        let (c, w, ht) = (g.rcCaret, (g.rcCaret.right - g.rcCaret.left).clamp(1, 8), (g.rcCaret.bottom - g.rcCaret.top).clamp(1, 400));
        let bits = vec![0xFF00_0000u32; (w * ht) as usize];
        let bmp = CreateBitmap(w, ht, 1, 32, bits.as_ptr().cast());
        if CreateCaret(h, bmp, w, ht) != 0 {
            SetCaretPos(c.left, c.top);
            ShowCaret(h);
        }
        CARET.with(|k| { let old = k.replace(bmp as isize); if old != 0 { DeleteObject(old as HGDIOBJ); } });
    }
}
thread_local!(static CARET: std::cell::Cell<isize> = const { std::cell::Cell::new(0) });

unsafe extern "system" fn settled(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if m == WM_WINDOWPOSCHANGING { unsafe { scroll::ahead(h, lp) }; }
    let r = unsafe { DefSubclassProc(h, m, wp, lp) };
    let draws = matches!(m, WM_PAINT | WM_ERASEBKGND | WM_CHAR | WM_KEYDOWN | WM_KEYUP | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_MOUSEMOVE | WM_MOUSELEAVE
        | WM_MOUSEWHEEL | WM_VSCROLL | WM_HSCROLL | WM_SETFOCUS | WM_KILLFOCUS | WM_SETTEXT | WM_TIMER | WM_ENABLE | WM_COMMAND | WM_CUT | WM_PASTE | WM_CLEAR | WM_UNDO)
        || (0x00B0..=0x00D9).contains(&m); // EM_*
    match m {
        WM_NCDESTROY => scroll::remove(h),
        _ if draws || matches!(m, WM_SIZE | WM_WINDOWPOSCHANGED | WM_SHOWWINDOW | WM_STYLECHANGED | WM_NCPAINT) => scroll::update(h),
        _ => {}
    }
    if draws && live() && super::settles() {
        // A caret drawn on what has no opacity yet would be taken for finished, as light as the glass: away with it meanwhile
        let caret = unsafe { HideCaret(h) } != 0;
        unsafe { settle(h) };
        if caret { unsafe { ShowCaret(h) }; }
        if style::style().light() && matches!(m, WM_SETFOCUS | WM_KEYDOWN | WM_CHAR | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_SIZE) { unsafe { dark_caret(h) }; }
    }
    r
}
