#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

/// Name column takes what the other three leave, so the list never needs a horizontal scrollbar (Recycle Bin).
pub unsafe fn fit_columns(list: HWND) {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(list, &mut cr);
    let rest: i32 = (1..4).map(|k| SendMessageW(list, LVM_GETCOLUMNWIDTH, k, 0) as i32).sum();
    SendMessageW(list, LVM_SETCOLUMNWIDTH, 0, (cr.right - rest).max(sc(200)) as isize);
}

/// The list's client width already excludes the scrollbar. Leave the margin between it and the last divider.
pub(crate) fn columns_right(client_width: i32) -> i32 { (client_width - list_margin()).max(0) }

thread_local! {
    static DAY_MIN: Cell<i32> = const { Cell::new(0) }; // the least width of the date without its time (0: no such form)
    static DAY_ONLY: Cell<bool> = const { Cell::new(false) }; // the dates stand without their time now
    /// Widths dragged while not all columns had their full width, and the list width they are for. The widths of a wide
    /// window (`COL_W`) stay as they are and come back with it.
    static NARROW: Cell<Option<(i32, [i32; 4])>> = const { Cell::new(None) };
}

/// The column is narrow: it shows the day alone, under a short header.
pub(crate) fn day_only() -> bool { DAY_ONLY.get() }
/// "Date", for the short header and the status line.
pub(crate) fn date_word() -> &'static str { t!("Дата", "Date", ja: "日付", pt: "Data", zh: "日期", es: "Fecha", de: "Datum", tr: "Tarih", tw: "日期", ko: "날짜", uk: "Дата") }

/// The columns for a list `avail` px wide.
fn fit_for(avail: i32) -> Fit {
    let f = column_widths(avail, Wish { want: COL_W.get(), min: COL_MIN.get(), day: DAY_MIN.get() }, sc(NAME_LEAST));
    match NARROW.get() { Some((at, w)) if at == avail => Fit { w, ..f }, _ => f }
}

/// Fits the browser list's columns to its width: Name takes what the other three leave; a column that would be cut goes
/// as a whole (`colfit`), and the user can make the others wider by dragging.
pub unsafe fn fit_browser_columns(list: HWND) {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(list, &mut cr);
    if cr.right > 0 { fit_browser_columns_w(list, cr.right); }
}

pub(crate) unsafe fn fit_browser_columns_w(list: HWND, client_width: i32) {
    if client_width <= 0 { return; } // not sized yet: the columns wait for the first WM_SIZE
    let cur: [i32; 4] = [0, 1, 2, 3].map(|k| SendMessageW(list, LVM_GETCOLUMNWIDTH, k, 0) as i32);
    if COL_W.get() == [0; 3] {
        COL_W.set([cur[1], cur[2], cur[3]]);
        COL_MIN.set(COL_W.get());
    }
    let Fit { w: widths, day } = fit_for(columns_right(client_width));
    if widths == cur && DAY_ONLY.get() == day { return; }
    DAY_ONLY.set(day);
    // all changed widths at once, then one complete repaint: a drag or a folder-size arrival never paints a column
    // beside an old layout or leaves an old divider line behind (that looked like ghosting on fast moves)
    SendMessageW(list, WM_SETREDRAW, 0, 0);
    for k in 0..4 {
        if widths[k] != cur[k] { SendMessageW(list, LVM_SETCOLUMNWIDTH, k, widths[k] as isize); }
    }
    SendMessageW(list, WM_SETREDRAW, 1, 0);
    let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
    if !hdr.is_null() { InvalidateRect(hdr, ptr::null(), 0); }
    InvalidateRect(list, ptr::null(), 0);
}

