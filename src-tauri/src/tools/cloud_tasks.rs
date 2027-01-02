//! Cloud tasks: hand Claude Code a task that runs in the cloud, on the user's
//! own Claude plan, and send it more messages later.
//!
//! Aru only runs the Claude Code that is installed, the way its docs describe:
//! `claude --cloud "<task>"` starts one, `claude -p --cloud <id>` sends a
//! message. Signing in, and everything sent, stays between Claude Code and
//! Anthropic; Aru never reads or keeps a sign-in.
//!
//! Starting needs a real terminal, so it runs in one nobody sees. What it
//! prints is kept as a screen, for two things: the new session's id, and the
//! questions Claude Code can ask first (trust this folder, upload a project
//! that isn't on GitHub). A question is shown as it is and only the user
//! answers it. Closing it instead starts nothing.
//!
//! Neither command says what Claude answered or when it's done, so Aru
//! doesn't claim to know either.
//!
//! Checked by hand against Claude Code 2.1.355 on Windows.
//!
//! The panel can also hand a task to T3 Code, which runs it on this computer:
//! see `t3`.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::AppHandle;

use crate::t3;

const TOOL: &str = "Cloud tasks";
/// The names Claude Code takes for its newest model of each kind.
const MODELS: [&str; 4] = ["haiku", "sonnet", "opus", "fable"];
/// Windows takes about 32,000 characters for a whole command.
const LONGEST: usize = 20_000;
const START_TIMEOUT: Duration = Duration::from_secs(120);
const SEND_TIMEOUT: Duration = Duration::from_secs(60);
/// A question left alone this long is closed, which answers no.
const ASK_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const SIZE: PtySize = PtySize { rows: 60, cols: 180, pixel_width: 0, pixel_height: 0 };
const NOT_FOUND: &str = "Claude Code isn't on this computer yet. Install it, run `claude` once to sign in, then come back.";

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn call(app: &AppHandle, action: &str, args: Value) -> Result<Value, String> {
    let text = |k: &str| args.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    match action {
        "setup" => Ok(json!({ "installed": claude().is_some(), "projects": projects().into_iter().take(30).collect::<Vec<_>>() })),
        "account" => account(),
        "start" => start_task(&text("task"), Path::new(&text("folder")), &text("model")),
        "answer" => answer(&text("option")),
        "cancel" => {
            // Dropping it ends Claude Code, which has started nothing yet.
            drop(lock(&ASKING).take());
            Ok(Value::Null)
        }
        "send" => send(&text("id"), &text("text"), Path::new(&text("folder"))),
        "t3-setup" => Ok(t3::setup()),
        "t3-start" => t3::start(&text("task"), Path::new(&text("folder")), &text("agent"), &text("model")),
        "t3-send" => t3::send(&text("id"), &text("text")),
        "t3-look" => t3::look(&text("id")),
        "t3-show" => t3::show(app, &text("id"), &text("folder")).map(|()| Value::Null),
        _ => Err(super::unknown(TOOL, action)),
    }
}

pub fn start(_app: &AppHandle) {}

// ---- Finding Claude Code and projects ----

/// npm's `claude.cmd` would run through cmd.exe, which reads `&` and `%` in a
/// task as its own, so the program behind it is started instead.
fn in_folder(dir: &Path) -> Option<PathBuf> {
    if !dir.is_absolute() {
        return None;
    }
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "node_modules/@anthropic-ai/claude-code/bin/claude.exe"] } else { &["claude"] };
    names.iter().map(|n| dir.join(n)).find(|p| p.is_file())
}

fn claude() -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    dirs.extend([".local/bin", ".claude/local", ".npm-global/bin", ".bun/bin", ".volta/bin"].map(|d| home.join(d)));
    if cfg!(windows) {
        dirs.extend(dirs::config_dir().map(|d| d.join("npm")));
    } else {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from));
    }
    dirs.iter().find_map(|d| in_folder(d)).or_else(from_shell)
}

