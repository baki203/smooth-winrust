# rust-explorer

The file manager, Recycle Bin and desktop. `main.rs` wires modules, re-exports shared state and runs `main()`; `state.rs` holds shared types/TLS state, `wndproc.rs` holds the main window procedure, `wall.rs` paints desktop wallpaper, `main_helpers.rs` holds startup/fullscreen helpers, and `main_tests.rs` holds tests. Test with `scripts\check.ps1 -p rust-explorer`; look at it with `scripts\shot-window.ps1 rust-explorer out.png C:\Windows`.

| Path under `src/` | What |
|---|---|
| `actions/` | open, new, rename, paste, properties and ZIP handling (`mod.rs`, submodules). |
| `appchooser/` | the "Choose an app" window of "Open with…" (#667): search field, handlers + Start menu programs, "Browse…" last. |
| `ask_delete.rs` | the question before files go to the Recycle Bin, switched by Windows' own setting (#1931). |
| `checksum.rs` | "SHA-256 checksum" of one file: progress, result and the comparison with the checksum on the clipboard, in one task dialog on its own thread. |
| `clipcue.rs` | the cue on files waiting on the clipboard (#681): cut = dimmed icon, copy = outline. |
| `desk/` | desktop icon layout, drag-and-drop and Wallpaper Engine host. |
| `desk_alpha/` | Unified Windows 11-style 32-bit ARGB desktop compositor (`mod.rs`, `font.rs`, `label.rs`, `render.rs`, `input.rs`). |
| `desk_icons.rs` | High-DPI desktop shell icon extraction (SHIL_LARGE / EXTRALARGE / JUMBO with GDI+ bicubic scaling) and translucent drag ghost bitmaps. |
| `desk_metrics.rs` | Desktop icon metrics: the icon size, the grid cell and the label font, in DIP. |
| `desktop/` | the desktop: icon options and its background menu. |
| `details/` | the details pane on the right of the list (`mod.rs`, `snapshot.rs`, `layout.rs`, `paint.rs`, `window.rs`). |
| `edits.rs` | the subclassed edit boxes. |
| `exact.rs` | std::fs for files whose name an ordinary path cannot say (`foo.`, `nul`): file jobs use it as `fs`; a row's file is `row_path`, never `dir.join(name)`. |
| `explorer_pins.rs` | Windows Explorer's pinned Quick access folders, read from its `.automaticDestinations-ms` Jump List (`DestList` stream) so a first run can import them (#1109). |
| `finding/` | search, folder sizes, network drives and the pane's "Recent files" (`mod.rs`, `gone.rs`, `net.rs`, `recent.rs`, `scope.rs`, `local.rs`, `sizes.rs`). |
| `folders.rs` | what is remembered about each folder: its sort order and how often it is opened (`folders.txt`). |
| `handlers/` | the big arms of the window procedure. |
| `jobs/` | Background file jobs (`mod.rs`, `walk.rs`, `volume.rs`, `copy.rs`, `delete.rs`, `archive.rs`). |
| `layouts/` | desktop icon history, manual checkpoints and undo restore. |
| `listing/` | reading a folder into rows, sorting and grouping them; `reader.rs` reads away from the UI thread (`go` = browse to a folder, the 1.5 s poll), `load` reads at once; `local_form.rs` writes dates and decimals as Windows is set (`date_text` stays the plain form to compare). |
| `main.rs` | module declarations, re-exports and `fn main()`. |
| `main_helpers.rs` | `namespace_target`, `bin_wanted`, `focus_is_text_input`, `toggle_fullscreen`. |
| `main_tests.rs` | unit tests moved out of `main.rs`. |
| `menu/` | WinRust menu drawing on top of native, keyboard-accessible popup menus. |
| `menus/` | the context menus and "open terminal here". |
| `navigate/` | going to folders, the address bar, tabs and drive names; `trail.rs` = Back / Forward, `missing.rs` = a folder that does not open (message) or is gone (nearest one above). |
| `newfile/` | "New" submenu: registry ShellNew file types with their icons, plus "Shortcut…" (`shortcut.rs`, #1888) and "New file type…". |
| `opening.rs` | a folder window from its creation to its first picture; what the picture does not need (drops, clipboard cue, shell registration, devices) comes after it. |
| `openwith.rs` | "Open with…" (#667): Windows' picker when Explorer is the shell, else our own list of the file type's programs (`IAssocHandler`) and "Choose another app…". |
| `ownstyle.rs` | the file manager's own theme (#1426, "Theme" in the View menu): as the bar, as Windows' app mode, or a fixed style. |
| `pins.rs` | Rust Explorer's ordered Quick access list, independent of the Windows Shell's pins. |
| `places.rs` | wallpaper, the saved window place and where the desktop icons may go. |
| `power.rs` | The shut-down box behind Alt+F4 on the desktop (#189). |
| `preview.rs` | A bigger picture next to the pointer while it rests on a picture or a video (#139). |
| `progress/` | Windows 11 style file-operation progress dialog; `panel.rs` its questions, `front.rs` when it comes up (0.6 s, at once for a question) and that it leaves the keyboard alone. |
| `recycle/` | rust-explorer --bin: the Recycle Bin window (reads `$Recycle.Bin\<SID>\$I*`). |
| `rowicons.rs` | the icons of the file list: the general icon at once, a file's own read by a background thread. |
| `sh/` | Shell COM integration: file ops, portable/MTP, clipboard/thumbs, context menu, drag-and-drop (`mod.rs`, `portable.rs`, `fileop.rs`, `rename_sink.rs`, `clip.rs`, `menu_util.rs`, `menu.rs`, `drop_util.rs`, `drop.rs`, `tab_drop.rs`). |
| `share/` | Windows share dialog integration. |
| `shellwin.rs` | Makes the file manager findable as a shell window (`SHOpenFolderAndSelectItems`). |
| `slideshow.rs` | Windows' desktop slideshow (`slideshow.ini`, `Desktop Slideshow` key), moved on by a background thread while Explorer is not the shell (#1934). |
| `standby/` | the next folder window, made in advance by a hidden `--standby` process; a start hands it its folder (`order.rs`) if program, user and settings are the same (`identity.rs`), else opens its own. `RX_STANDBY=0` switches it off. |
| `startup.rs` | the command line and handing a folder to an open or the waiting window. |
| `state.rs` | shared types (`Row`, `Hist`, `Tab`, `State`), constants (`MENU_*`, `BIN`) and TLS state. |
| `thumbq.rs` | which picture of a folder is made next: on-screen rows first (pure, tested). |
| `ui/` | window look and controls (`mod.rs`, `backdrop.rs`, `devices.rs`, `frame.rs`, `thumb_rename.rs`, `list_draw.rs`, `groups.rs`, `columns.rs`, `marquee.rs`, `list_proc.rs`, `layout.rs`, `paint.rs`, `status.rs`, `tips.rs`, `chrome.rs`, `nav_pins.rs`, `drives.rs`, `nav_layout.rs`, `nav_paint.rs`, `tabstrip.rs` (tabs that scroll), `colfit.rs` (which columns fit whole; pure), `keyfocus.rs` (Tab key: toolbar, pane, list), `tests.rs`). |
| `ui/glass_look.rs`, `picker/src/glass.rs` | the folder window's toolbar and row symbols, and the file dialog, in the Glass style |
| `undo/` | Ctrl+Z / Ctrl+Y undo and redo of file operations. |
| `viewmode.rs` | the named views (extra large, large, medium, small icons, details) and their menu. |
| `wall.rs` | desktop wallpaper painting. |
| `wndproc.rs` | main window procedure (`proc`). |
| `zipx/` | Our own ZIP engine (`mod.rs`, `huffman.rs`, `deflate.rs`, `inflate.rs`, `write.rs`, `read.rs`). |

`picker/src/` holds the file dialog: `lib.rs` (public API, `Ask`, `View`, `open`), `run.rs` (message loop), `window.rs` (window procedure, layout, controls, shortcuts), `names.rs` (endings, masks, what a name would replace; pure), `listing.rs` (reading, searching), `order.rs` (sorting, headings; pure), `list.rs` and `list_paint.rs` (the list, a window of ours: a list box draws past the glass), `places.rs` and `paint.rs`. It includes `src/listing/{calendar,local_form,texts}.rs` by path, so both lists say the same. `picker/src/companion/` puts it in the place of Windows' dialogs in other programs: `mod.rs` (`rust-explorer --dialogs`, the listener), `identify.rs` (what a dialog asks for, by its controls), `veil.rs` (taking it off the screen and giving it back), `answer.rs` (`--dialog <window>`, one process per dialog: types the answer in and watches what becomes of it). rs-shell keeps the listener running (`common/src/dialogs.rs`). Anything unexpected must end in `veil::give_back`; test with `cargo test -p winrust-picker -- --ignored`.

`late.txt` lists the functions whose libraries `build.rs` loads on first use instead of at every start: a new function of one of those libraries belongs there too.
