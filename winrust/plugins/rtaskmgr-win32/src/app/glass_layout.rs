//! Where things are in the Glass style: the pages as pills in a row under the title, the actions in a row at the bottom,
//! and on "Processes" four cards with the last minute over the list. Logical pixels, spacing 4/8/12/16/24.
use super::*;

/// The pages that always have a pill; the others are in the menu of the round button behind them, the open one is shown too.
const SHOWN: [Page; 4] = [Page::Processes, Page::Performance, Page::Startup, Page::Services];
const TITLE: f64 = 56.0;
const PILL: f64 = 40.0;
pub const HEADER: f64 = 32.0;

impl App {
    pub(super) fn glass_base(&self, g: &G, ui: &Ui, w: i32, h: i32) -> Lay {
        let px = |v: f64| g.px(v);
        let none = R::new(0, 0, 0, 0);
        let (top, bottom) = (px(TITLE), px(TITLE + PILL));
        let mut nav_items = vec![none; NAV.len()];
        let mut x = px(24.0);
        for (i, n) in NAV.iter().enumerate().filter(|(_, n)| SHOWN.contains(&n.0) || n.0 == ui.page) {
            let wide = g.text_w(n.2, Font::Semibold) + px(32.0);
            nav_items[i] = R::new(x, top, x + wide, bottom);
            x += wide + px(8.0);
        }
        let nav_toggle = R::new(x, top, x + px(PILL), bottom);
        let room = w - px(24.0) - nav_toggle.r - px(16.0);
        let search = R::new(w - px(24.0) - px(240.0).min(room.max(px(80.0))), top, w - px(24.0), bottom);

        let buttons = self.shown_buttons(ui);
        let low = if buttons.is_empty() { px(16.0) } else { px(16.0 + PILL + 16.0) };
        let mut right = w - px(24.0);
        let mut placed: Vec<_> = buttons.into_iter().rev().map(|(btn, label, glyph)| {
            let wide = if label.is_empty() { px(PILL) } else { g.text_w(label, Font::Ui) + px(56.0) };
            let r = R::new(right - wide, h - px(16.0 + PILL), right, h - px(16.0));
            right -= wide + px(8.0);
            (r, btn, label, glyph)
        }).collect();
        placed.reverse();
        // the cards stand between the pills and the list
        let from = if ui.page == Page::Processes { bottom + px(16.0) + px(112.0) + px(12.0) } else { bottom + px(16.0) };
        Lay {
            client: R::new(0, 0, w, h),
            nav: none,
            nav_toggle,
            nav_items,
            band: R::new(0, h - low, w, h),
            title: none,
            search,
            buttons: placed,
            body: R::new(px(16.0), from, w - px(16.0), h - low),
            header: none,
            rows_area: none,
            col_x: vec![],
            vbar: none,
            perf_list: none,
            perf_items: vec![],
            perf_main: none,
            perf_content_h: 0.0,
            perf_last_bottom: 0,
            setting_cards: vec![],
            run_panel: none,
            run_label: none,
            run_input: none,
            run_ok: none,
            run_cancel: none,
            run_browse: none,
        }
    }

    /// The menu of the round button behind the pills: the pages that have none.
    pub(super) fn pages_menu(&self) -> Vec<MI> {
        NAV.iter().filter(|n| !SHOWN.contains(&n.0)).map(|n| MI::Item(n.2, Act::Go(n.0))).collect()
    }
}

/// The four cards over the list of processes.
pub fn cards(g: &G, w: i32) -> [R; 4] {
    let (left, gap, top) = (g.px(24.0), g.px(12.0), g.px(TITLE + PILL + 16.0));
    let one = (w - 2 * left - 3 * gap) / 4;
    std::array::from_fn(|i| { let x = left + i as i32 * (one + gap); R::new(x, top, x + one, top + g.px(112.0)) })
}

/// Column widths of the processes on glass: a meter stands beside the processor's share.
pub fn column_widths(page: Page, cols: &mut [Col]) {
    if page == Page::Processes {
        for (c, w) in cols.iter_mut().zip([0.0, 96.0, 176.0, 88.0, 96.0, 104.0, 64.0, 112.0]) { c.w = w; }
    } else {
        for c in cols { c.w *= 1.12; } // 15 px text instead of 13
    }
}
