//! The folder window in the Glass style: tabs in the title row, round buttons, a pill for the path and one for the search,
//! line icons. Sizes in logical pixels; the colours come from `common::style`.
use super::*;
use winrust_common::style::{Tone, Variant, over, variant};

pub use winrust_common::style::frosted;

const TITLE: i32 = winrust_common::glass::frame::TITLE;
const EDGE: i32 = 24;
const BTN: i32 = 40;
const STEP: i32 = 44; // the buttons at the right: 40 and a gap of 4
pub(crate) const SEARCH_W: i32 = 240;

/// Heights that differ between Glass and the other styles.
pub(crate) fn chrome_h() -> i32 { if frosted() { TITLE + BTN + 8 } else { CHROME_H } }
pub(crate) fn status_h() -> i32 { if frosted() { 40 } else { STATUS_H } }
/// The strip with the tabs, at the top of the chrome.
pub(crate) fn tabs_h() -> i32 { if frosted() { TITLE } else { 40 } }
/// Text of 13 px elsewhere is 15 px on glass.
pub(crate) fn body_px() -> i32 { if frosted() { 15 } else { 13 } }
pub(crate) fn body_weight() -> i32 { if frosted() { 500 } else { 400 } }

/// A tone of the glass on the window's colour.
pub(crate) fn glass_tone(t: fn(&Variant) -> Tone) -> u32 { over(pal().bg, t(variant())) }

/// The field of an edit box that stands in a pill.
pub(crate) fn field_bg() -> u32 { if frosted() { winrust_common::glass::field(variant().fill) } else { pill() } }

/// A dialog's own title row; its page keeps its coordinates below it.
pub(crate) unsafe fn dialog_frame(h: HWND, glyph: &'static str) {
    winrust_common::glass::frame::adopt(h, winrust_common::glass::frame::Dress { glyph, below: true, ..Default::default() });
}

/// A size of a dialog: `glass` in the Glass style, where controls are 40 px high, else `other`.
pub(crate) fn pick(other: i32, glass: i32) -> i32 { sc(if frosted() { glass } else { other }) }

/// The search pill: the edit box stands in it while a search is typed.
pub(crate) fn search_pill(l: &Layout) -> RECT { if frosted() && l.search.right - l.search.left > sc(BTN) { l.search } else { l.pill } }

pub(crate) fn layout(cw: i32, n: usize, can_new: bool, drives: bool) -> Layout {
    let (gap, btn) = (sc(8), sc(BTN));
    let buttons = sc(8 + 3 * 48); // the frame's own three
    let (ty0, ty1) = (gap, sc(TITLE) - gap);
    let tw = ((cw - buttons - sc(12) - btn - gap) / n.max(1) as i32 - gap).clamp(sc(72), sc(220));
    let tabs: Vec<RECT> = (0..n as i32).map(|i| { let l = sc(12) + i * (tw + gap); rc(l, ty0, l + tw, ty1) }).collect();
    let close = tabs.iter().map(|t| rc(t.right - sc(36), ty0 + sc(6), t.right - sc(8), ty1 - sc(6))).collect();
    let px = tabs.last().map_or(sc(12), |t| t.right + sc(4));
    let plus = rc(px, ty0, px + btn, ty1);
    let (y0, y1) = (sc(TITLE), sc(TITLE) + btn);
    let left = |i: i32| rc(sc(EDGE) + i * (btn + gap), y0, sc(EDGE) + i * (btn + gap) + btn, y1);
    // from the right: the folder's own buttons, then what acts on the selection, then New
    let mut x = cw - sc(EDGE);
    let mut next = || { let r = rc(x - btn, y0, x, y1); x -= sc(STEP); r };
    let none = rc(0, 0, 0, 0);
    let more = next();
    let (side, view, reload) = if cw >= sc(520) { (next(), next(), next()) } else { (none, none, none) }; // all three are in the folder menu and on keys
    let mut cmds = vec![];
    if cw >= sc(900) && !drives {
        cmds = vec![none; CMD_GLYPHS.len()];
        let shown: &[usize] = if cw >= sc(1240) { &[6, 5, 4, 3, 2, 1, 0] } else if cw >= sc(1080) { &[4, 3, 2, 1, 0] } else { &[4, 2, 1, 0] };
        for &i in shown { cmds[i] = next(); }
    }
    let new = if can_new { next() } else { none };
    let start = left(2).right + gap;
    let room = x + sc(STEP - BTN) - gap - start;
    // the search gives way first: a button when the path would get too short
    let search_w = if room >= sc(320) { (room * 5 / 13).min(sc(SEARCH_W)) } else { btn };
    let search = rc(start + room - search_w, y0, start + room, y1);
    Layout { tabs, close, plus, back: left(0), fwd: left(1), up: left(2), reload, new, pill: rc(start, y0, (search.left - gap).max(start), y1), search, view, side, more, cmds }
}

