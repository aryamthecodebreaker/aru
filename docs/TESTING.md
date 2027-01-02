# Testing and releasing Aru

What has to be true before a release goes out, which checks prove it, and
where each check runs. A missing result is never a pass: write "untested"
when the hardware or account isn't available.

## The checks

`node scripts/verify/run.mjs` runs the ones that fit what you changed;
`--all` runs everything this computer can, before a release. How to use them
together, for people and coding agents: `.claude/skills/aryam-verify/SKILL.md`.

| Check | Runs | What it proves |
| --- | --- | --- |
| Type check, build, Vitest | `ci.yml`, Windows, macOS and Linux | Pure logic (ticker, money, dates, pacing). |
| Clippy and Rust tests | `ci.yml`, Windows, macOS and Linux | Native code compiles and its tests pass on each OS. |
| Demo checks | `demo-checks.yml`, Linux browser | Every notch panel and main-window section renders against the mock with no unknown command and no page error, at normal and narrow widths, plus the scenarios below. Screenshots and `results.json` are uploaded. |
| The real app, read and clicked | `scripts/verify/app.py`, Linux | It starts, opens, says what it should, wakes after its processes were frozen, and doesn't grow. |
| Real Claude Code | `scripts/verify/claude.py`, Linux | Claude Code asks Aru, the notch shows it (each one, when it asks several things at once), and Claude Code does what was clicked; Judge's Auto answers something and never a deletion. |
| The installed app | `scripts/verify/installed.ps1`, Windows; also in `install-smoke.yml` | A released Aru opens, its panels agree with each other and with Windows, and its log is clean. |
| Mac walkthrough | `mac-qa.yml` (manual) | The real app launches on a macOS runner and each panel opens. |
| Mac and install smoke | `mac-smoke.yml`, `install-smoke.yml` | Installers install, start and uninstall. |

Run the demo checks locally:

```sh
npx vite --port 1420 &
node scripts/demo-check.mjs --jobs 4   # --loose to warn instead of fail
```

Playwright isn't an app dependency: `npm i --no-save playwright` first, or
use a global install with `NODE_PATH`. The browser clock is fixed to
Wed 9 Dec 2026, 14:05, so every run renders the same board.

Demo mode in strict mode (`?strict`) throws for any command
`dev/demo/mock.ts` has no answer for, naming the command and fixture (never
its arguments). Window and OS plumbing that does nothing in a browser is in
an explicit null list at the bottom of the mock. A new command needs a fake
answer in the same change.

Seeded scenarios use `?fixture=<name>`; each starts healthy and moves on
when the check calls `window.__aruStep()`, so no check sleeps for real time.

## Regression matrix

Case IDs come from the December 2026 review. "Gap" means main doesn't meet
the invariant yet: the check reports it without failing CI, and the change
that fixes it removes the gap marker in `scripts/demo-check.mjs`.

