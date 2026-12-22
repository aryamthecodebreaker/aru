<p align="center"><img src="src-tauri/icons/128x128.png" width="88" alt="Aru icon"></p>

<h1 align="center">Aru</h1>

<p align="center"><b>Your whole day in a notch.</b><br>
Allow Claude Code and Codex commands from the top of your screen, and answer Claude's questions and plans there too.<br>
Mail, calendar, money, AI limits and music live in the same notch. Windows, Mac and Linux.<br>
Free, open source, and everything stays on your computer.</p>

<p align="center">
  <a href="https://github.com/aryamthecodebreaker/aru/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/aryamthecodebreaker/aru?label=release&color=ffb23f&labelColor=141416"></a>
  <a href="https://github.com/aryamthecodebreaker/aru/releases"><img alt="Downloads" src="https://img.shields.io/github/downloads/aryamthecodebreaker/aru/total?color=ffb23f&labelColor=141416"></a>
  <a href="https://github.com/aryamthecodebreaker/aru/stargazers"><img alt="Stars" src="https://img.shields.io/github/stars/aryamthecodebreaker/aru?style=flat&color=ffb23f&labelColor=141416"></a>
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-ececee?labelColor=141416">
  <img alt="macOS 11 and later" src="https://img.shields.io/badge/macOS-11%2B-ececee?labelColor=141416">
  <img alt="Linux" src="https://img.shields.io/badge/Linux-AppImage%20%7C%20.deb-ececee?labelColor=141416">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-ececee?labelColor=141416"></a>
  <img alt="No telemetry" src="https://img.shields.io/badge/telemetry-none-ececee?labelColor=141416">
</p>

<p align="center">
  <a href="../../releases/latest"><b>Download for Windows, Mac or Linux</b></a> ·
  <a href="https://tryaru.app">tryaru.app</a> ·
  <a href="https://tryaru.app/assets/aru-launch.mp4?v=3">Watch the launch film</a> ·
  <a href="#install">Install with one line</a>
</p>

## Your coding agents, in the notch

<p align="center"><img src="docs/media/agents.gif" width="760" alt="The notch answers a question from Claude Code, allows a Codex command and starts a Claude plan."></p>

Run Claude Code or Codex in a few terminals and stop alt-tabbing to check on them. The notch shows every live session like a departure board (**WORKING**, **NEEDS YOU**, **DONE**), the pill says `WEBSITE NEEDS YOU` when one is waiting, and with **Approve from the notch** on you can Allow or Deny a permission prompt, answer Claude's questions and start its plans without finding the terminal. When you do want the terminal, **Show terminal** brings the right one to the front (on Linux, that needs an X11 window).

It runs on your PC only: Claude Code's hooks hand each event to Aru on `127.0.0.1`, and if Aru isn't running Claude Code doesn't notice. Turn it on with **Connect Claude Code** in Settings. Codex sessions show up by themselves; turn on **Approve Codex from the notch** to Allow or Deny its requests too.

**[Aru Judge](docs/ARU_JUDGE.md)** is experimental and optional. With **Approve from the notch** enabled, open **Agents** and choose **Assisted** for local rule suggestions or **Auto** for one trusted Claude Code CLI session. Auto can approve verified project source reads and deny recognized risks. Other requests need your review. Judge starts in Manual, uses no model or external service, and is a permission helper, not a sandbox.

| Agent | On the notch | Allow or Deny there | Usage |
| --- | --- | --- | --- |
| Claude Code | Working, needs you, done | Yes | 5-hour and weekly limits, tokens, projects |
| Codex | Working, needs you, done | Yes | 5-hour and weekly limits |
| Antigravity | Working, needs you, done | | Calls and tokens |
| T3 Code, ZCode | Working, needs you, done | | |

## What is Aru?

Aru is a small app for Windows, Mac and Linux that lives at the top of your screen as a pill, styled like a railway departure board. Hover it and it opens into a board that shows your day: the next meeting, unread mail across every account, money in and out, how much of your Claude and Codex limits you have left, and what's playing. Click through for a calm main window with a real inbox, a week calendar, a money view and your notes.

There's no Aru account, no server and no API keys. Aru talks straight to your mail provider (Sign in with Google with your own key for Gmail, an app password for the rest), reads your calendar from its private iCal link, and keeps everything in a local SQLite file and your system's password store. No telemetry.

<p align="center">
  <a href="https://tryaru.app/assets/aru-launch.mp4?v=3"><img src="docs/media/launch-poster.jpg" width="820" alt="Aru launch film. Click to play."></a>
  <br><sub>Click to watch the 70-second launch film.</sub>
