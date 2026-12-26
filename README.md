# Smooth + WinRust

Two Rust projects as one package: [Smooth](https://github.com/fursonek/smooth) is the taskbar, Start and search,
[WinRust](https://github.com/HuhDept/WinRust) is the desktop, file manager, Task Manager and settings. Both are changed so that they work
together without `explorer.exe` as the shell.

This is an unofficial combination. The authors of Smooth and WinRust did not make it and do not support it. Please report problems
[here](../../issues), not to them.

![Measured against Windows: search, copying, ZIP, folder windows, memory](docs/comparison.png)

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

## How it was measured

One PC (Ryzen 9 5900X, three monitors), one evening: orders of magnitude, not laboratory numbers. The search row compares a finished index with
`dir /s`, which reads the disk. The index takes about 165 MB of memory, not included in the memory row. Copying one big file is about as fast as in Windows.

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
