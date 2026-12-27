//! A question or a message in the Glass style, with the arguments and answers of MessageBoxW. Other styles get Windows' own.
use super::{Kind, child, draw, frame, px, wide};
use crate::style::{frosted, pal, state};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const W: i32 = 440;
const PAD: i32 = 24;
/// A path has no spaces to break at: DT_EDITCONTROL breaks inside a word that is wider than the window.
const WRAP: u32 = DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL;

struct Ask { head: String, body: String, glyph: &'static str, tone: u32, buttons: Vec<(i32, &'static str)>, escape: i32, hot: Option<usize>, held: Option<usize>, focus: usize, keys: bool, answer: Option<i32>, head_h: i32, body_h: i32 }

fn name(id: i32) -> &'static str {
    match id {
        IDCANCEL => crate::t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消", es: "Cancelar", de: "Abbrechen", fr: "Annuler", tr: "İptal", tw: "取消", ko: "취소", uk: "Скасувати"),
        IDYES => crate::t!("Да", "Yes", ja: "はい", pt: "Sim", zh: "是", es: "Sí", de: "Ja", fr: "Oui", tr: "Evet", tw: "是", ko: "예", uk: "Так"),
        IDNO => crate::t!("Нет", "No", ja: "いいえ", pt: "Não", zh: "否", es: "No", de: "Nein", fr: "Non", tr: "Hayır", tw: "否", ko: "아니요", uk: "Ні"),
        IDRETRY => crate::t!("Повторить", "Retry", ja: "再試行", pt: "Tentar novamente", zh: "重试", es: "Reintentar", de: "Wiederholen", fr: "Réessayer", tr: "Yeniden dene", tw: "重試", ko: "다시 시도", uk: "Повторити"),
        _ => "OK",
    }
}

/// The answers from left to right, the important one last, and what Esc and the close button mean.
fn answers(flags: u32) -> (Vec<i32>, i32) {
    match flags & 0xF {
        MB_OKCANCEL => (vec![IDCANCEL, IDOK], IDCANCEL),
        MB_YESNO => (vec![IDNO, IDYES], IDNO),
        MB_YESNOCANCEL => (vec![IDCANCEL, IDNO, IDYES], IDCANCEL),
        MB_RETRYCANCEL => (vec![IDCANCEL, IDRETRY], IDCANCEL),
        _ => (vec![IDOK], IDOK),
    }
}

/// The first line of the text says it, the rest explains; one short line stands alone, a long one goes under the title.
fn split(text: &str, title: &str) -> (String, String) {
    let text = text.trim();
    match text.split_once('\n') {
        Some((head, body)) if head.trim().chars().count() <= 120 => (head.trim().into(), body.trim().into()),
        None if text.chars().count() <= 90 => (text.into(), String::new()),
        _ => (title.into(), text.into()),
    }
}

fn read(p: *const u16) -> String {
    if p.is_null() { return String::new(); }
    let n = (0..).take_while(|&i| unsafe { *p.add(i) } != 0).count();
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) })
}

/// MessageBoxW in the style of the program.
///
/// # Safety
/// The texts end with a zero, as for MessageBoxW; `owner` is a window of the calling thread or null.
#[allow(non_snake_case)]
pub unsafe fn MessageBoxW(owner: HWND, text: *const u16, title: *const u16, flags: u32) -> i32 {
    if !frosted() { return unsafe { windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(owner, text, title, flags) }; }
    let title = read(title);
    let (head, body) = split(&read(text), &title);
    let (ids, escape) = answers(flags);
    let second = flags & 0xF00 != 0; // MB_DEFBUTTON2: the careful answer has the keyboard, and shows it from the start
    let (glyph, tone) = match flags & 0xF0 {
        MB_ICONWARNING => ("\u{E7BA}", state(0, pal().text)),
        MB_ICONERROR => ("\u{EA39}", state(2, pal().text)),
        MB_ICONQUESTION => ("\u{E9CE}", pal().text),
        _ => ("\u{E946}", pal().text),
    };
    let focus = if second { 0 } else { ids.len() - 1 };
    let ask = Box::new(Ask { head, body, glyph, tone, buttons: ids.into_iter().map(|i| (i, name(i))).collect(), escape, hot: None, held: None, focus, keys: second, answer: None, head_h: 0, body_h: 0 });
    unsafe { run(owner, &title, ask, flags) }
}

