//! Finding files through an index somebody already keeps: WinRust's search service where it runs, else the one of Windows.
//! Nothing is indexed here.
use std::io::{Read, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use windows::core::*;
use windows::Storage::Search::*;
use windows::Storage::*;
use windows::Win32::Foundation::{LocalFree, HANDLE, HLOCAL};
use windows::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
use windows::Win32::Security::{IsWellKnownSid, WinBuiltinAdministratorsSid, WinLocalSystemSid, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID};

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub name: String,
    pub path: String,
    pub folder: bool,
}

/// Files and folders under the user's profile whose name contains every word of `query`.
pub fn search(query: &str, max: usize) -> Result<Vec<Hit>> {
    let Some((home, names)) = home().zip(names(query)) else { return Ok(vec![]) };
    let drive = home.chars().next().unwrap_or('C');
    let system = ["Windows", "ProgramData", "Program Files", "Program Files (x86)"].map(|d| format!(r"{drive}:\{d}"));
    let private = format!(r"{home}\AppData");
    if let Some(reply) = ask(drive, &request(query, &[&private, &system[0], &system[1], &system[2], &system[3], MADE[0], MADE[1], MADE[2], MADE[3]])) {
        return Ok(hits(&reply, |p| within(p, &home), max));
    }
    find(&home, &names, max)
}
/// The same everywhere else, for those who let Windows index more than their own folders. A disk it does not index has
/// nothing to say, and says so at once.
pub fn elsewhere(query: &str, max: usize) -> Vec<Hit> {
    let Some((home, names)) = home().zip(names(query)) else { return vec![] };
    let filter = format!("{names} AND NOT System.ItemPathDisplay:~<\"{home}\\\"");
    let mut out = vec![];
    for disk in crate::stats::fixed() {
        if out.len() >= max {
            break;
        }
        if let Some(reply) = ask(disk, &request(query, &[&home, r"\winsxs", r"\$recycle.bin"])) {
            out.extend(hits(&reply, |p| !within(p, &home), max - out.len()));
        } else {
            out.extend(find(&format!("{disk}:\\"), &filter, max - out.len()).unwrap_or_default());
        }
    }
    out
}