| ID | Transition | Required invariant | Where it's checked | Status (16 Dec) |
| --- | --- | --- | --- | --- |
| S01 | New mail arrives; the same facts on Home, their panel and the main window | Unread mail, next event, agents, battery, AI limits and money say the same everywhere | Demo `S01-places-agree` | Automated |
| M01 | Two errors, then one good zero, then two good zeros | Unavailable, partial, then clear. Never earlier. | Demo `M01-mail-offline`, `src/lib/mailsummary.test.ts` | Fixed (PR 39): "Mail unavailable", then "N of M checked". |
| M02 | One message read and another arrives | List refreshes despite the unchanged count | Mail panel refreshes on each check (`mailGen`, PR 39) | Not automated yet |
| D01 | 20, 21 and 101 same-day expenses | Daily totals match the complete query | Rust `day_summary_counts_every_row_not_only_the_recent_ones` | Automated (PR 39) |
| D02 | Hidden INR purchase and a USD deposit | Hidden excluded, currencies separate | Rust `day_summary_skips_hidden_rows_and_keeps_currencies_apart` | Automated (PR 39) |
| K01 | A waiting row appears before the selected Join | The selected occurrence survives | `src/notch/cmdselect.test.ts` (pick kept by id; Join id = occurrence key) | Automated (PR 39) |
| K02 | Selected event is cancelled | Enter launches nothing until reselected | Calendar thread | Not automated yet |
| P01 | Agent A, song, agent B, expiry of A | B stays reachable, A can't be answered | Demo `P01-collision` (run twice, same tree) | Covers both agents (PR 40) |
| P02 | Allow clicked but Claude never takes the answer; a Claude desktop app request | Notch says it didn't arrive; desktop app requests get Allow too (the hook runs alongside the app's prompt, first answer applies) | Demo `P02-allow-undelivered`, Rust `hook_reads_answer_and_acks` / `no_ack_means_not_delivered` / `notices_when_hook_hangs_up` | Hook acks the answer |
| P02 | Summary-only request or double click | No incomplete authorisation, at most one response | Agents thread | Not automated yet |
| P03 | Claude asks two questions and has a plan; Codex asks to run a command | Exactly what was picked and typed is sent; nothing can be sent half answered | Demo `P03-questions-and-plans`, Rust `questions_go_back_with_their_answers` / `plans_start_or_go_back_with_a_note` | Automated |
| P04 | Real Codex asks; "Show terminal" with two tabs of the same name | Aru's hook starts, Codex obeys Allow and Deny, keys land in the right tab | `agents-smoke.yml` (Windows and Mac) | Run by hand after changing agents.rs or terminal.rs |
| P05 | Antigravity uses a tool, asked about or not | Only what Antigravity would ask about reaches the notch; Allow and Deny are obeyed; without an answer Antigravity asks itself | `scripts/verify/antigravity.py` (Linux, real clicks), `agents-smoke.yml` (Windows and Mac), Rust `antigravity_ask::tests` | Run after changing antigravity_ask.rs, and when Antigravity changes: which mode it is in comes from its own records |
| P05 | Copilot wants to change a file; Kilo wants to run a command; OpenCode has a question; OpenCode 2 runs two folders from one process | The whole change is shown before Allow; the question says where to answer; both folders stay on the board | Demo `P05-copilot-and-opencode`, Rust `copilot::tests` / `opencode::tests` / `two_sessions_of_one_process_both_live` | Automated; run the real tools by hand after changing copilot.rs, opencode.rs or opencode_plugin.js |
| P06 | Claude Code isn't connected; a project thread and a chat without a folder ran in the Claude app | Each session shows by itself under its own name, stays as done after it closes, and the list says cloud conversations don't show | Demo `P06-claude-without-setup`, Rust `claude_sessions::tests` / `a_finished_app_session_stays_for_a_while` | Automated; run real Claude Code by hand after changing claude_sessions.rs |
| P08 | Claude Code runs in the Claude app or VS Code, which have no status line; or the last reading is from before a reset | The limits still reach Aru, and a dash on Home says when a number comes | Demo `P08-claude-limit-missing`, Rust `usage::tests::claude_limits_come_from_whoever_spoke_last`, `scripts/verify/claude.py limits` with real Claude Code | Automated; the Claude app itself by hand |
| W01 | A notification arrives: feature off, on, Do not disturb, app switched off, full screen, a meeting alert up, several at once, one replaced by the next, an older app's layout, a website | Every one shows once, only when it may; never covers a question, meeting or timer but waits behind it; Windows' own notices stay hidden; and what it says is never written to disk | Demo `W01-notifications`, `notifications-smoke.yml` (real ones, Windows 11), Rust `notifs::tests`, `notifQueue.test.ts` | Automated |
| W02 | Two devices run low while a meeting alert is up | The meeting stays, then each device is told in turn | Demo `W02-devices-wait-their-turn`, `ticker.test.ts` | Automated |
| T00 | Start, pause, resume, stop a timer | Each control changes only that timer | Demo `T00-timer-controls` | Passes |
| T01 | Long timer text and a second ticker item | Second item appears within the cycle | Timers thread (`ticker.test.ts`) | Not automated yet |
| T02 | Pick the Pomodoro's focus and break minutes | Both are used and kept; wrong lengths can't start | Demo `T02-pomodoro-lengths`, `timers.rs` | Passes |
| T02 | Sleep, wake, restart and overdue timer | One outcome, no replay storm | Native, needs a real machine | Untested |
| C01 | New York spring and autumn weeks | Seven local dates, correct exclusive end | Vitest in `src/lib/dates.test.ts` (`TZ=America/New_York`) | Automated |
| C02 | Visible calendar fails, local event stays | Coverage warning without losing the local event | Calendar thread | Not automated yet |
| R01 | Settings edited between connect and disconnect | Unrelated and newer settings survive | Rust `usage::tests::connect_then_disconnect_gives_back_what_was_there`, `disconnect_leaves_a_status_line_the_user_changed` | Passes |
| R02 | Canary strings in diagnostic inputs | No copied text, path, title or app name in output | Rust `diagnose::tests::report_never_contains_what_was_read`; Mac smoke fails if the marker text appears in `--diagnose` | Passes |
| G02 | Google's page closed before signing in | Cancel, Open the page again, and the button comes back by itself when you return; a page finished late still signs in | Demo `G02-google-page-closed`, `scripts/verify/google.py`, Rust `cancel_ends_the_wait_for_google` | Automated against a stand-in |
| G01 | No account yet: Sign in with Google on the notch, in Settings and in the setup window | Google's one-page setup opens, the key is found in Downloads and the sign-in page opens by itself; a second account gets its own key; both renew after a restart; Gmail left off gets a "Turn on Gmail" button | Demo `G01-*`, `scripts/verify/google.py`, Rust `google::oauth::tests` | Automated against a stand-in; Google's own pages need a person with a Google account |
| F01 | Fresh install, Skip, start a timer | No credential prompt, one visible timer | Demo `F01-fresh-skip-tour`, `F01-fresh-timer` | Passes: Skip and Esc only close the tour; Inbox shows a Connect email button instead of a sign-in form. |
| W04 | Weather at the smallest board, °C and °F | All 12 hours fit, wheel doesn't move the board | Demo `W04-weather-hours-*` | Passes (issue #4) |
| N02 | The closed pill: each message effect, nobody at the computer, hidden by a full-screen app, battery saver, a song playing | One frame per new picture; still when nobody is there or it is out of sight; in battery saver only text that has to crawl moves; the song's bar doesn't glide | Demo `N02-pill-redraws`, Rust `looks_at_the_pointer_only_as_often_as_it_must` | Automated |
| C01-world-clock | World clock: add a country by name, type a time, convert from another clock | Ten clocks to start, typed country added, New York reads the right converted time, clicking a clock makes it the source | Demo `C01-world-clock` + `src/lib/worldclock.test.ts` | Passes |
| W05 | Chrome side tabs: one profile, all Gmails, a profile that is closed | Every open window of that profile moves at once, others stay; a closed one waits and moves on opening | Demo `tools-chrome-tabs`, Rust `chrome_tabs::tests`, and `real_chrome` drives the real Chrome in tools-smoke.yml | Automated; a signed-in, syncing Google account is not |
| W06 | Linux: pick a colour, measure, zoom and draw, crosshairs, click rings, Ctrl twice, wrap; Esc and right-click | The size and colour are copied, the overlay goes, the app before gets the keyboard back; none of it shows on Wayland | `scripts/verify/linux-tools.sh` on Openbox, bspwm, i3, Xfwm4, Metacity | Automated; two real screens are not |
| W09 | Windows: a program with a Windows name in the wrong folder, one nobody signed in the temp folder, a hidden script, a new scheduled task, a microphone in use | Each is worth a look with its reason, Windows' own aren't, ending it works, "I know this one" sticks, and closed the panel reads nothing | Demo `W09-whats-running`, `scripts/running_smoke.mjs` (`tools-smoke.yml`), Rust `running::tests`, `running.test.ts` | Automated; no real spyware was tried |
| W08 | Mac: type a shortcut, pin a window and cover it, click the copy, move and close the window | The text goes in, the copy shows only while it's needed and follows the window | `scripts/verify/mac-tools.py` (`tools-smoke.yml`) | Changing brightness on a real screen is untested |
| W07 | Linux: bring a window forward, pin it, half the screen, save and open an app set, grab text, command helper, a variable in PATH | Each does its job in the real app; what the window manager can't do isn't offered | `scripts/verify/linux-tools.sh` on Openbox, bspwm, i3, Metacity; package names on 7 distributions (`package-names.yml`); variables in real shells (Rust tests, also on macOS) | Automated; the Hosts file's password window was tried by hand, and the Mac variables screen only through its tests |
| W10 | Open Cloud tasks from behind More and from Tools; send Claude Code a task with a model; a project that isn't on GitHub; say no; send another message | The task and its link are listed, the question is Claude Code's own words, no starts nothing and keeps the text | Demo `W10-cloud-tasks`, Rust `cloud_tasks::tests` (a stand-in in a real terminal) | Automated; the real cloud needs a signed-in paid Claude plan, so try one "hi" by hand |
| W10 | In Cloud tasks pick T3 Code: closed, a task, a question it asks, its answer; then Agents, and Allow with Claude Code connected | A closed T3 Code says so; the answer and the question show in the notch and a reply reaches it; its sessions say Show T3 Code; Allow does what was clicked | `scripts/verify/t3.py` (Linux, the real T3 Code, real clicks), demo `W10-t3-code`, Rust `t3::tests` | Run after changing t3.rs or agent_apps.rs, and when T3 Code changes; Windows and Mac were last tried by hand on 2 Jan 2027 with T3 Code's desktop app, and the other agents' limits need real accounts |
| L01 | Translate: tool and `translate hello to tamil` | Indian languages first, opens Google Translate in the browser with the text filled in; nothing leaves Aru before the click | Demo `L01-translate` + `src/lib/translate.test.ts` | Passes |