/// An app opened from the Dock or a menu doesn't get the PATH that a terminal
/// has (nvm and the like set theirs up there), so ask the user's shell.
#[cfg(unix)]
fn from_shell() -> Option<PathBuf> {
    let mut c = Command::new(std::env::var_os("SHELL")?);
    c.args(["-lic", "command -v claude"]).stdin(Stdio::null()).stderr(Stdio::null());
    let out = run("Claude Code", c, None, Duration::from_secs(5)).ok()?.1;
    out.lines().rev().map(|l| PathBuf::from(l.trim())).find(|p| p.is_absolute() && p.is_file())
}

#[cfg(not(unix))]
fn from_shell() -> Option<PathBuf> {
    None
}

/// Which Claude account Claude Code uses. It can be another one than the
/// browser's, and then a task's link opens nothing there.
fn account() -> Result<Value, String> {
    let mut c = quiet(&claude().ok_or(NOT_FOUND)?);
    c.args(["auth", "status"]).stderr(Stdio::null());
    Ok(account_of(&run("Claude Code", c, None, Duration::from_secs(20))?.1))
}

/// Null when it can't be read: then Aru says nothing about it.
fn account_of(status: &str) -> Value {
    let v: Value = serde_json::from_str(status).unwrap_or_default();
    match v["loggedIn"].as_bool() {
        Some(on) => json!({ "signed_in": on && v["authMethod"] == "claude.ai", "email": v["email"].as_str() }),
        None => Value::Null,
    }
}

/// A program without a window of its own.
pub(crate) fn quiet(exe: &Path) -> Command {
    let mut c = Command::new(exe);
    MARKS.iter().for_each(|m| {
        c.env_remove(m);
    });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

#[derive(Serialize)]
struct Project {
    path: String,
    name: String,
}

/// Folders Claude Code was used in that are git projects, latest first.
fn projects() -> Vec<Project> {
    crate::usage::claude_dir().map(|d| projects_in(&d)).unwrap_or_default()
}

/// Claude Code reads settings from the folder it starts in, so a page can only
/// name one it was used in before, one T3 Code has, or one the person picked.
/// The same goes for T3 Code: what's picked stays when switching between them.
pub(crate) fn known(folder: &Path) -> bool {
    used(folder) || crate::t3::has(folder) || crate::picked::is_known(folder)
}

fn used(folder: &Path) -> bool {
    projects().iter().any(|p| Path::new(&p.path) == folder)
}

fn projects_in(dir: &Path) -> Vec<Project> {
    // The list sits beside ~/.claude, or inside a folder the user moved it to.
    // Both files can exist, one of them without a list.
    let list = |f: PathBuf| serde_json::from_slice::<Value>(&std::fs::read(f).ok()?).ok()?.get("projects")?.as_object().cloned();
    let Some(all) = [dir.join(".claude.json"), dir.with_file_name(".claude.json")].into_iter().filter_map(list).find(|l| !l.is_empty()) else { return vec![] };
    let mut found: Vec<(SystemTime, Project)> = all
        .keys()
        .filter(|p| Path::new(p).join(".git").exists())
        .map(|p| {
            let slug: String = p.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
            let used = std::fs::metadata(dir.join("projects").join(slug)).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            (used, Project { path: p.clone(), name: crate::agents::project_of(p) })
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.path.cmp(&b.1.path)));
    found.into_iter().map(|(_, p)| p).collect()
}

// ---- Starting ----

/// Claude Code marks what it starts; an Aru opened from one of its sessions
/// must not pass those marks on.
const MARKS: [&str; 5] = ["CLAUDECODE", "CLAUDE_CODE_CHILD_SESSION", "CLAUDE_CODE_ENTRYPOINT", "CLAUDE_CODE_SESSION_ID", "CLAUDE_CODE_REMOTE"];

fn start_args(task: &str, model: &str) -> Result<Vec<String>, String> {
    let task = task.trim();
    if task.is_empty() {
        return Err("Write what Claude should do first.".into());
    }
    if task.chars().count() > LONGEST {
        return Err(format!("That's too long to send. Keep it under {LONGEST} characters."));
    }
    if task.contains('\0') || (!task.contains(char::is_whitespace) && session_id(task).is_some()) {
        return Err("That's a link to a session, not a task. Write what Claude should do.".into());
    }
    let mut args = vec![];
    if !model.is_empty() {
        if !MODELS.contains(&model) {
            return Err(format!("Claude Code has no model called {model}"));
        }
        args.extend(["--model".to_string(), model.to_string()]);
    }
    // A task that starts with a dash would be read as a setting.
    args.extend(["--cloud".to_string(), if task.starts_with('-') { format!(" {task}") } else { task.to_string() }]);
    Ok(args)
}

/// A question Claude Code asks before it starts, word for word.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Ask {
    text: String,
    options: Vec<String>,
    #[serde(skip)]
    at: usize,
}

