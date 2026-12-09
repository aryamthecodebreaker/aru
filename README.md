<p align="center"><img src="src-tauri/icons/128x128.png" width="88" alt="Aru icon"></p>

<h1 align="center">Aru</h1>

<p align="center"><b>Your whole day in a notch.</b><br>
A hover notch and a quiet main window for Windows: mail, calendar, money, AI limits and music, all in one place.<br>
Free, open source, and everything stays on your PC.</p>

<p align="center">
  <a href="../../releases/latest"><b>Download for Windows</b></a> ·
  <a href="https://tryaru.app">tryaru.app</a> ·
  <a href="https://tryaru.app/assets/aru-launch.mp4?v=2">Watch the launch film</a>
</p>

<p align="center">
  <a href="https://tryaru.app/assets/aru-launch.mp4?v=2"><img src="docs/media/launch-poster.jpg" width="820" alt="Aru launch film. Click to play."></a>
  <br><sub>Click to watch the 70-second launch film.</sub>
</p>

## What is Aru?

Aru is a small Windows app that lives at the top of your screen as a pill, styled like a railway departure board. Hover it and it opens into a board that shows your day: the next meeting, unread mail across every account, money in and out, how much of your Claude and Codex limits you have left, and what's playing. Click through for a calm main window with a real inbox, a week calendar, a money view and your notes.

There's no Aru account, no server and no API keys. Aru talks straight to your mail provider with an app password, reads your calendar from its private iCal link, and keeps everything in a local SQLite file and Windows Credential Manager. No telemetry.

| | |
|---|---|
| <img src="docs/media/notch-home.jpg" alt="Notch home board"> | <img src="docs/media/notch-money.jpg" alt="Money panel in the notch"> |
| **Hover the notch.** Up next, unread mail, money and AI limits at a glance. | **Money, read from your mail.** Payouts, receipts and renewals, no spreadsheet. |
| <img src="docs/media/inbox.jpg" alt="Inbox window"> | <img src="docs/media/calendar.jpg" alt="Calendar window"> |
| **Every inbox, side by side.** Read, star, archive, with keyboard shortcuts. | **Every calendar, one week.** Work and personal, colour-coded. |
| <img src="docs/media/money.jpg" alt="Money window"> | <img src="docs/media/ai-usage.jpg" alt="AI usage window"> |
| **Money, sorted for you.** Categories you can correct, subscriptions spotted. | **Know your AI limits.** Claude and Codex five-hour and weekly windows. |

<p align="center"><img src="docs/media/panels.jpg" width="820" alt="The 24 notch panels"><br><sub>24 panels, one notch.</sub></p>

<sub>All screenshots use made-up demo data.</sub>

## What it does

**The notch** (hover the pill to open it)

- **Pill:** an amber LED ticker that rotates through what you pick: time, CPU, memory, Claude and Codex 5-hour limits, next meeting, unread mail, weather, battery and now playing. You can also replace it with your own scrolling LED message.
- **Snippets:** save a shortcut such as `;addr` and its text. Type the shortcut in any app and Aru swaps it for the text. Only the last 64 typed characters are kept, in memory only, and they're cleared whenever you switch windows. The keyboard hook only runs while snippets are on and at least one is saved.
- **Alerts:** the pill grows for a few seconds on a new track, five minutes before a meeting, when Claude Code or Codex finishes, when money comes in, when a timer ends, and for water reminders. Each one can be switched off.
- **24 panels:** Home, Now playing, Volume mixer (per app), Mail, Calendar, Money, AI usage, Clipboard history, Downloads, Quick controls (keep awake, dark mode, lock), Shelf (drop files on the notch), Image converter, Timers (Pomodoro, countdowns, stopwatch, water), System stats, Screen time, Weather, Links and web search, Emoji, Colour picker, LED message, Sounds, Scratchpad, Notes and Snippets.

**The main window**

