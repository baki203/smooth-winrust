//! The parts of the window that look different in the Glass style: pills, cards, the list, the graphs.
use crate::{app::*, data::*, model::*, ui::*};
use super::{agg_text, draw_vbar, row_h, table::empty_text};
use std::collections::VecDeque;
use winrust_common::{glass::draw::line, style::{state, tone, variant}, t, tf};

/// The last points of a series as a smooth line in `r`, from 0 at the bottom to `ymax`.
pub(super) fn curve(g: &G, r: R, data: &VecDeque<f32>, ymax: f32, colour: Rgb) {
    let n = data.len();
    if n < 2 { return; }
    let at = |(i, v): (usize, &f32)| (r.r - ((n - 1 - i) as i32) * r.w() / (CAP as i32 - 1), r.b - ((v / ymax.max(0.001)).clamp(0.0, 1.0) * r.h() as f32) as i32);
    let points: Vec<_> = data.iter().enumerate().map(at).collect();
    unsafe { line(g.dc as _, &points, colour.c(), g.px(2.0) as f32) };
}

/// A thin bar, `share` of it filled.
fn meter(g: &G, r: R, share: f64) {
    g.round(r, r.h(), Some(Rgb::from(tone(|v| v.track, 0))), None);
    let wide = ((r.w() as f64 * share.clamp(0.0, 1.0)) as i32).max(g.px(2.0));
    g.round(R::new(r.l, r.t, r.l + wide, r.b), r.h(), Some(Rgb::from(variant().meter)), None);
}

fn dot(g: &G, x: i32, y: i32, c: Rgb) {
    let ring = g.px(7.0);
    g.round(R::new(x - ring, y - ring, x + ring, y + ring), ring, Some(g.th.bg.lerp(c, 0.25)), None);
    let core = g.px(4.0);
    g.round(R::new(x - core, y - core, x + core, y + core), core, Some(c), None);
}

impl App {
    /// The pages, the search field and the row of actions.
    pub(super) fn glass_band(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        let (fill, ink) = winrust_common::style::main_button();
        for (i, r) in lay.nav_items.iter().enumerate().filter(|(_, r)| r.w() > 0) {
            let on = NAV[i].0 == ui.page;
            let back = if on { Rgb::from(fill) } else if ui.hit == Hit::Nav(i) { th.sel } else { th.panel };
            g.round(*r, r.h(), Some(back), None);
            g.text_center(*r, NAV[i].2, Font::Semibold, if on { Rgb::from(ink) } else { th.text });
        }
        g.round(lay.nav_toggle, lay.nav_toggle.h(), Some(if ui.hit == Hit::NavToggle { th.sel } else { th.panel }), None);
        g.glyph(lay.nav_toggle, '\u{E712}', th.text, false);
        if ui.page_has_search() {
            let r = lay.search;
            g.round(r, r.h(), Some(th.panel), None);
            g.glyph(R::new(r.l + g.px(12.0), r.t, r.l + g.px(36.0), r.b), '\u{E721}', th.dim, false);
        }
        if ui.page == Page::Processes { self.cards(g, d, lay); }
        for (r, btn, label, glyph) in &lay.buttons {
            let enabled = self.btn_enabled(ui, d, *btn);
            let c = if enabled { th.text } else { th.dim.lerp(th.bg, 0.5) };
            let back = if !enabled { th.bg.lerp(th.panel, 0.5) } else if ui.hit == Hit::Button(*btn) { th.sel } else { th.panel };
            g.round(*r, r.h(), Some(back), None);
            if label.is_empty() {
                g.glyph(*r, *glyph, c, false);
            } else {
                g.glyph(R::new(r.l + g.px(16.0), r.t, r.l + g.px(32.0), r.b), *glyph, c, false);
                g.text(R::new(r.l + g.px(40.0), r.t, r.r - g.px(12.0), r.b), label, Font::Ui, c);
            }
        }
    }

