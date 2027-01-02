# Changelog

Notable changes are summarized here. See the linked release notes for details.

## [Unreleased]

- **Paste as > Remove repeated lines** keeps the blank lines between groups, and spaces at the end of a line no longer make it count as different. Thanks to @jay23606.
- **Downloads:** "Today" starts at midnight, not 24 hours ago. Thanks to @atharv-rem.
- **Command bar:** "100 m to ft" only converts, with no 100 minute timer above it. "remind me call mom in 10 min" works without the "to", and "remind me about the meeting in 10 min" works too. Thanks to @A2-37.
- **Vault search** finds notes from a single letter. Thanks to @A2-37.

## [0.3.52](docs/releases/v0.3.52.md)

- **Cloud tasks has its own panel.** Point at More on the notch and press the cloud. Drag it into the bottom row if you use it a lot.
- **Claude's limits show wherever you use Claude Code.** They only reached Aru from a terminal, so with the Claude app or VS Code the notch showed dashes. Now any session on your computer updates them (Claude Code 2.1.287 or later, in sessions you start after updating Aru). Home also says why when there's no number yet.
- **Shared calendars are off until you want them.** Calendars other people share with your Google account stay hidden until you press **Shared** at the top of Calendar. If you use one, press it once after updating. On the notch, its events say which calendar they're from.
- **Aru asks before it connects an account.** You confirm the address is yours before a new account or a private calendar link is saved, and before Aru uses a Google key it found in Downloads.
- **Removing an account also erases its entries in Money,** including the ones you changed. Entries from accounts you removed earlier go the first time you open this version.
- **Removing Aru from Windows clears its saved sign-ins.** If you install it again, it asks before opening the data that was there: Yes keeps everything. Aru's own updates keep everything and don't ask. Running this installer yourself over an older Aru may ask once.
- **Calendar comes straight back.** Sign in to Google again and your events load at once, not up to two minutes later.
- **Inbox:** when your mail service signs an account out while the Inbox is open, its list goes at the next mail check.
- **New notes can't vanish.** A name Aru wouldn't show afterwards, like `.plan` or `Ideas/`, is refused with the reason. Thanks to @A2-37.
- **Emoji search:** `-1` finds thumbs down, not thumbs up. Thanks to @jay23606.
- **Agents:** after a `!` command in Claude Code, the notch keeps showing what you asked, not the command's output. Thanks to @jay23606.
- **Quick Look and File previews** say so when a long text file is cut at 6,000 lines. Thanks to @jay23606.

## [0.3.51](docs/releases/v0.3.51.md)

- **Send Claude a task and close your laptop.** Tools > Cloud tasks: write a task, pick the project and the model, and Claude Code works on it in the cloud, also with your computer off. Send it more messages from Aru, or open the chat in your browser to read the answer. Or type `cloud fix the login bug` in the command bar, and it's filled in for you.
- **What it needs:** Claude Code on your computer, signed in with a paid Claude plan. Tasks use that plan. Aru shows which account a task goes to, and never sees your sign-in. If your project isn't on GitHub, Claude Code asks before it uploads anything, and Aru shows you that question.

## [0.3.50](docs/releases/v0.3.50.md)

- **Dot in your terminal.** Turn on Settings > Dot > Show in the terminal, and your cat sits above the prompt in Claude Code. It types along while Claude works, cheers when a turn is done and naps when it's quiet. It's off until you turn it on, and needs Claude Code 2.1.287 or later.
- **Dot reacts to your agents.** On the notch it paws at the screen when an agent needs you, celebrates when one finishes and sleeps when they all rest. Pick which ones in Settings > Dot.
- **Take a screenshot of Aru** (Windows). The notch lifted itself over the Snipping Tool, so you couldn't draw a box round it. Now it stays below, open or folded, just as it was.
- **Hosts file:** paste a whole line like `127.0.0.1 my-site.test` into either box and it's split for you. If an entry can't be saved, Aru says exactly what it needs.
- **Undo waits for you.** Delete a note or a snippet, or clear the Scratchpad or the Shelf, and Undo is still there when the notch folds and opens again within its 8 seconds. Thanks to @lowlevelbtw.
- **Copying a pinned clip** no longer adds a second copy of it to the clipboard history. Thanks to @T1lman.
- **Saved links with a space** in the address open in a Chrome profile. Thanks to @jay23606.
- **The shortcut sheet** leaves out key remaps and Shift-drag while they're switched off. Thanks to @AnirudhC745.
- **Less work in full screen.** The light that says an agent is waiting holds still while a full-screen app hides the notch.

## [0.3.49](docs/releases/v0.3.49.md)

- **Restart any app with one click.** In System, under Processes, press the round arrow beside an app. It closes and starts again the way it was. If it may have unsaved work, Aru asks first: cancel, save first, or restart anyway. Web-based apps also get their page cache cleared; sign-ins stay, and browsers come back with their tabs.
- **Something wrong? Tell us.** Settings > Aru has a box for problems and wishes. It opens your browser with your words filled in, no account needed. Nothing reaches us until you press Submit there.
- **Your system's own windows.** Aru now uses them to pick files and to confirm changes to your computer.
- **Tick boxes work in every note.** An indented code sample or a hidden comment with a task in it stopped all the tick boxes in that note. Thanks to @lowlevelbtw.
- `5pm london time` and `ist to pst time` in the command bar get an answer, like they do without "time". Thanks to @AnirudhC745.

## [0.3.48](docs/releases/v0.3.48.md)

