# Changes to the originals

Changed on 26 December 2026 by [baki203](https://github.com/baki203).

## WinRust

Based on [WinRust](https://github.com/HuhDept/WinRust) 0.8.9, commit `6f872c92133b`, by Lemxy and contributors.

- Draws no taskbar where Smooth is installed. The process stays for the tray, the task band, window snapping, screenshots and Win+R, X, . and Tab.
- Leaves Win, Win+1 to 9, Win+A, B, Q, S and V, Alt+Tab and the volume keys to Smooth.
- Passes notification-area icons on from Smooth.
- Ends Explorer processes that stay behind without a window.
- Gives the desktop's picture back after 20 seconds of rest, about 45 MB on three monitors.
- Copies files with normal instead of background disk priority.
- Searches its file index with a filter over pairs of letters and AVX2, and keeps each name only once: faster answers, less memory.
- Packs and copies many small files with fewer calls to Windows for each file.
- Unpacks ZIP files and deletes folders on several threads. Deleting no longer runs with background disk priority.
- Settings opens without asking for the power mode first, which took half of its start.
- Keeps the next folder window ready, hidden and empty. `RX_STANDBY=0` in the environment switches that off.
- Has a glass style with 15 kinds, one of them in the colours of the wallpaper, for all its windows, menus and dialogs. Off by default: round corners and a light edge for the windows of other programs. Games are left alone.
- Glides when it scrolls, at the rate of the screen, and paints only the part that came into view.
- Remembers where each window was closed and how large it was.
- Notepad reads the text of a restored tab when it is shown. The tabs keep a readable width, turn with the wheel and are listed in a menu.
- The photo viewer has a full screen without title and bars.
- The Task Manager shows its first picture before the slow counters are asked.
- Gives back the memory that idle parts of Windows' old shell hold.
- Has the styles Lagoon and Sakura already, taken from WinRust's development version (commit `004cd38`).
- Updates itself from this repository, with a signing key of its own. Bug reports go here, too.
- Builds with the GNU toolchain, too. New commands: `windows-search replace` and `windows-search restore`.

## Smooth

Based on [Smooth](https://github.com/fursonek/smooth) 0.5.0, commit `42bcc18a8b64`, by the Smooth contributors.

- Finds files through WinRust's search service, and through Windows Search where that is missing.
- Shows and starts WinRust's programs instead of the ones of Windows.
- Reserves the space of the bar itself when Explorer is not running.
- Passes notification-area messages on to WinRust when Explorer is not running.
- Asks Windows about apps and pictures in a second process that ends when it is not needed, and keeps pictures packed while nothing is painted.
- Can be installed over a running copy without Explorer.
- Updates itself from this repository, while nobody is at the computer. A version that did not start is not tried again.

Left out of the copies: the build workflows of both projects, WinRust's Scoop manifest and the sources of Smooth's film.
