<p align="center"><img src="src-tauri/icons/128x128.png" width="88" alt="Aru icon"></p>

<h1 align="center">Aru</h1>

<p align="center"><b>Aru is a free, open source notch app for Windows, macOS and Linux.</b><br>
It shows your calendar, mail, weather and music at the top of your screen, like a Dynamic Island<br>
for your desktop, and tells you when Claude Code or Codex needs you. Your data stays on your computer. MIT license.</p>

<p align="center">English · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center">
  <a href="https://github.com/aryamthecodebreaker/aru/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/aryamthecodebreaker/aru?label=release&color=ffb23f&labelColor=141416"></a>
  <img alt="Windows, macOS and Linux" src="https://img.shields.io/badge/Windows%20%7C%20macOS%20%7C%20Linux-ececee">
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-ececee?labelColor=141416"></a>
  <img alt="No telemetry" src="https://img.shields.io/badge/telemetry-none-ececee?labelColor=141416">
  <a href="https://github.com/aryamthecodebreaker/aru/stargazers"><img alt="Stars" src="https://img.shields.io/github/stars/aryamthecodebreaker/aru?style=flat&color=ffb23f&labelColor=141416"></a>
</p>

<p align="center">
  <a href="../../releases/latest"><b>Download</b></a> ·
  <a href="#install">Install with one line</a> ·
  <a href="https://tryaru.app/try/">Try it in your browser</a> ·
  <a href="https://tryaru.app">Website</a> ·
  <a href="https://tryaru.app/assets/aru-launch.mp4?v=3">68-second film</a> ·
  <a href="docs/FEATURES.md">All features</a>
</p>

<p align="center"><img src="docs/media/panel-home.webp" width="820" alt="Aru's board: music, the next meeting, unread mail, today's money, a coding agent that needs an answer, and this PC's CPU and memory"></p>

Aru sits at the top of your screen as a small black pill with an amber ticker. Hover it and it opens into a board with your day on it. Move away and it folds back up. When you need more than a glance, there's a calm main window with a real inbox, a week calendar and a money view.

## Your coding agents, in the notch

<p align="center"><img src="docs/media/agents.gif" width="760" alt="The notch answers a question from Claude Code, allows a Codex command and starts a Claude plan."></p>

Run Claude Code or Codex in a few terminals and stop alt-tabbing to check on them. The notch shows every live session like a departure board (**WORKING**, **NEEDS YOU**, **DONE**), the pill says `WEBSITE NEEDS YOU` when one is waiting, and with **Approve from the notch** on you can Allow or Deny a permission prompt, answer Claude's questions and start its plans without finding the terminal. When you do want the terminal, **Show terminal** brings the right one to the front (on Linux, that needs an X11 window).

It runs on your PC only: Claude Code's hooks hand each event to Aru on `127.0.0.1`, and if Aru isn't running Claude Code doesn't notice. Claude Code, Codex, Copilot CLI, Antigravity, OpenCode and Kilo sessions show up by themselves (those that run on your computer; Aru can't see conversations in the cloud). Turn on answering with **Connect Claude Code** in Settings, and for the others turn on **Approve from the notch** for each in Settings to Allow or Deny its requests too.

**[Aru Judge](docs/ARU_JUDGE.md)** is experimental and optional. With **Approve from the notch** enabled, open **Agents** and choose **Assisted** for a suggestion on each request, or **Auto** for one Claude Code session in a project you trust. Auto allows source file changes in that project and its plain test, build and lint commands, and denies known risks. Everything else still asks you. Judge is off until you pick one, follows fixed rules with no AI model or external service, and is a permission helper, not a sandbox.

| Agent | On the notch | Allow or Deny there | Usage |
| --- | --- | --- | --- |
| Claude Code | Working, needs you, done | Yes | 5-hour and weekly limits, tokens, projects |
| Codex | Working, needs you, done | Yes | 5-hour and weekly limits |
| GitHub Copilot CLI | Working, needs you, done | Yes | |
| OpenCode | Working, needs you, done | Yes | |
| Kilo Code | Working, needs you, done | Yes | |
| Antigravity | Working, needs you, done | Yes | Calls and tokens |
| T3 Code, ZCode | Working, needs you, done | | |

## Look inside

| | |
|---|---|
| <img src="docs/media/panel-agents.webp" alt="Agents panel"> | <img src="docs/media/panel-tools.webp" alt="Tools panel"> |
| **Agents.** Who's working, who needs you, Allow or Deny. | **Tools.** 34 small power tools on Windows, from text grab to window layouts. Fewer on Mac and Linux. |
| <img src="docs/media/panel-calendar.webp" alt="Calendar panel"> | <img src="docs/media/panel-ai-usage.webp" alt="AI usage panel"> |
| **Calendar.** Every calendar in one list, with one-click Join. | **AI usage.** Claude and Codex limits before you hit them. |
| <img src="docs/media/window-inbox.webp" alt="Inbox window"> | <img src="docs/media/window-money.webp" alt="Money window"> |
| **Inbox.** Every account side by side, with keyboard shortcuts. | **Money.** Income, spending and subscriptions, read from your mail. |

