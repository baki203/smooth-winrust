# Changes

What is under a version here becomes the text of its release, and what the program shows before it updates. So it is written for
those who use Smooth: what they will notice, in plain words.

## 0.11.13

File manager:

- Deleting no longer takes the keyboard away. The row goes at once, and the arrows, F2 and Delete go on from the same place instead of jumping to the top.
- Files can be deleted one after the other without waiting. The progress window only shows up when something takes longer than half a second.
- Pictures no longer vanish and come back whenever a file in their folder is deleted, added or changed.
- Back and Forward bring back the chosen files too, not only the place in the list.
- A download that finishes right after a file was renamed shows up in the list.

## 0.11.12

- No more grey squares behind the round corners of programs that bring their own window backdrop.

## 0.11.11

- Round corners on the windows of other programs look the same and take far less work from the computer, above all with many windows open.

## 0.11.10

- The dialog to open files now also stands in for Windows' own in Edge, in programs that name no file types, and on a busy computer.

## 0.11.9

- WinRust comes back by itself within half a minute when another program ends it or switches off its start at sign-in.
- While music plays, the sound bars take far less work from the computer. They rest when nobody has touched it for two minutes.
- The hidden parts of WinRust and the file search wake up much less often.

## 0.11.8

- The search in the dialog to open files goes through very large folders several times faster.

## 0.11.7

- The dialog to open and save files works like the file manager now: the newest file is on top, with date, type and size, sorted by a click on a column.
- Its search shows hits while you type, from the subfolders too.
- It has your pinned folders and the drives at the left.
- It stays in front of its program. Behind it, the program seemed to hang.

## 0.11.6

- Windows of other programs open without a white flash.
- While they are sized, the thin line and the shadow rest: no gaps or square pieces at the corners.

## 0.11.5

- Windows of other programs: the round corners are clean, no square shadow behind them. They now cast a soft round shadow of their own.

## 0.11.4

- Windows of other programs: no dark square left in the round corners.
- Editor: narrower tabs, so more of them are seen.

## 0.11.3

### New

- Two arrows beside the tabs of WinRust's Notepad turn to the tabs further left and right. They are there when not all of them fit.

### Better

- With round corners on, the windows of other programs follow the pointer in step with the screen when their size is changed, and stay round while they are moved or sized.
- Programs without any frame of their own get the round corners too.

### Fixed

- Taking such a window by its edge did nothing in many programs, Claude and Discord among them.
- A window that was just opened got its round corners only after another one had been in front.
- The strip to take a window by no longer covers small close buttons in the upper corner, like Telegram's.
- Trying out the colours and styles in WinRust Settings switched the round corners of other programs off. The switch has a place of its own now: whoever had it on turns it on once more, in WinRust Settings under Personalization.

## 0.11.2

### New

- On request WinRust shows its own Save, Open and folder dialogs in other programs: WinRust Settings, Personalization. Off by default. It always asks before a file is replaced.
- Smooth speaks German, by itself when Windows does. The language can also be chosen in the settings under General. “Zahnarzt morgen um 15 Uhr” is understood as well.
- Notifications can show up as cards in the top right corner of the main screen: who has written, up to three lines, a click opens the app. Messages of one conversation share a card. They leave by themselves, wait while you point at them or are away, and never cover a full screen program. In the settings under Notifications: Where, Top right.

### Better

- WinRust's windows no longer flicker while they are resized, and their edges are easier to grab.
- Round corners for other programs leave nothing of the old corners behind, and those windows can be resized again: right at the edge one sees, all around the curve, not beside it.
- The Task Manager shows the logos of the programs in the glass look, and counts only the memory that belongs to a program alone, as Windows does.
- File manager: values are never cut in narrow windows, many tabs roll, a folder that cannot be opened says why, Back leads out of a search, everything can be reached by keyboard.
- Notepad opens long texts with umlauts in half a second instead of many, saves tabs while you type, keeps the line ends of a file and has a context menu.
- The calculator uses the decimal comma where Windows does: 3.500*2 is 7000 there.
- Quick settings open at once. Until now they waited 0.15 seconds every time for Windows to say which power mode is on.
- A new notification is shown within a moment. It used to take up to one and a half seconds.
- A large picture from the list of what you copied is got ready in the background, so nothing stands still while it is pasted.

### Fixed

