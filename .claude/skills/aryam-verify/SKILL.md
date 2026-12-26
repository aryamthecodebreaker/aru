---
name: aryam-verify
description: Check a change to Aru end to end and keep fixing until it is right. Use after changing anything in this repo (notch, panels, main window, Rust, agents, Judge), when fixing a reported bug, and before saying something works.
---
# Verify Aru

Don't say a change works until you have seen it work. Checks that pass prove
each part alone; Aru has shipped bugs with every check green (Judge's Auto
mode allowed nothing, a pop-up said 50% while the panel said 40%). So run the
checks **and** use the thing.

## The loop

1. **Say what should happen**, as the person using it would see it.
2. **Run what fits the change:** `node scripts/verify/run.mjs`. It looks at
   what differs from main and runs only that, in a few minutes. `--list`
   says what it would run, and which GitHub workflows will start by themselves.
3. **Use it yourself** in the real app or demo mode (below), including the
   unhappy ways: nothing set up, offline, long names, the pointer leaving half way.
4. **Look at the pictures** (open the PNGs; don't assume). Cut-off text, wrong
   spacing, amber on something that isn't live, words a new user wouldn't get.
5. **Check it agrees.** If the same fact shows anywhere else (pill, Home, the
   panel, the main window, a pop-up, the system's own settings), compare them.
6. Anything wrong: fix it and go back to 2. Re-run only what failed while
   fixing, then `run.mjs` once more at the end. Stop when a whole round finds nothing.
7. **Report** what you saw, on which system, and what nobody has tested.

## Fixing a bug someone found

Make it happen first, with a check that fails. Then fix it, and see the same
check pass. One bug is one small check, added to the file that already covers
that part (never a new workflow per bug), and fast: under a few seconds. Never
delete, skip or loosen a check to save time; choose which ones run when.

| The bug is in | Add the check to |
| --- | --- |
| What a panel or window shows or does | a `scenario(...)` in `scripts/demo-check.mjs` |
| Two places that disagree | `S01-places-agree` in the same file |
| A calculation or wording | the `*.test.ts` beside the code |
| Rust: reading the system, parsing, rules | `#[cfg(test)]` in that file |
| Claude Code asking, Judge, sessions in the list | a `check_...` in `scripts/verify/claude.py` |
| The real window: opening, clicks, waking, memory | `scripts/verify/app.py` |
| The notch on other Linux window managers, and what a release AppImage does there | `scripts/verify/desktops.sh Aru.AppImage` |
| The notch and the keyboard on Hyprland | dispatch `hyprland-smoke.yml` (it needs a graphics device, which the container lacks) |
| Whether a release AppImage can be heard (timer chime, focus sounds) | `scripts/verify/sound.sh Aru.AppImage` |
| Installed Aru on Windows | `scripts/verify/installed.ps1` |

Prove a new check can fail: break the code on purpose, see FAIL, put it back.

## Using it yourself

**Demo mode** (interface only, any system, seconds). Made-up data, no Rust:

```sh
npx vite --port 1420 &
NODE_PATH=$(npm root -g) node scripts/demo-check.mjs --only S01,notch-panels   # pictures in demo-check/
NODE_PATH=$(npm root -g) node scripts/demo-check.mjs --jobs 4                  # all of them, about 2 min
```

For anything else, drive `http://localhost:1420/dev/demo/?strict` (main window) or
`?w=notch&strict` with Playwright: `__aruEmit("notch:hover", true)` opens the board.

**The real app on Linux**, in a made-up desktop and home folder. You move the
mouse, press keys and read the screen as text:

```sh
scripts/verify/app.py setup        # once: system packages
npm run build && cargo build --features tauri/custom-protocol --manifest-path src-tauri/Cargo.toml
scripts/verify/app.py start        # as a new user; --keep keeps the last data
scripts/verify/app.py click "Skip tour"
scripts/verify/app.py panel System # opens it and prints what it says
scripts/verify/app.py shot system  # then look at the picture
scripts/verify/app.py main Settings
scripts/verify/app.py freeze 30    # stopped dead for 30 s, as in sleep: does it wake?
scripts/verify/app.py leaks 18     # open and close panels; does memory grow?
scripts/verify/app.py check        # still running, no crash or stall in the log
scripts/verify/app.py stop
```

**Real Claude Code, real clicks.** A stand-in server hands out the requests, so
it needs no account and costs nothing. Run it for any change to agents,
Judge, "Always allow" or the hooks:

```sh
python3 scripts/verify/claude.py          # allow, deny, twins, judge-auto, disconnect
python3 scripts/verify/claude.py judge    # just one
```

`linux-smoke.yml` runs this too. Real Codex and Copilot: `agents-smoke.yml`. `ARU_EXE=/path/to/aru` points both scripts at another build.

**Windows and Mac** differ in fonts, windows and system readings, so the Linux
app proves nothing about them. Use the workflows: `win-qa.yml` and `mac-qa.yml`
walk the whole app, and the smoke workflows each cover one part. Their first
lines say what. Start one with

```sh
gh api -X POST repos/aryamthecodebreaker/aru/actions/workflows/win-qa.yml/dispatches -f ref=<branch>
```

Pictures are in the logs as base64 between `=====BEGIN name` and `=====END`.
Mac machines can take hours to arrive: use `macos-15-intel`, and carry on meanwhile.

## What can't be checked here

Say so in the report instead of implying it passed:

- **Real sleep and wake.** `freeze` stops Aru's processes; it can't show what
  Windows or a graphics driver does on waking.
- **Apple-chip Macs** when no machine is free, a real camera notch, two screens on a Mac.
- **Real Bluetooth devices, laptop batteries, brightness keys.** Runners have none.
- **Real mail providers.** Demo mail is made up; `mail-probe.yml` only checks refusals.
- **Looks good to a person.** You can judge it; the person decides.

Before a release, use **aryam-verify-release**. `docs/TESTING.md` has every case ID.

This repo is public: made-up names and data only, in checks, pictures and reports.