</p>

| | |
|---|---|
| <img src="docs/media/notch-home.jpg" alt="Notch home board"> | <img src="docs/media/notch-money.jpg" alt="Money panel in the notch"> |
| **Hover the notch.** Up next, unread mail, money and AI limits at a glance. | **Money, read from your mail.** Payouts, receipts and renewals, no spreadsheet. |
| <img src="docs/media/inbox.jpg" alt="Inbox window"> | <img src="docs/media/calendar.jpg" alt="Calendar window"> |
| **Every inbox, side by side.** Read, star, archive, with keyboard shortcuts. | **Every calendar, one week.** Work and personal, colour-coded. |
| <img src="docs/media/money.jpg" alt="Money window"> | <img src="docs/media/ai-usage.jpg" alt="AI usage window"> |
| **Money, sorted for you.** Categories you can correct, subscriptions spotted. | **Know your AI limits.** Claude and Codex five-hour and weekly windows. |

<p align="center"><img src="docs/media/panels.jpg" width="820" alt="The notch panels"><br><sub>Every panel, one notch.</sub></p>

<sub>All screenshots use made-up demo data.</sub>

## What it does

**The notch** (hover the pill to open it)

- **Pill:** an amber LED ticker that rotates through what you pick: time, CPU, memory, Claude and Codex 5-hour limits, next meeting, unread mail, weather, battery and now playing. You can also replace it with your own scrolling LED message.
- **Snippets:** save a shortcut such as `;addr` and its text. Type the shortcut in any app and Aru swaps it for the text. Only the last 64 typed characters are kept, in memory only, and they're cleared whenever you switch windows. The keyboard hook only runs while snippets are on and at least one is saved.
- **Alerts:** the pill grows for a few seconds on a new track, five minutes before a meeting, when Claude Code or Codex finishes or needs you, when money comes in, when a timer ends, and for water reminders. Each one can be switched off.
- **Command bar** (its shortcut is on the search button at the top of the board): apps, sums, timers, panels, snippets, notes, clipboard and the web in one box. It also converts as you type: `5 km to mi`, `72f`, `100 usd to inr`, `$20` (exchange rates are the European Central Bank's daily ones, saved so they work offline), and time zones: `time in tokyo`, `5pm london to ist`, `9am in sf`, `india to usa` (any country by name), and translations: `translate good morning to tamil` opens Google Translate in your browser with the text filled in (Aru has no translator of its own; the Translate tool lists 20 Indian languages first). For many places at once, open **World clock** in Tools: ten countries to start, type any country or city to add it, type a time (or drag) to see it everywhere, click a clock to convert from there. Type `join` to jump into a call that's on now or starts within 15 minutes. Other things to type: `lock`, `dark mode`, `keep awake`, `tea 5m`, `15% of 80`, `:fire`, `note buy milk`, `what font`, `colour picker`, `gmail` (add your email), `yt lofi`. The empty box shows one example at a time.
- **Join calls in one click:** when a meeting with a Meet, Zoom, Teams, Webex or Jitsi link is on or 15 minutes away, Home shows a Join button, and hovering the meeting alert opens your calendar.
- **Agents:** every live Claude Code and Codex session, what it's doing, which one needs you, Allow / Deny for Claude Code and Codex, answers to Claude's questions and plans, and a button that shows the right terminal.
- **27 panels:** Home, News (off until you turn it on and add your own sources; only breaking or cool stories pop up, family friendly only), Agents, Now playing, Volume mixer (per app), Mail, Calendar, Money, AI usage, Clipboard history, Downloads, Quick controls (keep awake, dark mode, lock), Shelf (drop files on the notch), Image converter, Timers (Pomodoro, countdowns, stopwatch, water), System (stats plus a task manager: processes, End task, startup apps), Screen time, Weather, Links and web search (open any link in a chosen Chrome profile or Incognito), Emoji, Colour picker, Font finder (hover any text to see and copy its font), LED message, Sounds, Scratchpad, Notes and Snippets.

**The main window**

- **Inbox:** every mail account in one list, or one account at a time. It has search, folders (Primary, Everything, Unread, Starred) and a safe reader. Keyboard: J and K to move, E to archive, S to star, U to mark unread.
- **Calendar:** a week view with all your calendars side by side. You can toggle each account, and one of them is your default. Add your own events (with a meeting link and repeats) and they stay on your computer.
- **Money:** income and spending read from bank alerts and receipts in your main inbox. It has categories you can correct, and spots subscriptions.
- **AI usage:** Claude and Codex limits, Claude Code activity (tokens, sessions, a 16-week heatmap, projects) and AI subscriptions found in your receipts.
- **Vaults:** add as many Obsidian vaults as you like, then browse, search, read and edit their notes in place.
- **Settings.**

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

## Install

The quickest way, with no security warnings, is one line. It downloads the latest release from GitHub, checks its SHA-256, installs Aru for your user only (no admin) and opens it. Read the scripts first if you like: [install.sh](https://tryaru.app/install.sh), [install.ps1](https://tryaru.app/install.ps1).

```sh
# Mac or Linux (Terminal)
curl -fsSL https://tryaru.app/install.sh | bash
```

```powershell
# Windows (PowerShell)
irm https://tryaru.app/install.ps1 | iex
```

### Windows

Or download `Aru_<version>_x64-setup.exe` from [Releases](../../releases/latest) (or [tryaru.app](https://tryaru.app)) and run it. It installs for your user only, so no admin is needed. Windows may show "Windows protected your PC" because the installer isn't code-signed yet. Click **More info**, then **Run anyway**.

### Mac

Aru runs on macOS 11 Big Sur or later, on Apple silicon and Intel Macs. The one-line install above is easiest. Or download `Aru_<version>_universal.dmg` from [Releases](../../releases/latest), open it and drag Aru into Applications.

Aru isn't notarised by Apple (that needs a paid Apple Developer ID), so the first time you open it macOS says it can't check it for malicious software. To open it anyway:

1. Open Aru once from Applications and close the warning.
2. Open **System Settings → Privacy & Security**, scroll down to the message about Aru and click **Open Anyway**, then confirm. (On macOS 14 and earlier you can instead right-click Aru in Applications and choose **Open**.)

Or, in Terminal: `xattr -dr com.apple.quarantine /Applications/Aru.app`

You only do this once; updates install by themselves. Closing the window, Cmd+Q or Quit in the Dock only hides Aru's window: the notch keeps running. To stop Aru completely, choose **Quit Aru** from its menu bar icon. On a Mac the pill sits in the menu bar, beside the camera notch if your Mac has one. Aru also shows a menu bar icon, and a Dock icon only while its window is open. The first time Aru reads what's playing, changes dark mode or volume, macOS asks whether Aru may control Spotify, Music or System Events.

What's different on a Mac: Now playing follows Spotify and Apple Music (macOS doesn't share other apps' media), the Volume panel has no per-app list (macOS has one volume for all apps), the colour picker uses macOS's own magnifier, Lock sleeps the display, and Snippets aren't available yet. Passwords live in the login Keychain.

### Linux

Aru runs on 64-bit Linux with GNOME, KDE Plasma, Xfce, Cinnamon and other desktops that have a compositor (all the usual ones do), on X11 or Wayland. The one-line install above puts the AppImage in `~/.local/bin` and adds Aru to your app menu. Or download from [Releases](../../releases/latest):

- **Ubuntu, Debian, Mint, Pop!_OS:** `Aru_<version>_amd64.deb`, then `sudo apt install ./Aru_<version>_amd64.deb`.
- **Anything else (Fedora, Arch, openSUSE...):** `Aru_<version>_amd64.AppImage`, then `chmod +x Aru_*.AppImage` and run it. Some distributions need `libfuse2` (or `fuse2`) for AppImages.

Updates install by themselves: the AppImage replaces itself while you're away; the .deb asks for your password when you click **Update** on the notch.

What's different on Linux:

- **Wayland:** Aru runs through XWayland (on by default in GNOME and KDE), because Wayland doesn't let apps place their own windows or follow the pointer. On GNOME, Aru adds its command bar shortcut to Settings → Keyboard → Custom Shortcuts so it works in every app. Elsewhere you can bind any key to `aru --command-bar` (or the AppImage's path with `--command-bar`).
- **Now playing** follows every player that shows in your desktop's media controls (Spotify, Firefox, Chrome, VLC, Rhythmbox...). **Volume** works with PipeWire or PulseAudio and has a per-app list.
- **Passwords** live in your keyring (GNOME Keyring or KWallet), unlocked when you log in.
- **Startup apps** lists and switches your XDG autostart entries. **Screen time** reads the window in front (X11 apps only on Wayland, where GNOME also reports idle time).
- **Not on Linux yet:** the colour picker, font finder, Snippets and 20 of the 33 tools (the ones that hook into Windows or macOS). They're left out of the Tools panel rather than shown greyed out.

Code signing: free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org) (applied for, see [Code signing policy](#code-signing-policy)).

## Connect your email (about a minute)

Aru needs no account of its own, no API keys and no server. Gmail connects with **Sign in with Google** through a free Google key you make yourself (Aru walks you through it), and other mail over IMAP with an **app password**. Calendars come from their private iCal link. Events you add in Aru stay on your computer unless you pick a Google account under **Save to**, which saves that event to that Google Calendar. Everything else stays on your computer: passwords and links sit in Windows Credential Manager, the macOS Keychain or your Linux keyring, and data in a local SQLite file.

The last stop of the first-run tour does this for you, or find it later in Settings → Email accounts.

1. Type your email.
2. **Gmail:** Aru shows six short steps to make your own free Google key (a Google Cloud project with Gmail and Calendar turned on, and you added as a test user). When you download the key, Aru finds it in your Downloads folder and signs you in with Google. Prefer an app password? Choose **Other way** (it needs 2-Step Verification on).
   **Other mail:** click **Get an app password**, create one named Aru and copy it. Aru picks it up from your clipboard and connects by itself.
3. Calendar: click **Open my calendar settings**, which opens the right page in Google Calendar, and copy **Secret address in iCal format**. Aru picks that up from your clipboard too. On iCloud, share your calendar as a public calendar and copy its link. You can skip this step.

This works with Gmail, Zoho, iCloud, Yahoo, Fastmail, AOL and most other IMAP mail. Outlook.com doesn't work yet, because Microsoft no longer accepts app passwords from other apps.

## Build from source

```powershell
npm install
npm run tauri dev
```

Requirements: Node 20+, Rust stable, and on Windows the Visual Studio Build Tools (Desktop C++) (WebView2 is already on Windows 11), on a Mac the Xcode Command Line Tools (`xcode-select --install`), or on Linux (Ubuntu/Debian names) `sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev libdbus-1-dev`.

Checks:

```powershell
npx tsc -b; npx vitest run; cargo test --manifest-path src-tauri/Cargo.toml
```

Build an installer: `npm run tauri build` (NSIS on Windows). On a Mac: `npm run tauri build -- --target universal-apple-darwin --bundles app,dmg` (needs `rustup target add aarch64-apple-darwin x86_64-apple-darwin`). On Linux: `npm run tauri build -- --bundles appimage,deb`.

**No Windows PC or Rust?** `npm run demo` runs the real interface in your browser against made-up data (`dev/demo/mock.ts`). Open `/dev/demo/?w=notch` for the notch. It's the fastest way to work on panels and styles. See [CONTRIBUTING.md](CONTRIBUTING.md).

## How it's built

- **Rust** (`src-tauri/src`): IMAP mail and iCal calendars (`mail/`); Gmail, Calendar and OAuth for the optional Google sign-in (`google/`); the money parser (`money/`); the AI limit readers (`usage.rs`), and the Claude Code bridge behind the Agents panel (`agents.rs`). `claude_stats.rs` is an incremental index of Claude Code's logs. Windows integrations live in `system/`: media, audio mixer, colour picker, screen time, stats, controls and image conversion. `notch.rs` handles placement, hover hit-testing and alerts, `bg.rs` runs the background checks, and `snippets.rs` is the keyboard hook behind text snippets.
- **React** (`src`): `notch/` holds the pill, alerts, board and panels. `app/` is the main window, `ui/Led.tsx` is the dot-matrix display, and `styles/` is plain CSS with tokens in `base.css`.

Design notes: [DESIGN.md](DESIGN.md).

## Privacy

Aru has no account, no server and no telemetry. Remote images in email stay blocked until you ask, so senders can't tell when you read them. Connected features talk straight to their own providers: your mail provider and calendar link, Google if you sign in with it, Open-Meteo and Photon for weather and city search, Frankfurter for currency rates, the news sites you add yourself if you turn News on, and GitHub for updates. Clipboard history and screen time can each be paused for 15 minutes or switched off. The [privacy policy](PRIVACY.md) lists what each feature sends, when, and how to turn it off.

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org). Only installers built from this repository by its release workflow are signed, and each signing is approved by hand. Team roles and details are in [CODE_SIGNING.md](CODE_SIGNING.md). (Applied for; releases are not signed yet.)

## License

MIT. See [LICENSE](LICENSE).

Film music made with the FluidR3_GM soundfont (CC BY 3.0).
