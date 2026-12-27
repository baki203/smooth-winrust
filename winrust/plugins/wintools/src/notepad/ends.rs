//! Line ends. RichEdit knows one kind only; the file's own come back when it is saved, line by line.
use std::borrow::Cow;

/// The lines of `s`, each with what ends it; the last one ends with nothing.
fn split(s: &str) -> Vec<(&str, &str)> {
    let (mut out, mut from) = (Vec::new(), 0);
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        let n = match c {
            '\r' if chars.peek().is_some_and(|n| n.1 == '\n') => { chars.next(); 2 }
            '\n' | '\r' | '\u{b}' | '\u{2028}' | '\u{2029}' => c.len_utf8(),
            _ => continue,
        };
        out.push((&s[from..i], &s[i..i + n]));
        from = i + n;
    }
    out.push((&s[from..], ""));
    out
}

/// `s` with \n as the only line end.
pub(super) fn plain(s: &str) -> Cow<'_, str> {
    if !s.contains(['\r', '\u{b}', '\u{2028}', '\u{2029}']) { return Cow::Borrowed(s); }
    let mut out = String::with_capacity(s.len());
    for (line, end) in split(s) {
        out.push_str(line);
        if !end.is_empty() { out.push('\n'); }
    }
    Cow::Owned(out)
}

/// `new` (\n only) with the line ends of `old`, the file it came from: a line that is still there keeps its own, a new one
/// gets the most frequent one.
pub(super) fn keep(old: &str, new: &str) -> Option<String> {
    let was = split(old);
    let mut kinds: Vec<(&str, usize)> = Vec::new();
    for (_, e) in &was[..was.len() - 1] {
        match kinds.iter_mut().find(|k| k.0 == *e) { Some(k) => k.1 += 1, None => kinds.push((e, 1)) }
    }
    let usual = kinds.iter().max_by_key(|k| k.1)?.0;
    if kinds.len() == 1 { return Some(new.replace('\n', usual)); }
    let now: Vec<&str> = new.split('\n').collect();
    let least = was.len().min(now.len());
    let head = (0..least).take_while(|&i| was[i].0 == now[i]).count();
    let tail = (1..=least - head).take_while(|&i| was[was.len() - i].0 == now[now.len() - i]).count();
    let mut out = String::with_capacity(new.len() + now.len());
    let mut at = head; // how far the old lines between head and tail are used up
    for (j, line) in now.iter().enumerate() {
        out.push_str(line);
        if j + 1 == now.len() { break; }
        let from = if j < head {
            Some(j)
        } else if j >= now.len() - tail {
            Some(j + was.len() - now.len())
        } else if was.len() == now.len() {
            Some(j)
        } else {
            let found = (at..(at + 200).min(was.len() - tail)).find(|&i| was[i].0 == *line);
            if let Some(i) = found { at = i + 1; }
            found
        };
        out.push_str(from.map(|i| was[i].1).filter(|e| !e.is_empty()).unwrap_or(usual));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_keeps_its_own_end() {
        let old = "one\r\ntwo\nthree\rfour\u{2028}five\u{b}six\r\r\nseven\r\n";
        let new = plain(old).into_owned();
        assert_eq!(new, "one\ntwo\nthree\nfour\nfive\nsix\n\nseven\n");
        assert_eq!(keep(old, &new).as_deref(), Some(old));
        let edit = |a: &str, b: &str| keep(old, &new.replacen(a, b, 1)).unwrap();
        assert_eq!(edit("two", "zwei"), old.replace("two", "zwei"));
        assert_eq!(edit("two\n", ""), old.replace("two\n", ""));
        assert_eq!(edit("two\n", "two\nnew\n"), old.replace("two\n", "two\nnew\r\n"));
        // two edits far apart, with a line more in between
        assert_eq!(keep(old, &new.replace("one", "1").replace("three", "3\nx").replace("seven", "7")).unwrap(), "1\r\ntwo\n3\r\nx\r\nfour\u{2028}five\u{b}six\r\r\n7\r\n");
    }

    #[test]
    fn one_kind_of_line_end_stays_the_only_one() {
        for e in ["\r\n", "\n", "\r"] {
            let old = ["a", "b", "c"].join(e);
            assert_eq!(keep(&old, "a\nx\ny\nc").unwrap(), ["a", "x", "y", "c"].join(e));
        }
        assert_eq!(keep("one line", "one\nline"), None); // nothing to go by
    }
}
