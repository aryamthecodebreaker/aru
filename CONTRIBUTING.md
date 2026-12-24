# Contributing to Aru

Thanks for helping. Aru is a small app with a few firm rules and a lot of room for polish. You can work on most of the interface in a browser, with no Rust and on any system.

## The rules

1. **Nothing leaves the computer** except what a feature the user turned on needs, and update checks. [PRIVACY.md](PRIVACY.md) lists every destination; a change that adds one updates it. No accounts, servers, API keys or telemetry.
2. **Secrets go in the system's own store** (`secrets.rs`): Credential Manager on Windows, Keychain on a Mac, the keyring on Linux. They're never in the database, logs or settings.
3. **Made-up data only** in tests, screenshots and demo mode. No real emails, names, amounts or accounts.
4. **Amber means live.** Readings that change (the LED, a working agent, unread counts) are amber. Buttons, tabs and switches are white or grey. See [DESIGN.md](DESIGN.md).
5. **Don't break the notch.** It's a click-through window with a Rust hit-test; read "How the notch works" below before touching `notch.rs` or `Notch.tsx`.

## Get set up

You need Node 20+.

```sh
npm install
npm run demo             # just the interface, in a browser, with fake data
npm run tauri dev        # the whole app
```

The whole app also needs Rust stable and your system's build tools: [docs/BUILDING.md](docs/BUILDING.md) lists them for Windows, Mac and Linux.

**Demo mode** needs no Rust and runs on any system. It loads the real React UI with `dev/demo/mock.ts` standing in for every Rust command. Open `http://localhost:1420/dev/demo/` for the main window and `/dev/demo/?w=notch` for the notch. In the browser console, `__aruEmit("notch:hover", true)` opens the board and `__aruEmit("notch:alert", { kind: "agent", title: "Hello", body: "From the console", art: null })` shows an alert. If you add a Rust command, add a fake answer to the mock too.

## Checks (CI runs these on Windows, Mac and Linux)

```sh
npx tsc -b
npx vitest run
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --all-targets --manifest-path src-tauri/Cargo.toml -- -D warnings
```

Please don't run Prettier over the codebase: the style is long lines, and a reformat makes reviews impossible.

## Where things live

| You want to… | Look in |
|---|---|
| Add a notch panel | `src/notch/panels/` (register it in `panels/index.tsx`; it starts behind More, so leave `STARTER` in `dock.ts` alone) |
| Add a pill ticker reading | `src/notch/ticker.ts` (pure, with tests) |
| Add a Rust command | `src-tauri/src/commands.rs`, then `src/lib/api.ts`, then `dev/demo/mock.ts` |
| Add an alert | `crate::notch::alert(app, kind, title, body, art)`; add the kind to `ALERTS` in `src/app/Settings.tsx` so it can be switched off |
| Background polling | `src-tauri/src/bg.rs` (each loop is panic-guarded) |
| Mail parsing / money | `src-tauri/src/mail/`, `src-tauri/src/money/parsers.rs` |
| Claude Code / Codex | `src-tauri/src/usage.rs` (limits), `agents.rs` (live sessions), `claude_stats.rs` (activity) |

## How the notch works

- The notch window is 1480 × 500 CSS px, transparent and click-through. The pill always sits at its centre; the board opens left, centred or right of it with CSS only.
- Windows sends no mouse events to a click-through window, so a Rust thread polls the cursor (every 30 ms near the notch, 90 ms away from it) and hit-tests it against the rectangle the UI reports with `notch_set_hit`. The board opens once the pointer has been on the pill for 300 ms and still for the last 200.
- Aru is open all day, so the closed pill must cost next to nothing: no CSS animation that runs forever on it, and no timer that redraws when nothing changed.
- Size is WebView zoom (`notch.scale`), so the page always lays out at 1480 × 500.

## Good first issues

Look for the [`good first issue`](https://github.com/aryamthecodebreaker/aru/labels/good%20first%20issue) label. Most new panels can be built and tested entirely in demo mode.

## Pull requests

- One change per PR, with a sentence on why.
- In a release PR, update [CHANGELOG.md](CHANGELOG.md) and link the release notes in `docs/releases/`.
- Add a screenshot (demo mode is fine) for anything visual.
- Add or update a test when you change parsing, the ticker, or anything pure.
- By contributing you agree your work is released under the [MIT license](LICENSE).
