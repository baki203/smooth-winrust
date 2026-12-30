//! What the columns of a file list say: type, size and date. The file dialog (`picker`) uses this file too.

use super::local_form::{decimal, shown_date, shown_day, shown_time};
use std::ptr;
use winrust_common::{t, tf};

/// Explorer's "Type" column in short form: "File folder", "TXT file", "File".
pub(crate) fn type_text(name: &str, dir: bool) -> String {
    if dir { return t!("Папка с файлами", "File folder", ja: "ファイル フォルダー", pt: "Pasta de arquivos", zh: "文件夹", es: "Carpeta de archivos", de: "Dateiordner", fr: "Dossier", tr: "Dosya klasörü", tw: "檔案資料夾", uk: "Тека з файлами").into(); }
    let file = name.rsplit('\\').next().unwrap_or(name);
    match file.rsplit_once('.') { Some((stem, e)) if !stem.is_empty() && !e.is_empty() => tf!("Файл {}", "{} file", ja: "{} ファイル", pt: "Arquivo {}", zh: "{} 文件", es: "Archivo {}", de: "{}-Datei", fr: "{} fichier", tr: "{} dosyası", tw: "{} 檔案", uk: "Файл {}", e.to_uppercase()), _ => t!("Файл", "File", ja: "ファイル", pt: "Arquivo", zh: "文件", es: "Archivo", de: "Datei", fr: "Fichier", tr: "Dosya", tw: "檔案", uk: "Файл").into() }
}

/// Explorer shows file sizes in KB; the bigger ones read better in MB / GB.
pub(crate) fn size_text(b: u64) -> String {
    const MB: u64 = 1 << 20;
    if b < MB { return format!("{} KB", b.div_ceil(1024)); }
    decimal(if b < 1 << 30 { format!("{:.1} MB", b as f64 / MB as f64) } else { format!("{:.2} GB", b as f64 / (1u64 << 30) as f64) })
}

/// `2026-12-24 09:48`, to compare and to cut; `shown_date` writes it for the user.
pub(crate) fn date_text(ft: u64) -> String {
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};
    if ft == 0 { return String::new(); }
    unsafe {
        let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
        let (mut u, mut l): (SYSTEMTIME, SYSTEMTIME) = (std::mem::zeroed(), std::mem::zeroed());
        if FileTimeToSystemTime(&f, &mut u) == 0 || SystemTimeToTzSpecificLocalTime(ptr::null(), &u, &mut l) == 0 { return String::new(); }
        format!("{:04}-{:02}-{:02} {:02}:{:02}", l.wYear, l.wMonth, l.wDay, l.wHour, l.wMinute)
    }
}

/// Today's and yesterday's local date texts, the days `friendly_date_in` names. Made once for a batch of rows, so a
/// batch converts each row's time once instead of three times.
pub(crate) struct Days { pub(crate) today: String, pub(crate) yest: String }

pub(crate) fn days_now() -> Days {
    let now = days_ago(0);
    Days { today: date_text(now), yest: date_text(now.saturating_sub(864_000_000_000)) } // 24 h in 100 ns ticks
}

/// The FILETIME `n` times 24 hours ago.
pub(crate) fn days_ago(n: u64) -> u64 {
    let mut now: windows_sys::Win32::Foundation::FILETIME = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime(&mut now) };
    ((now.dwHighDateTime as u64) << 32 | now.dwLowDateTime as u64).saturating_sub(n * 864_000_000_000)
}

/// "Today, 09:48" / "Yesterday, 21:50" for recent files, the plain date otherwise.
pub(crate) fn friendly_date(ft: u64) -> String { friendly_date_in(date_text(ft), &days_now()) }

/// `friendly_date` of the date text `s` (from `date_text`) against `days`.
pub(crate) fn friendly_date_in(s: String, days: &Days) -> String {
    let (today, yest) = (&days.today, &days.yest);
    match s.get(..10) {
        Some(d) if s.len() >= 16 && today.get(..10) == Some(d) => tf!("Сегодня, {}", "Today, {}", ja: "今日 {}", pt: "Hoje, {}", zh: "今天 {}", es: "Hoy, {}", de: "Heute, {}", fr: "Aujourd’hui, {}", tr: "Bugün, {}", tw: "今天 {}", uk: "Сьогодні, {}", shown_time(&s)),
        Some(d) if s.len() >= 16 && yest.get(..10) == Some(d) => tf!("Вчера, {}", "Yesterday, {}", ja: "昨日 {}", pt: "Ontem, {}", zh: "昨天 {}", es: "Ayer, {}", de: "Gestern, {}", fr: "Hier, {}", tr: "Dün, {}", tw: "昨天 {}", uk: "Учора, {}", shown_time(&s)),
        _ => shown_date(&s),
    }
}

/// The day of `s` (from `date_text`) alone: "Today", "Yesterday" or the date.
pub(crate) fn friendly_day(s: String) -> String { friendly_day_in(&s, &days_now()) }

pub(crate) fn friendly_day_in(s: &str, days: &Days) -> String {
    let is = |day: &str| s.len() >= 16 && s.get(..10) == day.get(..10);
    if is(&days.today) { t!("Сегодня", "Today", ja: "今日", pt: "Hoje", zh: "今天", es: "Hoy", de: "Heute", fr: "Aujourd’hui", tr: "Bugün", tw: "今天", ko: "오늘", uk: "Сьогодні").into() }
    else if is(&days.yest) { t!("Вчера", "Yesterday", ja: "昨日", pt: "Ontem", zh: "昨天", es: "Ayer", de: "Gestern", fr: "Hier", tr: "Dün", tw: "昨天", ko: "어제", uk: "Учора").into() }
    else { shown_day(s) }
}

/// The line icon of a file by its ending; None: its own picture says more (programs, shortcuts).
pub(crate) fn line_glyph(name: &str) -> Option<&'static str> {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    Some(match ext.as_str() {
        "exe" | "lnk" | "url" | "msi" | "ico" | "appref-ms" => return None,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "tif" | "tiff" | "heic" | "avif" | "raw" | "psd" => "\u{EB9F}",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "wma" | "opus" | "mid" => "\u{E8D6}",
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" | "m4v" | "mpg" | "mpeg" => "\u{E714}",
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "bz2" | "zst" | "cab" | "iso" => "\u{F012}",
        "xls" | "xlsx" | "xlsm" | "csv" | "ods" | "tsv" => "\u{E9F9}",
        "html" | "htm" | "xml" | "json" | "js" | "ts" | "css" | "rs" | "py" | "c" | "h" | "cpp" | "cs" | "java" | "go" | "sh" | "ps1" | "bat" | "cmd" | "toml" | "yml" | "yaml" => "\u{E943}",
        "ttf" | "otf" | "woff" | "woff2" => "\u{E8D2}",
        _ => "\u{E8A5}",
    })
}