/// Applies a divider drag on the list: column `k` goes to `target` px within the limits (see `resized`).
pub unsafe fn resize_column(list: HWND, k: usize, target: i32) {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(list, &mut cr);
    if cr.right <= 0 || COL_MIN.get() == [0; 3] { return; }
    let avail = columns_right(cr.right);
    let Fit { w: cur, day } = fit_for(avail);
    let min = COL_MIN.get();
    let mins = [sc(NAME_LEAST), if day { DAY_MIN.get() } else { min[0] }, min[1], min[2]];
    let Some(next) = resized(cur, mins, k, target) else { return };
    if NARROW.get().is_none() && [cur[1], cur[2], cur[3]] == COL_W.get() { COL_W.set([next[1], next[2], next[3]]); } else { NARROW.set(Some((avail, next))); }
    fit_browser_columns(list);
}

/// Every digit as a zero, which no other is wider than: all plain dates are one text to measure, and all sizes of a length.
fn zeros(s: &str) -> String { s.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect() }

#[cfg(test)]
#[test]
fn older_dates_all_measure_the_same() {
    assert!(sample_dates().iter().any(|s| zeros(&shown_date(s)) == zeros(&friendly_date(days_ago(3)))));
    assert_eq!((zeros("12,3 MB"), zeros("Datei")), ("00,0 MB".into(), "Datei".into()));
}

/// Room around a size: `list_draw` starts 10 after the column's left edge and ends 24 (Glass) or 14 before its right one.
fn size_pad() -> i32 { if frosted() { 36 } else { 24 } }

/// Measures the header and the widest value of the Date modified, Type and Size columns: those widths are each
/// column's minimum, so a column never shrinks below the text it shows. With `keep` the widths the user dragged
/// stay (a sort, or a reload of the same folder); without it they fit the content again (another folder, another
/// style). Call after a load, a search, a sort, or a style / DPI change.
pub unsafe fn measure_columns(list: HWND, keep: bool) {
    let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
    if hdr.is_null() { return; }
    let dc = GetDC(list);
    let (f_reg, f_bold) = (list_fonts().1 as HFONT, font(body_px(), 600, ui_face()) as HFONT); // the detail font is cached
    let search = searching();
    let drives = ST.with_borrow(|st| this_pc(&st.dir)) && !search;
    let mut day = 0;
    let sorted = if drives { 4 } else { SORT_COL.load(Relaxed).min(3) }; // This PC draws no sort arrow
    let mut min = [0i32; 3];
    for (k, m) in min.iter_mut().enumerate() {
        let i = k + 1;
        let mut buf = [0u16; 128];
        let mut it: HDITEMW = std::mem::zeroed();
        it.mask = HDI_TEXT;
        it.pszText = buf.as_mut_ptr();
        it.cchTextMax = 128;
        SendMessageW(hdr, HDM_GETITEMW, i, &mut it as *mut _ as isize);
        let mut label = wstr(buf.as_ptr());
        if sorted == i { label.push_str(if SORT_ASC.load(Relaxed) { "  \u{2191}" } else { "  \u{2193}" }); }
        let old = SelectObject(dc, if sorted == i { f_bold } else { f_reg } as HGDIOBJ);
        *m = label_width(dc, &label) + sc(if frosted() { 36 } else { 22 });
        if k == 0 && !drives { day = label_width(dc, &format!("{}{}", date_word(), if sorted == i { "  \u{2193}" } else { "" })) + sc(if frosted() { 36 } else { 22 }); }
        SelectObject(dc, old);
    }
    let old = SelectObject(dc, f_reg as HGDIOBJ);
    let mut seen = std::collections::HashSet::new(); // measuring is slow, and most rows repeat what others show
    let mut fit = |k: usize, s: &str, pad: i32| {
        let s = zeros(s);
        if !seen.insert((k, s.clone())) { return; }
        let s = &s;
        let width = label_width(dc, s) + sc(pad);
        min[k] = min[k].max(width.min(sc(280)));
    };
    let (days, plain) = (days_now(), days_ago(3)); // one "today" for every row measured; before `plain` a day has no name
    let mut older = false; // days without a name: all as wide as one of the samples
    ST.with_borrow(|st| {
        for r in st.rows.iter().filter(|r| !r.hdr).take(2000) {
            if drives {
                fit(0, &drive_text(&r.name, 1), 18);
                fit(1, &drive_text(&r.name, 2), 18);
                fit(2, &drive_text(&r.name, 3), size_pad());
            } else {
                if r.time != 0 && r.time < plain { older = true; } else { fit(0, &friendly_date_in(date_text(r.time), &days), 18); }
                fit(1, &type_text(&r.name, r.dir), 18);
                if r.size != SIZE_UNKNOWN { fit(2, &size_text(r.size), size_pad()); }
            }
        }
    });
    if older { sample_dates().iter().for_each(|s| fit(0, &shown_date(s), 18)); }
    if day > 0 {
        // also "Today" and "Yesterday": which days the folder shows changes at midnight, the width need not
        let days = sample_dates().into_iter().map(|s| shown_day(&s)).chain([friendly_day(date_text(days_ago(0))), friendly_day(date_text(days_ago(1)))]);
        day = day.max(days.map(|s| label_width(dc, &zeros(&s)) + sc(18)).max().unwrap_or(0));
    }
    DAY_MIN.set(day);
    SelectObject(dc, old);
    ReleaseDC(list, dc);
    DeleteObject(f_bold as HGDIOBJ);
    let prev = COL_W.with(|c| c.get());
    if COL_MIN.replace(min) != min || !keep { NARROW.set(None); }
    COL_W.set(if keep { [prev[0].max(min[0]), prev[1].max(min[1]), prev[2].max(min[2])] } else { min });
    fit_browser_columns(list);
}

