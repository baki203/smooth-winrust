//! Numbers as people type them into a calculator.
use std::sync::OnceLock;

/// Windows writes a comma before the fraction in this user's format.
pub fn decimal_comma() -> bool {
    static COMMA: OnceLock<bool> = OnceLock::new();
    *COMMA.get_or_init(|| {
        use windows_sys::Win32::Globalization::{GetLocaleInfoW, LOCALE_SDECIMAL};
        let mut b = [0u16; 8];
        unsafe { GetLocaleInfoW(0x0400, LOCALE_SDECIMAL, b.as_mut_ptr(), b.len() as i32) > 1 && b[0] == b',' as u16 }
    })
}

/// The commas of `s`: those between thousands go, one before a fraction becomes a point. "1,000" alone can be either, there
/// `decimal_comma` says which.
pub fn points(s: &str, decimal_comma: bool) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while !rest.is_empty() {
        let in_number = |c: char| c.is_ascii_digit() || c == ',' || c == '.';
        let end = rest.find(|c| !in_number(c)).unwrap_or(rest.len());
        let (number, tail) = rest.split_at(end);
        let (whole, fraction) = number.split_once('.').map_or((number, None), |(w, f)| (w, Some(f)));
        let groups: Vec<&str> = whole.split(',').collect();
        let thousands = groups.len() > 1
            && (1..=3).contains(&groups[0].len()) && !groups[0].starts_with('0') && groups[1..].iter().all(|g| g.len() == 3)
            && fraction.is_none_or(|f| !f.contains(','))
            && (groups.len() > 2 || fraction.is_some() || !decimal_comma);
        out += &number.replace(',', if thousands { "" } else { "." });
        let skip = tail.find(in_number).unwrap_or(tail.len());
        out += &tail[..skip];
        rest = &tail[skip..];
    }
    out
}

/// The numbers in `s` as the user of this format writes them, "1.234,56" or "1,234.56", with a point before the fraction and
/// nothing between the thousands. The other format's spelling is understood where it can mean nothing else; "1.234" alone
/// goes by `decimal_comma`. A number that makes no sense stays as it is, and is none for the reader.
pub fn typed(s: &str, decimal_comma: bool) -> String {
    let (mut out, mut rest) = (String::with_capacity(s.len()), s);
    while !rest.is_empty() {
        let in_number = |c: char| c.is_ascii_digit() || c == ',' || c == '.';
        let (number, tail) = rest.split_at(rest.find(|c| !in_number(c)).unwrap_or(rest.len()));
        out += &one(number, decimal_comma);
        let (between, next) = tail.split_at(tail.find(in_number).unwrap_or(tail.len()));
        out += between;
        rest = next;
    }
    out
}

fn one(n: &str, decimal_comma: bool) -> String {
    let (dec, sep) = if decimal_comma { (',', '.') } else { ('.', ',') };
    let grouped = |w: &str, by: char| {
        let g: Vec<&str> = w.split(by).collect();
        g.len() > 1 && (1..=3).contains(&g[0].len()) && !g[0].starts_with('0') && g[1..].iter().all(|g| g.len() == 3 && g.bytes().all(|b| b.is_ascii_digit()))
    };
    let count = |c: char| n.matches(c).count();
    let made = |by: char, before: char| n.split_once(before).filter(|(w, f)| grouped(w, by) && !f.contains(by)).map(|(w, f)| format!("{}.{f}", w.replace(by, "")));
    match (count(dec), count(sep)) {
        (0, 0) => n.into(),
        (1, 0) => n.replace(dec, "."),
        (0, _) if grouped(n, sep) => n.replace(sep, ""),
        (0, 1) => n.replace(sep, "."),
        (_, 0) if grouped(n, dec) => n.replace(dec, ""),
        (1, _) if made(sep, dec).is_some() => made(sep, dec).unwrap(),
        (_, 1) => made(dec, sep).unwrap_or_else(|| n.into()),
        _ => n.into(),
    }
}

