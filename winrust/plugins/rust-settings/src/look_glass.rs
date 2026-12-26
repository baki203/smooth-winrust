//! The looks of the Glass style in the gallery: a small window of that glass over a bit of sky.
use super::*;
use winrust_common::style::{self as st, Style, Tone};

/// Rows of the looks, two for every line of cards.
pub(super) const SLOTS: u8 = (st::VARIANTS.len().div_ceil(look::GALLERY_COLS) * 2) as u8;

/// The look at place `n` of the gallery, as its place in the table.
fn nth(n: usize) -> Option<usize> { st::variants().nth(n) }

/// A click on row `slot` of the looks: every open window wears it at once.
pub(super) fn pick(x: i32, left: i32, right: i32, slot: u8) {
    let card = look::column(x, left, right, look::GALLERY_COLS).map(|c| slot as usize / 2 * look::GALLERY_COLS + c);
    if let Some(i) = card.and_then(nth) {
        if st::try_set_variant(i).is_err() { look::write_denied_note(); }
    }
}

/// The glass at place `i` of the table in `view`.
pub(super) unsafe fn picture(dc: HDC, view: RECT, i: usize, dpi: i32) {
    let p = |v: i32| v * dpi / 96;
    let (v, pal) = (st::variant_at(i), st::variant_pal(i));
    let Tone(color, alpha) = v.tint();
    unsafe {
        // solid but for the round corners
        winrust_common::glass::opaque(dc, RECT { left: view.left + p(12), right: view.right - p(12), ..view });
        winrust_common::glass::opaque(dc, RECT { top: view.top + p(12), bottom: view.bottom - p(12), ..view });
        glass::with_canvas(dc, |g| {
            glass::sky(g, view, p(24));
            let w = RECT { left: view.left + p(14), top: view.top + p(10), right: view.right - p(14), bottom: view.bottom - p(10) };
            glass::fill_exact(g, w, color, alpha, p(20));
            glass::outline(g, w, v.rim[0].0, v.rim[0].1.max(v.ice[0] * 0.9), 1.0, p(20));
            let line = |top: i32, wide: i32, tall: i32, c: u32| glass::fill_exact(g, RECT { left: w.left + p(10), top: w.top + p(top), right: w.left + p(10) + wide, bottom: w.top + p(top + tall) }, c, 1.0, p(tall));
            let room = w.right - w.left - p(20);
            line(8, room / 2, 5, pal.text);
            line(18, room, 10, pal.active);
            line(34, room / 3, 5, pal.dim);
            let main = RECT { left: w.right - p(10) - p(24), top: w.top + p(32), right: w.right - p(10), bottom: w.top + p(41) };
            glass::fill_exact(g, main, v.main[0], 1.0, p(9));
        });
    }
}

/// One card of the looks in `r`.
pub(super) unsafe fn card(dc: HDC, ink: &mut Ink, r: RECT, n: usize, t: &Theme, dpi: i32) {
    let Some(i) = nth(n) else { return };
    let p = |v: i32| v * dpi / 96;
    let view = RECT { left: r.left + p(8), top: r.top + p(8), right: r.right - p(8), bottom: r.top + p(76) };
    let on = st::style() == Style::Glass && st::variant_index() == i;
    unsafe {
        if on { ring(dc, view, t, dpi); }
        picture(dc, view, i, dpi);
        ink.body(12.0, st::variant_at(i).title(), RECT { top: view.bottom + p(4), ..r }, if on { t.fg } else { t.dim }, DT_CENTER);
    }
}

/// The mark around the one in use.
pub(super) unsafe fn ring(dc: HDC, view: RECT, t: &Theme, dpi: i32) {
    let p = |v: i32| v * dpi / 96;
    unsafe {
        draw::shape(dc, inset(view, -p(4)), t.accent, p(32));
        draw::shape(dc, inset(view, -p(2)), t.card, p(28));
    }
}

fn inset(r: RECT, d: i32) -> RECT {
    RECT { left: r.left + d, top: r.top + d, right: r.right - d, bottom: r.bottom - d }
}
