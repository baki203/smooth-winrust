# Smooth + WinRust

Two Rust projects as one package: [Smooth](https://github.com/fursonek/smooth) is the taskbar, Start and search,
[WinRust](https://github.com/HuhDept/WinRust) is the desktop, file manager, Task Manager and settings. Both are changed so that they work
together without `explorer.exe` as the shell.

This is an unofficial combination. The authors of Smooth and WinRust did not make it and do not support it. Please report problems
[here](../../issues), not to them.

![Measured against Windows and the original WinRust: search, folder windows, ZIP, copying, memory](docs/comparison.png)

> [!WARNING]
> This replaces large parts of Windows. It has run on one PC so far (Windows 11, build 26300, x64). Create a restore point, save your work,
> and try it on a spare machine or in a virtual machine first. The programs are not code-signed, so SmartScreen and some virus scanners will warn.

## Install

1. Download `smooth-winrust-….zip` from [Releases](../../releases) and unpack it.
2. Double-click `Install.cmd` and type `YES`. Windows asks for administrator rights once.
3. Sign out and in again.

You need Windows 11 on an x64 processor.

## Remove

Run `Uninstall.cmd` from the same folder. It brings back Explorer, the taskbar and Windows Search.

If you are left without a taskbar: press Ctrl+Shift+Esc, start `explorer.exe`, then run `Uninstall.cmd`.

## What replaces what

| Windows | Here |
|---|---|
| Taskbar, Start, search box, Alt+Tab, quick settings | Smooth |
| Desktop, File Explorer | WinRust |
| Windows Search | WinRust's file index, also used by Smooth |
| Task Manager, Settings, Notepad, Calculator, Registry Editor, Event Viewer, Device Manager, Disk Management, Media Player | WinRust |

Some things stay with Windows: settings pages WinRust does not have (printers, accounts, privacy), and the programs that open pictures, texts
and videos on a double click. Choose those yourself with *Open with → Always*.

## What was changed

[CHANGES.md](CHANGES.md) lists every change to the two originals.

## Updates

Both programs update themselves from the [Releases](../../releases) of this repository. WinRust looks every hour and installs in the background; its
releases are signed, and anything with another signature is refused. Smooth looks every few hours and installs once nobody has touched the computer for five minutes.
If a new version of Smooth does not start, the old one comes back.

To switch it off: *Settings → About → Update by itself* for Smooth, and `"C:\Program Files\WinRust\WinRust.exe" autoupdate off` as administrator for WinRust.
Installing an original version of either program over this one undoes the changes.

## Benchmark

Everything below ran on one PC on 26 December 2026: Ryzen 9 5900X, NVMe SSD, Windows 11 build 26300, three monitors, Defender on.
"Original" is WinRust 0.8.9 without our changes, on the same PC and the same files.

| | Windows | Original | Smooth + WinRust 0.11.1 | against Windows | against the original |
|---|---:|---:|---:|---:|---:|
| Find a file by name, all of C: | 378 s | 23.6 ms | **0.44 ms** | about 860,000× | 54× |
| Open a folder window | 364 ms | 231 ms | **35 ms** | 10× | 6.6× |
| Pack 5,000 files into a ZIP | 38.7 s | 1.61 s | **0.35 s** | 110× | 4.6× |
| Unpack them again | 40.0 s | 4.11 s | **1.72 s** | 23× | 2.4× |
| Copy 5,000 small files | 45.6 s | 4.84 s | **1.75 s** | 26× | 2.8× |
| Delete 5,000 files | 2.1 s | 2.9 s | **0.80 s** | 2.7× | 3.6× |
| Copy one 1 GB file (0.10.1) | 0.34 s | 0.24 s | **0.25 s** | 1.4× | equal |
| Memory of the shell | 144 MB | not measured | **43 MB** | 3.3× less | |

The figures [WinRust itself publishes](https://github.com/HuhDept/WinRust#benchmark) come from another machine: search 45 ms, folder window 60 ms, ZIP 0.75 s,
four shell processes 46 MB. Here the same four processes take 28 MB, 8 MB of it for the folder window that waits for the next click.

<details>
<summary><b>How it was measured, and what to keep in mind</b></summary>

- **Search:** the running service was asked for `notepad` through its pipe, median of three rounds of 101 questions, 4.8 million files. Windows' side is `dir /s /b C:\*notepad*`, one run.
  This compares a finished index with reading the disk, so the factor says more about having an index than about speed. The index takes 137 MB of memory. A question with
  2.5 million hits ("a") takes 8.5 ms.
- **Folder window:** from starting the program to a visible window, median of 14 on a desktop of its own, in the glass style, in turn with Explorer and the original. It is this fast
  because the next window is already waiting. The first one after signing in, and one opened within about two seconds of another, takes some 150 ms.
- **ZIP:** `Compress-Archive` and `Expand-Archive` against the file manager's own code, 5,000 files, 171 MB, medians of 3 to 25. The files had been opened before. On files that Defender
  sees for the first time, packing takes about 2 s. Some 0.28 s of the 0.35 s are Windows opening 5,000 files.
- **Copying:** Explorer's engine (`IFileOperation`) against the file manager's, medians of 4 to 8. The original ran with normal instead of its lowest disk priority, which helps it.
- **Deleting:** for good, not into the recycle bin; Windows' side is `Remove-Item -Recurse`.
- **Memory:** private memory at rest. `explorer.exe` just started against Smooth and WinRust's bar, desktop, tray and waiting window, without the index. It grows with use on both sides.
- **Against 0.10.1:** the shell needs 9 MB less, the other figures were better then (search 0.35 ms, folder window 22 ms, unpacking 1.46 s, deleting 0.70 s).
  The PC was idle that time; now a remote session and other programs kept it up to 27% busy. Measured side by side under this load, both versions open a
  folder window equally fast. The rest was not compared side by side.

One PC and one day: orders of magnitude, not laboratory numbers.
</details>

## Build

GitHub builds every release from this source, see [the workflow](.github/workflows/build.yml). By hand, with
[Rust](https://rustup.rs) and the Visual Studio C++ build tools:

```powershell
cd smooth; cargo build --release --locked -p smooth-shell
cd ..\winrust; powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1
```

## Licences

`smooth/` is under [GPL-3.0](smooth/LICENSE), changes included. `winrust/` is under [MIT](winrust/LICENSE-MIT) or [Apache-2.0](winrust/LICENSE-APACHE),
changes included. The scripts in this folder are under MIT. The two are separate programs that talk through Windows messages and a named pipe.

## Kurz auf Deutsch

Smooth ersetzt Taskleiste, Start und Suche, WinRust den Desktop, den Dateimanager, den Taskmanager und die Einstellungen. ZIP herunterladen, entpacken,
`Install.cmd` starten, `YES` eintippen, danach ab- und wieder anmelden. `Uninstall.cmd` stellt Windows wieder her. Vorher einen
Wiederherstellungspunkt anlegen: Das Paket lief bisher nur auf einem PC.
