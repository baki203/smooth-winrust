//! What the keys and buttons write into the field, in the number format of Windows.
use super::{eval::{FUNCS, calc}, num::Num, ui::*};
use crate::gui::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use winrust_common::numbers;

thread_local!(pub(super) static DONE: Cell<bool> = const { Cell::new(false) }); // the field shows a result: a new number begins anew

/// A result as Windows' number format writes it.
pub(super) fn written(s: &str, groups: bool) -> String { numbers::written(s, numbers::decimal_comma(), groups) }

/// Typed after a result this begins a new calculation; an operator goes on with the result.
fn begins(c: char) -> bool { c.is_alphanumeric() || "(.,√π~".contains(c) }

/// `s` without the number at its end.
fn without_last(s: &str) -> &str { s.trim_end_matches(|c: char| c.is_ascii_digit() || ".,".contains(c)) }

pub(super) fn press(h: HWND, key: &str) {
    let mut s = text(item(FIELD));
    if DONE.get() && (key == "MR" || key.chars().next().is_some_and(begins) && !matches!(key, "C" | "MC" | "M+" | "M−" | "mod" | "and" | "or" | "xor")) { s.clear(); }
    match key {
        "C" => put(""),
        "=" => equals(h),
        "⌫" => put(&s.chars().take(s.chars().count().saturating_sub(1)).collect::<String>()),
        "±" => put(&s.strip_prefix("-(").and_then(|r| r.strip_suffix(')')).map_or_else(|| format!("-({s})"), str::to_string)),
        "MC" => STORED.set(Num::default()),
        "MR" => put(&format!("{}{}", without_last(&s), written(&STORED.get().show(), false))),
        "M+" | "M−" => {
            if let Some(v) = calc(&s) {
                let m = STORED.get();
                STORED.set(if key == "M+" { m.add(v) } else { m.sub(v) });
            }
        }
        "." => put(&(s + &written(".", false))),
        k if FUNCS.contains(&k) || k == "exp" => put(&format!("{s}{k}(")),
        "A" | "B" | "C " | "D" | "E" | "F" => {
            // a hex digit starts a 0x literal when none is open
            let open = s.rfind("0x").is_some_and(|i| s[i + 2..].chars().all(|c| c.is_ascii_hexdigit()));
            put(&format!("{s}{}{}", if open { "" } else { "0x" }, key.trim().to_lowercase()));
        }
        k => put(&format!("{s}{k}")),
    }
}

/// The keyboard does as the buttons: after a result a digit begins anew.
pub(super) fn watch(field: HWND) {
    unsafe { SetWindowSubclass(field, Some(typing), 9, 0) };
}

unsafe extern "system" fn typing(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if DONE.get() && (m == WM_PASTE || m == WM_CHAR && char::from_u32(wp as u32).is_some_and(begins)) {
        // only behind the result; who put the caret into it wants to change it
        let (mut from, n) = (0u32, unsafe { GetWindowTextLengthW(h) } as u32);
        send(h, EM_GETSEL, &mut from as *mut u32 as usize, 0);
        if from == n { send(h, EM_SETSEL, 0, -1); }
    }
    unsafe { DefSubclassProc(h, m, wp, lp) }
}

#[cfg(test)]
#[test]
fn a_new_number_begins_anew_and_an_operator_goes_on() {
    assert!("7(,.√πs".chars().all(begins) && !"+-*/^%!)&|<\r\u{8}".chars().any(begins));
    assert_eq!((without_last("5"), without_last("2+1.234,5"), without_last("(2)"), without_last("3*")), ("", "2+", "(2)", "3*"));
}
