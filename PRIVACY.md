# Privacy policy

Aru has no Aru account and no telemetry. Your working data is stored on this device. Connected features talk directly to their own providers; nobody behind Aru, the project or its authors, receives any of it. Below is what each feature sends, what it saves and how to turn it off.

## What stays on your computer

- Mail, calendar events, money entries, notes, clipboard history, screen time, timers and settings live in a local SQLite file in `%APPDATA%\dev.aru.app` (on a Mac, `~/Library/Application Support/dev.aru.app`). Once a day Aru copies that file next to it (`aru-copy.db`), without the clipboard history (pinned texts stay) and money entries, to go back to if a power cut damages the original. Something you delete leaves the copy within a day. A damaged file is kept as `aru-damaged.db` for 30 days.
- App passwords, calendar links and sign-in tokens live in Windows Credential Manager (on a Mac, the login Keychain; on Linux, GNOME Keyring or KWallet).
- **Clipboard history:** while it's on, Aru checks the clipboard every 0.6 seconds and keeps text you copy (up to 200 unpinned items; known app-password shapes and copies other apps mark as private are skipped). Copied passwords can still be saved. **Pause for 15 minutes** or **Off** (Clipboard panel, or Settings > Privacy) stops Aru reading the clipboard at all, link cleaning included; nothing copied during a pause is picked up later. Pinned items stay until you delete them; **Clear unpinned** removes the rest.
- **What's running (Windows):** while that panel is open, Aru reads the list of running programs with their files, signatures and commands, what starts by itself, which addresses programs are connected to, and Windows' own record of microphone and camera use. All of it is shown and then forgotten; signatures are checked without going online. Aru keeps only the names of things that start by themselves, to mark new ones, and the ones you said you know.
- **Bluetooth batteries:** Aru shows the names and battery levels your system already has for connected devices. It never searches for devices, and saves none of this.
- **Screen time:** while it's on, Aru adds up seconds per app in front, per day, and pauses after two minutes without input. Pause or turn it off on its own in Settings > Privacy or the Screen time panel; **Clear history** there deletes all of it. Timers, search and everything else work with both off.
- **Windows notifications (off until you turn them on):** Aru reads what is waiting in Windows' notification centre when something arrives, to show it on the notch. What notifications say is held in memory only, never saved and never logged. Aru keeps the names of the apps that sent one, so you can pick which may show. Turn it off in Settings > App notifications, or for every app at once in Windows Settings > Privacy & security > Notifications.
- Text snippets: the keyboard hook keeps only the last 64 typed characters, in memory, and clears them when you switch windows. It only runs while snippets are switched on. On a Mac, password boxes are never read.
- Pin on top, on a Mac: while something covers a pinned window, Aru captures that window to show a live copy on top. The pictures go straight to the screen and are never saved.
- Claude and Codex limits and sessions are read from files those tools already write on your computer (`~/.claude`, `~/.codex`). If you use T3 Code, its list of conversations and the limits it read for its agents come from `~/.t3`.
- Copilot CLI, OpenCode and Kilo sessions are read from the files those tools keep on your computer (`~/.copilot/session-state`, `~/.local/share/opencode/opencode.db`, `~/.local/share/kilo/kilo.db`): the folder, your last prompt and whether it's working. Aru only reads them, and keeps nothing.

## What Aru connects to

Every request goes straight from your computer to the service named here.

