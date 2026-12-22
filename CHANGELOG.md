# Changelog

Notable changes are summarized here. See the linked release notes for details.

## [Unreleased]

- **Setting up Aru takes less reading.** The tour is five short steps instead of seven and ends with three things you can switch on right there: a timer, your email, Claude Code. New installs start with thirteen icons in the dock instead of every panel; Apps still shows them all, and your own dock stays as it is.
- **The command bar shortcut works on Macs again.** Option+Space did nothing because macOS lets an app listen for shortcuts only once, and the screen tools asked first. All of Aru's shortcuts now share one listener, so the window layout shortcuts work too.
- **Tooltips look like Aru and stay out of the way.** They no longer cover the button below or, on Linux, take its click.
- Empty panels have a button that does the next thing. Mail and Money open the email setup itself, Calendar lets you add an event without an account, Weather suggests cities near you, and AI usage explains itself instead of showing zeros.
- **On Linux, you can type in the notch again.** Clicking a text box in the board now gives it the keyboard. On every system, the app you came from gets the keyboard back when the board closes, so you can carry on typing there.
- **Money reads bank alerts.** Emails about UPI payments, money received and card payments from HDFC Bank, ICICI Bank (cards) and Axis Bank now show up in Money. A new inbox is read right away, and Aru goes through the past year once more to add what it missed.
- Emails with a wide fixed layout shrink to fit instead of being cut off, the sender's name isn't shown twice, and yesterday's mail shows its time.
- **Vault notes work when you read them.** Links to other notes (`[[Note]]`) open them, tick boxes can be ticked, and the properties block at the top is left out.
- A link in a Markdown file opened in Quick look opens in your browser instead of replacing the notch.
- When your keyring is locked, Mail says so and keeps the account. Before, an email account asked for a Google client ID, and a Google account was signed out for good.
- On Linux, Aru no longer takes the shortcuts of screen tools that don't run there.
- Home shows today's money in your own currency on a day without any, and leads with what you spent when nothing came in.
- **The command bar understands more of what you type.** "timer 10", "set a timer for half an hour", "5'11 in cm", "150 lbs kg", "usd inr" and "what is 15% of 80" all work, and the bottom line says what Enter will do.
- Aru no longer says Outlook mail works (Microsoft doesn't allow it), and the shortcut cheat sheet shows the command bar shortcut you really have.
- Emoji your system can't draw are left out instead of showing an empty box.

## [0.3.18](docs/releases/v0.3.18.md)

- **Every tool in Tools is nicer to look at and quicker to use.** Tools sit in groups, tiles show what's switched on, arrow keys, Enter and Esc work, more tools fit without scrolling, and many keep what you typed when the notch closes.
- Bulk rename shows its Rename button and highlights each change, the screen ruler copies the size of a box you drag, monitor brightness follows the slider while you drag it, and Paste as shows the result next to your text.
- **Mail in the notch opens at once.** The newest unread mail loads quietly in the background, so the list is there when you open it. It also downloads faster (six messages an account instead of 25, all over one connection), and Home shows who wrote last.
- **Every notch panel is a little better.** Highlights: Pause answers the click straight away, volume sliders no longer jump while you drag, deleted notes, snippets and cleared text can be undone, agents that need you come first, timers show how much is left, all panels fit on the Apps page without scrolling, and Links remembers your search engine.
- **A short stall no longer empties the notch.** When Aru's main thread pauses, a healthy notch page isn't reloaded any more, so it keeps the mail it had loaded. The log says which panel was open.
- **The main window feels quicker.** Inbox, Calendar and AI usage show what they last loaded straight away and refresh behind it. Switch sections with Ctrl+1 to Ctrl+6 (⌘ on Mac).
- Inbox groups mail by day, sizes each message to its content and puts a message back if a change is refused. Calendar shows event times and lengths more clearly and keeps your draft when you click outside it.
- Money groups purchases by day and shows monthly subscriptions per currency. Notes reopens the last note you had open.
- Settings has a list of sections to jump to, setup and email sign-in steps are clearer, and the command bar opens with suggestions and hides unrelated matches.
- **Updates recover by themselves.** If an update can't install, Aru keeps running and the version button on the notch offers a new download. Failed checks stay visible with the reason, and an old "available" notice clears once you're up to date.
- If your settings can't be read when Aru starts, it keeps trying instead of showing the defaults until a restart.

## [0.3.17](docs/releases/v0.3.17.md)

- **Clicking an email or "Open" in the notch no longer jams Aru on Windows.** Opening the main window from the notch could leave both stuck until Aru was restarted.

## [0.3.16](docs/releases/v0.3.16.md)

- **Tools look right again.** A broken stylesheet rule had stripped the layout from Window layouts, App sets, Key remapper, Share mouse, Command helper, Monitor controls, Window hopper, Hosts file, Registry viewer and Environment variables.
- **Command helper never wipes a PowerShell or zsh profile it can't read.** UTF-16 profiles keep their text and format; other encodings are left alone with a message.
- AI usage reads long Claude Code logs one line at a time instead of loading them whole, and keeps counting after a log is shortened. Aru Judge catches `rm -vr` and similar.
- **Money reads more currencies.** Euro amounts with a decimal comma or the sign after the number (`12,50 €`) are read correctly, and Canadian, Australian, New Zealand, Hong Kong and Singapore dollars are no longer counted as US dollars.
- Outlook calendars show events at the right time for eleven common time zones.
- Typing a new search in the command bar no longer blocks Enter, Hosts file lets you type several names in one entry, and deleting a key remap no longer changes the one you're editing.
- If Aru's main thread freezes, it now always ends and restarts itself after 60 seconds.
- When Aru's main thread stalls, the log now says what Windows had it waiting for and when it came back. Raising the notch no longer waits on a stalled main thread.

## [0.3.15](docs/releases/v0.3.15.md)

- **Forty-four small fixes, almost all from contributors.** No new features. Safer update version checks, stricter dates and times in My events and Calendar, more accurate mail and subscription reading, edge cases fixed across the tools, and the notch now clears its timers and late answers when panels close.

## [0.3.14](docs/releases/v0.3.14.md)

- **Settings, Features: switch off what you don't use.** Every tracker (clipboard history, screen time, now playing, money from mail, AI usage, each coding agent app), panel and tool has its own switch. Everything starts on, and your choices survive restarts and updates.
- **Agents shows Antigravity, T3 Code and ZCode.** Their sessions appear on the board next to Claude Code and Codex: working, waiting on you, done. Aru reads each app's own files on this PC; answer their requests in the app itself.
- **Colour wave shows beside Numa.** With the notch docked next to Numa, the wave layer shrank to zero width and never showed. It now fills the notch wherever it sits.

## [0.3.13](docs/releases/v0.3.13.md)

- **Allow from the notch works with the Claude desktop app.** Requests from Claude Code in the desktop app now get Allow and Deny on the notch like terminal ones (the first answer, notch or app, applies).
- **Colour wave shows on the closed pill.** The rivers were too faint and still there; they're wider, brighter and drift slowly.

## [0.3.12](docs/releases/v0.3.12.md)

- **Open on click** and **Colour wave**: two new switches on the notch's Home panel and in Settings, both off by default. Click mode keeps the board open until you click outside it; the colour wave runs rivers of colour round the inside of the notch's rim.
- The notch keeps opening on a busy PC: a slow page is no longer reloaded over and over. Missing readings show a grey `--` instead of `NaN`, large counts reach trillions, and initials skip email addresses.

## [0.3.11](docs/releases/v0.3.11.md)

- Scratchpad, LED message, Notes and Snippets handle failed saves more carefully. Editing the process search no longer sends Delete to a selected program.
- Improved search across the tool grid and command bar, keyboard navigation, countdown validation, sound fade settings and feedback on failed reads and actions. Aru Judge remains **Experimental**.

## [0.3.10](docs/releases/v0.3.10.md)

- The hourly forecast follows your system’s 12- or 24-hour format and preserves the forecast location’s time across daylight-saving changes. Thanks to [jay23606](https://github.com/aryamthecodebreaker/aru/pull/151).
- **Aru Judge (Experimental)** is now included in the regular app. It starts in Manual mode. Assisted and session-specific Auto are opt-in.

## [0.3.10-experimental.1](docs/releases/v0.3.10-experimental.1.md)

- Experimental Aru Judge adds local Claude Code permission recommendations and opt-in automation for one selected session. Manual remains the default. Codex stays read-only.

## [0.3.9](docs/releases/v0.3.9.md)

- After the board closed, its whole area stayed hoverable and clickable on some PCs: the notch opened by itself there, swallowed clicks and couldn't be dragged. Closing now always shrinks the area back to the pill, and a notch page that stops answering reloads itself.
- aru.log notes why the board opened each time.

## [0.3.8](docs/releases/v0.3.8.md)

- If Aru's main thread stops responding (seen after waking from sleep), it logs it, saves a small dump in `diag\` and restarts itself within a minute.
- Now playing keeps one Windows media session manager instead of making one every second (leaked ~200 MB a day while media played), reads cover art once per track and sends the notch only real changes.
- Clicking an account that can't sync on the notch signs it in again.

## [0.3.7](docs/releases/v0.3.7.md)

- The notch opens on hover only when the pointer stops on it, not when it passes over or an alert drops down under it, and it doesn't bounce open right after closing.
- The board never stays open by itself: it folds away if it opens while the pointer is elsewhere.
- The pill stays draggable when another always-on-top app covers it.
- Google sign-in with a box left unticked now says so and asks you to tick every box, instead of showing "Can't sync".

## [0.3.6](docs/releases/v0.3.6.md)

- Timers ring when they end: a soft bell (or marimba, beeps, a gentle chord, or off) made by Aru itself, for 3 seconds (or 10 or 30, until you look at the notch) while the notch swings and glows. Change the sound, volume, ring length and flash in Settings, Timers, or click Sound on the notch's Timers panel.
- AI usage: Claude Code limits now arrive on Windows PCs where `bash` is WSL's, Codex limits are no longer hidden by its helper sessions, and Google Antigravity activity (calls and tokens from its own files) is shown.

- World clock tool, countries in the command bar's time answers, and Translate (opens Google Translate in your browser).
- Allow on the notch says so if Claude didn't get the answer.
- Lighter while idle on Windows: Aru hands unused memory back when the notch is untouched.
- A watchdog that waits for free memory before restarting Aru, and an hourly health line in aru.log.

## [0.3.5](docs/releases/v0.3.5.md)

- News shows each story once, even when a feed repeats it, and opens story links exactly as the feed gives them.

## [0.3.4](docs/releases/v0.3.4.md)

- Add an opt-in News panel: you add your own RSS or Atom sources, and only breaking or notable stories pop up on the notch.

## [0.3.3](docs/releases/v0.3.3.md)

- Add Linux AppImage and Debian packages and Linux updates.

## [0.3.2](docs/releases/v0.3.2.md)

- Keep the expanded notch inside the display and restore styling for the new tools.

## [0.3.1](docs/releases/v0.3.1.md)

- Show "Mail unavailable" instead of "All read" when mail can't be checked, and count every purchase in today's spending.
- Keep coding-agent requests visible and show the full command before Allow.
- Add privacy controls to pause clipboard history and screen time, and make `aru --diagnose` safe to share.

## [0.3.0](docs/releases/v0.3.0.md)

- Add the Tools panel with 31 power tools, including text grab, Paste as, screen ruler, mouse helpers, file tools, window layouts and a key remapper.

## [0.2.13](docs/releases/v0.2.13.md)

- Show an upcoming call separately from the active meeting, and say so when Google signs you out.
- Fix daylight-saving weeks and holidays shown as "Up next".

## [0.2.12](docs/releases/v0.2.12.md)

- Show example commands in an empty command bar, and run `dark mode` and `keep awake` straight away.

## [0.2.11](docs/releases/v0.2.11.md)

- Add a step-by-step email setup guide, saving events to Google Calendar, and the newest unread mail in the notch.

[Older releases](https://github.com/aryamthecodebreaker/aru/releases).