    /// Processor, memory, graphics, network: the value now and the last minute.
    fn cards(&self, g: &G, d: &Data, lay: &Lay) {
        let th = g.th;
        let s = &d.series;
        let top = s.rx.iter().cloned().fold(1000.0f32, f32::max) * 1.15;
        let all = [
            (t!("Процессор", "Processor", ja: "プロセッサ", pt: "Processador", zh: "处理器", es: "Procesador", de: "Prozessor", fr: "Processeur", tr: "İşlemci", tw: "處理器", ko: "프로세서", uk: "Процесор"), agg_text(d, Metric::Cpu), &s.cpu, 100.0),
            (t!("Память", "Memory", ja: "メモリ", pt: "Memória", zh: "内存", es: "Memoria", de: "Arbeitsspeicher", fr: "Mémoire", tr: "Bellek", tw: "記憶體", ko: "메모리", uk: "Пам'ять"), tf!("{} ГБ", "{} GB", fr: "{} Go", uk: "{} ГБ", dec(d.mem_used as f64 / (1u64 << 30) as f64, 0)), &s.mem, 100.0),
            (t!("Графика", "Graphics", ja: "グラフィックス", pt: "Gráficos", zh: "图形", es: "Gráficos", de: "Grafik", fr: "Graphismes", tr: "Grafik", tw: "圖形", ko: "그래픽", uk: "Графіка"), agg_text(d, Metric::Gpu), &s.gpu, 100.0),
            (t!("Сеть", "Network", ja: "ネットワーク", pt: "Rede", zh: "网络", es: "Red", de: "Netzwerk", fr: "Réseau", tr: "Ağ", tw: "網路", ko: "네트워크", uk: "Мережа"), agg_text(d, Metric::Net), &s.rx, top),
        ];
        for (r, (name, value, data, ymax)) in crate::app::cards(g, lay.client.r).into_iter().zip(all) {
            g.round(r, g.px(24.0), Some(th.panel), None);
            let row = R::new(r.l + g.px(16.0), r.t + g.px(12.0), r.r - g.px(16.0), r.t + g.px(42.0));
            let split = row.r - g.text_w(&value, Font::Big) - g.px(2.0);
            g.text(R::new(row.l, row.t, split - g.px(8.0), row.b), name, Font::Ui, th.dim);
            g.text_right(R::new(split, row.t, row.r, row.b), &value, Font::Big, th.text);
            curve(g, R::new(r.l + g.px(16.0), r.t + g.px(56.0), r.r - g.px(16.0), r.b - g.px(18.0)), data, ymax, Rgb::from(variant().graph));
        }
    }