- Notifications are seen once. While Smooth shows them, the banners of Windows are switched off for each program, and put back as they were when you turn that off, quit Smooth or remove it.
- A click on a notification leads to the message itself in programs like Discord, not just to their window.
- Discord and other programs send their notifications again. They ask Windows first whether notifications are welcome, and without the taskbar of Windows nobody answered. Besides, Smooth's windows covered the whole screen, so Windows took it for a full screen program and quietly switched to “alarms only”.
- An error in the background no longer switches a part of Smooth off until the next start, such as the volume or the notifications.
- Icons and the list of apps are asked for again if they got lost on the way, and nothing waits for them for ever.
- The bars that dance to the music go on when the sound moves to another device.
- The preview of an app's windows closes with the last of them, instead of staying there empty.
- Long titles of appointments no longer reach the edge of their card.
- Settings, Bar: a text was cut off, and another one was wrong for a bar at the top.

## 0.11.1

### Fixed

- Smooth no longer ends when a sound device comes or goes, for example with a headset or a remote session. This began with 0.11.0.
- After two crashes in a row it tries again a minute later, instead of staying away.
- The progress window of WinRust's file manager does not start white.

## 0.11.0

### New

- WinRust has a glass look: the blurred desktop shines through its windows, with round corners like Smooth's bar. There are 15 kinds, one takes its colours from your wallpaper. Choose it in WinRust Settings under Personalization.
- On request the windows of other programs get the same round corners and a matching title bar: WinRust Settings, Personalization. Off by default, games are left alone.
- The photo viewer has a real full screen: double click, F11 or Enter.

### Better

- Needs a good third less memory, and the small copy that looks after the taskbar three quarters less.
- Scrolling glides in WinRust's programs instead of jumping.
- The Task Manager opens in half a second and never shows a white window first.
- WinRust's windows open where you closed them, and as large as they were.
- Notepad opens with many tabs in a fraction of the time, names unsaved tabs after their first line and keeps the tabs readable.
- Windows can be resized from just outside their edge and along the round corners.

### Fixed

- The Windows key opens Smooth's Start again after the computer was very busy, instead of the one of Windows.

## 0.10.1

### Better

- Unpacking a ZIP takes less than half the time, deleting many files a quarter.
- WinRust Settings opens in half the time.

## 0.10.0

### Better

- Needs less memory. The parts that ask Windows about apps and pictures run in a second process that ends when nobody needs it.
- Notifications are only read when Windows has written a new one down.
- A file search takes less than a millisecond, and the file index takes a quarter less memory.
- A folder opens in a fraction of the time, because the next window is already waiting.
- Packing many small files into a ZIP and copying them is several times faster.

## 0.9.1

### Fixed

- Installing an update of WinRust no longer opens a window of the old Explorer.

## 0.9.0

Smooth together with WinRust, as one package. Based on Smooth 0.5.0.

### New

- Files are found through WinRust's search service, also when Windows Search is off.
- The file manager, settings, Task Manager, photo viewer, notepad and calculator of WinRust take the place of the ones of Windows
  on the bar, in Start and in every menu.
- WinRust has two new styles, Lagoon and Sakura: WinRust Settings → Personalization.
- New versions install themselves: WinRust in the background, Smooth while nobody is at the computer. Settings → About switches it off
  for Smooth.

### Better

- Without Explorer, maximised windows stop below the bar, and the space comes back by itself after a full-screen game.
- Installing a new version over a running one works without Explorer, too.

### Fixed

- Programs with an icon beside the clock no longer freeze for seconds. Smooth and WinRust could wait for each other, and every program
  that touched its icon waited with them.

## 0.5.0

### New

- Icons of programs in the background can be pinned to the bar. Choose "Pin icons" in quick settings, or go to Settings → Bar → Tray
  icons.
- With a bar on every screen, each can show only the apps that have a window there. It is "Open apps" under Settings → Bar.
- Panels can float beside the bar, so nothing on it moves when they open. Turn on "Floating panels" under Settings → Bar.
- The preview of a player has buttons for previous, pause and next, and they reach that player and no other.
- The volume of each app is one click away: the arrow next to the volume in quick settings.
- The size of the app icons on the bar can be chosen, from 16 to 32 pixels.
- A middle click can close an app instead of opening a new window. There is a switch for it under Settings → Bar.
- The disk island can show how busy the disk is instead of the free space.
- The accent can be the one of Windows. That also follows programs with moving wallpapers when they set it.
- The brightness of a screen that shows HDR can be changed.

### Better

