//! What a new start hands to the waiting window: the folder, and what a process of its own would have got from its starter
//! (current folder, environment). Pure, tested without a window.
use std::{ffi::{OsStr, OsString}, os::windows::ffi::{OsStrExt, OsStringExt}, path::PathBuf};

/// An order older than this is refused: its starter has given up waiting and opens a window itself.
const FRESH_MS: u64 = 60;
const VERSION: &str = "1";

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Order {
    /// Program, user and settings folders of the starter (`identity::who`).
    pub(crate) who: String,
    /// When it was sent, `now_ms`.
    pub(crate) sent: u64,
    pub(crate) dir: PathBuf,
    /// The file to select in `dir`.
    pub(crate) pick: Option<String>,
    pub(crate) cwd: PathBuf,
    pub(crate) vars: Vec<(OsString, OsString)>,
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

pub(crate) fn fresh(sent: u64, now: u64) -> bool { now.saturating_sub(sent) <= FRESH_MS }

impl Order {
    /// The fields, each ended by a NUL: no path and no variable can hold one.
    pub(crate) fn encode(&self) -> Vec<u16> {
        let mut text = Vec::with_capacity(8192);
        let mut field = |parts: &[&OsStr]| {
            for p in parts { text.extend(p.encode_wide()); }
            text.push(0);
        };
        let pick = self.pick.as_deref().unwrap_or_default();
        for s in [OsStr::new(VERSION), OsStr::new(&self.who), OsStr::new(&self.sent.to_string()), self.dir.as_os_str(), OsStr::new(pick), self.cwd.as_os_str()] { field(&[s]); }
        for (k, v) in &self.vars { field(&[k, OsStr::new("="), v]); }
        text
    }

    /// None for anything this version did not write.
    pub(crate) fn decode(text: &[u16]) -> Option<Order> {
        let mut fields = text.strip_suffix(&[0])?.split(|&c| c == 0).map(OsString::from_wide);
        let mut text = || fields.next()?.into_string().ok();
        if text()? != VERSION { return None; }
        let (who, sent) = (text()?, text()?.parse().ok()?);
        let dir = PathBuf::from(fields.next()?);
        let pick = fields.next()?.into_string().ok()?;
        let cwd = PathBuf::from(fields.next()?);
        if dir.as_os_str().is_empty() { return None; }
        let vars = fields.map(|f| {
            let wide: Vec<u16> = f.encode_wide().collect();
            let at = wide.iter().skip(1).position(|&c| c == b'=' as u16)? + 1; // "=C:=C:\dir": a name may start with one
            Some((OsString::from_wide(&wide[..at]), OsString::from_wide(&wide[at + 1..])))
        }).collect::<Option<Vec<_>>>()?;
        Some(Order { who, sent, dir, pick: (!pick.is_empty()).then_some(pick), cwd, vars })
    }
}

/// What has to change for `have` to become `want`: variables to set and names to remove. Names differ by more than case.
pub(crate) fn changes(have: &[(OsString, OsString)], want: &[(OsString, OsString)]) -> (Vec<(OsString, OsString)>, Vec<OsString>) {
    let hidden = |k: &OsStr| k.encode_wide().next() == Some(b'=' as u16); // the current folder of each drive, kept by Windows itself
    let find = |v: &[(OsString, OsString)], k: &OsStr| v.iter().position(|(n, _)| n.eq_ignore_ascii_case(k));
    let set = want.iter().filter(|(k, v)| !hidden(k) && find(have, k).is_none_or(|i| have[i].1 != *v)).cloned().collect();
    let gone = have.iter().filter(|(k, _)| !hidden(k) && find(want, k).is_none()).map(|(k, _)| k.clone()).collect();
    (set, gone)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(v: &[(&str, &str)]) -> Vec<(OsString, OsString)> { v.iter().map(|(k, v)| (k.into(), v.into())).collect() }

    fn order() -> Order {
        Order { who: "me|exe".into(), sent: 1234, dir: r"C:\Ordner ü\目录".into(), pick: Some("a=b.txt".into()), cwd: r"D:\".into(),
            vars: vars(&[("PATH", r"C:\a;C:\b=c"), ("=C:", r"C:\x"), ("EMPTY", "")]) }
    }

    #[test]
    fn an_order_arrives_as_it_was_sent() {
        assert_eq!(Order::decode(&order().encode()), Some(order()));
        let bare = Order { pick: None, vars: vec![], ..order() };
        assert_eq!(Order::decode(&bare.encode()), Some(bare));
        // half a surrogate pair, which NTFS allows in a name
        let odd = Order { dir: OsString::from_wide(&[b'C' as u16, b':' as u16, b'\\' as u16, 0xD800]).into(), ..order() };
        assert_eq!(Order::decode(&odd.encode()), Some(odd));
    }

    #[test]
    fn anything_else_is_refused() {
        let text = order().encode();
        assert_eq!(Order::decode(&[]), None);
        assert_eq!(Order::decode(&text[..text.len() - 1]), None, "cut off");
        assert_eq!(Order::decode(&text[..12]), None);
        let mut other = text.clone();
        other[0] = b'2' as u16;
        assert_eq!(Order::decode(&other), None, "another version");
        assert_eq!(Order::decode(&Order { dir: PathBuf::new(), ..order() }.encode()), None);
        assert_eq!(Order::decode(&Order { vars: vars(&[("", "x")]), ..order() }.encode()), None, "a variable without a name");
    }

    #[test]
    fn an_order_whose_starter_gave_up_is_not_taken() {
        assert!(fresh(1000, 1000) && fresh(1000, 1000 + FRESH_MS));
        assert!(!fresh(1000, 1001 + FRESH_MS));
        assert!(fresh(1000, 990), "the clock was set back");
        assert!(FRESH_MS < super::super::WAIT_MS as u64, "the window must have refused before the starter goes on alone");
    }

    #[test]
    fn only_the_variables_that_differ_are_touched() {
        let have = vars(&[("Path", "a"), ("SAME", "1"), ("OLD", "x"), ("=C:", r"C:\1")]);
        let want = vars(&[("PATH", "b"), ("SAME", "1"), ("NEW", "y"), ("=C:", r"C:\2")]);
        assert_eq!(changes(&have, &want), (vars(&[("PATH", "b"), ("NEW", "y")]), vec!["OLD".into()]));
        assert_eq!(changes(&have, &have), (vec![], vec![]));
    }
}