Store evidence by case ID, platform and commit: the `demo-check` artifact
of each run holds `results.json` and screenshots.

## Platform matrix for a release

A source version, an installer that exists, and behaviour someone saw on
the OS are three different claims. Each release note says which were
checked, per channel:

| Channel | Evidence needed | How |
| --- | --- | --- |
| Windows installer (.exe) | Hash, clean install, upgrade from the last release, starts at login, uninstall | `install-smoke.yml`, then a real PC |
| Microsoft Store (MSIX) | Aru's own updater stays off; an update while it runs brings it back; coding agents still reach it, and stay quiet once it's removed | `store-package.yml` on a clean machine. The Store's side needs a copy from the Store |
| macOS Apple silicon | Launches, pill beside the camera notch, permission prompts, update | `mac-qa.yml` for launch; notch placement needs a real Mac |
| macOS Intel | The universal .dmg has an x86_64 slice and launches | `lipo -archs` on the built app (not automated yet); launch is untested without an Intel Mac |

Tauri's updater signature protects the update download. It is not
Windows publisher signing or Apple notarisation; neither is in place today
(see `CODE_SIGNING.md`), so release notes keep the "Run anyway" and "Open
Anyway" steps.

`two-screens-smoke.yml` adds a virtual second screen to a Windows machine and
drags the notch across, unplugs and replugs the screen, follows the mouse,
changes the scale, and checks that Aru is missing from a screen grab only
when asked. On real displays, before calling a release done: drag near an
edge, unplug a display, sleep and wake, and play a full-screen video (the pill tucks away, or stays with
**Stay on top of full screen** on; on Linux `desktops.sh` covers X11, except
GNOME, and MATE and Wayland don't offer it). On a Mac also check a
menu-bar-only session.

## Release gates

| Gate | Evidence | If it fails |
| --- | --- | --- |
| Frontend | Build, vitest, demo checks with no new failure | Hold that change and reproduce it in demo mode |
| Native | Clippy and Rust tests on Windows and macOS, plus the smoke workflow for what changed | Name the failing platform in the notes; don't claim parity |
| Upgrade | Settings, notes, pinned clips, hidden transactions and running timers survive an update from the last release | Stop the rollout; restore only a copy that was checked |
| Data | A schema change is additive and runs twice cleanly; the previous version still opens the upgraded database | Don't ship it |

Stop an automatic rollout for any channel that loses a running timer,
offers the wrong action, or fails a clean upgrade. For a correctness bug,
roll forward to "unavailable" rather than back to a misleading all-clear.

Every release note names the operating systems it was tested on, what is
still untested, and anything a user will notice after the restart.

## Idle cost

Aru runs all day, so the cost of a closed pill matters more than bundle
size. Machine stats (CPU, memory, network, battery) are read every 2 s only
while the board is open, every 5 s while the closed pill rolls CPU or
memory, and once a minute otherwise (`src/notch/pace.ts`). Opening the board
reads straight away.

A sign asks for a frame only when its picture changes (`src/ui/Led.tsx`), and
nothing that is on show for long may have a CSS transition or animation that
never ends: either makes the web view redraw the notch 60 times a second.
After a minute without a key or the mouse, the pill holds still and the
hover loop looks at the pointer 5 times a second (`look_again` in `notch.rs`).
`N02-pill-redraws` in the demo checks guards the page's side.

To measure a change, on the same machine and plugged in:

1. Closed pill, no accounts, 15 minutes: CPU time, wakeups, memory, disk.
2. Open and close the board 100 times: memory after settling should be flat.
3. First command-bar query and first `:emoji`: keypress to painted results, then warm.

Run five matched trials and an idle pass on battery. Record OS build,
hardware, power mode and display count, and report the median with the raw
values. Keep timings local; Aru has no telemetry.

## Memory

Aru sits beside everything else all day, so it has to stay light. What keeps
it that way:

- The main window is made when it is first opened, not at start, and let go
  a minute after it is closed (`show_main_at` / `hide_main` in
  `src-tauri/src/lib.rs`). Starting at login costs only the notch.
- On Windows the notch page is asked to use less memory (WebView2's low
  memory target) after 30 s with nobody near it, and goes back to normal as
  the pointer comes within reach, before the board opens
  (`webview_memory_low` in `src-tauri/src/notch.rs`).
- Parts of a window that aren't on screen when it opens are read when they're
  first shown (`later` in `src/ui/later.tsx`). Big data is fetched, not
  imported, so it can be let go again (`useEmoji` in `src/lib/emoji.ts`).

Checks:

- `.github/workflows/memory.yml` builds Aru on Windows and measures it the
  way Task Manager does (Aru plus its WebView2 processes, private working
  set) idle at login, with the main window open, and after closing it
  (`scripts/mem-check.ps1`). It fails a change that goes over
  `scripts/memory-budget.json`, and measures the latest release beside it
  for comparison. If a change needs a higher budget, say why in the PR.
- The same workflow then times both (`scripts/speed-check.mjs`): starting,
  opening the board, every panel twice and the main window, and measures
  memory again after all that use. These are printed, not judged. Compare
  only numbers from one run: runners differ.
- `P01-board-memory` and `P01-main-memory` in `scripts/demo-check.mjs` open
  and close the board through every panel, and switch every main section,
  many times over: after garbage collection the JS heap, DOM nodes and
  listeners must come back to where they were, and each window's settled
  heap must stay under its budget.

## Start time

Opened by hand, Aru makes its main window first and then the notch; at
sign-in, only the notch. What nothing on screen waits for (tools, agents,
volume, Bluetooth, news, updates) starts on another thread (`after_start` in
`src-tauri/src/lib.rs`), because no page can draw while the main thread is
busy. Put new start-up work there unless it has to be on the main thread.

- `aru.log` has a "started in" line for each start, with the time every step
  took (`src-tauri/src/start.rs`), so a slow start on a real PC can be read
  afterwards. It ends when the pill is drawn.
- `.github/workflows/start-time.yml` (by hand) times this version and the
  latest release on one Windows machine, taking turns
  (`scripts/start-check.mjs`): opened by hand and at sign-in, with and
  without everything already in memory. A runner's disk is slow, so the runs
  with nothing in memory show the order of things, not what a PC would take.
- Most of a start is WebView2 itself. Browser switches (no background
  network, no proxy lookup, no GPU, a spare page) made no difference worth
  having when tried on 23 December 2026.