/// What builds and version control fill by the thousand.
const MADE: [&str; 4] = [r"\node_modules", r"\.git", r"\target\release", r"\target\debug"];
/// What programs keep for themselves, and shortcuts to apps, which are found as apps.
const OF_NO_USE: [&str; 2] = [r"\AppData\", r"\Start Menu\"];

/// What WinRust's service is asked: the words, then a line for each folder it should leave out. It answers with a hundred
/// paths at most, so what is of no use must not take their place.
fn request(query: &str, without: &[&str]) -> String {
    let words = query.lines().next().unwrap_or("").trim();
    std::iter::once(words).chain(without.iter().copied()).collect::<Vec<_>>().join("\n")
}
/// The service of one drive. `None` where there is none.
fn ask(drive: char, request: &str) -> Option<String> {
    const IDENTIFICATION: u32 = 0x0001_0000;
    const BUSY: i32 = 231;
    let name = format!(r"\\.\pipe\rs-search-{drive}");
    // Whoever holds the pipe may know who asks, and no more.
    let open = || std::fs::OpenOptions::new().read(true).write(true).security_qos_flags(IDENTIFICATION).open(&name);
    let mut pipe = open();
    for _ in 0..25 {
        if !pipe.as_ref().is_err_and(|e| e.raw_os_error() == Some(BUSY)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        pipe = open();
    }
    let mut pipe = pipe.ok().filter(trusted)?;
    pipe.write_all(request.as_bytes()).ok()?;
    let mut out = vec![];
    // It hangs up when it has said everything, which counts as an error here.
    let _ = pipe.read_to_end(&mut out);
    Some(String::from_utf8_lossy(&out).into_owned())
}
/// Any program can make a pipe of that name, but only the service's belongs to the system.
fn trusted(pipe: &std::fs::File) -> bool {
    unsafe {
        let (mut owner, mut all) = (PSID::default(), PSECURITY_DESCRIPTOR::default());
        if GetSecurityInfo(HANDLE(pipe.as_raw_handle()), SE_KERNEL_OBJECT, OWNER_SECURITY_INFORMATION, Some(&mut owner), None, None, None, Some(&mut all)).is_err() {
            return false;
        }
        let ok = IsWellKnownSid(owner, WinLocalSystemSid).as_bool() || IsWellKnownSid(owner, WinBuiltinAdministratorsSid).as_bool();
        let _ = LocalFree(Some(HLOCAL(all.0)));
        ok
    }
}
fn within(path: &str, folder: &str) -> bool {
    path.get(..folder.len()).is_some_and(|p| p.eq_ignore_ascii_case(folder)) && path[folder.len()..].starts_with('\\')
}
/// The paths of an answer. Its other lines ("... 5 more") are no paths.
fn hits(reply: &str, wanted: impl Fn(&str) -> bool, max: usize) -> Vec<Hit> {
    let paths = reply.lines().filter(|l| l.get(1..3) == Some(":\\") && !OF_NO_USE.iter().any(|p| l.contains(p)) && wanted(l));
    paths.take(max).map(|p| Hit { name: p.rsplit('\\').next().unwrap_or(p).into(), path: p.into(), folder: std::path::Path::new(p).is_dir() }).collect()
}

fn home() -> Option<String> {
    std::env::var("USERPROFILE").ok().filter(|h| !h.is_empty())
}
/// The question to the index: every word somewhere in the name.
fn names(query: &str) -> Option<String> {
    let words: Vec<String> = query.split_whitespace().map(|w| w.replace(['"', '*', '(', ')', ':'], "")).filter(|w| !w.is_empty()).collect();
    (!words.is_empty()).then(|| words.iter().map(|w| format!("System.FileName:~=\"{w}\"")).collect::<Vec<_>>().join(" AND "))
}
fn find(dir: &str, filter: &str, max: usize) -> Result<Vec<Hit>> {
    let o = QueryOptions::new()?;
    o.SetFolderDepth(FolderDepth::Deep)?;
    o.SetIndexerOption(IndexerOption::OnlyUseIndexer)?;
    o.SetUserSearchFilter(&HSTRING::from(filter))?;
    let sort = o.SortOrder()?;
    sort.Clear()?;
    sort.Append(&SortEntry { PropertyName: h!("System.DateModified").clone(), AscendingOrder: false })?;
    let dir = StorageFolder::GetFolderFromPathAsync(&HSTRING::from(dir))?.join()?;
    let items = dir.CreateItemQueryWithOptions(&o)?.GetItemsAsync(0, max as u32)?.join()?;
    Ok(items
        .into_iter()
        .filter_map(|i| Some(Hit { name: i.Name().ok()?.to_string(), path: i.Path().ok()?.to_string(), folder: i.IsOfType(StorageItemTypes::Folder).unwrap_or(false) }))
        .filter(|h| !h.path.is_empty() && !OF_NO_USE.iter().any(|p| h.path.contains(p)))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_answer_gives_only_the_paths_that_are_wanted() {
        let reply = "C:\\Users\\Me\\Bill.pdf\nC:\\Users\\Me\\AppData\\Local\\bill.tmp\nC:\\Users\\Meike\\bill.txt\nD:\\bill\n... 419 more (page:2)\n";
        let names = |v: Vec<Hit>| v.into_iter().map(|h| h.path).collect::<Vec<_>>();
        let home = r"c:\users\me";
        assert_eq!(names(hits(reply, |p| within(p, home), 8)), [r"C:\Users\Me\Bill.pdf"]);
        assert_eq!(names(hits(reply, |p| !within(p, home), 8)), [r"C:\Users\Meike\bill.txt", r"D:\bill"]);
        assert_eq!(hits(reply, |_| true, 1).len(), 1);
    }
    #[test]
    fn folders_to_leave_out_come_on_lines_of_their_own() {
        assert_eq!(request(" bill 2026 ", &[r"C:\Users\Me\AppData", r"\winsxs"]), "bill 2026\nC:\\Users\\Me\\AppData\n\\winsxs");
    }
    /// Needs WinRust's service: `cargo test -p smooth-platform live_ -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_the_service_answers() {
        let t = std::time::Instant::now();
        let found = search("smooth", 8).unwrap();
        println!("{:?} {found:#?} elsewhere {:#?}", t.elapsed(), elsewhere("steam", 8));
        assert!(!found.is_empty());
    }
}
