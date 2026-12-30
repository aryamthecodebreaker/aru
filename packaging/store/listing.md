# Microsoft Store listing for Aru

Everything to paste into Partner Center > Aru. The page each part belongs to is in its heading. Checked against [Store Policies 7.20](https://learn.microsoft.com/en-us/windows/apps/publish/store-policies).

## Store listing: Description

Aru puts your whole day in a notch at the top of your screen.

It sits there as a small black pill. Point at it and it opens into a board with your next meeting, unread mail, what's playing and how your PC is doing. Move away and it folds back up. When you need more than a glance, there's a calm main window with a real inbox and a week calendar.

FOR PEOPLE WHO USE CODING AGENTS
See every session of Claude Code, Codex, GitHub Copilot CLI, Antigravity, OpenCode and Kilo Code on your computer: which one is working, which one needs you, which one is done. Allow or deny a command from the notch, without looking for the right terminal. You need those apps yourself; Aru works fine without them, and isn't made by or connected to the companies behind them.

EVERY INBOX AND CALENDAR
Mail from Gmail, iCloud, Yahoo, Zoho, Fastmail and most other IMAP accounts in one list, with keyboard shortcuts. All your calendars in one week, and a Join button when a call is about to start. Outlook.com mail doesn't work yet.

34 SMALL TOOLS
Copy text out of anything on screen, lay out windows, pin one on top, measure pixels, pick colours, rename files in bulk, tidy up links, and more. There's also a command bar for apps, sums, conversions and time zones, a clipboard history, text snippets, timers, notes, weather, lyrics and a volume mixer.

PRIVATE BY DESIGN
There's no Aru account, no Aru server and no telemetry. Aru talks straight to your own mail provider and calendar, and keeps everything on your PC. Every panel is optional.

If you like, Aru can also add up spending from the receipts and bank alerts in your mail. It never asks for a bank account or card number.

Aru is free and open source (MIT).

## Store listing: Short description

Your whole day in a notch: your next meeting, mail, music, coding agents and 34 small tools. Free, open source, and everything stays on your PC.

## Store listing: What's new in this version

Leave empty the first time. After that, the release notes without the Mac and Linux lines (1,500 characters at most).

## Store listing: Product features (one per line)

A notch that opens when you point at it, and folds away when you don't
See which coding agent is working and which one needs you
Allow or deny an agent's command without finding its terminal
Every inbox in one list, with search and keyboard shortcuts
Every calendar in one week, with one-click Join for calls
34 small tools: text grab, window layouts, pin on top, colour picker and more
A command bar for apps, sums, conversions and time zones
Clipboard history, text snippets, timers and notes
Now playing with lyrics, and a volume slider for each app
Browse, search and edit Obsidian vaults
No account, no server, no telemetry

## Store listing: Search terms

Seven at most, no names of other products and nothing about the price (policy 10.1.3).

notch, dynamic notch, productivity, inbox, calendar, coding agents, desktop widgets

## Store listing: Pictures and their captions

`node packaging/store/shots.mjs` takes them again from demo mode. All data in them is made up.

| Screenshot (desktop, 1920 x 1080) | Caption |
| --- | --- |
| screenshot-1-home.png | Point at the notch and your day opens. |
| screenshot-2-agents.png | See which coding agent needs you, and answer it here. |
| screenshot-3-tools.png | 34 small tools for your desktop. |
| screenshot-4-calendar.png | What's next, with one-click Join. |
| screenshot-5-inbox.png | Every inbox in one calm list. |
| screenshot-6-week.png | All your calendars in one week. |
| screenshot-7-ai-usage.png | Your AI limits, before you hit them. |

App tile icon (300 x 300): tile-300.png. Box art and poster art are for games: leave them out.

## Store listing: Additional information

- Copyright: Copyright (c) 2026 Aru contributors
- Additional license terms: MIT License: https://github.com/aryamthecodebreaker/aru/blob/main/LICENSE
- Developed by: leave empty

## Properties

- Category: Productivity
- Does this product access, collect or transmit personal information? **Yes**
- Privacy policy URL: https://github.com/aryamthecodebreaker/aru/blob/main/PRIVACY.md
- Website: https://tryaru.app
- Support contact: https://github.com/aryamthecodebreaker/aru/issues
- Product declarations: leave "depends on non-Microsoft drivers or NT services" off. Aru needs none.

## Pricing and availability

- Markets: all. Price: free. Visibility: public.
- Publish: **"Don't publish this submission until I select Publish now"**, so passing certification doesn't put it live by itself.

## Age ratings

Answer for what the app itself holds: an app that is not a game, with no violence, sex, gambling, drugs or bad language. It doesn't let its users talk to each other, doesn't share their location with others, and sells nothing. Mail comes from the user's own provider. If the form asks about unrestricted internet access, say no: Aru opens links in the user's own browser.

## Packages

The `.msix` from the `store-package` artifact of the newest Release run. Aru 0.3.45 is 1.3.45.0 there, because the Store takes no version that begins with 0. The Store signs it.

## Submission options: Restricted capabilities

**runFullTrust.** Aru is a desktop (Win32) program written in Rust, packed as MSIX. It needs full trust to draw its notch above other windows, to read media and system status, for its global keyboard shortcut, and for its window and screen tools. It runs as the signed-in user. Only saving in its hosts file editor asks Windows for administrator rights, each time.

## Submission options: Notes for certification

Aru needs no account or sign-in. After it opens, a short tour starts; every step can be skipped.

1. Look for the small black pill at the top centre of the screen. Point at it: it opens into a board. Move the pointer away: it closes.
2. The icons along the bottom are its panels. "More" has the rest.
3. Alt+Space opens the command bar. Try: 5 km to mi
4. Open the main window from the tray icon. Quit is there too.

Mail and calendar are optional. To try them, use any IMAP mailbox with an app password, or paste any public iCal link in Settings. Everything else works without them.

Money is optional and off to the side: it adds up amounts found in the user's own receipts and bank alert mails, on the PC. Aru never asks for bank or card details and makes no payments.

Coding agents: with Claude Code, Codex or a similar app installed, Aru can answer its permission requests. It only adds its hook to that app's settings after the user presses Connect, and Disconnect takes it out.

userNotificationListener: off until the user turns on "App notifications". Windows then asks for permission.

Updates come only from the Store. This package never downloads or runs code from anywhere else.

Uninstall: Settings > Apps > Installed apps > Aru. Users who connected a coding agent are told to press Disconnect first.

Source code: https://github.com/aryamthecodebreaker/aru

## Each update

`.github/workflows/store-submit.yml` sends each release by itself: the package from its Release run, and What's new from `docs/releases/`. Everything else stays as it is in the Store; change that in Partner Center. `BY_ITSELF` in that file says how far it goes alone. Microsoft may take up to three business days, and meanwhile newer releases wait: the newest one goes next.

- Once a version is sent this way, don't edit that submission in Partner Center. Microsoft then no longer lets the workflow touch it.
- By hand: Actions > Send to the Microsoft Store > Run workflow. `draft` rehearses everything but sending.

It signs in with three repository secrets, set up once:

1. A Microsoft Entra directory linked to the developer account (Partner Center > Account settings > Tenants).
2. In Partner Center > Account settings > User management > Microsoft Entra applications, an application with the **Manager** role for Windows.
3. Its Tenant ID, Client ID and a key, as `STORE_TENANT_ID`, `STORE_CLIENT_ID` and `STORE_CLIENT_SECRET`. The key runs out (two years at most); the daily look fails when it does, and a new key in `STORE_CLIENT_SECRET` fixes it.