/// The line icon of a row, and its colour; None: the file's own picture says more (programs, shortcuts).
pub(crate) fn row_glyph(name: &str, dir: bool) -> Option<(&'static str, u32)> {
    if dir { return Some(("\u{E8B7}", variant().state[0])); }
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    let glyph = match ext.as_str() {
        "exe" | "lnk" | "url" | "msi" | "ico" | "appref-ms" => return None,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "tif" | "tiff" | "heic" | "avif" | "raw" | "psd" => "\u{EB9F}",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "wma" | "opus" | "mid" => "\u{E8D6}",
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" | "m4v" | "mpg" | "mpeg" => "\u{E714}",
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2" | "zst" | "cab" | "iso" => "\u{F012}",
        "xls" | "xlsx" | "xlsm" | "csv" | "ods" | "tsv" => "\u{E9F9}",
        "html" | "htm" | "xml" | "json" | "js" | "ts" | "css" | "rs" | "py" | "c" | "h" | "cpp" | "cs" | "java" | "go" | "sh" | "ps1" | "bat" | "cmd" | "toml" | "yml" | "yaml" => "\u{E943}",
        "ttf" | "otf" | "woff" | "woff2" => "\u{E8D2}",
        _ => "\u{E8A5}",
    };
    Some((glyph, pal().text))
}

/// The window's own controls in the title row; the rest of it moves the window.
pub(crate) fn title_taken(h: HWND, p: POINT) -> bool {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(h, &mut r) };
    let l = super::layout(r.right, ST.with(|c| c.try_borrow().map_or(1, |s| s.tabs.len())));
    hit(&l, p.x, p.y) != NONE || TABDRAG.get().is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_overlaps_from_the_narrowest_to_a_wide_window() {
        for w in [420, 640, 760, 900, 1000, 1080, 1240, 2500] {
            for (can_new, drives) in [(true, false), (false, true)] {
                let l = layout(sc(w), 2, can_new, drives);
                let mut row: Vec<RECT> = [l.back, l.fwd, l.up, l.pill, l.search, l.new, l.reload, l.view, l.side, l.more].into_iter().chain(l.cmds.iter().copied()).filter(|r| r.right > r.left).collect();
                row.sort_by_key(|r| r.left);
                assert!(row.windows(2).all(|p| p[0].right <= p[1].left), "{w} wide");
                assert!(row.last().unwrap().right <= sc(w));
                assert!(l.plus.right <= sc(w) - sc(8 + 3 * 48) || w < 760, "{w}: tabs and the caption buttons");
            }
        }
    }

    #[test]
    fn programs_keep_their_own_icon() {
        assert!(row_glyph("setup.EXE", false).is_none() && row_glyph("a.lnk", false).is_none());
        assert_eq!(row_glyph("Lager.XLSX", false).unwrap().0, "\u{E9F9}");
        assert_eq!(row_glyph("ohne", false).unwrap().0, "\u{E8A5}");
        assert_eq!(row_glyph("a.png", true).unwrap().0, "\u{E8B7}", "a folder is a folder");
    }
}