unsafe fn run(owner: HWND, title: &str, ask: Box<Ask>, flags: u32) -> i32 {
    unsafe {
        let (inst, class) = (GetModuleHandleW(null()), wide("WinRustGlassAsk"));
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: class.as_ptr(), hCursor: LoadCursorW(null_mut(), IDC_ARROW), ..std::mem::zeroed() });
        let owner = if owner.is_null() { owner } else { GetAncestor(owner, GA_ROOT) };
        let p = Box::into_raw(ask);
        let h = CreateWindowExW(if flags & (MB_TOPMOST | MB_SYSTEMMODAL) != 0 { WS_EX_TOPMOST } else { 0 }, class.as_ptr(), wide(title).as_ptr(), WS_POPUP | WS_SYSMENU, 0, 0, 0, 0, owner, null_mut(), inst, p.cast());
        if h.is_null() {
            let escape = Box::from_raw(p).escape;
            return escape;
        }
        let near = if owner.is_null() || IsWindowVisible(owner) == 0 || IsIconic(owner) != 0 { None } else { Some(owner) };
        measure(h, &mut *p);
        place(h, near, height(h, &*p));
        super::dress_as(h, Kind::Window);
        let was_on = !owner.is_null() && EnableWindow(owner, 0) == 0;
        ShowWindow(h, SW_SHOW);
        SetForegroundWindow(h);
        let mut m = MSG::default();
        while (*p).answer.is_none() && crate::msg::next(&mut m) {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        if (*p).answer.is_none() { PostQuitMessage(m.wParam as i32); } // the program ends: pass it on
        if was_on { EnableWindow(owner, 1); } // before the window goes, else another program comes to the front
        SetWindowLongPtrW(h, GWLP_USERDATA, 0);
        DestroyWindow(h);
        let ask = Box::from_raw(p);
        ask.answer.unwrap_or(ask.escape)
    }
}

fn height(h: HWND, a: &Ask) -> i32 {
    px(h, PAD + 56 + 16 + 24 + 40 + PAD) + a.head_h + if a.body_h > 0 { a.body_h + px(h, 4) } else { 0 }
}

unsafe fn measure(h: HWND, a: &mut Ask) {
    unsafe {
        let dc = GetDC(h);
        let r = RECT { right: px(h, W - PAD * 2), ..Default::default() };
        let most = px(h, 400); // a very long text is cut rather than taller than the screen
        a.head_h = draw::text(dc, h, &a.head, r, 20, 600, 0, WRAP | DT_CALCRECT).min(most / 2);
        a.body_h = if a.body.is_empty() { 0 } else { draw::text(dc, h, &a.body, r, 15, 400, 0, WRAP | DT_CALCRECT).min(most) };
        ReleaseDC(h, dc);
    }
}