There's more: a command bar that does sums, conversions and time zones, timers, clipboard history, screen time, weather, now playing, Obsidian vaults and notes. See **[everything Aru does](docs/FEATURES.md)**, with keyboard shortcuts.

<sub>All screenshots use made-up demo data.</sub>

## Install

One line, with no security warnings. It downloads the latest release from GitHub, checks its SHA-256, installs Aru for your user only (no admin) and opens it. Read the scripts first if you like: [install.sh](https://tryaru.app/install.sh), [install.ps1](https://tryaru.app/install.ps1).

```powershell
# Windows 10 or 11 (PowerShell)
irm https://tryaru.app/install.ps1 | iex
```

```sh
# macOS 11 or later, or 64-bit Linux (Terminal)
curl -fsSL https://tryaru.app/install.sh | bash
```

Prefer a file? Get the `.exe`, `.dmg`, `.deb` or `.AppImage` from [Releases](../../releases/latest). Aru isn't code-signed yet, so Windows and macOS ask before opening a downloaded installer: the [install guide](docs/INSTALL.md) shows what to click, and what's different on [Mac](docs/INSTALL.md#mac) and [Linux](docs/INSTALL.md#linux). Updates install by themselves.

**Then connect your email** (optional, about a minute). A short tour does it with you for Gmail, iCloud, Yahoo, Zoho, Fastmail and most other IMAP mail. [How it works](docs/EMAIL.md). Outlook.com doesn't work yet.

## Privacy

Aru has no account, no server and no telemetry. Remote images in email stay blocked until you ask, so senders can't tell when you read them. Connected features talk straight to their own providers: your mail provider and calendar link, Google if you sign in with it, Open-Meteo and Photon for weather and city search, Frankfurter for currency rates, the news sites you add yourself if you turn News on, LRCLIB for song lyrics if you turn them on, and GitHub for updates. Clipboard history and screen time can each be paused for 15 minutes or switched off. The [privacy policy](PRIVACY.md) lists what each feature sends, when, and how to turn it off.

## Roadmap

<!-- The same list is on tryaru.app/roadmap/: change both. -->

**The plan can change.** This is a plan, not a promise. Features can move to another version, change or be dropped, and there are no dates.

### 0.3.46 · Out now

- **Clearer Mouse helpers.** On Windows the screen no longer turns whitish while click rings are on.
- **Take your events with you.** Save My events as a file for another calendar app.
- **Safer answers to your agents.** A double click can't allow a second request by mistake.
- **19 fixes** from two reviews, for mail, Money, Vault, snippets, the calendar and your keyboard.

### Later · No version yet

- **Faster mail.** In iCloud, Yahoo and other app password accounts, emails with big attachments open quickly.
- **Faster Money setup.** The first sync takes minutes, not hours.
- **Meeting time left.** See how many minutes are left in your meeting on the pill and Home.
- **Search in Settings.** Type a few words to jump to a setting.
- **Drag files out of the Shelf.** Drop them back into a folder or another app.
- **Skip through a song.** Click the song bar to jump to a spot or skip 10 seconds forward or back.
- **Hide the notch.** Use a shortcut to hide it, or let it hide in full screen on Mac.

[Want to build something yourself?](https://github.com/aryamthecodebreaker/aru/issues?q=is%3Aopen+label%3A%22good+first+issue%22%2C%22help+wanted%22)

Missing something? [Ask for it](https://github.com/aryamthecodebreaker/aru/issues).

## Contribute

Aru is Rust and React on [Tauri](https://tauri.app). You don't need Windows or Rust to work on the interface: `npm install`, then `npm run demo` runs it in your browser with made-up data.

- [CONTRIBUTING.md](CONTRIBUTING.md): the rules, and where things live
- [Building from source](docs/BUILDING.md) and [how it's designed](DESIGN.md)
- [Good first issues](https://github.com/aryamthecodebreaker/aru/labels/good%20first%20issue)
- [Report a bug or ask for something](https://github.com/aryamthecodebreaker/aru/issues)

If Aru earns a spot on your screen, a star helps other people find it.

## Code signing policy

Releases are not code-signed yet. The plan is in [CODE_SIGNING.md](CODE_SIGNING.md).

## License

MIT. See [LICENSE](LICENSE). Film music made with the FluidR3_GM soundfont (CC BY 3.0).
