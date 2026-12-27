//! Which columns of the details view are shown, and how wide (pure). A value cut in half says nothing, so a column that
//! does not fit goes as a whole and comes back when there is room: Type first, then the date loses its time, then the date.
//! The size stays whole, and Name keeps `NAME_LEAST`.

/// Logical pixels Name keeps before another column has to go.
pub(crate) const NAME_LEAST: i32 = 160;

/// The widths Date, Type and Size are to have, the least that shows their header and widest value whole, and the same for
/// a date without its time (0: there is no such form).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Wish { pub(crate) want: [i32; 3], pub(crate) min: [i32; 3], pub(crate) day: i32 }

/// Widths of Name, Date, Type and Size; 0 = not shown. `day`: the date stands without its time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Fit { pub(crate) w: [i32; 4], pub(crate) day: bool }

/// The columns of a list `avail` px wide; the widths sum to `avail` exactly, the list never scrolls sideways.
pub(crate) fn column_widths(avail: i32, wish: Wish, min_name: i32) -> Fit {
    let avail = avail.max(0);
    let Wish { want, min, day } = wish;
    let choices = [
        (want, min, false),
        ([want[0], 0, want[2]], [min[0], 0, min[2]], false),
        ([day, 0, want[2]], [day, 0, min[2]], true),
        ([0, 0, want[2]], [0, 0, min[2]], false),
    ];
    for (want, min, short) in choices {
        if short && (day <= 0 || day >= wish.min[0]) { continue; }
        if avail - min.iter().sum::<i32>() < min_name { continue; }
        let [a, b, c] = squeezed(want, min, avail - min_name);
        return Fit { w: [avail - a - b - c, a, b, c], day: short };
    }
    // not even Name's least beside the size: the size stays whole while Name has as much as it
    let size = if avail >= 2 * min[2] { min[2] } else { 0 };
    Fit { w: [avail - size, 0, 0, size], day: false }
}

/// `want` while there is `room`, else all shrink together toward `min` (whose sum fits). Rounding is settled, so that they never
/// take more than the room.
fn squeezed(want: [i32; 3], min: [i32; 3], room: i32) -> [i32; 3] {
    let (sum, floor) = (want.iter().sum::<i32>(), min.iter().sum::<i32>());
    if room >= sum { return want; }
    let (spare, take) = (sum - floor, room - floor);
    let mut r = [0, 1, 2].map(|k| min[k] + ((want[k] - min[k]) * take + spare / 2) / spare);
    // rounding can leave the three a pixel over (or under) their room: move that pixel to a column with room
    let mut diff = room - r.iter().sum::<i32>();
    while diff != 0 {
        let step = diff.signum();
        let Some(k) = (0..3).find(|&k| if step > 0 { r[k] < want[k] } else { r[k] > min[k] }) else { break };
        r[k] += step;
        diff -= step;
    }
    r
}

/// Column widths after the user drags the divider right of column `k` to `target` px. A column never goes below
/// its minimum; a growing column takes the room from the columns to its right, which stop at their minimums (the
/// divider stops there); a shrinking column gives the freed room to the next column that is shown. The four
/// widths keep summing to the list width. None = nothing changes.
pub(crate) fn resized(cur: [i32; 4], mins: [i32; 4], k: usize, target: i32) -> Option<[i32; 4]> {
    let after = (k + 1..4).find(|&j| cur[j] > 0)?;
    let old = cur[k];
    let new = target.max(mins[k]);
    if new == old || old == 0 { return None; }
    let mut next = cur;
    if new > old {
        let (mut need, mut taken) = (new - old, 0);
        for j in (after..4).filter(|&j| cur[j] > 0) {
            let t = need.min(next[j] - mins[j]);
            next[j] -= t;
            need -= t;
            taken += t;
        }
        if taken == 0 { return None; } // everything to the right is at its minimum
        next[k] += taken;
    } else {
        next[k] = new;
        next[after] += old - new;
    }
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: Wish = Wish { want: [150, 86, 85], min: [150, 86, 85], day: 96 };
    fn shown(avail: i32) -> (Vec<usize>, bool) {
        let f = column_widths(avail, W, 160);
        assert_eq!(f.w.iter().sum::<i32>(), avail, "the columns fill the list exactly");
        ((1..4).filter(|&k| f.w[k] > 0).collect(), f.day)
    }

    #[test]
    fn a_column_goes_as_a_whole_and_the_size_stays() {
        assert_eq!(shown(1000), (vec![1, 2, 3], false));
        assert_eq!(shown(481), (vec![1, 2, 3], false), "exactly enough");
        assert_eq!(shown(480), (vec![1, 3], false), "the type first");
        assert_eq!(shown(395), (vec![1, 3], false));
        assert_eq!(shown(394), (vec![1, 3], true), "then the time of the date");
        assert_eq!(shown(341), (vec![1, 3], true));
        assert_eq!(shown(340), (vec![3], false), "then the date");
        assert_eq!(shown(170), (vec![3], false), "the size to the last");
        assert_eq!(shown(100), (vec![], false));
        for avail in 0..1200 {
            let f = column_widths(avail, W, 160);
            let least = [W.min[0], W.min[1], W.min[2]];
            assert!((0..3).all(|k| f.w[k + 1] == 0 || f.w[k + 1] >= if k == 0 && f.day { W.day } else { least[k] }), "{avail}: nothing is cut");
            assert!(f.w[0] >= 160 || f.w[1] + f.w[2] == 0, "{avail}: the name first");
        }
        // This PC: free space has no shorter form
        assert_eq!(column_widths(380, Wish { day: 0, ..W }, 160).w, [295, 0, 0, 85]);
    }

    #[test]
    fn wide_columns_shrink_to_their_least_before_one_goes() {
        let wide = Wish { want: [220, 186, 90], ..W };
        assert_eq!(column_widths(900, wide, 160).w, [404, 220, 186, 90]);
        let w = column_widths(560, wide, 160).w;
        assert_eq!((w[0], w.iter().sum::<i32>()), (160, 560));
        assert!(w[1] > 150 && w[2] > 86 && w[3] >= 85);
        assert_eq!(column_widths(481, wide, 160).w, [160, 150, 86, 85]);
        assert_eq!(column_widths(480, wide, 160).w, [170, 220, 0, 90], "without the type there is room again");
        assert_eq!(column_widths(900, wide, 160).w, [404, 220, 186, 90], "and wide again as it was");
        for avail in 481..700 { assert_eq!(column_widths(avail, Wish { want: [151, 87, 85], ..W }, 160).w.iter().sum::<i32>(), avail); }
    }

    #[test]
    fn a_drag_passes_over_columns_that_are_not_shown() {
        let mins = [160, 150, 0, 85];
        assert_eq!(resized([200, 180, 0, 100], mins, 1, 150), Some([200, 150, 0, 130]));
        assert_eq!(resized([200, 150, 0, 100], mins, 0, 260), Some([215, 150, 0, 85]));
        assert_eq!(resized([200, 180, 0, 100], mins, 2, 90), None);
        assert_eq!(resized([200, 0, 0, 100], mins, 0, 180), Some([180, 0, 0, 120]));
    }
}
