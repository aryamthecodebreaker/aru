# Aru Judge (Experimental)

Judge helps you answer Claude Code's permission requests from the notch. It follows fixed rules on your computer: no AI model, no account, no API key, nothing sent anywhere. It is not a sandbox.

## Start with Assisted

1. Open **Settings → Claude Code**. Connect Claude Code and turn on **Approve from the notch**. Start a new Claude Code session so it loads the hooks.
2. Open **Agents** in the notch and pick **Assisted**. Each new request then shows a suggestion (Allow, Ask or Block) and why. You still choose. Assisted stays on when Aru restarts.
3. For a project you trust, pick **Auto**, choose one Claude Code session, check its folder and click **Enable Auto**. It works for sessions in the terminal and in the Claude app. Other sessions are not affected.
4. **Stop Auto** goes back to what you had before. Auto also ends when the session ends or restarts, when you disconnect Claude Code or turn off notch approvals, and when Aru quits. It carries on when Claude Code compacts its history, and when Claude moves into a folder inside the project.

## What the rules say

| Request | Judge |
| --- | --- |
| Edit or write a source file inside the project | Allow |
| Read a source file inside the project (Claude Code seldom asks for this) | Allow |
| The project's own checks, written plainly: `npm test`, `npm run build`, `cargo clippy`, `go vet`, `pytest`, `tsc --noEmit` | Allow |
| Deleting folders, formatting disks, force pushes, running code straight from a download | Block |
| Credentials, keys, browser profiles, and Aru's or an agent's own settings, by name | Block |
| Everything else: other commands, installs, commits, pushes, web pages, settings and data files, anything outside the project | Ask, with what it does when Judge can tell |

In Assisted, a Block is only advice. In Auto, Allow and Block are answered for you, and Ask waits for you as usual. When Auto blocks something, Claude is told why and asked to check with you before trying another way.

**Allow is narrow on purpose.** A file must exist inside the project (or be new, in a folder that exists), have a common source code extension and an ordinary name, and not be reached through a link. Files that instruct agents, such as `CLAUDE.md` and `AGENTS.md`, always ask. A command must be one of the known checks with plain arguments. `&&` between two checks and a tail like `2>&1 | tail -20` are fine; any other shell syntax asks. The scripts Judge knows are `test`, `build`, `lint`, `format`, `typecheck`, `type-check` and `check`. While Claude is in plan mode, only reads can be allowed.

**Auto lets a project run its own code.** Claude can change a source file and then run the tests that use it, without asking you. Only turn it on for a project you trust, and keep Claude Code's own permissions and isolation in place.

## Limits and privacy

Judge only sees the requests Claude Code sends to Aru. It can't restrict what Claude Code already permits, and it does nothing while Aru is closed. Claude Code reads files inside the project without asking anyone, `.env` included; to stop that, add a deny rule such as `Read(./.env)` with `/permissions` in Claude Code. Blocks go by recognizable commands and names, so they can't catch every spelling or alias. An ordinary file name can still hold a secret: Judge never opens your files. A file could change between the check and its use. Avoid network drives.

**Recent decisions** keeps the last 32 in memory: the time, verdict, rule, reason and what happened. "For review" means it was left to you, "Auto · sent" that Claude Code received the answer, and "Auto · unconfirmed" that it didn't confirm. Commands, paths and prompts are never kept. Clear the list in Agents, or quit Aru.

Questions, plans, requests too long to show, and other agents such as Codex aren't judged.

## Checking changes to Judge

`cargo test --lib judge` covers the rules, the session and folder limits, and links. The demo checks cover the controls. Before a release, try a real Claude Code session with Auto on: an edit, `npm test`, a blocked delete, and `cd` into a folder.