    pub(super) fn glass_table(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        let (page, cols, xs, area) = (ui.page, columns(ui.page), &lay.col_x, lay.rows_area);
        let first_l = |c: R| c.l + g.px(if matches!(page, Page::Processes | Page::Users) { 60.0 } else { 20.0 });
        // the cells of a column begin and end at the same place as its heading
        let inner = |ci: usize, c: R| R::new(if ci == 0 { first_l(c) } else { c.l + g.px(8.0) }, c.t, c.r - g.px(8.0), c.b);
        let with_meter = |ci: usize| cols[ci].metric == Some(Metric::Cpu) && page == Page::Processes && xs[ci + 1] - xs[ci] >= g.px(150.0);
        let value = |ci: usize, c: R| if with_meter(ci) { R::new(c.l, c.t, c.r - g.px(104.0), c.b) } else { inner(ci, c) };

        let sort = ui.sort_of(page);
        for (i, c) in cols.iter().enumerate() {
            let cell = R::new(xs[i], lay.header.t, xs[i + 1], lay.header.b);
            let ink = if ui.hit == Hit::Header(i) || sort.0 == i { th.text } else { th.dim };
            let r = value(i, cell);
            let arrow = if sort.1 { '\u{E70D}' } else { '\u{E70E}' };
            let (wide, room) = (g.text_w(c.title, Font::Ui), g.px(16.0));
            if c.align == Align::Right || c.metric.is_some() {
                // the arrow keeps its place before a title that is cut off
                let from = if sort.0 == i { (r.r - wide - room).max(cell.l) } else { r.l - room };
                g.text_right(R::new(from + room, r.t, r.r, r.b), c.title, Font::Ui, ink);
                if sort.0 == i { g.glyph(R::new(from, r.t, from + room, r.b), arrow, th.dim, true); }
            } else {
                g.text(r, c.title, Font::Ui, ink);
                if sort.0 == i { let x = (r.l + wide + g.px(2.0)).min(r.r - room); g.glyph(R::new(x, r.t, x + room, r.b), arrow, th.dim, true); }
            }
            if ui.hit == Hit::ColResize(i) { g.vline(cell.l - 1, cell.t + g.px(6.0), cell.b - g.px(6.0), th.text); }
        }

        let row_h = g.px(row_h());
        g.clip(area);
        let first = (ui.scroll / row_h as f64).floor().max(0.0) as usize;
        let last = ((ui.scroll + area.h() as f64) / row_h as f64).ceil() as usize + 1;
        for (i, row) in ui.rows.iter().enumerate().skip(first).take(last.saturating_sub(first)) {
            let y = area.t + i as i32 * row_h - ui.scroll as i32;
            let line = R::new(lay.body.l, y, lay.body.r, y + row_h);
            if !g.sees(line) { continue; }
            if row.header {
                g.text(R::new(line.l + g.px(20.0), y, line.r, line.b), row.cells.first().map_or("", String::as_str), Font::Semibold, th.dim);
                continue;
            }
            let hovered = matches!(ui.hit, Hit::Row(j) | Hit::Chevron(j) if j == i);
            let selected = ui.sel.as_deref() == Some(row.key.as_str());
            let alarm = page == Page::Processes && row.sev >= 2;
            let base = if selected { Some(th.sel) } else if alarm { Some(Rgb::from(tone(|v| v.alert, 0))) } else if hovered { Some(th.panel) } else { None };
            if let Some(c) = base { g.round(line, row_h, Some(c), None); }
            let step = row.depth as i32 * g.px(22.0);
            let mid = y + row_h / 2;
            if matches!(page, Page::Processes | Page::Users) {
                if page == Page::Processes || row.depth > 0 {
                    dot(g, line.l + g.px(20.0) + step, mid, Rgb::from(state(match row.sev { 3 => 2, 2 => 0, _ => 1 }, 0)));
                }
                if row.expandable {
                    let x = line.l + g.px(32.0) + step;
                    g.glyph(R::new(x, y, x + g.px(24.0), line.b), if row.expanded { '\u{E70D}' } else { '\u{E76C}' }, th.dim, true);
                }
            }
            for (ci, c) in cols.iter().enumerate() {
                let cell = R::new(xs[ci], y, xs[ci + 1], line.b);
                let text = row.cells.get(ci).map(String::as_str).unwrap_or("");
                let heat = row.heat.get(ci).copied().flatten();
                if ci == 0 {
                    let mut r = inner(0, cell);
                    r.l += step;
                    if row.icon_path.is_some() || page == Page::Processes {
                        let (sz, icon) = (g.px(20.0), row.icon_path.as_deref().and_then(|p| d.res.get(p)).map_or(0, |r| r.icon));
                        g.icon(if icon != 0 { icon } else { d.res.generic_icon }, r.l, mid - sz / 2, sz);
                        r.l += g.px(32.0);
                    }
                    // a program without processes to open begins where the others do
                    g.text(R::new(r.l, y, r.r, r.b), text, if row.depth == 0 { Font::Semibold } else { Font::Ui }, th.text);
                } else if page == Page::Processes && ci == cols.len() - 1 && row.sev > 0 {
                    g.text(inner(ci, cell), text, Font::Ui, match row.sev { 3 => th.bad, 2 => th.warn, _ => th.dim });
                } else if c.metric.is_some() {
                    let quiet = heat.is_none_or(|(v, _)| v < 0.05) && !matches!(c.metric, Some(Metric::Cpu | Metric::Mem));
                    g.text_right(value(ci, cell), text, if quiet { Font::Ui } else { Font::Semibold }, if quiet { th.dim } else { th.text });
                    if with_meter(ci) {
                        // the root: small shares stay visible, as in the coloured cells of the other styles
                        let share = heat.map_or(0.0, |(v, _)| (v / 100.0).max(0.0).sqrt());
                        meter(g, R::new(cell.r - g.px(92.0), mid - g.px(2.0), cell.r - g.px(4.0), mid + g.px(2.0)), share);
                    }
                } else if c.align == Align::Right {
                    g.text_right(inner(ci, cell), text, Font::Ui, th.dim);
                } else {
                    g.text(inner(ci, cell), text, Font::Ui, th.dim);
                }
            }
        }
        g.unclip();
        if ui.rows.is_empty() {
            g.text_center(R::new(area.l, area.t + g.px(32.0), area.r, area.t + g.px(72.0)), empty_text(ui, d), Font::Ui, th.dim);
        }
        draw_vbar(g, lay.vbar, ui.rows.len() as f64 * row_h as f64, ui.scroll, ui.drag.is_some() || ui.hit == Hit::VBar);
    }
}