- **Inbox:** every mail account in one list, or one account at a time. It has search, folders (Primary, Everything, Unread, Starred) and a safe reader. Keyboard: J and K to move, E to archive, S to star, U to mark unread.
- **Calendar:** a week view with all your calendars side by side. You can toggle each account, and one of them is your default.
- **Money:** income and spending read from bank alerts and receipts in your main inbox. It has categories you can correct, and spots subscriptions.
- **AI usage:** Claude and Codex limits, Claude Code activity (tokens, sessions, a 16-week heatmap, projects) and AI subscriptions found in your receipts.
- **Vaults:** add as many Obsidian vaults as you like, then browse, search, read and edit their notes in place.
- **Settings.**

Everything stays on this PC. Passwords and tokens live in Windows Credential Manager, and data sits in a local SQLite file.

## Install

Download `Aru_<version>_x64-setup.exe` from [Releases](../../releases/latest) (or [tryaru.app](https://tryaru.app)) and run it. It installs for your user only, so no admin is needed. Windows may show "Windows protected your PC" because the installer isn't code-signed yet. Click **More info**, then **Run anyway**.

Code signing: free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org) (applied for, see [Code signing policy](#code-signing-policy)).

## Connect your email (about a minute)

Aru needs no account of its own, no API keys and no server. It reads your mail over IMAP with an **app password**, and your calendar from its private iCal link. Everything stays on your PC: passwords and links sit in Windows Credential Manager, and data in a local SQLite file.

1. Type your email on the first screen.
2. Click **Get an app password**. For Gmail, that's myaccount.google.com/apppasswords (it needs 2-Step Verification on). Name it Aru, press Create and copy the code. Aru picks it up from your clipboard by itself.
3. Optional: paste your calendar's private link. In Google Calendar, go to Settings, click your calendar, then copy **Secret address in iCal format**.

This works with Gmail, Zoho, iCloud, Yahoo, Fastmail, AOL and most other IMAP mail. Outlook.com doesn't work yet, because Microsoft no longer accepts app passwords from other apps.

Prefer Google's own sign-in? Under Settings → Email accounts → Advanced, you can connect through your own Google Cloud app instead.

## Build from source

```powershell
npm install
npm run tauri dev
```

Requirements: Node 20+, Rust stable, and the Visual Studio Build Tools (Desktop C++). WebView2 is already on Windows 11.

Checks:

```powershell
npx tsc -b; npx vitest run; cargo test --manifest-path src-tauri/Cargo.toml
```

Build an installer: `npm run tauri build` (NSIS).

## How it's built

- **Rust** (`src-tauri/src`): IMAP mail and iCal calendars (`mail/`); Gmail, Calendar and OAuth for the optional Google sign-in (`google/`); the money parser (`money/`); and the AI limit readers (`usage.rs`). `claude_stats.rs` is an incremental index of Claude Code's logs. Windows integrations live in `system/`: media, audio mixer, colour picker, screen time, stats, controls and image conversion. `notch.rs` handles placement, hover hit-testing and alerts, `bg.rs` runs the background checks, and `snippets.rs` is the keyboard hook behind text snippets.
- **React** (`src`): `notch/` holds the pill, alerts, board and panels. `app/` is the main window, `ui/Led.tsx` is the dot-matrix display, and `styles/` is plain CSS with tokens in `base.css`.

Design notes: [DESIGN.md](DESIGN.md).

## Privacy

Aru has no account, no server and no telemetry. It connects only to the services you set up: your mail provider, your calendar link, and Open-Meteo for weather. Read the full [privacy policy](PRIVACY.md).

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org). Only installers built from this repository by its release workflow are signed, and each signing is approved by hand. Team roles and details are in [CODE_SIGNING.md](CODE_SIGNING.md). (Applied for; releases are not signed yet.)

## License

MIT. See [LICENSE](LICENSE).

Film music made with the FluidR3_GM soundfont (CC BY 3.0).