/// A result ("1234.5", "(1.5*10^20)") as this format writes it; `groups`: with the mark between the thousands, for reading.
pub fn written(s: &str, decimal_comma: bool, groups: bool) -> String {
    let (dec, sep) = if decimal_comma { (',', '.') } else { ('.', ',') };
    let digits = s.chars().position(|c| c.is_ascii_digit()).unwrap_or(0); // all before it is ASCII too
    let whole = s[digits..].chars().take_while(char::is_ascii_digit).count();
    let mut out = String::with_capacity(s.len() + whole / 3);
    for (i, c) in s.chars().enumerate() {
        let left = (digits + whole).saturating_sub(i);
        if groups && i > digits && left > 0 && left % 3 == 0 { out.push(sep); }
        out.push(if c == '.' { dec } else { c });
    }
    out
}

/// The `p` of a "p%" at the start of `t` that ends a term, and its length: in 200+10% the ten percent are of the 200.
pub fn percent_term(t: &[char]) -> Option<(f64, usize)> {
    let n = t.iter().take_while(|c| c.is_ascii_digit() || **c == '.').count();
    let ends = matches!(t.get(n + 1), None | Some('+' | '-' | ')'));
    (t.get(n) == Some(&'%') && ends).then(|| t[..n].iter().collect::<String>().parse().ok()).flatten().map(|p: f64| (p, n + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commas_between_thousands_and_before_a_fraction() {
        for (s, point, comma) in [("1,000+1", "1000+1", "1.000+1"), ("1,5*2", "1.5*2", "1.5*2"), ("1,234,567", "1234567", "1234567"), ("1,000.5-0,500", "1000.5-0.500", "1000.5-0.500"),
            ("12,34", "12.34", "12.34"), ("sin(1,000)", "sin(1000)", "sin(1.000)"), ("", "", ""), (",5", ".5", ".5")] {
            assert_eq!((points(s, false).as_str(), points(s, true).as_str()), (point, comma), "{s}");
        }
    }

    #[test]
    fn numbers_are_read_in_the_users_format() {
        for (s, point, comma) in [("1.234,56+1", "1234.56+1", "1234.56+1"), ("1,234.56", "1234.56", "1234.56"), ("1.234+1", "1.234+1", "1234+1"), ("1,234", "1234", "1.234"),
            ("3.500*2", "3.500*2", "3500*2"), ("1.000.000", "1000000", "1000000"), ("1,000,000", "1000000", "1000000"), ("1,5", "1.5", "1.5"), ("1.5", "1.5", "1.5"), ("0.125", "0.125", "0.125"),
            ("0,125", "0.125", "0.125"), (",5", ".5", ".5"), ("12.34", "12.34", "12.34"), ("sin(1.000)", "sin(1.000)", "sin(1000)"), ("1,5.2", "1,5.2", "1,5.2"), ("1.2.3", "1.2.3", "1.2.3"), ("", "", "")] {
            assert_eq!((typed(s, false).as_str(), typed(s, true).as_str()), (point, comma), "{s}");
        }
    }

    #[test]
    fn a_result_is_written_in_the_users_format_and_read_back() {
        for (s, plain, german) in [("1234.5", "1234,5", "1.234,5"), ("-1234567", "-1234567", "-1.234.567"), ("123", "123", "123"), ("0.0001234", "0,0001234", "0,0001234"), ("(1.84467*10^19)", "(1,84467*10^19)", "(1,84467*10^19)")] {
            assert_eq!((written(s, true, false).as_str(), written(s, true, true).as_str()), (plain, german));
            assert_eq!((typed(plain, true).as_str(), typed(german, true).as_str()), (s, s));
            assert_eq!(typed(&written(s, false, true), false), s);
        }
        assert_eq!(written("1234567.891", false, true), "1,234,567.891");
    }

    #[test]
    fn a_percent_ends_its_term() {
        let p = |s: &str| percent_term(&s.chars().collect::<Vec<_>>());
        assert_eq!((p("10%"), p("2.5%+1"), p("10%)")), (Some((10.0, 3)), Some((2.5, 4)), Some((10.0, 3))));
        assert_eq!((p("10%3"), p("10"), p("%"), p("10%*2")), (None, None, None, None));
    }
}
