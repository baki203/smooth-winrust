# common (`winrust-common`)

Code shared by every program and by the installer. Look here before writing a helper: process, registry, service, window, search and
MFT code usually exists. Test with `scripts\check.ps1 -p winrust-common`.

Use it with `#[macro_use] extern crate winrust_common;` at the crate root.

## Texts

- `t!(ru, en, ja: .., pt: .., zh: .., ..)` is a text in the current language; `tf!` is `format!` with the same arms (checked at compile time).
  A language without its arm shows English.
- Languages: en, ru, ja, pt, zh, cs, es, de, fr, tr, zh-TW (`tw:`), ko, uk. The list is `Lang` in `src/i18n.rs` (re-exported from `src/lib.rs`); the choice is in `%ProgramData%\WinRust\lang.txt`.
- `lang!()` and `en!()` return Russian under `cfg!(test)`, so unit tests keep Russian expectations. Use them, not `lang()`, in code that has tests.
- Static tables of texts go through `tables.rs` (keyed by the English text; exempt from ADR-0001 line limits as a lookup data table).

## Modules

| Path under `src/` | What |
|---|---|
| `lib.rs`, `i18n.rs` | crate root, i18n macros, `Lang` / `lang.txt` switching, `utf8_console`, shared small helpers |
| `style/` | UI style (`style.txt`), cache, bar/palette/glass/themes/backdrop/fonts, Windows-looks colours, the 98 / 7 bevels and gloss (`mod.rs`, `storage.rs`, `cache.rs`, `bar.rs`, `palette.rs`, `glass.rs`, `themes.rs`, `backdrop.rs`, `corners.rs`, `fonts.rs`, `windows_looks.rs`, `classic.rs`). `style()` is what this program shows (`own.rs`: rust-explorer can have its own), `bar_style()` what the bar shows |
| `style/variants.rs`, `style/picture.rs` | the 15 kinds of the Glass style (`glass.txt`, first line) with all their colours; the one that takes its colours from the wallpaper (`wallpaper.txt`) |
| `glass/` | the Glass style. Programs paint opaque on `pal().bg`; `show` gives every pixel its opacity (`unmix`), the ice, the edge and the round corners. `frame::adopt` = title row and buttons, `child::{buffer, edit, paint, paint_parts}` = controls and WM_PAINT, `sheet` = the blurred window below (feature `glass`), `grip` = resizing beside the edge, `menu`, `dialog`, `draw`, `round`, `scroll`; `bare` = a sheet for programs that know no style (`plugins/glass-sheet`). `WindowFromDC` of a target can be null (a menu that fades in, a strip): `meant_for` names the window. `glass::opaque` marks photos |
| `roll/` | scrolling: the picture on the screen glides, only the strip that comes into view is painted. `list(h)` for Windows' lists and trees, `rich(h)` for rich edits, `glide` / `shift` for windows that paint themselves; their paint must be cheap for a small clip (`RectVisible`) |
| `foreign/` | the Glass look on other programs' windows from outside (run by rs-shell). Two switches, off by default (`foreign.txt`, `corners.txt`), and `foreign-exclude.txt`. Never dresses anything by itself at the start |
| `dialogs.rs` | the switch for our file dialog in other programs (`dialogs.txt`, off by default) and the names its processes go by |
| `shortcuts/` | centralized keyboard shortcut registry (`%APPDATA%\WinRust\shortcuts.txt`), `get`/`cached`/`reload`, conflict checks (`mod.rs`, `catalog.rs`, `store.rs`). Guide: `docs/agents/shortcuts.md` |
| `install/`, `store/` | WinRust install/update/stale-copy helpers (`install/{mod,updates,stale}.rs`) and Store package index/install (`store/{mod,index,install}.rs`) |
| `reg.rs`, `startup.rs`, `svc.rs`, `proc.rs` | registry, Run/StartupApproved helpers, services, processes without starting `reg.exe` / `sc.exe` / PowerShell |
| `journal.rs` | format of the installer's change journal (old value first); pure, with tests |
| `mft.rs`, `mft_walk.rs`, `mft_runs.rs` | NTFS MFT reader and data-run decoding, directory-walk fallback for ReFS/other file systems (rust-search, wiztree, rs-du) |
| `search/`, `apps/`, `content.rs`, `extract.rs` | rust-search pipe client and exclusion/pin rules (`search/{mod,rules}.rs`), Start Menu / AppsFolder catalog (`apps/{mod,shell}.rs`, feature `apps`), search inside files, text extraction |
| `power_mode.rs` | Windows' power mode (efficiency / balanced / performance), the undocumented overlay calls |
| `launch/`, `settings/`, `power.rs`, `desktop.rs`, `fg.rs`, `place.rs` | shell-less versions of what Explorer normally does (`launch/{mod,paths}.rs`, `settings/{mod,explorer}.rs`) |
| `window_list.rs`, `bar_displays.rs` | which windows and displays the bar and Alt+Tab use (pure rules) |
| `numbers.rs` | numbers and percents as typed into the two calculators: `typed` / `written` in the format of Windows (wintools), `points` (rust-search) |
| `files.rs`, `wallpaper.rs` | file-manager commands subset, age-aware Temp cleaning (`clean_dir`), the desktop wallpaper bitmap |
| `msg.rs` | `msg::next`: GetMessageW for every message loop. Never write `GetMessageW(..) > 0`: a UAC prompt can fail one call and end the program (#1533) |
| `frames.rs` | `frames::next(h, id)`: one `WM_TIMER` after the next screen frame. Use it for animation instead of a 15 / 16 ms `SetTimer` |
| `quiet.rs` | the "Do not disturb" switch shared by the bar and the notification centre |
| `crash.rs` | `log_panics(name)`, first in `main`: writes a panic to `%LOCALAPPDATA%\WinRust\<name>-crash.log` |
| `vulkan.rs` | `crashed()`: a Vulkan driver crashed one of our programs before, so rust-glass draws without Vulkan (#1727); notes such a crash in `%LOCALAPPDATA%\WinRust\vulkan-crash.txt` |
| `mods.rs` | `.txt` mods (see `mods/README.md`) |
| `brightness.rs` | brightness of the built-in panel |
| `mem.rs`, `eco.rs`, `audio.rs`, `utf16.rs` | memory lists, efficiency mode, Core Audio (feature `audio`), UTF-16 rules |
| `dwrite/` | shared DirectWrite + Direct2D text rendering and measurement onto GDI DCs (`mod.rs`, `engine.rs`, `render.rs`, feature `dwrite`), with GDI fallback; `draw_runs` for many texts in one pass |

## Rules

- Keep modules free of window and program state: they are used by several exes.
- Logic with no Windows call stays pure and gets a test in the same file.
- A program reads its arguments with `launch::args()`: `std::env::args()` panics on a file name with half a surrogate pair.
- A new public module is added to `src/lib.rs`; a Cargo feature is used only when a dependency is heavy (`audio`, `dwrite`, `apps`, `radios`).