/// A folder size arrived from the background walk: widen the Size column (and its minimum) when the new value
/// needs more room than any value before it, so folder sizes are never cut off.
pub unsafe fn folder_size_fits(list: HWND, size: u64) {
    if list.is_null() || COL_MIN.with(|c| c.get()) == [0; 3] { return; }
    let dc = GetDC(list);
    let f = list_fonts().1 as HFONT; // the cached detail font: one of these arrives per folder
    let old = SelectObject(dc, f as HGDIOBJ);
    let width = (label_width(dc, &size_text(size)) + sc(size_pad())).min(sc(280));
    SelectObject(dc, old);
    ReleaseDC(list, dc);
    let mut min = COL_MIN.with(|c| c.get());
    if width <= min[2] { return; }
    min[2] = width;
    NARROW.set(None);
    let mut want = COL_W.with(|c| c.get());
    want[2] = want[2].max(width);
    COL_MIN.set(min);
    COL_W.set(want);
    fit_browser_columns(list);
}

/// This PC shows free and total space where a folder shows date and size.
pub fn drive_columns(list: HWND, drives: bool) {
    let date = t!("Дата изменения", "Date modified", ja: "更新日時", pt: "Data de modificação", zh: "修改日期", es: "Fecha de modificación", de: "Änderungsdatum", fr: "Date de modification", tr: "Değiştirilme tarihi", tw: "修改日期", uk: "Дата змінення");
    let free = t!("Свободно", "Free space", ja: "空き領域", pt: "Espaço livre", zh: "可用空间", es: "Espacio libre", de: "Freier Speicher", tw: "可用空間", uk: "Вільно");
    let size = t!("Размер", "Size", ja: "サイズ", pt: "Tamanho", zh: "大小", es: "Tamaño", de: "Größe", fr: "Taille", tr: "Boyut", tw: "大小", ko: "크기", uk: "Розмір");
    let cap = t!("Ёмкость", "Capacity", ja: "容量", pt: "Capacidade", zh: "容量", es: "Capacidad", de: "Kapazität", tw: "容量", uk: "Місткість");
    for (i, txt) in [(1, if drives { free } else if recent() { opened_label() } else { date }), (3, if drives { cap } else { size })] {
        let mut text = w(txt);
        let col = LVCOLUMNW { mask: LVCF_TEXT, pszText: text.as_mut_ptr(), ..Default::default() };
        put(list, LVM_SETCOLUMNW, i, &col as *const _ as isize);
    }
}
