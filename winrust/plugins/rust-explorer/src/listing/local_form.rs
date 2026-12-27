//! Dates, times and decimals the way Windows is set (Region). `date_text` and the sizes are built in one plain form, which
//! the program compares; only what is shown goes through here.

use crate::w;
use std::ptr;
use windows_sys::Win32::{Foundation::SYSTEMTIME, Globalization::{DATE_SHORTDATE, GetDateFormatEx, GetLocaleInfoEx, GetTimeFormatEx, LOCALE_SDECIMAL, TIME_NOSECONDS}};

/// `12.3 MB` with the decimal sign of Windows.
pub(crate) fn decimal(plain: String) -> String {
    thread_local!(static SIGN: String = sign());
    SIGN.with(|s| if s == "." { plain } else { plain.replacen('.', s, 1) })
}

fn sign() -> String {
    if cfg!(test) { return ".".into(); } // the tests do not depend on this PC
    let mut buf = [0u16; 8];
    let n = unsafe { GetLocaleInfoEx(ptr::null(), LOCALE_SDECIMAL, buf.as_mut_ptr(), buf.len() as i32) };
    if n < 2 { ".".into() } else { String::from_utf16_lossy(&buf[..n as usize - 1]) }
}

/// The plain `2026-12-24 09:48` as Windows writes it: `24.12.2026 09:48`. Anything else stays as it is.
pub(crate) fn shown_date(plain: &str) -> String {
    if cfg!(test) { return plain.to_string(); }
    split(plain).map_or_else(|| plain.to_string(), |t| format!("{} {}", date_in(None, &t), time_in(None, &t)))
}

/// The time alone.
pub(crate) fn shown_time(plain: &str) -> String {
    let time = plain.get(11..).unwrap_or_default().to_string();
    if cfg!(test) { return time; }
    split(plain).map_or(time, |t| time_in(None, &t))
}

fn split(plain: &str) -> Option<SYSTEMTIME> {
    let part = |r: std::ops::Range<usize>| plain.get(r)?.parse().ok();
    (plain.len() == 16).then_some(())?;
    Some(SYSTEMTIME { wYear: part(0..4)?, wMonth: part(5..7)?, wDay: part(8..10)?, wHour: part(11..13)?, wMinute: part(14..16)?, ..Default::default() })
}

fn date_in(locale: Option<&str>, t: &SYSTEMTIME) -> String {
    let name = locale.map(w);
    let mut buf = [0u16; 80];
    let n = unsafe { GetDateFormatEx(name.as_ref().map_or(ptr::null(), |n| n.as_ptr()), DATE_SHORTDATE, t, ptr::null(), buf.as_mut_ptr(), buf.len() as i32, ptr::null()) };
    if n < 2 { return format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay); }
    String::from_utf16_lossy(&buf[..n as usize - 1])
}

fn time_in(locale: Option<&str>, t: &SYSTEMTIME) -> String {
    let name = locale.map(w);
    let mut buf = [0u16; 80];
    let n = unsafe { GetTimeFormatEx(name.as_ref().map_or(ptr::null(), |n| n.as_ptr()), TIME_NOSECONDS, t, ptr::null(), buf.as_mut_ptr(), buf.len() as i32) };
    if n < 2 { return format!("{:02}:{:02}", t.wHour, t.wMinute); }
    String::from_utf16_lossy(&buf[..n as usize - 1])
}

/// The day alone, for a narrow column.
pub(crate) fn shown_day(plain: &str) -> String {
    let day = plain.get(..10).unwrap_or_default().to_string();
    if cfg!(test) { return day; }
    split(plain).map_or(day, |t| date_in(None, &t))
}

/// One plain date per month: a short date may write the month as a word, and the widest of these fits every other day.
pub(crate) fn sample_dates() -> Vec<String> { (1..=12).map(|m| format!("2020-{m:02}-28 22:00")).collect() }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_date_is_written_as_the_region_does() {
        let t = split("2026-02-04 09:48").unwrap();
        assert_eq!((date_in(Some("de-DE"), &t).as_str(), time_in(Some("de-DE"), &t).as_str()), ("04.02.2026", "09:48"));
        assert_eq!(date_in(Some("en-US"), &t), "2/4/2026");
        assert!(split("").is_none() && split("2026-02-04").is_none() && split("Heute, 09:48 Uhr").is_none());
    }

    #[test]
    fn only_the_shown_text_changes() {
        assert_eq!((shown_date("2026-02-04 09:48"), shown_time("2026-02-04 09:48"), decimal("5.0 MB".into())), ("2026-02-04 09:48".into(), "09:48".into(), "5.0 MB".into()));
        assert_eq!((shown_date(""), shown_time("")), (String::new(), String::new()));
    }
}
