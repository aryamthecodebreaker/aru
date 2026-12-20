# Aru Judge (Experimental)

Judge is a local permission helper for Claude Code CLI. It is not a sandbox. It has no model, remote service, account, API key, telemetry or additional runtime. The rules ship with Aru under the same MIT license.

## Start with Assisted

1. Open **Settings → Claude Code**. Connect Claude Code and enable **Approve from the notch**. Start a new CLI session so it loads the hooks.
2. Open **Agents** in the notch. Pick **Assisted**. The next supported permission card shows a suggestion and reason. You still choose Allow once, Deny or Answer in terminal.
3. For a trusted project, pick **Auto**, select one Claude Code session, check the folder and session ID, then click **Enable Auto**. This only affects new requests. Other sessions stay manual.
4. Use **Stop Auto** to return to Manual. Auto also resets when the corresponding session ends or restarts, on a reported folder change, on disconnect, when notch approvals are disabled or when Aru quits. Judge always starts in Manual.

## Which requests can be answered?

| Request | Judge behavior |
| --- | --- |
| Structured Read of an existing source file under the selected project | Allow only when all checks pass |
| Paths suggesting credentials, private profiles, or Aru or agent settings | Block |
| Recognized recursive deletes, disk formatting, force pushes or downloads combined with shell interpreters | Block |
| Shell commands including Git, tests, package installs and scripts | Ask unless a block rule matches |
| Edits, writes, searches, unsupported inputs and uncertain paths | Ask or defer to Claude Code |

In Assisted, even a Block is a recommendation. Auto can send an allow or deny only for a matching CLI session. The existing hook must be enabled and Claude Code must request a decision. An Ask waits for you. With no answer in time, Claude Code can ask normally. Unsupported hosts, plans, interactive questions and requests too large to review follow Aru's existing handoff. Codex monitoring remains read-only.

Only the exact Read input containing a single absolute file_path can earn Allow. Judge checks the session, working directory, pinned canonical root, path components, link metadata and file type. Eligible extensions are rs, ts, tsx, js, jsx, css, html, md, py, go, java, c, cpp and h. Relative paths, parent traversal, hidden components, ambiguous names, missing files, symbolic links below the root and Windows reparse points require review. A slow evaluation cannot auto-allow. Unknown shell syntax never earns Allow.

## Limits and privacy

Choose a trusted local folder. Files with ordinary names can contain secrets. Judge checks metadata and names, never file contents. Claude Code can read an allowed file and handle it according to its own settings. The operating system may access storage on mounted drives. Avoid network mounts. File replacement between a check and a read is possible. Name-based blocks cannot recognize every shell spelling or alias. Keep Claude Code's native permissions and isolation in place.

Judge handles only PermissionRequest events delivered to Aru. It cannot restrict actions Claude Code already permits, enforce policy when Aru is unavailable, or control what a user approves in a terminal. No new listener or background polling is added.

**Recent decisions** keeps up to 32 evaluations in memory, newest first. It includes time, suggested verdict, rule ID, reason and routing outcome. “For review” describes a recommendation, not the user's final choice. “Auto · sent” means the hook acknowledged receipt, not that a tool ran. “Auto · unconfirmed” means no acknowledgement arrived. Clear the list in Agents or quit Aru. History excludes command strings, file paths, session IDs and prompts.

## Verification

Run the standard interface build and tests, then run cargo test --locked --manifest-path src-tauri/Cargo.toml. The demo checks cover the selection and confirmation flow. Rust tests cover rule boundaries, malformed inputs, session isolation, local history and filesystem checks.

Before release, verify a real Claude Code CLI prompt on each platform, switch modes while a prompt is pending, test two sessions in the same folder, verify terminal fallback, and measure the incremental idle memory and decision latency on representative machines.
