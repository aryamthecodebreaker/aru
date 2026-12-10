# Privacy policy

Aru has no account, no server and no telemetry. Nobody behind Aru, the project or its authors, receives any of your data.

## What stays on your PC

- Mail, calendar events, money entries, notes, clipboard history, timers and settings live in a local SQLite file in `%APPDATA%\dev.aru.app`.
- App passwords, calendar links and sign-in tokens live in Windows Credential Manager (on a Mac, the login Keychain).
- Text snippets: the keyboard hook keeps only the last 64 typed characters, in memory, and clears them when you switch windows. It only runs while snippets are switched on.
- Claude and Codex limits are read from files those tools already write on your PC.

## What Aru connects to, and only when you set it up

| Service | Why | What is sent |
|---|---|---|
| Your mail provider (IMAP, for example imap.gmail.com) | Read, star and archive your mail | Your email address and app password, sent straight to your provider over TLS |
| Your calendar's iCal link | Show your events | A request to the link you pasted |
| Open-Meteo (open-meteo.com) | Weather in the notch | The city you search for, or its coordinates |
| Google (only if you choose "own Google Cloud app" under Settings > Advanced) | Gmail and Calendar through Google's API | Your Google sign-in, made with your own Google Cloud app |

You can turn each one off: remove the account in Settings, or switch weather off.

## Changes Aru makes to your system

- **Start with Windows:** a startup entry and a scheduled task named "Aru start" (in the Microsoft Store version, a startup task that Windows manages). Switch this off in Settings, or in Windows' Startup apps list. On a Mac, **Open at login** adds a LaunchAgent (`~/Library/LaunchAgents/Aru.plist`), listed under System Settings > General > Login Items.
- **Connect Claude Code (only if you click it):** adds a small status-line command to Claude Code's settings. Your old status line is saved and put back when you disconnect.

## Uninstalling

Use **Settings > Apps > Installed apps > Aru > Uninstall**. To remove your data too, delete `%APPDATA%\dev.aru.app` and the Aru entries in Credential Manager. On a Mac, quit Aru, drag it from Applications to the Bin, and to remove your data delete `~/Library/Application Support/dev.aru.app`, `~/Library/LaunchAgents/Aru.plist` and the `dev.aru.app/…` items in Keychain Access.

Questions: [open an issue](https://github.com/aryamthecodebreaker/aru/issues).