- **Search your mail in any language.** With an app password, search dropped every letter outside plain English, so a word in Hindi or Chinese listed all your mail. Now it finds the word. A mail server that can't do this says so.
- **One broken event can't stop your calendar.** An event with an impossibly long duration kept every event in that calendar from loading.
- **Events that last several days** show under **Today** in the notch's calendar while they're still going on, not under the day they began. Thanks to @himashuraj2004.
- **Your own files are safer.** If the disk is full, turning on Command helper or saving a variable no longer risks emptying your terminal's settings file. Aru also keeps your Claude Code and Codex settings in the order you wrote them.
- **Coding agents get through.** Another program on the computer can no longer keep their requests from reaching the notch.
- **Click rings say when they go on or off.** The shortcut is easy to press by accident, and the rings then seemed to come from nowhere.
- **Less work while you're away.** The pill reads its clock less often when nobody is at the computer or a full-screen app covers it. A timer you can see still counts every second. Thanks to @vaibhavkumar-in.
- **Quick look** shows a JSON file as it is, with its own order and every digit.
- **Windows:** a note can't get a name like `Meeting: Friday`, which hid it where you'd never find it. Removing Aru takes its startup task along, and `winget uninstall --silent` works without a window.
- **Mac:** Aru opened straight from its disk image asks you to move it to Applications, instead of downloading each update over and over. An update that needs an administrator's password waits for your click.

## [0.3.47](docs/releases/v0.3.47.md)

- **Search in Settings.** Type a few words at the top of Settings and pick a result to jump to it.
- **Drag files out of the Shelf** into a folder or another app. On Linux this needs X11.
- **Skip through a song.** In **Now playing**, click or drag the song bar to jump, or skip 10 seconds forward or back. Lyrics follow. It shows for players that allow it.
- **Hide the notch with a shortcut.** It's off until you pick one in Settings. The same keys bring it back, and so does opening Aru again. Alerts wait in the main window meanwhile. On Linux this needs X11.
- **Minutes left in your meeting**, on the pill and on Home.
- **Dot has its own switch**, under **Dot** in Settings. If you had picked your ticker readings before 0.3.45, Dot never came by, and nothing said why.
- **Quick changes in Settings stay.** When saving was slow, a letter typed or a choice made right after another could be undone.
- **More private.** Web pictures in notes load only when you ask, pictures in notes and emails load over a secure connection only, and on Mac and Linux only you can open Aru's data folder. Thanks to @Nitjsefnie for the emails.
- **Coding agents and Aru check each other first.** On a computer you share, your agents' requests go only to your own Aru. Nothing to set up again.
- **Join opens only real meeting sites.** A link that merely looks like Meet, Zoom or Teams no longer gets the button.
- **On Linux**, Aru no longer crashes now and then while starting.
- **The stopwatch** no longer reads a second too high, and in notes the right task gets ticked beside a code sample.

## [0.3.46](docs/releases/v0.3.46.md)

- **Take your events with you.** The new button beside **New event** saves My events as an .ics file in Downloads, ready for another calendar app. Thanks to @Nitjsefnie.
- `20 pounds to usd` in the command bar now means money. `5 pounds to kg` is still weight. Thanks to @jay23606.
- **Windows:** **No more whitish film over the screen** while Click rings, Crosshairs, Find my pointer or another mouse helper is on. The panel also says more plainly what each one does.
- **Click rings show with animations switched off.** With reduced motion on, a click drew no ring; now it shows one that doesn't move.
- **Pointer jump shows only with two or more screens.** It comes and goes as you plug a screen in or out, and with one screen its shortcut is free for other apps. Your shortcut is kept.
- **One press answers one request.** With two agents waiting, a double click on **Allow once** could also allow the second agent's request. Every request now holds still for a moment after an answer.
- **App passwords:** adding an account no longer takes a password that was copied earlier for another one, and passwords copied with unusual spaces stay out of clipboard history.
- **All-day events keep their date** when you travel to another time zone, in Aru and in the saved file.
- **Vault** keeps a note's file permissions on Mac and Linux, and never saves over a note it can't read.
- **Money:** entries you corrected by hand survive when Aru goes back to its daily copy.
- **Windows:** clicking somewhere else halfway through a snippet's shortcut no longer erases text there.
- **A shortcut that can't do its job says why.** The ruler, zoom, pointer jump and window layouts did nothing when something was in the way. The notch now tells you.
- **Clipboard history and Screen time have one answer.** Switched off under Features, they still said On under Privacy and in their panels. On now really turns them on.
- **Calendar by keyboard.** Event windows take the keyboard, keep it while they're open and give it back when they close.
- **Weather:** a new town shows on the notch at once, not at the next refresh.
- **Mac:** App sets and window layouts ask for Accessibility access instead of waiting 20 seconds per app, the ruler and zoom ask for Screen Recording access instead of showing a bare desktop, and Key remapper no longer offers eight media keys it can't change.
- **Linux:** closing the notch and opening it again quickly on Wayland no longer takes the keyboard away.
- **Google sign-in:** Cancel also works at the last moment, and removing an account forgets its older app password and calendar link too.

## [0.3.45](docs/releases/v0.3.45.md)