struct Run {
    screen: Arc<Mutex<vt100::Parser>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    child: Box<dyn Child + Send + Sync>,
    /// Held: closing it ends what runs in it.
    _master: Box<dyn MasterPty + Send>,
    ask: Option<Ask>,
    asked: Instant,
}

impl Drop for Run {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The run that waits for the user's answer.
static ASKING: Mutex<Option<Run>> = Mutex::new(None);
/// One start at a time, so two clicks can't start two tasks.
static STARTING: Mutex<()> = Mutex::new(());

fn start_task(task: &str, folder: &Path, model: &str) -> Result<Value, String> {
    let args = start_args(task, model)?;
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("That project folder isn't there any more. Pick another one.".into());
    }
    if !known(folder) {
        return Err("Pick this folder with “Other folder” first.".into());
    }
    let _one = STARTING.try_lock().map_err(|_| "Another task is still being sent.")?;
    drop(lock(&ASKING).take());
    follow(open(&claude().ok_or(NOT_FOUND)?, &args, folder)?, None)
}

fn fail(e: impl std::fmt::Display) -> String {
    failed("Claude Code", e)
}

fn failed(who: &str, e: impl std::fmt::Display) -> String {
    format!("Couldn't start {who}: {e}")
}

fn open(exe: &Path, args: &[String], folder: &Path) -> Result<Run, String> {
    let pair = native_pty_system().openpty(SIZE).map_err(fail)?;
    let mut cmd = CommandBuilder::new(exe);
    cmd.args(args);
    cmd.cwd(folder);
    cmd.env("TERM", "xterm-256color");
    MARKS.iter().for_each(|m| cmd.env_remove(m));
    let child = pair.slave.spawn_command(cmd).map_err(fail)?;
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().map_err(fail)?;
    let writer = Arc::new(Mutex::new(pair.master.take_writer().map_err(fail)?));
    let screen = Arc::new(Mutex::new(vt100::Parser::new(SIZE.rows, SIZE.cols, 0)));
    let (s, w) = (screen.clone(), writer.clone());
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        let mut last = Vec::new();
        while let Ok(n @ 1..) = reader.read(&mut buf) {
            let (row, col) = {
                let mut s = lock(&s);
                s.process(&buf[..n]);
                s.screen().cursor_position()
            };
            // Windows' console asks where the cursor is and shows nothing
            // until it's told. The question can arrive in two halves.
            last.extend_from_slice(&buf[..n]);
            if last.windows(4).any(|b| b == b"\x1b[6n") {
                // In one write: Windows doesn't take the answer in parts.
                let _ = lock(&w).write_all(format!("\x1b[{};{}R", row + 1, col + 1).as_bytes());
                last.clear();
            }
            last.drain(..last.len().saturating_sub(3));
        }
    });
    Ok(Run { screen, writer, child, _master: pair.master, ask: None, asked: Instant::now() })
}

