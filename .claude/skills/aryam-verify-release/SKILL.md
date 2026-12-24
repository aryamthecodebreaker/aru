---
name: aryam-verify-release
description: The full check of Aru around a release - every test once before it, then the installed app used on a real computer after it. Use when preparing or publishing a version, or when asked if a released Aru is healthy.
---
# Verify a release of Aru

Day to day, `aryam-verify` runs only what a change needs. A release runs
everything, once, on the exact commit that ships.

## Before publishing

1. `node scripts/verify/run.mjs --all`: everything this computer can check.
2. `node scripts/verify/run.mjs --list` on the release branch names the
   workflows that start by themselves. Start these by hand if they aren't in
   that list: `win-qa.yml`, `mac-qa.yml`, `linux-smoke.yml`, `soak.yml`,
   `agents-smoke.yml`, `update-smoke.yml`, and the smoke test of each part that changed.

   ```sh
   gh api -X POST repos/aryamthecodebreaker/aru/actions/workflows/<name>.yml/dispatches -f ref=<branch>
   gh api "repos/aryamthecodebreaker/aru/commits/<sha>/check-runs?per_page=100" --jq '.check_runs[] | "\(.conclusion // .status)  \(.name)"'
   ```

3. A failure is real until its log says otherwise. Re-run only what failed.
   Don't change the commit after the checks: a new commit needs them again.
4. Go through the release notes line by line and use each thing they promise.
5. Publishing needs the owner's yes.

## After publishing

`install-smoke.yml` starts by itself: it installs from tryaru.app and, on
Windows, uses what it installed. Then do the same on a real PC, with the
owner's leave, because only that has their accounts, screen, headphones and other apps:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\verify\installed.ps1 -Wait 600
```

It waits until nobody is using the PC, opens each panel with the mouse and
checks that the notch answers, that unread mail, battery and Bluetooth agree
between panels and with Windows, that agents can be told apart, and that the
log has no crash or freeze. It prints numbers, not mail or names; `-Words` and
`-Pictures` do show them, so keep those out of public places.

- Check the version it prints is the new one: Aru updates itself only when idle.
- Run it again **after the PC has slept and woken**, and after a day of use.
  Freezes and leaks have only ever shown up there.
- Only one session uses the screen at a time. Don't start Aru from a remote
  session: it dies with the session. Use `explorer.exe "<path>\aru.exe"`.

## Report

One table: what was checked, on which system, passed or not. Then the list of
what nobody tested this time (Apple-chip Mac if no machine came, sleep, real
headphones). Never leave that list out.
