//! English is the source language; the key is the English text itself.
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tongue {
    #[default]
    English,
    Polish,
    German,
}
use Tongue::*;
static TONGUE: AtomicU8 = AtomicU8::new(English as u8);

pub fn set(t: Tongue) {
    TONGUE.store(t as u8, Ordering::Relaxed);
}
pub fn tongue() -> Tongue {
    [English, Polish, German][TONGUE.load(Ordering::Relaxed) as usize % 3]
}

type Table = HashMap<&'static str, &'static str>;
fn table(t: Tongue) -> Option<&'static Table> {
    static ALL: [OnceLock<Table>; 2] = [const { OnceLock::new() }; 2];
    let (all, text) = match t {
        English => return None,
        Polish => (&ALL[0], include_str!("pl.txt")),
        German => (&ALL[1], include_str!("de.txt")),
    };
    Some(all.get_or_init(|| text.lines().filter_map(|l| l.split_once(" = ")).collect()))
}

pub fn tr(en: &'static str) -> &'static str {
    table(tongue()).and_then(|t| t.get(en).copied()).unwrap_or(en)
}
/// Whether every other language has it.
pub fn known(en: &str) -> bool {
    [Polish, German].into_iter().filter_map(table).all(|t| t.contains_key(en))
}
/// A number the way it is written there: `1,5`.
pub fn number(s: String) -> String {
    if tongue() == English {
        s
    } else {
        s.replace('.', ",")
    }
}
/// What is printed on the keys: `Strg + Enter`.
pub fn keys(s: &str) -> String {
    if tongue() == German {
        s.replace("Ctrl", "Strg").replace("Del", "Entf").replace("Shift", "Umschalt")
    } else {
        s.into()
    }
}

/// `n` of something, with Polish plural forms: `plural(5, ["app", "apps"], ["aplikacja", "aplikacje", "aplikacji"], ["App", "Apps"])`.
pub fn plural(n: u64, en: [&str; 2], pl: [&str; 3], de: [&str; 2]) -> String {
    let word = match (tongue(), n, n % 10, n % 100) {
        (English, ..) => en[(n != 1) as usize],
        (German, ..) => de[(n != 1) as usize],
        (_, 1, ..) => pl[0],
        (_, _, 2..=4, t) if !(12..=14).contains(&t) => pl[1],
        _ => pl[2],
    };
    format!("{n} {word}")
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_PL: [&str; 12] = ["stycznia", "lutego", "marca", "kwietnia", "maja", "czerwca", "lipca", "sierpnia", "września", "października", "listopada", "grudnia"];
const MONTHS_PL_NOM: [&str; 12] = ["Styczeń", "Luty", "Marzec", "Kwiecień", "Maj", "Czerwiec", "Lipiec", "Sierpień", "Wrzesień", "Październik", "Listopad", "Grudzień"];
const MONTHS_DE: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const DAYS_PL: [&str; 7] = ["poniedziałek", "wtorek", "środa", "czwartek", "piątek", "sobota", "niedziela"];
const SHORT_PL: [&str; 7] = ["pon.", "wt.", "śr.", "czw.", "pt.", "sob.", "niedz."];
const DAYS_DE: [&str; 7] = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"];

pub fn weekday(w: usize) -> &'static str {
    match tongue() {
        English => DAYS[w % 7],
        Polish => DAYS_PL[w % 7],
        German => DAYS_DE[w % 7],
    }
}
pub fn weekday_short(w: usize) -> &'static str {
    match tongue() {
        English => &DAYS[w % 7][..3],
        Polish => SHORT_PL[w % 7],
        German => &DAYS_DE[w % 7][..2],
    }
}
pub fn month(m: u8) -> &'static str {
    let i = (m.max(1) as usize - 1) % 12;
    match tongue() {
        English => MONTHS[i],
        Polish => MONTHS_PL_NOM[i],
        German => MONTHS_DE[i],
    }
}
/// Polish names of days are written small, but not at the beginning of a line.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}
/// `Thursday, December 24` / `czwartek, 24 grudnia` / `Donnerstag, 24. Dezember`.
pub fn long_date(d: crate::date::Date) -> String {
    let (day, i) = (weekday(d.weekday()), (d.m.max(1) as usize - 1) % 12);
    match tongue() {
        English => format!("{day}, {} {}", MONTHS[i], d.d),
        Polish => format!("{day}, {} {}", d.d, MONTHS_PL[i]),
        German => format!("{day}, {}. {}", d.d, MONTHS_DE[i]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plurals_and_dates() {
        let f = |n| plural(n, ["file", "files"], ["plik", "pliki", "plików"], ["Datei", "Dateien"]);
        let eve = crate::date::Date::new(2026, 12, 24);
        assert_eq!((f(1), f(2)), ("1 file".into(), "2 files".into()));
        set(Polish);
        assert_eq!((0..7).map(|d| capital(weekday(d))).collect::<String>(), "PoniedziałekWtorekŚrodaCzwartekPiątekSobotaNiedziela");
        assert_eq!([f(1), f(3), f(5), f(12), f(22)], ["1 plik", "3 pliki", "5 plików", "12 plików", "22 pliki"].map(String::from));
        assert_eq!(long_date(eve), "czwartek, 24 grudnia");
        set(German);
        assert_eq!((f(0), f(1), f(2)), ("0 Dateien".into(), "1 Datei".into(), "2 Dateien".into()));
        assert_eq!((long_date(eve), weekday_short(3), month(3)), ("Donnerstag, 24. Dezember".into(), "Do", "März"));
        assert_eq!((tr("Settings"), number("1.5".into()), keys("Ctrl + Del")), ("Einstellungen", "1,5".into(), "Strg + Entf".into()));
        set(English);
        assert_eq!((long_date(eve), tr("Settings"), number("1.5".into())), ("Thursday, December 24".into(), "Settings", "1.5".into()));
    }
    /// Both languages have the same lines, each once, and leave the same gaps to fill in.
    #[test]
    fn no_line_is_missing_in_any_language() {
        let lines = |s: &'static str| s.lines().map(|l| l.split_once(" = ").unwrap_or_else(|| panic!("no translation: {l}"))).collect::<Vec<_>>();
        let (pl, de) = (lines(include_str!("pl.txt")), lines(include_str!("de.txt")));
        for (a, b) in [(&pl, Polish), (&de, German)] {
            assert_eq!(table(b).unwrap().len(), a.len(), "{b:?}: one of them is there twice");
            for (en, there) in a {
                assert!(known(en), "{en}");
                assert!(!there.trim().is_empty() && en.matches("{}").count() == there.matches("{}").count(), "{en}");
            }
        }
    }
}