/// Wait for a started task, or for a question. `after` is the one that was
/// just answered: it can stay on the screen for a moment.
fn follow(mut run: Run, after: Option<Ask>) -> Result<Value, String> {
    let begun = Instant::now();
    let mut seen: Option<(Ask, Instant)> = None;
    loop {
        std::thread::sleep(Duration::from_millis(50));
        if let Some(status) = run.child.try_wait().map_err(fail)? {
            // Its last words can still be on their way.
            let until = Instant::now() + Duration::from_millis(1500);
            loop {
                let said = lock(&run.screen).screen().contents();
                match session_id(&said) {
                    Some(id) if status.success() => return Ok(json!({ "id": id })),
                    _ if Instant::now() < until => std::thread::sleep(Duration::from_millis(50)),
                    _ => return Err(why(&said)),
                }
            }
        }
        let ask = question(lock(&run.screen).screen());
        match (ask, &seen) {
            (Some(a), Some((b, since))) if a == *b => {
                // Drawn in pieces: it counts once it holds still.
                let old = after.as_ref().is_some_and(|x| x.text == a.text && x.options == a.options) && begun.elapsed() < Duration::from_secs(5);
                if since.elapsed() > Duration::from_millis(500) && !old {
                    let shown = json!({ "ask": a });
                    run.ask = Some(a);
                    run.asked = Instant::now();
                    *lock(&ASKING) = Some(run);
                    std::thread::spawn(forget_later);
                    return Ok(shown);
                }
            }
            (a, _) => seen = a.map(|a| (a, Instant::now())),
        }
        if begun.elapsed() > START_TIMEOUT {
            return Err("Claude Code took too long. Look at claude.ai/code before you send it again: it may have started.".into());
        }
    }
}

/// Close a question nobody answered.
fn forget_later() {
    std::thread::sleep(ASK_TIMEOUT + Duration::from_secs(1));
    let mut held = lock(&ASKING);
    if held.as_ref().is_some_and(|r| r.asked.elapsed() > ASK_TIMEOUT) {
        drop(held.take());
    }
}

