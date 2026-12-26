# Build Aru from source

```powershell
npm install
npm run tauri dev
```

Requirements: Node 20+, Rust stable, and on Windows the Visual Studio Build Tools (Desktop C++) (WebView2 is already on Windows 11), on a Mac the Xcode Command Line Tools (`xcode-select --install`), or on Linux (Ubuntu/Debian names) `sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev libdbus-1-dev`.

Checks:

```powershell
npx tsc -b; npx vitest run; cargo test --manifest-path src-tauri/Cargo.toml
```

Build an installer: `npm run tauri build` (NSIS on Windows). On a Mac: `npm run tauri build -- --target universal-apple-darwin --bundles app,dmg` (needs `rustup target add aarch64-apple-darwin x86_64-apple-darwin`). On Linux: `npm run tauri build -- --bundles appimage,deb`. The AppImage carries its own sound and typing plugins, so build it on Ubuntu 22.04 with `gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-alsa gstreamer1.0-pulseaudio ibus-gtk3 fcitx5-frontend-gtk3` installed too.

**No Windows PC or Rust?** `npm run demo` runs the real interface in your browser against made-up data (`dev/demo/mock.ts`). Open `/dev/demo/?w=notch` for the notch. It's the fastest way to work on panels and styles. See [CONTRIBUTING.md](../CONTRIBUTING.md).

## How it's built

- **Rust** (`src-tauri/src`): IMAP mail and iCal calendars (`mail/`); Gmail, Calendar and OAuth for the optional Google sign-in (`google/`); the money parser (`money/`); the AI limit readers (`usage.rs`), and the Claude Code bridge behind the Agents panel (`agents.rs`). `claude_stats.rs` is an incremental index of Claude Code's logs. Windows integrations live in `system/`: media, audio mixer, colour picker, screen time, stats, controls and image conversion. `notch.rs` handles placement, hover hit-testing and alerts, `bg.rs` runs the background checks, and `snippets.rs` is the keyboard hook behind text snippets.
- **React** (`src`): `notch/` holds the pill, alerts, board and panels. `app/` is the main window, `ui/Led.tsx` is the dot-matrix display, and `styles/` is plain CSS with tokens in `base.css`.

Design notes: [DESIGN.md](../DESIGN.md).