| Feature | When | Where it goes | What is sent |
|---|---|---|---|
| Mail (IMAP) | You add an account; then while Aru runs | Your mail provider, for example imap.gmail.com | Your email address and app password over TLS |
| Mail server lookup | Once, while adding an account on an unknown domain | autoconfig.thunderbird.net and cloudflare-dns.com | Only the domain after the @ |
| Calendar link | You paste an iCal link; then while Aru runs | The address in that link | A request to the link |
| Google sign-in | Only if you choose Sign in with Google | accounts.google.com, oauth2.googleapis.com, openidconnect.googleapis.com, gmail.googleapis.com, www.googleapis.com | Your sign-in, made with your own Google Cloud app; then mail and calendar requests |
| Saving a calendar event to Google | Only when you pick a Google account under **Save to** in the event editor | Google Calendar, that account | The event's title, time, place and notes. **This computer** keeps it local |
| Weather | Weather is on | api.open-meteo.com | The coordinates of the city you chose |
| News | You turned News on and added a source | Only the news sites you added (Aru ships none) | A plain request for each site's RSS or Atom feed, about every 15 minutes |
| Song lyrics | You turned lyrics on, and the Now playing panel is open | lrclib.net | The title, artist and length of what's playing, videos in a browser included, and Aru's name and version. Tracks with no artist, under 30 seconds or over 15 minutes aren't looked up. Aru keeps the last few answers in memory, never on disk |
| City search | You search for a city | geocoding-api.open-meteo.com and photon.komoot.io | What you type in the city box |
| Currency conversion | You convert a currency in the command bar | api.frankfurter.dev (fallback api.frankfurter.app) | Nothing about you: Aru downloads the day's rates table and converts on your computer |
| Updates | A minute after Aru starts, then every half hour | github.com and api.github.com (this project's releases) | A normal download request. Updates are signed and checked before they install. The Microsoft Store version never does this: it asks the Store for its own update, while nobody is at the computer |
| Share mouse and keyboard | You switch the tool on | The other computer you pair, on your own network (TCP port 47811; UDP port 47812 to find it) | Mouse moves, keys and, if you leave that on, copied text, encrypted with your pairing code. To be found, Aru also announces this computer's name to your network |
| T3 Code tasks (Cloud tasks) | You send a task, a message or ask to see the answer, with T3 Code picked | Aru hands it to T3 Code on your computer; the agent you picked sends it to its own company, on your own account | Aru runs T3 Code's own command, and keeps the same few details of your last 20 tasks on your computer |
| Coding agents: the list | On from the start; switch each agent off in Settings › Features | Nothing leaves your computer | Aru reads the agents' own local files. For Claude Code: which sessions run (`~/.claude/sessions`), the last prompt from the end of their transcripts, and the names the Claude app gave them. It never uses your sign-in, so conversations in the cloud don't show |
| Cloud tasks (Tools) | You send a task or a message | Claude Code sends it to Anthropic on your own account, with your project if it isn't on GitHub and you say yes to that | Aru runs the Claude Code on your computer and never sees your sign-in. It keeps the first line, folder, model and link of your last 20 tasks on your computer |
| Coding agents: answering Claude Code | You click **Connect Claude Code** | Nothing leaves your computer | Claude Code's hooks hand events to Aru on 127.0.0.1 only |
| Codex requests | You turn on **Approve Codex from the notch** | Nothing leaves your computer | Codex's hooks hand events to Aru on 127.0.0.1 only |
| Copilot, Antigravity, OpenCode and Kilo requests | You turn on **Approve Copilot**, **Approve Antigravity**, **Approve OpenCode** or **Approve Kilo from the notch** | Nothing leaves your computer | A hook or plugin hands requests to Aru on 127.0.0.1 only |

You can turn each one off: remove the account in Settings, switch weather off, switch News off or remove its sources, switch Song lyrics off, switch Share mouse off, or disconnect Claude Code.

## Changes Aru makes to your system

- **Start with Windows:** a startup entry and a scheduled task named "Aru start" (in the Microsoft Store version, a startup task that Windows manages). Switch this off in Settings, or in Windows' Startup apps list. On a Mac, **Open at login** adds a LaunchAgent (`~/Library/LaunchAgents/Aru.plist`), listed under System Settings > General > Login Items.
- **Connect Claude Code (only if you click it):** adds Aru's hooks and a small status-line command to Claude Code's settings (`~/.claude/settings.json`), leaving other hooks alone. It also puts a small add-on in `~/.claude/skills/aru-limits` that saves how much of your plan's limits is used and when they reset, and nothing else. Your old status line is saved and put back, and Aru's hooks and add-on are removed, when you disconnect. With hooks connected, the notch can answer Claude Code's permission prompts, questions and plans.
- **Approve Codex from the notch (only if you turn it on):** adds Aru's hooks to `~/.codex/hooks.json`, after a copy, leaving other hooks alone. Codex asks you to trust them before it runs them. Switching it off removes them.
- **Approve Copilot, OpenCode or Kilo from the notch (only if you turn it on):** adds one file of Aru's own, `~/.copilot/hooks/aru.json`, `~/.config/opencode/plugins/aru.js` or `~/.config/kilo/plugins/aru.js`. No other file is changed. Switching it off deletes it.
- **Approve Antigravity from the notch (only if you turn it on):** adds one group called `aru` to `~/.gemini/config/hooks.json`, after a copy, leaving other hooks alone. To tell what Antigravity would ask about, Aru reads the conversation's own file, the permissions in Antigravity's settings and the mode noted in its log, and keeps nothing. Switching it off removes the group.
- **Show terminal:** looks up which program an agent runs in and brings its window to the front. Aru doesn't read or type into the terminal. On a Mac, macOS asks once before Aru may pick a tab in Terminal or iTerm2.

- **Aru Judge (optional):** evaluates supported Claude Code permission prompts locally using Rust rules and filesystem metadata. No model, account, telemetry or external service is involved. Whether suggestions are on is kept in Aru's settings; Auto holds the selected session and project in memory only. Judge keeps up to 32 evaluations in memory with time, rule, verdict, reason and routing outcome. The history excludes paths, commands and prompts. Clear it in Agents or quit Aru. Files approved for Claude Code are then handled by Claude Code under its own settings.

## Uninstalling

Use **Settings > Apps > Installed apps > Aru > Uninstall**. That clears its saved sign-ins too. To remove your data as well, delete `%APPDATA%\dev.aru.app`. On a Mac, quit Aru, drag it from Applications to the Bin, and to remove your data delete `~/Library/Application Support/dev.aru.app`, `~/Library/LaunchAgents/Aru.plist` and the `dev.aru.app/…` items in Keychain Access.

The Microsoft Store version is removed the same way, and Windows deletes its data with it (sign-ins can stay in Credential Manager). Disconnect your coding agents in Settings first: Windows takes a Store app away without letting it tidy up.

## Telling us something

**Settings > Aru > Tell us** opens your browser with what you typed already filled in, plus Aru's version and the name of your system, in a Google Form that needs no account, or on GitHub. Google or GitHub gets it when that page opens; we get it only when you press send there. Reports on GitHub are public. What you typed stays in memory until Aru quits, and is never saved.

Questions: use **Tell us**, or [open an issue](https://github.com/aryamthecodebreaker/aru/issues).

## Keeping this page true

A change that adds a network destination, keeps new data or changes a system setting updates this page, the README and Settings in the same pull request.