- **Windows:** **Ready for the Microsoft Store.** A copy from the Store updates itself while Aru is running and comes back by itself, and your coding agents stay connected through updates.
- **Meet Dot.** A tiny cat made of the pill's own lights takes a turn between the readings. It dances when music plays, types along with your agents, naps at night, and now and then finds a star. It moves for about three seconds, then holds still, and it stays away while an agent waits on you. Switch it off under **Ticker** in Settings.
- **Make Dot yours**, under **Dot** in Settings. Give it a name, a colour and a pace, and choose how often it comes by and what it reacts to. It can be a cat, dog, bunny, bear, duck, ghost, robot or a crab with a beach ball, or draw your own, light by light.
- **Day ticket.** Your day as a train ticket, to save as a picture and share: hours at the screen, apps used, Claude messages. Only counts are printed, never names. It's behind **Apps** and **More**.
- **A cleverer calculator in the command bar.** It now reads `2(3+4)`, `2e3+1`, `5!`, `7 mod 2`, `3 squared`, `100 choose 2`, `log(8, 2)`, `max(3, 5)`, `square root of 16`, `sin(30 deg)` and `asin(1) in degrees`. A sum with no answer, such as `1/0` or `sqrt(-1)`, says why.
- **See what's running on your computer (Windows).** A new panel, What's running, lists every program in plain words with who made it, what starts by itself and what joined that list lately, and what is using your microphone, camera or internet. Odd things are marked "worth a look" with the reason. It isn't an antivirus, it only looks while it's open, and nothing leaves your computer.
- **Linux:** **Less work while nobody's at the computer.** New readings on the closed notch change in place instead of sliding in. On a computer without a graphics card, Aru's idle processor use fell from about 8% of one core to under 2%.
- **Emoji show up right away.** On Windows the panel froze for up to a few seconds the first time while it checked every emoji. The first ones now show at once, and they're a little bigger.
- **More emoji.** Every skin tone: pick yours once, or right-click an emoji for all of its versions. Two new groups have characters (₹ → ∞ ½ é) and text faces like `¯\_(ツ)_/¯`. Anything your computer can't draw stays hidden.
- **Find emoji by what you mean.** `lol`, `good luck`, `wfh` and `diwali` work, words can be in any order, and a typo like `brithday` still finds 🎂. The command bar's `:` search does the same.
- **Names for icons, by keyboard too.** Tab to an icon in the open notch to see its name. The emoji groups show theirs as quickly.
- **An update that was taken back no longer installs itself.** If a downloaded version is withdrawn before it goes in, Aru drops it at the next check.
- **`14 day` is now `14 days`** in the command bar's answers, and so are the other units written as words. Thanks to @jay23606.

## [0.3.44](docs/releases/v0.3.44.md)

- **Connect Codex, Copilot, OpenCode, Kilo or Antigravity from the start.** The tour and the empty Agents panel only offered Claude Code; the others appeared once a session was open, which was then too old to answer from the notch. Aru now offers the agents you have, and reminds you to restart sessions that were already open.
- **Linux:** **On Hyprland the notch always comes back** after the command bar closes. Now and then it stayed away until Aru was started again.
- **The command bar knows more cities.** `3pm in são paulo`, `kathmandu`, `hanoi` and `hawaii` get an answer, and Pune is no longer written PUNE. Thanks to @jay23606.

## [0.3.43](docs/releases/v0.3.43.md)

- **Connect Claude Code and you can answer it from the notch right away.** The button said so, but answering stayed off until you found a switch in Settings. Connected before? The Agents panel now offers to turn it on.
- **Removing Aru leaves nothing behind in your coding agents.** Claude Code said "hook failed" under every message once Aru was deleted. On Windows the uninstaller also gives you back your own status line.
- **The tour stops saying "Hover me"** once you have.

## [0.3.42](docs/releases/v0.3.42.md)

- **Birthdays.** Your events can repeat every year: pick **Every year** in the event window, here or in Google Calendar. A birthday on 29 February shows on the 28th in other years. Setting an all-day event's first day back to the year of birth now moves its last day too.
- **Your own Pomodoro.** Type how many minutes to focus and to rest in Timers. Aru keeps them for next time.
- **Mac:** **Snippets.** Type a shortcut like `;addr` in any app and it turns into your text. macOS asks for Accessibility access first.
- **Mac:** **Pin on top.** Keep a window above the others: when something covers it, a live copy shows on top, and a click on it brings the window back. Needs macOS 12.3 or later and Screen Recording access.
- **Mac:** **Monitor controls.** Brightness for the built-in screen and Apple's own displays, and brightness, contrast and volume for other monitors on Apple silicon.

## [0.3.41](docs/releases/v0.3.41.md)

- **Closed Google's page by mistake? Aru no longer gets stuck.** While it waits you get **Open the page again** and **Cancel**, and when you come back without signing in, the **Sign in with Google** button is back by itself. "Sign in again" on the notch, in Settings, Mail and Calendar can also be pressed again at any time.
- **Allow or Deny Antigravity from the notch.** Turn on **Approve Antigravity from the notch** in Settings, or press Connect Antigravity in Agents. Commands, connected tools and file changes it would ask about show up on the notch, and your own rules in Antigravity still count. Tried with Antigravity's terminal version.

## [0.3.40](docs/releases/v0.3.40.md)

- **Sign in with Google is one button now,** on the notch, in Settings and in the tour. The first time, Google opens one page that's already filled in: tick, Continue, Download, and Aru does the rest. That replaces seven steps, and with it goes the "Google hasn't verified this app" page and the weekly sign-outs. After that it's one click. Accounts you already added stay as they are.
- **Star and Share, at the top.** Two small buttons on the open notch and the main window. Star opens Aru's GitHub page. Share opens a post on X or LinkedIn that you finish yourself.
- **Calendar: repeating events are right.** Ones that began years ago still show, and the clock change no longer moves or stretches them.
- **Imported calendars** show extra and removed dates, and a reminder without an end no longer takes up an hour.
- **Paste as** keeps vowel signs and accents in names.
- **Linux:** **Environment variables are safer.** A save that fails changes nothing, a name your shell owns is refused, and shells with strict settings keep starting.
- **Linux:** **Two apps with the same name are both listed,** and Aru says which is which.
- **Linux:** **Startup apps lists only what really starts,** and shows the right file.
- **Linux:** **The process list keeps look-alikes apart,** and shows apps under their right name.
- **Mac:** **Apps show the right name** in Hong Kong Chinese and Serbian.
- **Mac:** **The notch stays on its screen** when you unplug another one just like it.
- **Mac:** **The battery says "Plugged in"** when it isn't charging.

## [0.3.39](docs/releases/v0.3.39.md)