/// Pick an option the way a person does: move to it, look, then Enter.
fn answer(option: &str) -> Result<Value, String> {
    let _one = STARTING.try_lock().map_err(|_| "Another task is still being sent.")?;
    let run = lock(&ASKING).take().ok_or("Claude Code isn't asking any more. Send the task again.")?;
    let ask = run.ask.clone().ok_or("Claude Code isn't asking any more. Send the task again.")?;
    let to = ask.options.iter().position(|o| o == option).ok_or("That isn't one of the answers.")?;
    let key: &[u8] = if to > ask.at { b"\x1b[B" } else { b"\x1b[A" };
    let press = |k: &[u8]| {
        let mut w = lock(&run.writer);
        w.write_all(k).and_then(|()| w.flush()).map_err(fail)
    };
    let mut at = ask.at;
    while at != to {
        press(key)?;
        at = if to > at { at + 1 } else { at - 1 };
        // Enter goes in only where the arrow is seen to be.
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            let now = question(lock(&run.screen).screen());
            if now.is_some_and(|q| q.options == ask.options && q.at == at) {
                break;
            }
            if Instant::now() > until {
                return Err("Claude Code's question didn't take the answer, so nothing was sent. Run `claude` in this folder once and answer it there.".into());
            }
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    press(b"\r")?;
    follow(run, Some(ask))
}

/// The id in a link to a cloud session.
fn session_id(text: &str) -> Option<String> {
    let link = regex::Regex::new(r"claude\.ai/code/((?:session|cse)_[A-Za-z0-9]+)").unwrap();
    link.captures_iter(text).last().map(|c| c[1].to_string())
}

/// What Claude Code said when it stopped: its last lines, without the empty ones.
fn why(screen: &str) -> String {
    let lines: Vec<&str> = screen.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    match lines.len() {
        0 => "Claude Code stopped without saying why.".into(),
        n => lines[n.saturating_sub(4)..].join("\n"),
    }
}

/// A list to choose from: one line has the arrow, the others start under its
/// text. What stands above it is the question.
fn question(screen: &vt100::Screen) -> Option<Ask> {
    let rows: Vec<Vec<char>> = screen.rows(0, SIZE.cols).map(|r| r.chars().map(|c| if "│┃|".contains(c) { ' ' } else { c }).collect()).collect();
    let arrow = |r: &Vec<char>| r.iter().position(|c| *c != ' ').filter(|i| matches!(r[*i], '❯' | '›' | '>') && r.get(i + 1) == Some(&' ') && r.get(i + 2).is_some_and(|c| *c != ' '));
    let (row, col) = rows.iter().enumerate().rev().find_map(|(n, r)| Some((n, arrow(r)?)))?;
    let option = |r: &Vec<char>| (r.len() > col + 2 && r[..col + 2].iter().all(|c| *c == ' ') && r[col + 2] != ' ').then_some(());
    let mut first = row;
    while first > 0 && option(&rows[first - 1]).is_some() {
        first -= 1;
    }
    let mut last = row;
    while last + 1 < rows.len() && option(&rows[last + 1]).is_some() {
        last += 1;
    }
    let number = regex::Regex::new(r"^\d+\.\s+").unwrap();
    let options: Vec<String> = rows[first..=last].iter().map(|r| number.replace(r[col + 2..].iter().collect::<String>().trim(), "").into_owned()).collect();
    let text: Vec<String> = rows[..first]
        .iter()
        .map(|r| r.iter().collect::<String>().trim_matches(|c: char| c.is_whitespace() || "─━╭╮╰╯┌┐└┘═╔╗╚╝▔▁".contains(c)).to_string())
        .filter(|l| !l.is_empty())
        .collect();
    (options.len() > 1 && !text.is_empty()).then(|| Ask { text: text[text.len().saturating_sub(12)..].join("\n"), options, at: row - first })
}

// ---- Sending more ----

fn send(id: &str, text: &str, folder: &Path) -> Result<Value, String> {
    if session_id(&format!("claude.ai/code/{id}")).as_deref() != Some(id) {
        return Err("That isn't a cloud task.".into());
    }
    if text.trim().is_empty() {
        return Err("Write a message first.".into());
    }
    let mut c = quiet(&claude().ok_or(NOT_FOUND)?);
    c.args(["-p", "--cloud", id, "--output-format", "json"]);
    // With -p it doesn't ask whether to trust a folder, so only one it knows.
    if let Some(d) = Some(folder.to_path_buf()).filter(|d| d.is_dir() && used(d)).or_else(dirs::home_dir) {
        c.current_dir(d);
    }
    c.stderr(Stdio::piped());
    let (_, out, err) = run("Claude Code", c, Some(text.trim().to_string()), SEND_TIMEOUT)?;
    sent(&out, &err)
}

fn sent(out: &str, err: &str) -> Result<Value, String> {
    let said = out.lines().rev().find_map(|l| serde_json::from_str::<Value>(l.trim()).ok().filter(Value::is_object));
    match said {
        Some(v) if v["ok"] == true => Ok(Value::Null),
        Some(v) if v["error"].is_string() => Err(v["error"].as_str().unwrap_or_default().to_string()),
        _ => Err(why(if err.trim().is_empty() { out } else { err })),
    }
}

/// Run a command of `who` to its end, or stop it: whether it worked, and what
/// it wrote.
pub(crate) fn run(who: &str, mut c: Command, input: Option<String>, most: Duration) -> Result<(bool, String, String), String> {
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped());
    let mut child = c.spawn().map_err(|e| failed(who, e))?;
    if let (Some(text), Some(mut pipe)) = (input, child.stdin.take()) {
        std::thread::spawn(move || pipe.write_all(text.as_bytes()));
    }
    fn read(from: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
        std::thread::spawn(move || {
            let mut all = vec![];
            if let Some(mut f) = from {
                let _ = f.read_to_end(&mut all);
            }
            String::from_utf8_lossy(&all).into_owned()
        })
    }
    let (out, err) = (read(child.stdout.take()), read(child.stderr.take()));
    let until = Instant::now() + most;
    loop {
        if let Some(status) = child.try_wait().map_err(|e| failed(who, e))? {
            return Ok((status.success(), out.join().unwrap_or_default(), err.join().unwrap_or_default()));
        }
        if Instant::now() > until {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{who} took too long to answer. Look at the task there before you send it again."));
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(text: &str) -> vt100::Parser {
        let mut p = vt100::Parser::new(SIZE.rows, SIZE.cols, 0);
        p.process(text.replace('\n', "\r\n").as_bytes());
        p
    }

    const UPLOAD: &str = "Upload this repository to Anthropic?\n\nThis cloud session isn't starting from GitHub.\n\n \u{276f} 1. No, don't start the session\n   2. Yes, upload it\n\n Enter to confirm";

    #[test]
    fn the_task_is_one_argument_and_the_model_is_known() {
        assert_eq!(start_args(" hi & calc %PATH% ", "haiku").unwrap(), ["--model", "haiku", "--cloud", "hi & calc %PATH%"]);
        assert_eq!(start_args("--help", "").unwrap(), ["--cloud", " --help"], "never a setting");
        assert!(start_args("hi", "--dangerously-skip-permissions").is_err());
        assert!(start_args("  ", "").is_err());
        assert!(start_args(&"x".repeat(LONGEST + 1), "").is_err());
        assert!(start_args("https://claude.ai/code/session_01Abc", "").is_err(), "that would open an old one");
        assert!(start_args("Carry on from https://claude.ai/code/session_01Abc", "").is_ok());
    }

    #[test]
    fn questions_are_read_word_for_word() {
        let q = question(screen(UPLOAD).screen()).unwrap();
        assert_eq!(q.options, ["No, don't start the session", "Yes, upload it"]);
        assert_eq!((q.at, q.text.lines().next().unwrap()), (0, "Upload this repository to Anthropic?"));
        assert!(question(screen("Created cloud session: x\n> hi there\n").screen()).is_none(), "one line is no choice");
    }

    #[test]
    fn whose_account_it_is() {
        let on = r#"{"loggedIn": true, "authMethod": "claude.ai", "email": "alex@example.com"}"#;
        assert_eq!(account_of(on), json!({ "signed_in": true, "email": "alex@example.com" }));
        assert_eq!(account_of(r#"{"loggedIn": false, "authMethod": "none"}"#)["signed_in"], false);
        assert_eq!(account_of(r#"{"loggedIn": true, "authMethod": "api_key"}"#)["signed_in"], false, "a key can't start one");
        assert_eq!(account_of("error: unknown command"), Value::Null);
    }

    #[test]
    fn projects_come_from_the_file_that_lists_them() {
        let home = crate::tools::temp_path("cloud-projects", "d");
        let (dir, shop) = (home.join(".claude"), home.join("shop"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(shop.join(".git")).unwrap();
        std::fs::write(dir.join(".claude.json"), "{\"userID\":\"x\"}").unwrap();
        std::fs::write(home.join(".claude.json"), json!({ "projects": { shop.to_str().unwrap(): {}, home.to_str().unwrap(): {} } }).to_string()).unwrap();
        let found: Vec<String> = projects_in(&dir).into_iter().map(|p| p.path).collect();
        assert_eq!(found, [shop.to_str().unwrap()]);
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn only_folders_the_person_picked() {
        let folder = std::env::temp_dir().join(format!("aru-cloud-{:x}", rand::random::<u64>()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(start_task("hi", &folder, "").unwrap_err().starts_with("Pick this folder"));
        crate::picked::chosen([&folder]);
        assert!(known(&folder) && !known(&folder.join("../elsewhere")));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn answers_of_a_message() {
        assert!(sent("{\"ok\":true,\"session_id\":\"session_01Abc\"}", "").is_ok());
        assert_eq!(sent("{\"ok\":false,\"error\":\"archived\"}", "").unwrap_err(), "archived");
        assert_eq!(sent("", "Error: not signed in\n").unwrap_err(), "Error: not signed in");
        assert!(send("session_1 --x", "hi", Path::new("/")).is_err() && send("nope", "hi", Path::new("/")).is_err());
    }

    /// A stand-in that asks like Claude Code does, in a real terminal.
    #[cfg(windows)]
    #[test]
    fn a_question_is_answered_in_a_real_terminal() {
        const ASKS: &str = "$a=1;while(1){Clear-Host;'Upload this?';'';1..2|%{$(if($_ -eq $a){'> '}else{'  '})+$_+'. '+@('','No','Yes')[$_]};$k=[Console]::ReadKey($true).Key;if($k -eq 'DownArrow'){$a=2}elseif($k -eq 'UpArrow'){$a=1}elseif($k -eq 'Enter'){break}};Clear-Host;if($a -eq 1){'Nothing was uploaded.';exit 1};'View: https://claude.ai/code/session_01Test?from=cli'";
        let exe = Path::new(&std::env::var_os("SystemRoot").unwrap()).join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
        let ask = |pick: &str| {
            let shown = follow(open(&exe, &["-NoProfile".into(), "-Command".into(), ASKS.into()], &std::env::temp_dir()).unwrap(), None).unwrap();
            assert_eq!(shown["ask"]["options"], json!(["No", "Yes"]), "{shown}");
            answer(pick)
        };
        assert_eq!(ask("Yes").unwrap()["id"], "session_01Test");
        assert_eq!(ask("No").unwrap_err(), "Nothing was uploaded.");
    }

    #[cfg(unix)]
    #[test]
    fn a_question_is_answered_in_a_real_terminal() {
        use std::os::unix::fs::PermissionsExt;
        let dir = crate::tools::temp_path("cloud-test", "d");
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("claude");
        std::fs::write(&exe, "#!/bin/bash\n[ -t 1 ] || exit 9\nat=1\ndraw() { printf '\\e[2J\\e[HUpload this?\\r\\n\\r\\n'; for i in 1 2; do [ $i = $at ] && printf '\u{276f} ' || printf '  '; [ $i = 1 ] && printf '1. No\\r\\n' || printf '2. Yes\\r\\n'; done; }\nstty raw -echo\ndraw\nwhile IFS= read -rsn1 k; do\n case \"$k\" in $'\\e') read -rsn2 r; [ \"$r\" = '[B' ] && at=2 || at=1; draw;; $'\\r'|'') break;; esac\ndone\nprintf '\\e[2J\\e[H'\n[ $at = 1 ] && { printf 'Nothing was uploaded.\\r\\n'; exit 1; }\nprintf 'Created cloud session: %s\\r\\nView: https://claude.ai/code/session_01Test?from=cli\\r\\n' \"$2\"\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let ask = |pick: &str| {
            let shown = follow(open(&exe, &start_args("hi", "").unwrap(), &dir).unwrap(), None).unwrap();
            assert_eq!(shown["ask"]["options"], json!(["No", "Yes"]), "{shown}");
            answer(pick)
        };
        assert_eq!(ask("Yes").unwrap()["id"], "session_01Test");
        assert_eq!(ask("No").unwrap_err(), "Nothing was uploaded.");
        assert!(answer("Yes").is_err(), "nothing left to answer");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
