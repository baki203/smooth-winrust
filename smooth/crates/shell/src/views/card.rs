//! A notification as a card in the corner.
use super::home::ago;
use crate::cards::Card;
use crate::layout::MARGIN;
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::{Align, TextStyle};
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const W: f32 = 400.0;
const PAD: f32 = 16.0;
const FACE: f32 = 40.0;
const HEAD: f32 = 20.0;
const TITLE: f32 = 24.0;
/// Small text and the name of who writes.
const SMALL: f32 = 15.0;
const LARGE: f32 = 16.0;
/// How many lines of what was written are shown.
const LINES: usize = 3;
const CROSS: f32 = 40.0;
const MORE_H: f32 = 40.0;

/// What is written on it: all of one message, or a line of each of the last ones.
fn words(c: &Card) -> String {
    match &c.notes[..] {
        [n] => n.body.trim().to_string(),
        all => {
            let one = |n: &smooth_platform::notify::Note| n.body.split_whitespace().collect::<Vec<_>>().join(" ");
            let last: Vec<_> = all.iter().rev().map(one).filter(|t| !t.is_empty()).take(LINES).collect();
            last.into_iter().rev().collect::<Vec<_>>().join("\n")
        }
    }
}
fn line(sh: &Shared) -> f32 {
    sh.measure("Ag", SMALL, 400, None).1.ceil()
}
/// How wide the words may get.
fn room(w: f32) -> f32 {
    w - 2.0 * PAD - FACE - 12.0
}
fn height(c: &Card, sh: &Shared, w: f32) -> f32 {
    let (t, line) = (words(c), line(sh));
    let lines = if t.is_empty() {
        0
    } else if c.notes.len() > 1 {
        t.lines().count()
    } else {
        ((sh.measure(&t, SMALL, 400, Some(room(w))).1 / line).round() as usize).clamp(1, LINES)
    };
    let title = if c.last().title.is_empty() { 0.0 } else { TITLE };
    (PAD * 2.0 + HEAD + title + lines as f32 * line).max(PAD * 2.0 + FACE)
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, key: u16) -> (f32, f32) {
    let w = W.min(ctx.w - 2.0 * MARGIN);
    (w, st.cards.get(key).map_or(PAD * 2.0 + FACE, |c| height(c, sh, w)))
}

pub fn draw(ui: &mut Ui, key: u16) {
    let (st, c, all) = (ui.st, ui.c, ui.p.area());
    let Some(card) = st.cards.get(key) else { return };
    let (n, t) = (card.last(), words(card));
    let app = if n.app.is_empty() { st.app_name(&n.aumid) } else { n.app.clone() };
    ui.spot(all, &format!("{app}: {}. {t}", n.title), 28.0, Act::CardOpen(key));

    let mut a = all.inset(PAD, PAD);
    ui.sender(n, rect(a.x, a.y, FACE, FACE));
    a.cut_left(FACE + 12.0);
    let mut head = a.cut_top(HEAD);
    let cross = rect(all.right() - CROSS - 4.0, 4.0, CROSS, CROSS);
    if st.card == Some(key) {
        ui.icon_button(cross, g::CLOSE, tr("Dismiss"), Act::CardClose(key));
        head.cut_right(CROSS + 4.0 - PAD + 8.0);
    } else {
        // The place is there all the same, for those who do not point.
        ui.spot(cross, tr("Dismiss"), CROSS / 2.0, Act::CardClose(key));
        let when = ago(st, n.at);
        let w = ui.p.measure(&when, SMALL, 400).ceil() + 1.0;
        ui.right(&when, head.cut_right(w), SMALL, 400, c.dim);
        head.cut_right(12.0);
    }
    let app = if card.notes.len() > 1 { format!("{app} · {}", card.notes.len()) } else { app };
    ui.text(&app, head, SMALL, 400, c.dim);
    if !n.title.is_empty() {
        ui.text(&n.title, a.cut_top(TITLE), LARGE, 600, c.text);
    }
    let line = line(ui.p.shared());
    if card.notes.len() > 1 {
        for l in t.lines() {
            ui.text(l, a.cut_top(line), SMALL, 400, c.text);
        }
    } else {
        // A little more room below, or the last line does not count as one that fits.
        ui.p.text(&t, Rect { h: a.h + 2.0, ..a }, TextStyle { size: SMALL, weight: 400, align: Align::Left, color: c.text, wrap: true });
    }
}

fn rest(st: &State) -> String {
    tr("+{} more").replace("{}", &st.cards.more().to_string())
}
pub fn more_size(st: &State, sh: &Shared) -> (f32, f32) {
    (sh.measure(&rest(st), SMALL, 600, None).0.ceil() + 2.0 * PAD, MORE_H)
}
pub fn more(ui: &mut Ui) {
    let (t, a) = (rest(ui.st), ui.p.area());
    ui.center(&t, a, SMALL, 600, ui.c.text);
    ui.spot(a, &t, a.h / 2.0, Act::Notes);
}