- **Kilo Code in Agents.** Its sessions show up by themselves, from the terminal and from its editor extensions. Turn on **Approve Kilo from the notch** in Settings to Allow or Deny what it asks.
- **Bulk rename does exactly what you saw.** A file that arrives after the preview isn't renamed, Undo never moves another file that took the old name, and Aru says so when there are too many files.
- **Tidy JSON keeps everything,** long numbers and repeated keys included.
- **Clean links only takes out the tracking.** The rest of the link stays exactly as it was.
- **Quick look** reads tables with semicolons or commas in quotes, and says when there are more rows.
- **Vault search shows the words you looked for,** also far along a long line and in deep folders.
- **Linux:** **Environment variables and Command helper never touch what isn't Aru's.** An empty profile of your own stays, and so do lines that only look like Aru's.
- **Linux:** **Aru's start-up entry keeps your changes** when Aru has moved to another place.
- **Linux:** **Command helper only suggests packages your system has,** on Ubuntu, Debian and Alpine.
- **Linux:** **The media buttons act on the player you see,** also without `gdbus`.
- **Linux:** **Volume, brightness, Bluetooth, dark mode and window tools come back by themselves** when the sound server, Bluetooth or your window manager starts late or restarts.
- **Linux:** **The notch keeps working while your keyring waits for its password,** as after an automatic login.
- **Linux:** **Apps show the right name and icon** in your language, and the battery is right with two batteries.
- **Linux:** **"What's using this file" finds more,** also a file that is open under another name.
- **Mac:** **Window tools move the right window,** with several open or on a second screen, and say what couldn't be moved.
- **Mac:** **The microphone gets its own level back** after you switch to another one.
- **Mac:** **AirPods and other earbuds** warn when one of them is low, and show the case by itself.
- **Mac:** **A mouse or keyboard that connects later** shows its battery too.

## [0.3.38](docs/releases/v0.3.38.md)

- **Pick Aru's font and icons.** Settings has a new Look section, with three more fonts and three more icon styles for the notch and the main window. Today's look stays unless you change it.
- **A pinned board takes clicks again.** Once the mouse had left it, clicks fell through to the window below, so it couldn't be unpinned. On Linux it also shrank to the pill.
- **Coding agents: every request shows up.** When an agent asked several things at once, only one appeared and the agent kept waiting. They now come one after the other.
- **Connecting Claude Code never replaces settings Aru can't read**, and links and private files stay as they were.
- **Coding agents:** the card says when a command runs outside the sandbox or in another folder, Aru's window no longer opens by itself with older versions of Claude Code, and requests still arrive when Aru's port was busy at start.
- **Aru no longer freezes and closes while a password window is waiting**, for example to unlock the keyring at sign-in.
- **Vault: changes made in Obsidian or another app are never saved over.** If a note changed in both places, Aru asks which one to keep.
- **A half-typed note or snippet is still there** after the notch closes.
- **Phone photos keep the right way up** in the image converter and previews.
- **Linux: no second notch when Aru is opened twice** on systems without a D-Bus session, which is common with startx and small window managers.
- **Linux: Aru starts, and its notch stays in place, with `GDK_BACKEND=wayland`**, which guides for Sway and Hyprland recommend, and after every screen has been off.
- **Linux: Aru says what is missing when the notch can't show**: XWayland, or a working graphics driver.
- **Linux: the AppImage no longer crashes when it shows a message** on systems without the shared MIME database.
- **Linux: the whole board shows after the screen's scale changes**, not just its left half.
- **Linux: no holes in Aru's window** where the notch's board was, on desktops without a compositor.
- **Linux: an AppImage in a folder Aru can't write to** offers the download page instead of an update that fails each time.
- **"Check for updates" works on shared networks**, where GitHub answers only so many questions an hour.
- **Linux: Stay on top of full screen.** Switch it on from Home or in Settings and the small notch stays in sight over videos, games and presentations; click it to open. On X11 desktops, except MATE.
- **Linux: four more tools** on X11: the colour picker, Screen ruler, Zoom & draw and Mouse helpers (find my pointer, click rings, crosshairs, wrap around the edges, pointer jump).
- **Linux: five window tools** on X11: Window hopper, Pin on top, Window layouts, App sets and the Shortcut cheat sheet (that one on Wayland too), each where the window manager allows it.
- **Linux: Text grab** (X11, reads with Tesseract), **Hosts file** and **Command helper**, which knows apt, dnf, pacman, zypper, xbps and apk in bash, zsh and fish.
- **Linux and Mac: Environment variables.** The ones you make in Aru reach bash, zsh and fish; your own shell files stay as you wrote them.
- **The notch shows a picked colour or an alert in full** when it arrives as the board folds away; on Linux it could be cut off.

## [0.3.37](docs/releases/v0.3.37.md)

