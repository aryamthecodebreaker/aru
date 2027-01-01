# Everything Aru does

**The notch** (hover the pill to open it)

- **Pill:** an amber LED ticker that rotates through what you pick: time, CPU, memory, Claude and Codex 5-hour limits, next meeting, unread mail, weather, battery and now playing. You can also replace it with your own scrolling LED message. Between the readings, Dot comes by: a tiny cat made of the same lights that does something to fit the moment, then holds still. It paws at the screen when an agent needs you, celebrates when one finishes and sleeps when they all rest. **Show in the terminal** also puts it above the prompt in Claude Code (2.1.287 or later). Settings > Dot changes its name, animal, colour, pace, visits and moments, or lets you draw your own.
- **Two screens:** drag the pill onto any screen, pick one in Settings, or let it follow your mouse. When its screen is unplugged it waits on the main one and goes back when that screen returns.
- **Screen sharing:** people you share your screen with can see Aru unless you hide it. Turn on **Hide in screen sharing** on Home, in Settings › Privacy or from the command bar. (Windows 10 version 2004 and later, and macOS before 15. Newer macOS versions show every window.)
- **Snippets:** save a shortcut such as `;addr` and its text. Type the shortcut in any app and Aru swaps it for the text. Only the last 64 typed characters are kept, in memory only, and they're cleared whenever you switch windows. The keyboard hook only runs while snippets are on and at least one is saved. On Windows and Mac; a Mac asks for Accessibility access first, and password boxes are never read there.
- **Alerts:** the pill grows for a few seconds on a new track, five minutes before a meeting, when a coding agent finishes or needs you, when money comes in, when a timer ends, for water reminders, and when a Bluetooth device connects (with its battery level) or runs low. Changing the volume or a laptop's screen brightness shows the new level on the pill for a moment, without growing it (macOS doesn't report screen brightness). Each one can be switched off.
- **Command bar** (its shortcut is on the search button at the top of the board): apps, sums, timers, panels, snippets, notes, clipboard and the web in one box. Sums go well past a pocket calculator: `2(3+4)`, `2e3+1`, `5!`, `7 mod 2`, `3 squared`, `100 choose 2`, `sqrt 16`, `log(8, 2)`, `max(3, 5)`, `sin(30 deg)` (angles are in radians unless you say `deg`), `asin(1) in degrees`; one with no answer, such as `1/0`, says why. It also converts as you type: `5 km to mi`, `72f`, `100 usd to inr`, `$20` (exchange rates are the European Central Bank's daily ones, saved so they work offline), and time zones: `time in tokyo`, `5pm london to ist`, `9am in sf`, `india to usa` (any country by name), and translations: `translate good morning to tamil` opens Google Translate in your browser with the text filled in (Aru has no translator of its own; the Translate tool lists 20 Indian languages first). For many places at once, open **World clock** in Tools: ten countries to start, type any country or city to add it, type a time (or drag) to see it everywhere, click a clock to convert from there. Type `join` to jump into a call that's on now or starts within 15 minutes. Other things to type: `lock`, `dark mode`, `keep awake`, `tea 5m`, `15% of 80`, `:fire`, `note buy milk`, `what font`, `colour picker`, `gmail` (add your email), `yt lofi`. The empty box shows one example at a time.
- **Join calls in one click:** when a meeting with a Meet, Zoom, Teams, Webex or Jitsi link is on or 15 minutes away, Home shows a Join button, and hovering the meeting alert opens your calendar.
- **Agents:** every live Claude Code, Codex, GitHub Copilot CLI, OpenCode, Kilo Code, Antigravity, T3 Code and ZCode session, what it's doing, which one needs you, Allow / Deny for Claude Code, Codex, Copilot CLI, Antigravity, OpenCode and Kilo Code, Always allow for Claude Code (it shows what that covers first), answers to Claude's questions and plans, and a button that shows the right terminal. Only what runs on your computer: conversations in the cloud don't show.
- **App notifications** (Windows 11, up to date; off until you turn it on): when an app like WhatsApp or Discord sends you a notification, see it on the notch too. Point at the notch to read the ones you missed, grouped by app; click one to open its app, or clear it. You pick which apps show, and Windows' own notices (battery, storage) stay hidden unless you pick them. Several at once take turns. It stays quiet while Do not disturb is on; in full screen it waits, then shows what came in. Windows still shows its own pop-ups; you can turn those off per app in Windows Settings > System > Notifications.
- **The row along the bottom** holds the panels you open most. Point at **More** for the others, one click each. Drag icons along the row, into More or out of it, or pin and unpin them from **Apps**.
- **32 panels:** Home, News (off until you turn it on and add your own sources; only breaking or cool stories pop up, family friendly only), App notifications (Windows), Agents, Cloud tasks (give Claude Code a task that keeps going with your computer off), Now playing (with lyrics that follow the song, if you turn them on), Volume mixer (per app), Mail, Calendar, Money, AI usage, Clipboard history, Downloads, Quick controls (keep awake, dark mode, lock), Shelf (drop files on the notch), Image converter, Timers (Pomodoro with your own focus and break lengths, countdowns, stopwatch, water), System (stats, Bluetooth batteries, plus a task manager: processes, End task, Restart (closes a program properly, asks first if it may have unsaved work, clears a web-based app's cache and opens it again), startup apps), What's running (Windows: who made each program, what starts by itself, what uses the mic, camera or internet, and anything worth a look; it isn't an antivirus), Screen time, Day ticket (your day as a train ticket, to save and share), Weather, Links and web search (open any link in a chosen Chrome profile or Incognito), Emoji, Colour picker, Font finder (hover any text to see and copy its font), Tools (35 small power tools on Windows, fewer on Mac and Linux), LED message, Sounds, Scratchpad, Notes and Snippets.

**The main window**

- **Inbox:** every mail account in one list, or one account at a time. It has search, folders (Primary, Everything, Unread, Starred) and a safe reader. Keyboard: J and K to move, E to archive, S to star, U to mark unread.
- **Calendar:** a week view with all your calendars side by side. You can toggle each account, and one of them is your default. Add your own events (with a meeting link and repeats, yearly for birthdays) and they stay on your computer. The button beside **New event** saves them as an .ics file for another calendar app.
- **Money:** income and spending read from bank alerts and receipts in your main inbox. It has categories you can correct, and spots subscriptions.
- **AI usage:** Claude and Codex limits, Claude Code activity (tokens, sessions, a 16-week heatmap, projects) and AI subscriptions found in your receipts. Activity counts what is saved on your computer, not conversations in the cloud.
- **Vaults:** add as many Obsidian vaults as you like, then browse, search, read and edit their notes in place.
- **Settings.** Under **Look**, pick the font (your system's, Geist, Figtree or Atkinson) and the icons (Aru's own, thin, bold or solid) of the notch and this window.

Everything stays on your computer. Passwords and tokens live in Windows Credential Manager (or the macOS Keychain), and data sits in a local SQLite file.

## Keyboard shortcuts

| Action | Windows | macOS |
| --- | --- | --- |
| Open the command bar (default, configurable) | Alt+Space | Option+Space |
| Inbox: move to the next or previous message | J / K or ↓ / ↑ | J / K or ↓ / ↑ |
| Inbox: archive, toggle star, mark unread or move to Trash | E, S, U, # | E, S, U, # |
| Calendar: previous week, next week, jump to today | ←, →, T | ←, →, T |
| Resize the notch while hovering over it | Ctrl+scroll or Alt+scroll | Pinch on the trackpad |
| Save a note or snippet from its editor | Ctrl+Enter | Cmd+Enter |
| Place a window in a layout zone | Ctrl+Alt+Win+1–9 | Ctrl+Option+Cmd+1–9 |
| Move a window between zones | Ctrl+Alt+Win+← / → | Ctrl+Option+Cmd+← / → |
| Cycle through windows of the current app | Alt + backtick | — |
| Drop a window into a layout zone | Shift + drag | — |
| Find shortcuts for a tool or app | Open **Shortcut cheat sheet** in the notch | Open **Shortcut cheat sheet** in the notch |

Inbox and calendar keys apply while their panels are open and you're outside a text field.