unsafe fn place(h: HWND, near: Option<HWND>, tall: i32) {
    unsafe {
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut at = POINT::default();
        GetCursorPos(&mut at);
        GetMonitorInfoW(near.map_or_else(|| MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), |o| MonitorFromWindow(o, MONITOR_DEFAULTTONEAREST)), &mut mi);
        let (work, wide) = (mi.rcWork, px(h, W));
        let mut on = work;
        if let Some(o) = near { GetWindowRect(o, &mut on); }
        let x = ((on.left + on.right - wide) / 2).clamp(work.left, (work.right - wide).max(work.left));
        let y = ((on.top + on.bottom - tall) / 2).clamp(work.top, (work.bottom - tall).max(work.top));
        SetWindowPos(h, null_mut(), x, y, wide, tall, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

fn button_rects(h: HWND, a: &Ask) -> Vec<RECT> {
    let c = frame::content(h);
    let (pad, gap, n) = (px(h, PAD), px(h, 8), a.buttons.len() as i32);
    let one = if n == 1 { px(h, 192) } else { (c.right - pad * 2 - gap * (n - 1)) / n };
    let left = (c.right - one * n - gap * (n - 1)) / 2;
    (0..n).map(|i| { let x = left + i * (one + gap); RECT { left: x, top: c.bottom - pad - px(h, 40), right: x + one, bottom: c.bottom - pad } }).collect()
}

unsafe fn paint(h: HWND, dc: HDC, a: &Ask) {
    unsafe {
        let c = frame::content(h);
        let (pad, mid, big) = (px(h, PAD), c.right / 2, px(h, 56));
        let disc = RECT { left: mid - big / 2, top: pad, right: mid - big / 2 + big, bottom: pad + big };
        draw::round(dc, disc, pal().active, big);
        draw::text(dc, h, a.glyph, disc, 24, 400, a.tone, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        let mut r = RECT { left: pad, top: disc.bottom + px(h, 16), right: c.right - pad, bottom: 0 };
        r.bottom = r.top + a.head_h;
        draw::text(dc, h, &a.head, r, 20, 600, pal().text, WRAP | DT_END_ELLIPSIS);
        r.top = r.bottom + px(h, 4);
        r.bottom = r.top + a.body_h;
        draw::text(dc, h, &a.body, r, 15, 400, pal().dim, WRAP | DT_END_ELLIPSIS);
        for (i, r) in button_rects(h, a).into_iter().enumerate() {
            let on = |v: Option<usize>| if v == Some(i) { 1.0 } else { 0.0 };
            draw::button(dc, h, r, a.buttons[i].1, draw::Look { main: i == a.focus, hover: on(a.hot), press: on(a.held), focus: a.keys && a.focus == i, off: false });
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_NCCREATE { SetWindowLongPtrW(h, GWLP_USERDATA, (*(lp as *const CREATESTRUCTW)).lpCreateParams as isize); }
        let p = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut Ask;
        if p.is_null() { return DefWindowProcW(h, m, wp, lp); }
        let a = &mut *p;
        let hit = |a: &Ask| { let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32); button_rects(h, a).iter().position(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom) };
        match m {
            WM_PAINT => { child::paint(h, |dc| paint(h, dc, a)); return 0; }
            WM_ERASEBKGND => return 1,
            WM_CLOSE => { a.answer = Some(a.escape); return 0; }
            WM_NCHITTEST => {
                let mut at = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
                ScreenToClient(h, &mut at);
                let on = button_rects(h, a).iter().any(|r| at.x >= r.left && at.x < r.right && at.y >= r.top && at.y < r.bottom);
                return if on { HTCLIENT } else { HTCAPTION } as LRESULT; // the free part moves the window
            }
            WM_MOUSEMOVE => {
                let hot = hit(a);
                if a.hot != hot {
                    a.hot = hot;
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    TrackMouseEvent(&mut t);
                }
            }
            WM_MOUSELEAVE => a.hot = None,
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => { a.held = hit(a); SetCapture(h); }
            WM_LBUTTONUP => {
                let held = a.held.take();
                ReleaseCapture();
                if held.is_some() && held == hit(a) { a.answer = held.map(|i| a.buttons[i].0); }
            }
            WM_KEYDOWN => {
                let n = a.buttons.len();
                match wp as u16 {
                    VK_ESCAPE => a.answer = Some(a.escape),
                    VK_RETURN | VK_SPACE => a.answer = Some(a.buttons[a.focus].0),
                    VK_TAB if GetKeyState(VK_SHIFT as i32) >= 0 => (a.focus, a.keys) = ((a.focus + 1) % n, true),
                    VK_RIGHT => (a.focus, a.keys) = ((a.focus + 1) % n, true),
                    VK_TAB | VK_LEFT => (a.focus, a.keys) = ((a.focus + n - 1) % n, true),
                    _ => return 0,
                }
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
        InvalidateRect(h, null(), 0);
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answers_are_those_of_a_message_box() {
        assert_eq!(answers(MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2), (vec![IDNO, IDYES], IDNO));
        assert_eq!(answers(MB_OK), (vec![IDOK], IDOK));
        assert_eq!(answers(MB_YESNOCANCEL).1, IDCANCEL);
        assert_eq!(answers(MB_RETRYCANCEL).0, [IDCANCEL, IDRETRY]);
    }

    #[test]
    fn a_long_path_wraps_instead_of_being_cut_off() {
        let height = |text: &str| unsafe {
            let dc = CreateCompatibleDC(null_mut());
            let mut r = RECT { right: 392, ..Default::default() };
            let tall = DrawTextW(dc, wide(text).as_ptr(), -1, &mut r, WRAP | DT_CALCRECT | DT_NOPREFIX);
            DeleteDC(dc);
            (tall, r.right)
        };
        let (one, _) = height("C:");
        let (tall, right) = height(&format!(r"C:\{}", "Ordner".repeat(40)));
        assert!(tall >= 2 * one && right <= 392, "{tall} high, {right} wide");
    }

    #[test]
    fn the_first_line_is_the_headline() {
        assert_eq!(split("Kann nicht öffnen\n\nZugriff verweigert\n", "Editor"), ("Kann nicht öffnen".into(), "Zugriff verweigert".into()));
        assert_eq!(split("3 Dateien löschen?", "Dateien"), ("3 Dateien löschen?".into(), String::new()));
        let long = "x".repeat(200);
        assert_eq!(split(&long, "Dateien"), ("Dateien".into(), long.clone()));
    }
}
