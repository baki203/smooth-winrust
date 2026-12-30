//! The date headings of a file list and which of them a time falls under. The file dialog (`picker`) uses this file too.

use winrust_common::t;

const DAY: i64 = 864_000_000_000; // FILETIME ticks per day

#[derive(Clone, Copy)]
pub(crate) struct BucketCtx { pub(crate) today: i64, pub(crate) off: i64, pub(crate) week_start: i64, pub(crate) last_week_start: i64, pub(crate) month_start: i64, pub(crate) prev_month_start: i64, pub(crate) year_start: i64 }

thread_local! {
    // (today's local day number, local - UTC in ticks, and the local day numbers the headings start at)
    pub(crate) static BCTX: std::cell::Cell<BucketCtx> = const { std::cell::Cell::new(BucketCtx { today: 0, off: 0, week_start: 0, last_week_start: 0, month_start: 0, prev_month_start: 0, year_start: 0 }) };
}

/// The date headings of "Group by date", in bucket order: shown above the rows of each group.
pub(crate) fn bucket_name(i: usize) -> &'static str {
    [
        t!("Сегодня", "Today", ja: "今日", pt: "Hoje", zh: "今天", es: "Hoy", de: "Heute", fr: "Aujourd’hui", tr: "Bugün", tw: "今天", uk: "Сьогодні"),
        t!("Вчера", "Yesterday", ja: "昨日", pt: "Ontem", zh: "昨天", es: "Ayer", de: "Gestern", fr: "Hier", tr: "Dün", tw: "昨天", uk: "Учора"),
        t!("Ранее на этой неделе", "Earlier this week", ja: "今週", pt: "No início desta semana", zh: "本周早些时候", es: "Anteriormente esta semana", de: "Früher in dieser Woche", fr: "Plus tôt cette semaine", tr: "Bu hafta", tw: "本週較早", uk: "Раніше цього тижня"),
        t!("На прошлой неделе", "Last week", ja: "先週", pt: "Semana passada", zh: "上周", es: "La semana pasada", de: "Letzte Woche", fr: "La semaine dernière", tr: "Geçen hafta", tw: "上週", uk: "Минулого тижня"),
        t!("Ранее в этом месяце", "Earlier this month", ja: "今月", pt: "No início deste mês", zh: "本月早些时候", es: "Anteriormente este mes", de: "Früher in diesem Monat", fr: "Plus tôt ce mois-ci", tr: "Bu ay", tw: "本月較早", uk: "Раніше цього місяця"),
        t!("В прошлом месяце", "Last month", ja: "先月", pt: "Mês passado", zh: "上个月", es: "El mes pasado", de: "Letzter Monat", fr: "Le mois dernier", tr: "Geçen ay", tw: "上個月", uk: "Минулого місяця"),
        t!("Ранее в этом году", "Earlier this year", ja: "今年", pt: "No início deste ano", zh: "今年早些时候", es: "Anteriormente este año", de: "Früher in diesem Jahr", fr: "Plus tôt cette année", tr: "Bu yıl", tw: "今年較早", uk: "Раніше цього року"),
        t!("Давно", "A long time ago", ja: "ずっと前", pt: "Há muito tempo", zh: "很久以前", es: "Hace mucho tiempo", de: "Vor langer Zeit", fr: "Il y a longtemps", tr: "Uzun zaman önce", tw: "很久以前", uk: "Давно"),
    ][i]
}

/// Takes "now" and the time zone offset once, so bucket() is plain arithmetic while a folder is sorted and painted.
pub(crate) fn bucket_refresh() {
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, Storage::FileSystem::FileTimeToLocalFileTime, System::Time::FileTimeToSystemTime};
    let now = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() / 100) as i64) + 116_444_736_000_000_000;
    let (utc, mut local) = (FILETIME { dwLowDateTime: now as u32, dwHighDateTime: (now >> 32) as u32 }, FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 });
    let local_ticks = if unsafe { FileTimeToLocalFileTime(&utc, &mut local) } != 0 { (local.dwHighDateTime as i64) << 32 | local.dwLowDateTime as i64 } else { now };
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { FileTimeToSystemTime(&local, &mut st) };
    if st.wYear == 0 { unsafe { FileTimeToSystemTime(&utc, &mut st) }; }
    let (y, m, d) = (st.wYear as i64, st.wMonth as i64, st.wDay as i64);
    let today = local_ticks / DAY;
    // day 0 (1601-01-01) was a Monday; the locale decides which day starts the week
    let weekday = today.rem_euclid(7);
    let week_start = today - (weekday - first_day_of_week()).rem_euclid(7);
    let month_start = today - (d - 1).max(0);
    let (py, pm) = if m <= 1 { (y - 1, 12) } else { (y, m - 1) };
    BCTX.set(BucketCtx {
        today,
        off: local_ticks - now,
        week_start,
        last_week_start: week_start - 7,
        month_start,
        prev_month_start: ymd_day(py, pm, 1),
        year_start: ymd_day(y, 1, 1),
    });
}

/// Days from 1970-01-01 to y-m-d (Howard Hinnant's days_from_civil).
fn civil_days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The same in FILETIME day numbers (since 1601-01-01).
fn ymd_day(y: i64, m: i64, d: i64) -> i64 { civil_days(y, m, d) + 134_774 }

/// First day of the week in the user's locale: 0 = Monday ... 6 = Sunday.
fn first_day_of_week() -> i64 {
    let mut buf = [0u16; 16];
    let n = unsafe { windows_sys::Win32::Globalization::GetLocaleInfoW(0x0400, 0x0000_100C, buf.as_mut_ptr(), buf.len() as i32) };
    if n > 0 { (buf[0] as i64 - '0' as i64).clamp(0, 6) } else { 0 }
}

/// Which heading a local day number falls under: Today, Yesterday, Earlier this week, Last week, Earlier this month,
/// Last month, Earlier this year, A long time ago.
pub(crate) fn bucket_of_day(day: i64, c: &BucketCtx) -> i32 {
    if day >= c.today { 0 }
    else if day >= c.today - 1 { 1 }
    else if day >= c.week_start { 2 }
    else if day >= c.last_week_start { 3 }
    else if day >= c.month_start { 4 }
    else if day >= c.prev_month_start { 5 }
    else if day >= c.year_start { 6 }
    else { 7 }
}

/// Index into BUCKETS of a FILETIME (UTC ticks).
pub(crate) fn bucket(time: u64) -> i32 {
    let c = BCTX.get();
    bucket_of_day((time as i64 + c.off) / DAY, &c)
}
