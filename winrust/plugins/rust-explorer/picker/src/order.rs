//! The order of the rows and the headings between them.
use crate::{calendar, listing::Row, texts::type_text};
use winrust_common::files::name_key;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Col { Name, Time, Kind, Size }

/// A line of the list: the heading of a time, or a row by its number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Line { Head(i32), Row(usize) }

/// A column starts the way it is looked for: the newest and the biggest first, names from A on.
pub fn starts_up(c: Col) -> bool { matches!(c, Col::Name | Col::Kind) }

/// The rows `shown` in the order of `col`. By time folders and files are mixed, the newest is what is wanted; every other
/// order has the folders first.
pub fn lines(rows: &[Row], mut shown: Vec<usize>, col: Col, up: bool) -> Vec<Line> {
    // by name first: the later sorts keep the order of what is equal for them
    shown.sort_by_cached_key(|&i| name_key(rows[i].file()));
    match col {
        Col::Name => if !up { shown.reverse(); },
        Col::Time => shown.sort_by_key(|&i| if up { rows[i].time } else { !rows[i].time }),
        Col::Kind => {
            shown.sort_by_cached_key(|&i| type_text(&rows[i].name, false));
            if !up { shown.reverse(); }
        }
        Col::Size => shown.sort_by_key(|&i| if up { rows[i].size } else { !rows[i].size }),
    }
    if col != Col::Time {
        shown.sort_by_key(|&i| !rows[i].dir);
        return shown.into_iter().map(Line::Row).collect();
    }
    calendar::bucket_refresh();
    let (mut out, mut last) = (Vec::with_capacity(shown.len() + 8), -1);
    for i in shown {
        let b = calendar::bucket(rows[i].time);
        if b != last { out.push(Line::Head(b)); }
        last = b;
        out.push(Line::Row(i));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, dir: bool, size: u64, age: u64) -> Row { // `age` in days
        Row { name: name.into(), dir, size, time: crate::texts::days_ago(age) }
    }

    fn names(rows: &[Row], col: Col, up: bool) -> Vec<&str> {
        lines(rows, (0..rows.len()).collect(), col, up).into_iter().filter_map(|l| if let Line::Row(i) = l { Some(rows[i].file()) } else { None }).collect()
    }

    #[test]
    fn the_newest_is_on_top_whatever_it_is() {
        let rows = [row("alt", true, 0, 900), row(r"x\neu.pdf", false, 5, 0), row("b10.txt", false, 9, 400), row("b9.TXT", false, 1, 30), row("Zuletzt", true, 0, 1)];
        assert_eq!(names(&rows, Col::Time, false), ["neu.pdf", "Zuletzt", "b9.TXT", "b10.txt", "alt"]);
        assert_eq!(names(&rows, Col::Time, true), ["alt", "b10.txt", "b9.TXT", "Zuletzt", "neu.pdf"]);
        assert_eq!(names(&rows, Col::Name, true), ["alt", "Zuletzt", "b9.TXT", "b10.txt", "neu.pdf"], "numbers count, folders first");
        assert_eq!(names(&rows, Col::Name, false), ["Zuletzt", "alt", "neu.pdf", "b10.txt", "b9.TXT"]);
        assert_eq!(names(&rows, Col::Size, false), ["alt", "Zuletzt", "b10.txt", "neu.pdf", "b9.TXT"]);
        assert_eq!(names(&rows, Col::Kind, true)[2..], ["neu.pdf", "b9.TXT", "b10.txt"]);
    }

    #[test]
    fn every_time_has_one_heading_before_its_rows() {
        let rows = [row("a", false, 0, 0), row("b", false, 0, 0), row("c", false, 0, 5000)];
        for up in [false, true] {
            let l = lines(&rows, vec![0, 1, 2], Col::Time, up);
            let heads: Vec<i32> = l.iter().filter_map(|l| if let Line::Head(b) = l { Some(*b) } else { None }).collect();
            assert_eq!(heads, if up { [7, 0] } else { [0, 7] });
            assert!(matches!(l[0], Line::Head(_)) && l.len() == 5);
        }
        assert!(lines(&rows, vec![0, 1, 2], Col::Name, true).iter().all(|l| matches!(l, Line::Row(_))));
        assert!(lines(&rows, vec![], Col::Time, false).is_empty());
    }
}
