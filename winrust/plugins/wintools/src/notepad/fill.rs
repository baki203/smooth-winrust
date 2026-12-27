//! Puts texts into a RichEdit without its slow way: it looks for a font at every letter that is not English, and the time for
//! that grows with the square of the length (4 MB of German took 13 s). So a long text goes in with that search off, and only
//! what the font has no picture for (emoji, Japanese) is put in once more with the search on.
use super::ends;
use crate::{gui::*, richedit::*};
use windows::Win32::UI::Controls::RichEdit::{ITextDocument, tomResume, tomSuspend};
use windows::core::Interface;
use windows_sys::Win32::Graphics::Gdi::*;

const SHORT: usize = 50_000;
/// More places than this are left to Windows' plain substitute glyphs in a very long text, and to the slow way in others.
const PLACES: usize = 500;
const VERY_LONG: usize = 1_000_000;

/// The whole text; it cannot be undone.
pub(super) fn whole(e: HWND, s: &str) {
    put(e, s, true);
}

/// In place of what is selected, as one step to undo.
pub(super) fn selection(e: HWND, s: &str) {
    put(e, s, false);
}

fn put(e: HWND, s: &str, all: bool) {
    let s = &*ends::plain(s);
    let mut at: CHARRANGE = unsafe { std::mem::zeroed() };
    if !all { send(e, EM_EXGETSEL, 0, &mut at as *mut _ as isize); }
    let insert = || if all { set_text(e, s) } else { send(e, EM_REPLACESEL, 1, w(s).as_ptr() as isize); };
    if s.len() < SHORT || s.is_ascii() { return insert(); }
    let known = known(e, s);
    let strange = strangers(s, |c| known.get(c as usize).is_some_and(|k| *k));
    if strange.len() > PLACES && s.len() < VERY_LONG { return insert(); }
    let search = send(e, EM_GETLANGOPTIONS, 0, 0);
    send(e, EM_SETLANGOPTIONS, 0, search & !IMF_AUTOFONT);
    insert();
    send(e, EM_SETLANGOPTIONS, 0, search);
    if strange.is_empty() || strange.len() > PLACES { return; }
    let mut sel: CHARRANGE = unsafe { std::mem::zeroed() };
    send(e, EM_EXGETSEL, 0, &mut sel as *mut _ as isize);
    let events = send(e, EM_SETEVENTMASK, 0, 0);
    let doc = document(e);
    unsafe {
        send(e, WM_SETREDRAW, 0, 0);
        if let Some(d) = &doc { let _ = d.Undo(tomSuspend.0); }
        for (from, s) in strange {
            let r = CHARRANGE { cpMin: at.cpMin + from, cpMax: at.cpMin + from + s.encode_utf16().count() as i32 };
            send(e, EM_EXSETSEL, 0, &r as *const _ as isize);
            send(e, EM_REPLACESEL, 1, w(&s).as_ptr() as isize);
        }
        if let Some(d) = &doc { let _ = d.Undo(tomResume.0); }
        send(e, EM_EXSETSEL, 0, &sel as *const _ as isize);
        send(e, WM_SETREDRAW, 1, 0);
        InvalidateRect(e, std::ptr::null(), 1);
    }
    send(e, EM_SETEVENTMASK, 0, events);
}

/// The edit's object model: the only way to do something past its list of steps to undo.
fn document(e: HWND) -> Option<ITextDocument> {
    let mut p: *mut core::ffi::c_void = std::ptr::null_mut();
    send(e, EM_GETOLEINTERFACE, 0, &mut p as *mut _ as isize);
    (!p.is_null()).then(|| unsafe { windows::core::IUnknown::from_raw(p) })?.cast().ok()
}

/// For every character of `s` below U+10000 whether the edit's font has it.
fn known(e: HWND, s: &str) -> Vec<bool> {
    let mut known = vec![true; 0x1_0000];
    let mut seen = vec![false; 0x1_0000];
    for c in s.chars().filter(|c| !c.is_ascii()) {
        if let Some(b) = seen.get_mut(c as usize) { *b = true; }
    }
    let chars: Vec<u16> = (0x80..=0xFFFFu16).filter(|&c| seen[c as usize]).collect();
    let mut glyphs = vec![0u16; chars.len()];
    unsafe {
        let dc = GetDC(e);
        let old = SelectObject(dc, send(e, WM_GETFONT, 0, 0) as HGDIOBJ);
        GetGlyphIndicesW(dc, chars.as_ptr(), chars.len() as i32, glyphs.as_mut_ptr(), GGI_MARK_NONEXISTING_GLYPHS);
        SelectObject(dc, old);
        ReleaseDC(e, dc);
    }
    for (c, g) in chars.iter().zip(glyphs) { known[*c as usize] = g != 0xFFFF; }
    known
}

/// The places of `s` (\n only) with characters that are not `known`, as RichEdit counts them.
fn strangers(s: &str, known: impl Fn(char) -> bool) -> Vec<(i32, String)> {
    let (mut out, mut at, mut open): (Vec<(i32, String)>, i32, bool) = (Vec::new(), 0, false);
    for c in s.chars() {
        let strange = !c.is_ascii() && !known(c);
        if strange {
            if !open { out.push((at, String::new())); }
            out.last_mut().unwrap().1.push(c);
        }
        open = strange;
        at += c.len_utf16() as i32;
    }
    out
}

#[cfg(test)]
#[test]
fn places_are_counted_as_richedit_counts_them() {
    let found = strangers("\u{e4}\u{1F600}b\n\u{6F22}\u{5B57}, \u{6F22}", |c| c == '\u{e4}');
    assert_eq!(found, [(1, "\u{1F600}".to_string()), (5, "\u{6F22}\u{5B57}".to_string()), (9, "\u{6F22}".to_string())]);
}

/// Pastes the clipboard's text.
pub(super) fn paste(main: HWND, e: HWND) {
    if let Some(s) = clipboard(main) { selection(e, &s); }
}

fn clipboard(owner: HWND) -> Option<String> {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    const UNICODE_TEXT: u32 = 13;
    unsafe {
        if OpenClipboard(owner) == 0 { return None; }
        let h = GetClipboardData(UNICODE_TEXT);
        let p = if h.is_null() { std::ptr::null_mut() } else { GlobalLock(h) } as *const u16;
        let s = (!p.is_null()).then(|| from_w(std::slice::from_raw_parts(p, GlobalSize(h) / 2)));
        if !p.is_null() { GlobalUnlock(h); }
        CloseClipboard();
        s
    }
}
