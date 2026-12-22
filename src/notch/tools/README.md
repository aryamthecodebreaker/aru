# Tools panel

Aru's own take on everyday power tools: one grid in groups, next to the
System panel (and a tile on Home). Names, looks and code are Aru's own.

## Adding or finishing a tool

Every tool already has its two files. Fill them in; nothing else needs
editing, so threads working on different tools never touch the same file.

1. **`src/notch/tools/<id>.tsx`** exports `tool: ToolDef` (see `types.ts`).
   Set `status: "ready"` only when it works end to end on every platform in
   `platforms`. Open it one of three ways:
   - `Comp`: its own screen inside the Tools panel (gets `ToolCtx`:
     `go(panelId)`, `pickColor()`, `pickFont()`, `flash(title, body)` for
     good news and `fail(error)` for anything that went wrong),
   - `run(ctx)`: a one-shot action (from the command bar, the bar closes
     first and `flash` shows on the notch),
   - `panel`: an existing panel that already does the job.
   `words` make it findable in the command bar and the panel search, `group`
   says where it sits in the grid, and `isOn` lights the "On" mark while it
   works in the background. `takesFiles` sends files dropped on the notch to
   the tool's `PathPicker` while it's open.
2. **`src-tauri/src/tools/<id_with_underscores>.rs`** has
   `call(app, action, args) -> Result<Value, String>`, reached from the UI as
   `api.tool<T>("<id>", "<action>", args)` (runs on a worker thread, may
   block), and `start(app)` for background work (hooks, timers), started
   once at launch. Keep platform code behind `#[cfg(windows)]` /
   `#[cfg(target_os = "macos")]` with a plain error on the other OS.

Settings: use `useSettings()` / `useJsonSetting()` in the UI with keys
prefixed `tool.<id>.`; Rust reads them with `db::get_setting`.

The board closes when the pointer leaves it. Keep anything typed or half done
with `createSession` (`src/lib/store.ts`) instead of `useState`.

Every action needs a made-up answer in `dev/demo/tools.ts`:
`scripts/demo-check.mjs` opens every tool as Windows, Mac and Linux and fails
on a missing one, on a page error, and on anything wider than the board.

Shared files (only if you must): new `windows` crate features in
`src-tauri/Cargo.toml`, CSS in `src/styles/panels.css` under a
`/* tool: <id> */` comment, and a test file `src/notch/tools/<id>.test.ts`.

## Who owns what (v0.3.0)

- Lead ("Add PowerToys-style tools to Aru"): text-grab, paste-as, auto-dark,
  pin-on-top, keep-awake, colour-picker, command-bar, app-launcher,
  image-resizer, the panel itself, integration and the release.
- "Build screen and mouse tools": screen-ruler, mouse-helpers, window-crop,
  zoom-draw, drag-windows, accent-picker.
- "Build file tools": bulk-rename, file-in-use, quick-look, file-templates,
  file-previews, registry-viewer, hosts-file, env-vars.
- "Build window and keyboard tools": window-layouts, app-sets, key-remapper,
  shortcut-sheet, share-mouse, command-helper, monitor-controls,
  window-hopper.
