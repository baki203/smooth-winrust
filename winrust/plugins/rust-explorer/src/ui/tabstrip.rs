//! Which tabs the strip shows. They share the room and never get so narrow that a name says nothing; more of them than fit
//! are scrolled by whole tabs, with an arrow at each end, and the active one is always brought into view.
use super::*;

/// Logical widths: a tab, the arrows of a strip that scrolls.
const LEAST: i32 = 128;
const MOST: i32 = 220;
const ARROW: i32 = 28;

thread_local! {
    static FIRST: Cell<usize> = const { Cell::new(0) }; // the leftmost tab shown
    static FOLLOWED: Cell<(usize, usize, usize)> = const { Cell::new((0, 0, 0)) }; // (active, tabs, places) FIRST was last made for
}

/// The tabs' rectangles (empty: scrolled out of view) and the two arrows (empty: all tabs fit).
pub(crate) struct Strip { pub(crate) tabs: Vec<RECT>, pub(crate) arrows: [RECT; 2], pub(crate) end: i32 }

/// How many of `n` tabs fit into `room` pixels, and how wide each is; `least`, `most` and `gap` in pixels too.
fn fit(room: i32, n: usize, least: i32, most: i32, gap: i32) -> (usize, i32) {
    let places = (((room + gap) / (least + gap)).max(1) as usize).min(n.max(1));
    (places, ((room + gap) / places as i32 - gap).clamp(1, most))
}

/// `n` tabs between `left` and `right`, `gap` apart. The right arrow and what follows the tabs start at `end`.
pub(crate) fn strip(left: i32, right: i32, (top, bottom): (i32, i32), n: usize, gap: i32) -> Strip {
    let (least, most, arrow) = (sc(LEAST), sc(MOST), sc(ARROW));
    let (mut left, mut places, mut wide) = { let (p, w) = fit(right - left, n, least, most, gap); (left, p, w) };
    let mut arrows = [rc(0, 0, 0, 0); 2];
    if places < n {
        arrows[0] = rc(left, top, left + arrow, bottom);
        left += arrow + gap;
        (places, wide) = fit(right - arrow - gap - left, n, least, most, gap);
        let x = left + places as i32 * (wide + gap);
        arrows[1] = rc(x, top, x + arrow, bottom);
    }
    let first = FIRST.get().min(n - places.min(n));
    let tabs = (0..n).map(|i| {
        if i < first || i >= first + places { return rc(0, 0, 0, 0); }
        let l = left + (i - first) as i32 * (wide + gap);
        rc(l, top, l + wide, bottom)
    }).collect();
    let last = left + places as i32 * (wide + gap) - gap;
    Strip { tabs, arrows, end: if places < n { arrows[1].right } else if n == 0 { left } else { last } }
}

pub(crate) fn shown(t: &RECT) -> bool { t.right > t.left }
fn places(tabs: &[RECT]) -> usize { tabs.iter().filter(|t| shown(t)).count() }

/// The first tab to show so that `active` is among `places`, moving the strip no further than needed.
fn follow(first: usize, places: usize, active: usize, n: usize) -> usize {
    first.clamp((active + 1).saturating_sub(places), active).min(n - places.min(n))
}

/// Before the strip is painted: another active tab, more or fewer of them or another width bring the active one into view.
/// Until then the strip stays where the user scrolled it. True: the layout has to be made again.
pub(crate) fn keep_active_in_view(tabs: &[RECT], active: usize) -> bool {
    let now = (active, tabs.len(), places(tabs));
    if FOLLOWED.replace(now) == now { return false; }
    let to = follow(FIRST.get(), now.2, active, now.1);
    FIRST.replace(to) != to
}

/// The wheel or an arrow: `by` tabs on. False when there is nothing to scroll.
pub(crate) fn scroll_tabs(tabs: &[RECT], by: isize) -> bool {
    let most = tabs.len() - places(tabs);
    let to = FIRST.get().min(most).saturating_add_signed(by).min(most);
    FIRST.replace(to) != to
}

/// The gap between the tabs (0..=len) nearest to client x: where a dragged tab lands.
pub(crate) fn tab_gap(tabs: &[RECT], x: i32) -> usize {
    let hit = tabs.iter().position(|t| shown(t) && x < (t.left + t.right) / 2);
    hit.or_else(|| tabs.iter().rposition(shown).map(|i| i + 1)).unwrap_or(tabs.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_share_the_room_and_scroll_when_they_would_get_too_narrow() {
        assert_eq!(fit(800, 1, 112, 220, 8), (1, 220));
        assert_eq!(fit(800, 5, 112, 220, 8), (5, 153));
        assert_eq!(fit(800, 28, 112, 220, 8), (6, 126));
        assert_eq!(fit(50, 3, 112, 220, 8), (1, 50), "a narrow window still shows one");
    }

    #[test]
    fn nothing_leaves_the_strip_and_the_active_tab_is_in_view() {
        for (n, active) in [(1, 0), (5, 4), (6, 5), (28, 27), (28, 0), (28, 13)] {
            FIRST.set(0);
            FOLLOWED.set((usize::MAX, 0, 0));
            let make = || strip(12, 788, (8, 48), n, 8);
            keep_active_in_view(&make().tabs, active);
            let s = make();
            assert!(shown(&s.tabs[active]), "{active} of {n}");
            let row: Vec<RECT> = [s.arrows[0]].into_iter().chain(s.tabs.iter().copied()).chain([s.arrows[1]]).filter(shown).collect();
            assert!(row.windows(2).all(|p| p[0].right <= p[1].left) && row[0].left >= 12, "{n}");
            assert!(s.end <= 788 && row.last().unwrap().right == s.end, "{n}: {}", s.end);
            assert_eq!(shown(&s.arrows[0]), n > 5);
        }
    }

    #[test]
    fn the_strip_stays_where_it_was_scrolled_until_another_tab_is_active() {
        FIRST.set(0);
        FOLLOWED.set((usize::MAX, 0, 0));
        let tabs = || strip(12, 788, (8, 48), 28, 8).tabs;
        keep_active_in_view(&tabs(), 0);
        assert!(scroll_tabs(&tabs(), 3) && !keep_active_in_view(&tabs(), 0) && !shown(&tabs()[0]));
        assert!(keep_active_in_view(&tabs(), 1) && shown(&tabs()[1]));
        assert!(scroll_tabs(&tabs(), 99) && !scroll_tabs(&tabs(), 1) && shown(&tabs()[27]));
        assert!(scroll_tabs(&tabs(), -99) && !scroll_tabs(&tabs(), -1) && shown(&tabs()[0]));
    }

    #[test]
    fn a_dragged_tab_lands_between_the_tabs_that_are_shown() {
        let t = |l| rc(l, 0, l + 100, 40);
        let tabs = [rc(0, 0, 0, 0), t(10), t(118), rc(0, 0, 0, 0)];
        assert_eq!([0, 59, 61, 167, 169, 900].map(|x| tab_gap(&tabs, x)), [1, 1, 2, 2, 3, 3]);
        assert_eq!(tab_gap(&[t(10)], 900), 1);
    }
}
