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
- Has the styles Lagoon and Sakura already, taken from WinRust's development version (commit `004cd38`).
- Updates itself from this repository, with a signing key of its own. Bug reports go here, too.
- Builds with the GNU toolchain, too. New commands: `windows-search replace` and `windows-search restore`.

## Smooth

Based on [Smooth](https://github.com/fursonek/smooth) 0.5.0, commit `42bcc18a8b64`, by the Smooth contributors.

- Finds files through WinRust's search service, and through Windows Search where that is missing.
- Shows and starts WinRust's programs instead of the ones of Windows.
- Reserves the space of the bar itself when Explorer is not running.
- Passes notification-area messages on to WinRust when Explorer is not running.
- Can be installed over a running copy without Explorer.
- Updates itself from this repository, while nobody is at the computer. A version that did not start is not tried again.

Left out of the copies: the build workflows of both projects, WinRust's Scoop manifest and the sources of Smooth's film.