- Search finds files on all disks when Windows is set to index them.
- New programs show up in Start within seconds, and uninstalled ones leave it.
- A click on a notification opens what it is about when the program says where that is.
- The bar steps aside for more games, not only those from Steam.
- Another tab or another page of the settings changes only what is new, and the rest no longer blinks. Changing a colour or a size no
  longer takes you back to the top of the page.
- Icons in the notification area are sharp.
- A picture of the wallpaper stands in for the glass on Windows 10, and the icons there are no longer empty boxes. Smooth is still made
  for Windows 11.

### Fixed

- SourceTree and other programs that show their progress on the taskbar no longer crash at their start.
- Menus of icons in the background stay open, and the bar no longer covers their last entries.
- Pinned profiles of Chrome and Brave have their own icon, open, and keep their windows to themselves.
- The bar comes back over maximized windows that draw their own title bar.
- Programs that dim the screen or draw on it no longer make the bar go away.
- Alt+Tab goes to the previous window even when the pointer lies over another one.
- Turning off the bar on other screens no longer crashes Smooth when the settings are open on one of them.
- A laptop beside a bigger screen has its brightness back, and a screen that cannot be dimmed no longer dims another one.
- Events made in other time zones show at the right time. Events on weekdays stay away from the weekend, and those that give their length
  have one.
- "timer 1.5h" runs for an hour and a half, not for fifteen hours.
- A screenshot flies into the pill once, not twice.
- The preview of a colour stays in sight while you pick it.

Most of this was made by people who joined in since the last version. Thank you @yanexx01, @W4L0KI, @marotherwise, @ardakrt, @till-tus,
@AetherLapse, @usopp-sama, @VitorAf0nso, @desmonub, @juminai, @MihCWats, @samu-el, @Kukzze, @yrCodem, @uqruu8, @arex6240,
@Jnyananjan, @dlndaii, @n3vzery, @electr0x0 and everyone who wrote down what went wrong!

## 0.4.1

### Fixed

- Maximized windows end where the bar begins. The space for the bar was not kept before, so it covered their edge.
- Pinned programs like Steam and Proton VPN have their icon back, and open with a click.
- Icons of programs in the background stay in the list. Some of them, Proton VPN for one, were gone after a moment.
- Windows of programs that run as administrator come back when you click them on the bar.
- Pins keep the order they have on the Windows taskbar, also when some of the programs are open already.
- Smooth no longer closes right after its start on some versions of Windows when there are a few notifications.
- The bar no longer waits for the Windows taskbar to answer. That could make it hang, most of all on older versions of Windows 11.
- Events that repeat every month show all their dates, and "the second Tuesday" or "the last working day" are understood.

### Better

- Win+B goes to the icons of programs in the background. The arrow keys move between them, and Shift+F10 or the menu key opens their
  menu.

Most of this comes from people who found the cause or sent the fix. Thank you @sakazux, @sh-ayu, @pyrosensei, @pabloescobar-reborn,
@sivasaiboggu and @MortezaFp!

## 0.4.0

### New

- Win+V opens what you copied: texts, links, colours, files, and pictures large enough to see. Type to search, and Enter puts it
  right where you were typing. What you need often can be kept for good.
- A screenshot flies into the pill and waits there for a few seconds. Drag it into a chat or a folder, or point at it for a closer
  look and draw on it. It goes away by itself and stays in the list. If you would rather not see it, there is a switch under
  *Settings → Notifications*.
- Everything in the list can be dragged out into any program.

### Better

- The bar no longer comes out over a game or a video in full screen when the pointer gets to the edge of the screen.

## 0.3.1

### Better

- A program started from Start, from search or from the bar has the keyboard at once. Before, you often had to click into it first,
  most of all with browsers.

## 0.3.0

### New

- The menu of an app in Start and in search opens the location of its file, and uninstalls it after a question. Apps from the Store
  also have a way to their settings there.
- The menu of an app on the bar opens the location of its file too.

### Better

- Menus over a panel are frosted, so that the text under them no longer shines through.

## 0.2.0

The first version to download, and the first that can replace itself with the next one.

### New

- Smooth looks for new versions. The pill says when there is one, a click shows what is new, and one more click brings it. If the
  new version does not start, the old one takes its place again.
- Windows can be moved by dragging their preview out of the bar, also to another screen.
- The agents of T3 Code can speak up in the pill when they need an answer. It is off until you switch it on under Notifications.
- Apps found by searching can be pinned to Start.

### Better

- Alt+Tab lays windows out wider than tall, so two or three of them are next to each other.
- A bar that hides comes back faster, and spreads out from where the pointer is.
- AI limits take less room: small rings on the bar, everything else after a click.