- **A damaged data file no longer keeps Aru from starting.** Aru makes a daily copy of settings, notes and events and goes back to it. When it can't start at all, for example because the disk is full, it says so.
- **Linux: no second notch behind the board that opens**, with the settings NVIDIA guides recommend and on small installs without OpenGL ES.
- **Linux: on Hyprland** the notch stays at the spot you picked, and the blur stays away after a config reload.
- **Downloads, Desktop, Documents and Pictures are found where you keep them**: another drive, OneDrive, or a name in your language.
- **Claude Code and Codex are found** when `CLAUDE_CONFIG_DIR` or `CODEX_HOME` keeps their files elsewhere.
- **Calculator:** sin(pi) and the like show 0, and the longer minus signs from Word and web pages work. Thanks to [jay23606](https://github.com/jay23606).
- **Linux: less work in the background** while Aru waits for the mouse. Thanks to [vstaln](https://github.com/vstaln).

## [0.3.36](docs/releases/v0.3.36.md)

- **Mac: searching apps no longer fills the memory on macOS 26**, where one search left Aru with about 500 MB.
- **Windows laptops: the brightness slider** in Monitor controls follows your finger and stops where you let go.
- **Linux: Aru works on Hyprland.** Hovering opens the notch, the command bar gets what you type, apps around the notch get every click and key, and nothing is blurred.
- **Linux:** MATE's panel no longer covers the notch, and there is no stray strip under it on i3, bspwm, Openbox, Xfce and MATE.

## [0.3.35](docs/releases/v0.3.35.md)

- **Linux: Aru can be heard.** The AppImage's timer chime and focus sounds were silent, and Quick look couldn't play songs or videos.
- **Linux: type Hindi, Japanese, Chinese** and other languages through IBus or Fcitx in the AppImage.
- **Linux: clipboard history, idle time and quiet updates work on KDE, Sway and other Wayland desktops**, and the notch leaves full-screen videos on Sway alone.
- **Linux:** screen time names Flatpak, Wine and Python apps right, and the command bar finds apps by their program's name.
- **Mac: the command bar knows apps by their name in your language**, Window hopper lists apps whose windows are all in the Dock, and Command-Q keeps the notch after a cancelled log out.
- **Show terminal finds agents inside tmux** on Linux and Mac.

## [0.3.34](docs/releases/v0.3.34.md)

- **Mac: Lock Mac locks at once**, Aru's window keeps the keyboard, and closing it in full screen no longer spoils its size.
- **Mac:** Finder and other system apps are in the command bar, and memory matches Activity Monitor.
- **Linux: larger text and sharp screens** no longer cut the notch off.
- **Linux: the command bar's shortcut works on KDE Wayland**, and Settings shows how to set one on Sway and Hyprland.
- **Linux:** Lock screen, Keep awake, Dark mode and Open at login work on more desktops, and Mute, battery and network readings are right on more computers.
- The board fits small screens with large text.

## [0.3.33](docs/releases/v0.3.33.md)

- **Faster mail:** Gmail messages open at once, the Inbox is there as soon as the window opens, and large app-password inboxes are checked with a tiny request.
- **Aru catches up in seconds** when it starts before the network, and Google calendars load together.
- **Long clipboard copies, notes, agent histories, Bulk rename lists, hosts and .reg files, and photo folders** no longer slow Aru down.
- **A specially made email can no longer freeze the window.**
- News no longer repeats old alerts, and Screen time writes to disk less often.
- **Linux: about 300 MB less memory** than 0.3.32 on computers that draw without a graphics card.
- **Linux: following your music** no longer starts about 200 small programs a minute.

## [0.3.32](docs/releases/v0.3.32.md)

- **Linux: no more doubled or ghosted notch**, and no shadow, blur or black block around it, with or without a compositor.
- **Linux: tiling window managers work** (i3, bspwm, awesome, Sway and others). The notch no longer takes room from your windows or keeps the keyboard.
- **GNOME:** the notch hangs below the top bar, the board closes when you leave it, and the command bar uses Ctrl+Alt+Space, because Alt+Space is GNOME's window menu.
- **Linux: typing goes where you expect**, in the command bar on KDE and back in your app after it closes.
- **Linux: links and apps opened from the AppImage** no longer inherit its libraries and settings.
- **Linux: the AppImage starts on small installs** (Void, Debian, Fedora) that lack some system libraries.

## [0.3.31](docs/releases/v0.3.31.md)

- **Aru opens on every Windows PC.** It needed Microsoft's Visual C++ runtime, which Windows doesn't include and the installer didn't add. On a PC without it, Aru installed but couldn't start. The runtime is now part of Aru.

## [0.3.30](docs/releases/v0.3.30.md)

- **Always allow is stricter with options in the middle.** Rules such as `docker compose -f dev.yml exec web *` or `kubectl *` would let an agent run anything inside a container, so the notch no longer offers them.
- **A song or video that was already playing shows its real place** when it takes over Now playing. It used to start again near 0:00, lyrics included.
- Dragging an icon along the bottom row no longer brings back panels you had switched off, and a switched-off panel keeps its place.
- A low battery alert that a timer or a waiting agent cut short comes back afterwards.
- After you disconnect Claude Code in Settings, its sessions no longer stay stuck on what the hooks last said.
- **Chrome side tabs** wait more lightly: watching for a closed profile to open takes much less work.

## [0.3.29](docs/releases/v0.3.29.md)

- **Chrome side tabs**, a new tool on Windows. It lists every Chrome profile by its Gmail with a switch that moves its tabs to the side or back on top, with one switch for all Gmails and one for your other accounts. Open windows change straight away; a closed profile changes when you next open it.
- **Headphones show up on the notch about a second after they connect.** Aru used to wait up to 20 seconds for Windows to give a fresh battery level. Now it says they're connected right away, with the level from last time marked as such, and changes the number when the headphones report a new one.

## [0.3.28](docs/releases/v0.3.28.md)

- **Aru uses less of your processor and battery.** Moving text on the pill asks for one picture per step instead of two or three, and the rainbow turns a little slower. The song's bar in Now playing no longer redraws the notch 60 times a second.
- With nobody at the computer for a minute, Aru looks at the pointer and for music less often, and the light for a waiting agent stays lit instead of breathing.
- When Windows' battery saver is on, the pill holds still. Only text too long to fit keeps moving, so you can read it.
- **Mail lists no longer miss emails.** When Gmail was too busy to hand some over, Aru left them out without saying so. Now it asks for them again. It also signs in to Gmail while its windows are still opening, once for each account, so there is less to wait for at the start.

## [0.3.27](docs/releases/v0.3.27.md)

- **The yellow ring can stay on your pointer.** Tap Ctrl twice to find the pointer, then Shift, and the pulsing ring follows it across every screen. Shift, Esc or Ctrl twice ends it. Switch on **Ring follows the pointer** in Tools › Mouse helpers. Typing capitals doesn't end it, clicks go through it, and that Esc doesn't reach the app you're in.
- **The notch stays in sight while you move it.** In 0.3.26 it turned invisible as you dragged it along the top edge and came back when you let go.

## [0.3.26](docs/releases/v0.3.26.md)

- **A calmer row of icons along the bottom.** It holds the 13 panels most people open, bigger and further apart. Point at **More** and the rest rise up with their names, so every panel is still one click away. Drag any icon along the row, into More or out of it: the others glide apart to make room, and Esc puts it back. A row you already chose stays exactly as it is, and **Show every panel** in Apps brings all of them back.
- **Lyrics with the wrong timing are caught.** Lyrics sites often hold several versions of a song. Aru now compares them and follows the timing most agree on, instead of trusting the one nearest in length, which could put every line seconds ahead of the voice. When it can't tell which is right, the words show without scrolling.

## [0.3.25](docs/releases/v0.3.25.md)

- **Hide in screen sharing** is now a switch on Home, beside Open on click and Colour wave. Aru no longer asks about it around calls. Aru stays visible unless you turn it on, and if you had already picked Hide, it stays hidden.
- On a Mac, updating no longer brings up "Aru wants to use your confidential information stored in dev.aru.app/google…". Each new version now takes over your saved sign-ins from the old one by itself, and they stay closed to every other app. The update that brings this in asks one last time, once for each saved sign-in: type your Mac's password and choose **Allow**.
- **App notifications misses less and looks better.** When several arrive together each gets its turn instead of only the last, and ones that come in during a meeting alert, a timer or a full-screen app show afterwards. A chat's next message shows even when it replaces the one before. The pop-up and the panel show each app's own icon, the panel groups by app, and **Hide app** is one click away.
- Windows' own notices, such as battery and storage tips, no longer show on the notch unless you pick them in **Choose apps**.
- **Typing in the command bar can't freeze the notch any more** when you have a long saved snippet, or when a window or meeting has a very long title.
- News no longer follows a site that sends it to an address on your own computer or home network. A feed on your own server, at an address you typed, still works.
- File previews and Quick Look use far less memory on large GIFs and on pictures that unpack to an enormous size. Pictures too big to open safely say so.
- Share mouse: another device on your network can't keep your own computers from connecting by holding the line open, has to wait between wrong pairing codes, and can't put its errors on your screen.
- A folder with a percent sign and an accented letter in its name no longer stops Codex, Antigravity and other agents from updating.
- On Windows, Aru's status line for Claude Code works from a folder with characters such as `$` in its name, and nothing in the name is run.
- **Click rings and Crosshairs stay on.** Both switched themselves off whenever Aru updated or the computer restarted. They now stay the way you left them, and keep covering the whole screen when you plug in another one or change its size.
- Click rings no longer do any work while you only move the mouse.
- **Lyrics keep closer to the voice.** Just after you pressed play, Aru could count up to 4.5 seconds that hadn't been sung yet, and it never put right being less than 2 seconds off. The time in Now playing had the same fault.
- **Always allow** also looks inside quotes, so a rule such as `cmd /c "del *"` is no longer offered.

## [0.3.24](docs/releases/v0.3.24.md)

- **Always allow** is no longer offered for rules that would let Claude run anything, such as every command that starts with `uv run`, `npm exec`, `docker exec` or `ssh` and a computer's name. Allow once still works for those. A rule you already agreed to stays until you remove it with `/permissions`.
- It isn't offered either for reading or changing every file of a project, your home folder or a drive, or for deleting with Windows options such as `del /s /q`.
- On Windows, Judge's Auto no longer takes a file inside the project that is a second name (a hard link) of a file elsewhere for one of the project's own. It asks you.
- A headset connecting or a new song no longer covers a meeting alert, a finished timer or an agent waiting for you. When two devices are low at once, the notch tells you about both.
- On Windows, two Bluetooth devices of the same model are both listed.
- When headphones connect on Windows, the notch no longer shows the battery level from last time. It waits for them to say today's, up to about 15 seconds.
- Codex stays in Agents through a long turn, instead of disappearing partway.
- Switching off "start with the computer" in Aru's first seconds is no longer undone.
- Lyrics never come from another artist whose name merely contains the right one.
- A section of the main window can no longer stay empty when it loads at the very moment it opens. Typing "alerts" or "toasts" in the command bar finds Notifications.
- Links in event text keep brackets that belong to them, as in Wikipedia addresses, and addresses that start with `www.` are links too. Thanks to jay23606.
- **GitHub Copilot CLI and OpenCode in Agents.** Their sessions show up by themselves: working, done or needs you, with an alert when one finishes or has a question. Switch on **Approve Copilot from the notch** or **Approve OpenCode from the notch** in Settings to Allow or Deny what they ask without leaving what you're doing. Works with OpenCode 1 and 2.
- Two agent sessions sharing one process no longer vanish from the board while they run.
- **Opening Aru answers your click at once.** On Windows its window is on the screen straight away and fills in first, before the notch, instead of appearing only once everything else was ready.
- The notch comes up sooner after the PC was switched on: tools, agents, volume, Bluetooth and the rest now start beside it instead of ahead of it.
- **Resize, at the top of Settings.** Click **Resize** to make the notch bigger or smaller, from 80% to 130%, and watch it change as you do. **Reset** puts it back to 100%. Ctrl+scroll over the notch still works too.
- **Aru Judge (Experimental) does its job now.** Auto could only allow file reads that Claude Code never asks about. It now allows source file changes in the project you pick, and plain test, build and lint commands such as `npm test`. Everything else still asks you.
- Judge no longer blocks `npm run format`, a commit message with the word "token" or a file called `tokenizer.rs`. It now catches a downloaded script that is saved and then run, force pushes from another folder, and risks inside `bash -c "…"`.
- Judge's suggestions say what a command does when it can tell: installs packages, sends commits, throws away changes.
- Assisted stays on when Aru restarts. Auto no longer stops when Claude moves into a folder of the project or compacts its history, and works for sessions in the Claude app too. When Auto blocks something, Claude is told to ask you before trying another way.
- **Claude Code sessions show up by themselves.** Nothing to connect, and sessions that were open before Aru started are there too. Connecting Claude Code is only for answering it from the notch and for its limits.
- **Agents are called what you call them.** The list and the pop-ups show the name a session has in the Claude app instead of its folder, a session opened by a Claude project says "Project thread", and one that finished and closed stays on the list as done for 20 minutes.
- Codex sessions that had been open for hours could be missing from Agents on Windows. They show again.
- Agents and AI usage say that they only know what runs or is saved on your computer, not conversations in the cloud.
- **Keep the notch in sight over full screen.** Switch on **Stay on top of full screen** on Home (or in Settings › Notch) and the small notch stays put over videos, games and presentations instead of tucking away. It holds still there, and opens on a click, so reaching for the player's own buttons doesn't drop the board on your film. Off until you turn it on. Windows; a Mac already shows it, and games that take over the whole display still hide it.
- **App notifications explains itself.** The panel, now called App notifications, says in plain words what it does before you turn it on, and you can turn it off from the panel too.

## [0.3.23](docs/releases/v0.3.23.md)

- **Windows notifications on the notch.** Turn them on in the new Notifications panel or in Settings, and pick which apps may show. Aru stays quiet while Do not disturb is on or an app is full screen, and never saves what a notification says. Needs an up-to-date Windows 11.
- **Lyrics that follow the song.** Switch on **Show lyrics** in Now playing and the words scroll along beside the player. They come from LRCLIB, a free public lyrics site. It's off until you turn it on, because Aru then sends LRCLIB the title, artist and length of what's playing while that panel is open.
- The time in Now playing is right when you open the panel partway through a song, and follows songs played faster or slower on Windows.
- **"What's new" stays out of the way.** Aru no longer pops up after an update or swaps the version for a link. Point at the version on the notch and **What's new** appears beside it; clicking the version always checks for updates.
- Aru looks for a new version every half hour instead of every two, so you don't have to check by hand.
- The colour wave takes less than half the graphics work while the notch is open or showing an alert. It also carries on from where it was when the notch opens, instead of jumping.
- Dragging the notch keeps it under your pointer from where you pressed, also while the PC is slow.
- Following Codex takes less work: Aru reads a session log again only when it has changed, instead of every few seconds.

## [0.3.22](docs/releases/v0.3.22.md)

- **On Linux, the AppImage no longer puts a dark block over the top of the screen.** On most starts everything behind the notch's see-through window was hidden until you quit Aru.
- The tour lets you put the notch on the left, in the centre or on the right straight away. Agents shows Aru Judge only once Claude Code is connected, so the first thing you see there is how to connect it.
- The version on the notch is easier to read, the category picker in Money shows when the keyboard is on it, and screen readers read the task manager's headings and list correctly.
- **Always allow, from the notch.** When Claude Code asks to run a command, **Always allow…** shows what that would cover in plain words ("Any command that starts with `npm run`", in this project) before you agree. Claude Code keeps the rule in its own settings, and `/permissions` takes it back. It isn't offered for `sudo`, a bare shell or anything else that would allow everything.
- **Two screens.** Drag the pill onto any screen and it stays there, or pick one under Settings › Notch › Screen. It can also follow your mouse from screen to screen. Unplug the screen it's on and it waits on the main one, then goes back when you plug it in again. The notch keeps the right size and spot on screens with different scaling.
- **You choose whether people see Aru when you share your screen.** Aru asks once, beside a call you can join, and stays visible unless you pick Hide. Change it in Settings › Privacy or from the command bar. Works on Windows 10 (version 2004) and later, and on macOS before 15; newer macOS versions show every window, so Aru doesn't offer it there.
- **Volume and brightness on the pill.** Change the volume, mute it or turn a laptop's screen brighter, and the pill shows the new level for a moment, without growing. Switching to other speakers says nothing. Windows, Mac and Linux; brightness on Windows and Linux laptops.
- **Bluetooth batteries.** The notch says how full your headphones, mouse or keyboard are when they connect, and warns once at 15%. System > Performance lists every connected device that shares its level. Settings > Alerts switches each of these off.
- **Agents say what's really going on.** Stopping Claude Code with Esc, an API error or limit, a failed command and a closed or crashed session all show in the notch now, instead of "working" for hours. Stopping Codex does too.
- When Claude Code runs several agents that ask at once, their requests wait in line, so you can answer every one from the notch. Before, the last one replaced the others, and news of an earlier command could take a request away.
- Money counts two equal payments as two, even with only one receipt, and shops such as "Hanuman Stores" are no longer filed under AI & software. Rows already saved are put right.
- Bulk rename understands `$1_copy` and `$1{n}` in a pattern's replacement. With nothing typed, the command bar also lists the tools you use most, and it says why when a link can't open.
- **The main window opens faster.** It reads only the section you open, not every section and notch panel. Aru also lets go of the emoji list a minute after you've used it, and writes in its log how long each start took.

## [0.3.21](docs/releases/v0.3.21.md)

- After a minute without mouse or keyboard, or behind a full-screen app, the notch's scrolling message and colour wave hold still, so Aru uses next to nothing while you're away. They carry on when you're back.
- **Holidays no longer fill your calendar.** Google adds a public holiday calendar to every account, so each holiday showed on the notch for a week ahead, once per account. They're now hidden. To see them, switch on **Holidays** at the top of Calendar, and each shows once.
- **Tidier notch panels.** Figures on the board end where the number ends, headers are clearer, buttons that aren't ready are quieter, tooltips match the board, and Money, AI usage, Weather and the stopwatch have better spacing.
- Settings links to Aru on GitHub, to star it or report a problem. A few days after setup, the main window offers this once.
- **Paste as** keeps acronyms together in camelCase, snake_case and kebab-case ("XMLHttpRequest" becomes "xml_http_request"), and Sort lines puts empty lines last.

## [0.3.20](docs/releases/v0.3.20.md)

- **Less work to draw the notch.** Scrolling text, the rainbow and pulse effects and the resting colour wave take less of your computer, and look the same.
- **The command bar forgives a typo and stops guessing wildly.** "calender" finds Calendar, "wifi" no longer finds "What's using this file", "new note" opens Notes, "lock" locks the computer first, "remind me to stretch" fills in a time you can change, and "open mail", "calendar panel", "turn off dark mode" or "open github.com" do what they say. Words can come in any order, so "mic mute" works too.
- Calendar's day names line up with their columns on Linux, and an email account without a calendar is no longer listed as one. Esc closes a new event you haven't typed in, and saving one shows its calendar again if you had hidden it. Three events at once show their names instead of "Lu…".
- When Mail can't be checked, the panel says why. On Linux, the task manager shows long process names in full, counts Aru's own web pages as Aru and keeps the kernel to one row, and Screen time no longer lists an app twice after it updates while running. The newest emoji show in colour instead of as a box of digits.
- Resizing a window by its left or top edge with Alt-drag stops at the smallest size instead of pushing the window along. Switching Alt-drag or accent keys on and off quickly can't leave a second copy running.
- **Agent requests say everything they'll do.** An edit that replaces every match in a file says so before you allow it, and reading part of a file shows which lines. On Mac and Linux, other people with an account on your computer can no longer read the key Claude Code uses to reach Aru.
- Your own Claude Code status line can't get stuck behind Aru's, and changing a Claude setting twice in a row keeps both backups. Settings says why when removing an account, disconnecting or starting with Windows fails.
- Long emails with files show the paper clip in the inbox list for app-password accounts. While typing on a zoomed screen, shortcuts such as Ctrl+C no longer type a letter.
- In Agents, the time on a request says it's the time left to answer, long project names stand still instead of scrolling, and screen readers can tell two sessions in one folder apart.
- The name of the window layout zone you point at is readable again.

## [0.3.19](docs/releases/v0.3.19.md)

- **Less work while Aru just sits there.** The pill redraws only when something changes, and Aru no longer pushes its own memory out every 10 minutes. The "needs you" lamp is a small light again, not a large blob.
- **Answer Claude's questions from the notch.** When Claude Code asks you to choose something, pick an answer or type your own right there. When it has a plan ready, read it, start it, or send it back with what to change. The terminal asks at the same time, and whichever you answer first counts.
- **Allow or Deny Codex too.** Turn on **Approve Codex from the notch** in Settings (or **Connect Codex** in Agents), then trust Aru's hooks when Codex asks you to review them.
- **Show terminal.** Every Claude Code session, and Codex once connected, has a button that brings its window to the front: the right tab in Windows Terminal, Terminal and iTerm2, or the editor or app it runs in. On Linux this needs X11.
- On a Mac, macOS now asks whether Aru may control Music, Spotify or your terminal, instead of being able to refuse without asking.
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
- **Safer file tools.** Bulk rename can no longer replace a file that isn't part of the rename, New from template leaves out shortcuts that point outside the folder, and saving a linked note updates the real note instead of swapping the link for a copy.
- Renaming an environment variable saves the new one before removing the old, and a value with a line break can't add other registry entries. Saving the hosts file works when the temp folder's name contains `&`.
- Copying from an app that leaves its text unfinished can't crash Aru, and very large GIFs no longer stall Quick look. On Linux, commands with long output don't time out, and cover art is only read from picture files.
- **Google Calendar shows every event.** Calendars with more than 250 events in view no longer lose the rest, and starring mail or adding an event works right after Google drops an old sign-in.
- Mail works for providers whose names merely end like Microsoft's (such as olive.com), and searching with `From:` works in capitals. Money only trusts a sender's real address, not the name it shows.
- News keeps headlines that contain `<`, finds feeds on more pages, and no longer brings back stories from a source you just removed.
- **Environment profiles always give your own values back.** Switching from one profile to another, or a change Windows refuses halfway, could lose what was there before.
- A note that can't be saved when you leave it is kept, and Aru tells you so you can try again. A setting that can't be saved goes back to what's stored instead of only looking changed.
- Pausing clipboard history or screen time while it's off never switches it on for a moment. Adding an account checks the provider before trying a password you copied, and the registry viewer only imports what its preview shows.
- Editing an all-day event across a clock change keeps its last day.
- **Share mouse is harder to break into.** Guessing a pairing code is now far slower, and a computer no longer answers a caller that hasn't proved it knows the code. **Update Aru on both computers**: this version can't pair with older ones. Keys like the arrows and right Ctrl no longer stay stuck when the link drops.
- Switching Snippets, Key remapper, Window hopper or Share mouse on and off quickly can't leave a second copy running. Window layouts recovers if a window closes while you drag it, and the colour picker no longer reports white where the screen can't be read.
- On Mac, Aru leaves key mappings you made with `hidutil` alone unless you add a rule in Key remapper.
- Now playing picks up a cover that arrives late, and on Mac a line break in a song's name no longer mixes up the details. On Linux, an app with several sounds gets one volume slider.
- End task checks every process first, so a refusal never comes after some have already ended. Switching a startup app off on Linux leaves its menu entries as they were.
- Files dropped on the notch while Shelf's file picker is open stay on the shelf, and undoing Clear shelf keeps what you added since. Notes counts words in Chinese, Japanese and Thai.
- The privacy page lists what Share mouse sends on your own network.
- On Mac and Linux, start-up apps, Keep awake, File in use and Zoom no longer talk about Windows, Task Manager or the wrong keys.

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
