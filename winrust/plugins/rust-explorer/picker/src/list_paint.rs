//! The picture of the list: the titles of its columns, the headings, and rows like those of the folder window.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::{calendar::bucket_name, order::{Col, Line}, texts::{days_now, date_text, friendly_date_in, line_glyph, size_text, type_text}};
use winrust_common::{glass::draw, style::{frosted, variant}};

/// The columns in a list `w` wide, left to right with their left and right edge; a narrow list leaves some out.
pub(super) fn columns(v: &View, w: i32) -> Vec<(Col, i32, i32)> {
    let px = |n| v.px(n);
    let mut right = w - px(16);
    let mut out = vec![];
    for (col, wide, least) in [(Col::Size, 84, 340), (Col::Kind, 130, 620), (Col::Time, 156, 470)] {
        if w < px(least) { continue; }
        out.push((col, right - px(wide), right));
        right -= px(wide + 12);
    }
    out.push((Col::Name, px(16), right));
    out.reverse();
    out
}

fn title(v: &View, c: Col) -> &'static str {
    match c {
        Col::Name => t!("Имя", "Name", ja: "名前", pt: "Nome", zh: "名称", es: "Nombre", fr: "Nom", tr: "Ad", tw: "名稱", ko: "이름", uk: "Ім'я"),
        Col::Time => t!("Дата изменения", "Date modified", ja: "更新日時", pt: "Data de modificação", zh: "修改日期", es: "Fecha de modificación", de: "Änderungsdatum", fr: "Date de modification", tr: "Değiştirilme tarihi", tw: "修改日期", uk: "Дата змінення"),
        // the hits of a search come from many folders
        Col::Kind if v.finding.get() => t!("Папка","Folder",ja:"フォルダー",pt:"Pasta",zh:"文件夹", es: "Carpeta", de: "Ordner",tw:"資料夾", uk: "Папка"),
        Col::Kind => t!("Тип", "Type", ja: "種類", pt: "Tipo", zh: "类型", es: "Tipo", de: "Typ", tr: "Tür", tw: "類型", ko: "유형", uk: "Тип"),
        Col::Size => t!("Размер", "Size", ja: "サイズ", pt: "Tamanho", zh: "大小", es: "Tamaño", de: "Größe", fr: "Taille", tr: "Boyut", tw: "大小", ko: "크기", uk: "Розмір"),
    }
}

const ONE: u32 = DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;

/// All of the list that `dc` lets through.
pub(super) unsafe fn paint(h: HWND, v: &View, dc: HDC) {
    let (mut all, mut clip) = (RECT::default(), RECT::default());
    GetClientRect(h, &mut all);
    if GetClipBox(dc, &mut clip) == 0 { clip = all; }
    let (head, tall, top) = (list::head(v), list::tall(v), v.list.top.get());
    let columns = columns(v, all.right);
    let saved = SaveDC(dc);
    IntersectClipRect(dc, 0, head, all.right, all.bottom);
    let lines = v.list.lines.borrow();
    let first = ((clip.top - head).max(0) + top) / tall;
    let days = days_now();
    for (n, line) in lines.iter().enumerate().skip(first.max(0) as usize) {
        let y = head + n as i32 * tall - top;
        if y >= clip.bottom { break; }
        let r = RECT { left: 0, top: y, right: all.right, bottom: y + tall };
        match *line {
            Line::Head(b) => heading(h, v, dc, r, b),
            Line::Row(i) => row(h, v, dc, r, i, &columns, &days),
        }
    }
    if lines.is_empty() && !v.busy.get() {
        let says = if v.finding.get() { t!("Ничего не найдено", "Nothing found", ja: "何も見つかりません", pt: "Nada encontrado", zh: "未找到任何内容", es: "No se encontró nada", de: "Nichts gefunden", fr: "Aucun résultat", tr: "Bir şey bulunamadı", tw: "找不到任何項目", ko: "검색 결과가 없습니다", uk: "Нічого не знайдено") } else { t!("Эта папка пуста", "This folder is empty", ja: "このフォルダーは空です", pt: "Esta pasta está vazia", zh: "此文件夹为空", es: "Esta carpeta está vacía", de: "Dieser Ordner ist leer", fr: "Ce dossier est vide", tr: "Bu klasör boş", tw: "此資料夾是空的", ko: "이 폴더는 비어 있습니다", uk: "Ця тека порожня") };
        draw::text(dc, h, says, RECT { top: head, bottom: head + (all.bottom - head) / 2, ..all }, 15, 400, pal().dim, ONE | DT_CENTER);
    }
    RestoreDC(dc, saved);
    if clip.top >= head { return; }
    let (now, up) = v.sort.get();
    for &(col, left, right) in &columns {
        let on = col == now;
        let says = if on { format!("{} {}", title(v, col), if up { "\u{2191}" } else { "\u{2193}" }) } else { title(v, col).into() };
        let color = if on || v.list.over.get() == Some(col) { pal().text } else { pal().dim };
        draw::text(dc, h, &says, RECT { left, top: 0, right, bottom: head }, 14, if on { 600 } else { 400 }, color, ONE | if col == Col::Size { DT_RIGHT } else { DT_LEFT });
    }
}

fn accent() -> u32 { if frosted() { variant().state[0] } else { pal().accent } }

unsafe fn heading(h: HWND, v: &View, dc: HDC, r: RECT, b: i32) {
    draw::text(dc, h, bucket_name(b as usize), RECT { left: r.left + v.px(16), ..r }, 15, 500, accent(), ONE);
}

unsafe fn row(h: HWND, v: &View, dc: HDC, r: RECT, i: usize, columns: &[(Col, i32, i32)], days: &crate::texts::Days) {
    let rows = v.rows.borrow();
    let Some(row) = rows.get(i) else { return };
    let (chosen, over) = (v.list.chosen.borrow().contains(&i), v.list.hot.get() == Some(i));
    if chosen || over {
        let shape = RECT { top: r.top + 1, bottom: r.bottom - 1, ..r };
        draw::round(dc, shape, if chosen { pal().active } else { pal().hover }, if frosted() { r.bottom - r.top } else { v.px(6) });
    }
    for &(col, left, right) in columns {
        let at = RECT { left, right, ..r };
        match col {
            Col::Name => {
                let (glyph, color) = if row.dir { ("\u{E8B7}", accent()) } else { (line_glyph(&row.name).unwrap_or("\u{ECAA}"), pal().text) };
                draw::text(dc, h, glyph, RECT { right: left + v.px(20), ..at }, 18, 400, color, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
                draw::text(dc, h, row.file(), RECT { left: left + v.px(32), ..at }, 15, 400, pal().text, ONE);
            }
            Col::Time => { draw::text(dc, h, &friendly_date_in(date_text(row.time), days), at, 15, 400, pal().dim, ONE); }
            Col::Kind => {
                let says = if v.finding.get() { row.folder().to_string() } else { type_text(&row.name, row.dir) };
                draw::text(dc, h, &says, at, 15, 400, pal().dim, ONE);
            }
            Col::Size => if !row.dir { draw::text(dc, h, &size_text(row.size), at, 15, 400, pal().dim, ONE | DT_RIGHT); },
        }
    }
}
