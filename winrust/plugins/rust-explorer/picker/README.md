# WinRust file picker

Open files in a window like the file manager's: the newest file on top under headings such as "Today", columns to sort by, the pinned folders and the drives at the left. The search filters the folder at once and goes on through its subfolders. Press Ctrl+L for the path, Ctrl+F for search, Backspace in the list to go up, F5 to refresh, Enter to open or Esc to cancel. **Windows dialog** returns to the app's own picker for multiple selection, shell locations, cloud providers or app-specific controls.

## WinRust applications

The workspace links the picker directly into WinTools (Notepad, media, subtitles and registry imports), the Settings picture and video wallpaper choosers, Task Manager's empty Browse prompt and Explorer's program chooser. There is no background process on this path. The picker returns an existing file to its caller. Each application remains responsible for opening it. The last folder is kept in memory on the calling UI thread.

## Other programs

**Settings, Personalization, "WinRust file dialog in other programs too"** puts this dialog in the place of Windows' own Open, Save As and Select folder dialogs. It is off by default (`%ProgramData%\WinRust\dialogs.txt`). While it is on, `rs-shell` keeps `rust-explorer.exe --dialogs` running; that process ends by itself when the switch goes off.

Nothing is loaded into other programs. The process hears of new windows through an out-of-process [WinEvent listener](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook) and recognizes a file dialog by the controls only it has, before it is shown. It makes the original transparent and starts one more process for the time the dialog is open. That one reads the folder, the name and the file types from the original, hides it, shows ours, then sets the type, types in the full path, reads both back and presses the original's button. The program validates the answer as ever. Several files can be picked in an Open dialog; one that takes a single file uses the first.

The original comes back, visible, on **Windows dialog** and whenever something is not as expected: a dialog that changed, a name it does not take, no reaction, a process of ours that was ended by force.

Before a file is replaced there is one question, ours, also for programs that would not ask. Windows' own question after it is answered only if it can mean nothing but the same file. In every other case it stays on the screen.

These keep Windows' dialog:

- programs run as administrator or in a sandbox, games, and programs named in `%ProgramData%\WinRust\foreign-exclude.txt` (one `program.exe` a line);
- dialogs to which the program added controls, such as an encoding or a checkbox: those choices would go unseen;
- old dialogs whose button is not a known word for Open or Save, the old folder tree (`SHBrowseForFolder`), and dialogs a program draws itself.

A place that is no folder, such as This PC, starts ours in the user's folder. A file type without a mask in its label lists all files.

## Development

From the repository root, run the following in PowerShell.

```powershell
cargo build --release --locked -p winrust-picker
cargo test --locked -p winrust-picker
cargo test --locked -p winrust-picker --lib -- --ignored
cargo test --locked -p winrust-picker --test dialogs -- --ignored
cargo test --locked --release -p winrust-picker --test desktop native_open -- --ignored --nocapture
```

`target\release\winrust-picker.exe` is the listener without the file manager. The `dialogs` test saves real files through ours in new and old dialogs on an isolated desktop, over existing files too. The last test creates an isolated desktop and temporary fixtures. It measures time to a responsive window and to the complete filtered list, checks Open, cancel and fallback, then reports handles, graphics objects and peak working set. Set `PICKER_FILES`, `PICKER_RUNS` and `PICKER_FILTER` (text, images, programs, exe, video, registry, subtitles or media) to vary the workload.
