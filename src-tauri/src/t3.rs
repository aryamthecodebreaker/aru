//! T3 Code: give it a task, read the answer, and its agents' plan limits.
//!
//! T3 Code (pingdotgg/t3code) runs coding agents on this computer. Aru only
//! uses its own `t3` command, the way its help describes:
//! `t3 thread start <project> -` starts one, `t3 thread send <id> -` sends a
//! message (or answers a question it asked), `t3 thread show <id>` says how it
//! stands. All three need T3 Code to be running. Messages go in through stdin,
//! so nothing in them can be read as a setting.
//!
//! The projects come from its database and the agents, their models and their
//! plan limits from the notes it keeps in `caches/<agent>.json`, all only read.
//! Aru never reads its sign-ins or starts its server.
//!
//! Checked by hand against T3 Code 0.1.18.

use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};
use tauri::AppHandle;
use tauri_plugin_opener::OpenerExt;

use crate::tools::cloud_tasks::{quiet, run};
use crate::usage::{epoch_of, settle, Limits, Window};

const NAME: &str = "T3 Code";
const NOT_FOUND: &str = "T3 Code isn't on this computer yet, or has never been opened. Open it once, then come back.";
const NOT_RUNNING: &str = "T3 Code isn't running. Open it, then send the task again.";
const LONGEST: usize = 100_000;
const MOST: Duration = Duration::from_secs(40);
/// Limits nobody has refreshed for this long say nothing any more.
const OLD: i64 = 8 * 86_400;

/// T3 Code's own folder: where its setting says, else `~/.t3`.
pub fn home() -> Option<PathBuf> {
    std::env::var_os("T3CODE_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| Some(crate::antigravity::home()?.join(".t3")))
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// What its running server says about itself. The file stays after a crash, so
/// the port is tried too.
fn server(dir: &Path) -> Option<Value> {
    let v = read_json(&dir.join("userdata/server-runtime.json"))?;
    let port = u16::try_from(v["port"].as_u64()?).ok()?;
    TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_millis(300)).ok()?;
    Some(v)
}

// ---- Finding it ----

/// The `t3` command: the one that belongs to the running version, the one the
/// desktop app writes when it first opens, then the usual places. Windows'
/// `.cmd` is fine here: nothing the user wrote is among its arguments.
fn cli(dir: &Path) -> Option<PathBuf> {
    let (exe, script) = if cfg!(windows) { ("t3.exe", "t3.cmd") } else { ("t3", "t3") };
    let version = read_json(&dir.join("userdata/server-runtime.json")).and_then(|v| v["serverVersion"].as_str().map(str::to_string));
    let own = version.filter(|v| v.chars().all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))).map(|v| dir.join("runtime/versions").join(v)).filter(|d| d.join(".install-complete").is_file());
    let mut all: Vec<PathBuf> = own.map(|d| d.join(exe)).into_iter().collect();
    all.push(dir.join("bin").join(script));
    all.extend(crate::antigravity::home().map(|h| h.join(".local/bin").join(script)));
    let path = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect::<Vec<_>>()).unwrap_or_default();
    let usual: &[&str] = if cfg!(windows) { &[] } else { &["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] };
    all.extend(path.into_iter().chain(usual.iter().map(PathBuf::from)).filter(|d| d.is_absolute()).map(|d| d.join(script)));
    all.into_iter().find(|p| p.is_file())
}

#[derive(Serialize, Debug, PartialEq)]
struct Model {
    id: String,
    name: String,
}

/// An agent T3 Code can start now, its usual model first.
#[derive(Serialize, Debug, PartialEq)]
struct Runner {
    id: String,
    name: String,
    models: Vec<Model>,
}

/// T3 Code's notes about each of its agents.
fn notes(dir: &Path) -> Vec<Value> {
    let Ok(files) = std::fs::read_dir(dir.join("caches")) else { return vec![] };
    let mut all: Vec<Value> = files.flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).filter_map(|p| read_json(&p)).filter(|v| v["instanceId"].is_string() && v["driver"].is_string()).collect();
    // Claude and Codex first, as T3 Code does.
    let rank = |v: &Value| (["claudeAgent", "codex"].iter().position(|d| v["driver"] == *d).unwrap_or(2), v["instanceId"].as_str().unwrap_or_default().to_string());
    all.sort_by_key(rank);
    all
}

fn called(v: &Value) -> String {
    v["displayName"].as_str().filter(|n| !n.is_empty()).or(v["instanceId"].as_str()).unwrap_or(NAME).to_string()
}

fn runners(dir: &Path) -> Vec<Runner> {
    let ready = |v: &Value| v["enabled"] == true && v["installed"] == true && v["status"] != "error" && v["status"] != "disabled" && v["auth"]["status"] != "unauthenticated";
    notes(dir)
        .iter()
        .filter(|v| ready(v))
        .filter_map(|v| {
            let mut models = v["models"].as_array()?.clone();
            models.sort_by_key(|m| m["isDefault"] != true);
            let models: Vec<Model> = models.iter().filter_map(|m| Some(Model { id: m["slug"].as_str()?.to_string(), name: m["name"].as_str().or(m["slug"].as_str())?.to_string() })).collect();
            (!models.is_empty()).then(|| Runner { id: v["instanceId"].as_str().unwrap_or_default().to_string(), name: called(v), models })
        })
        .collect()
}

#[derive(Serialize, Debug, PartialEq)]
struct Project {
    path: String,
    name: String,
}

fn projects_of(db: &Connection) -> Vec<Project> {
    // `archived_at` came later than the rest.
    let ask = |also: &str| {
        let mut st = db.prepare(&format!(
            "SELECT p.workspace_root, p.title FROM projection_projects p WHERE p.deleted_at IS NULL {also}
             ORDER BY (SELECT max(t.updated_at) FROM orchestration_v2_projection_threads t WHERE t.project_id = p.project_id) DESC, p.updated_at DESC"
        ))?;
        let rows = st.query_map([], |r| Ok(Project { path: r.get(0)?, name: r.get(1)? }))?;
        rows.collect::<rusqlite::Result<Vec<_>>>()
    };
    let all = ask("AND p.archived_at IS NULL").or_else(|_| ask("")).unwrap_or_default();
    all.into_iter().filter(|p| !p.path.replace('\\', "/").ends_with("/.t3/scratch") && Path::new(&p.path).is_dir()).collect()
}

fn projects(dir: &Path) -> Vec<Project> {
    crate::agent_apps::open(&dir.join("userdata/statev2.sqlite")).map(|db| projects_of(&db)).unwrap_or_default()
}

/// Whether a folder is one of its projects.
pub(crate) fn has(folder: &Path) -> bool {
    home().is_some_and(|d| projects(&d).iter().any(|p| Path::new(&p.path) == folder))
}

// ---- Tasks ----

pub fn setup() -> Value {
    let Some(dir) = home().filter(|d| cli(d).is_some()) else { return json!({ "installed": false, "running": false, "agents": [], "projects": [] }) };
    let all: Vec<Project> = projects(&dir).into_iter().take(30).collect();
    json!({ "installed": true, "running": server(&dir).is_some(), "agents": runners(&dir), "projects": all })
}

/// Runs `t3` and hands back the JSON it prints.
fn t3(args: &[&str], input: Option<&str>) -> Result<Value, String> {
    let dir = home().ok_or(NOT_FOUND)?;
    let mut c = quiet(&cli(&dir).ok_or(NOT_FOUND)?);
    c.args(args).stderr(Stdio::piped());
    if let Some(h) = crate::antigravity::home() {
        c.current_dir(h);
    }
    let (ok, out, err) = run(NAME, c, input.map(str::to_string), MOST)?;
    if !ok {
        return Err(why(if err.trim().is_empty() { &out } else { &err }));
    }
    Ok(out.lines().rev().find_map(|l| serde_json::from_str(l.trim()).ok()).unwrap_or_default())
}

/// The first line of what it said, without its time, its kind of error and
/// where in its code that was.
fn why(said: &str) -> String {
    let line = said.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("T3 Code stopped without saying why.");
    if line.starts_with("No running T3 Code server") {
        return NOT_RUNNING.into();
    }
    let head = regex::Regex::new(r"^\[[\d:.]+\] [A-Z]+ \(#\d+\): (?:\w+: )?").unwrap();
    head.replace(line, "").into_owned()
}

/// An id T3 Code gave, which can't be taken for a setting.
fn is_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphanumeric()) && id.len() < 200 && id.chars().all(|c| c.is_ascii_alphanumeric() || ":-_.%".contains(c))
}

fn message(text: &str) -> Result<&str, String> {
    match text.trim() {
        "" => Err("Write what it should do first.".into()),
        t if t.chars().count() > LONGEST => Err(format!("That's too long to send. Keep it under {LONGEST} characters.")),
        t => Ok(t),
    }
}

pub fn start(task: &str, folder: &Path, agent: &str, model: &str) -> Result<Value, String> {
    let task = message(task)?;
    let dir = home().ok_or(NOT_FOUND)?;
    if !folder.is_absolute() || !folder.is_dir() {
        return Err("That project folder isn't there any more. Pick another one.".into());
    }
    if !runners(&dir).iter().any(|r| r.id == agent && r.models.iter().any(|m| m.id == model)) {
        return Err("T3 Code doesn't offer that model now. Pick another one.".into());
    }
    let path = folder.to_str().ok_or("T3 Code can't open a folder with that name.")?;
    // Agents read settings from the folder they start in, so only one they
    // were used in already, or one the person picked.
    if !projects(&dir).iter().any(|p| Path::new(&p.path) == folder) {
        if !super::tools::cloud_tasks::known(folder) {
            return Err("Pick this folder with “Other folder” first.".into());
        }
        t3(&["project", "add", path], None)?;
    }
    let said = t3(&["thread", "start", path, "-", "--provider", agent, "--model", model, "--json"], Some(task))?;
    let id = said["threadId"].as_str().filter(|id| is_id(id)).ok_or("T3 Code didn't say whether it started. Look there before you send it again.")?;
    Ok(json!({ "id": id }))
}

pub fn send(id: &str, text: &str) -> Result<Value, String> {
    if !is_id(id) {
        return Err("That isn't a T3 Code task.".into());
    }
    t3(&["thread", "send", id, "-", "--json"], Some(message(text)?)).map(|_| Value::Null)
}

/// How a task stands and the last thing it said.
pub fn look(id: &str) -> Result<Value, String> {
    if !is_id(id) {
        return Err("That isn't a T3 Code task.".into());
    }
    t3(&["thread", "show", id, "--messages", "6", "--json"], None).map(|v| standing(&v))
}

fn standing(v: &Value) -> Value {
    let t = &v["thread"];
    let questions = t["pendingQuestionRequestIds"].as_array().map_or(0, |q| q.len() as u64);
    let asks = t["pendingRequestCount"].as_u64().unwrap_or(0);
    let state = match t["status"].as_str().unwrap_or_default() {
        _ if questions > 0 => "question",
        _ if asks > 0 => "approval",
        "completed" => "done",
        "failed" => "failed",
        "interrupted" | "cancelled" | "rolled_back" => "stopped",
        _ => "working",
    };
    // Only what came after the last message it was sent.
    let said = v["messages"].as_array().and_then(|m| m.iter().rev().take_while(|m| m["role"] != "user").find(|m| m["role"] == "assistant")).and_then(|m| m["text"].as_str());
    json!({ "state": state, "answer": said.map(str::trim).filter(|s| !s.is_empty()) })
}

/// Shows a task: its project in the desktop app when that's open, else the
/// task itself in the browser, where T3 Code runs then.
pub fn show(app: &AppHandle, id: &str, folder: &str) -> Result<(), String> {
    // Windows only lets the program that was just clicked come to the front,
    // and that's Aru: without this T3 Code's window stays behind.
    #[cfg(windows)]
    let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(windows::Win32::UI::WindowsAndMessaging::ASFW_ANY) };
    if Path::new(folder).is_absolute() && Path::new(folder).is_dir() && t3(&["app", folder], None).is_ok() {
        return Ok(());
    }
    let dir = home().ok_or(NOT_FOUND)?;
    let link = link(&server(&dir).ok_or("T3 Code isn't running. Open it to see this one.")?, std::fs::read_to_string(dir.join("userdata/environment-id")).ok().as_deref(), id);
    app.opener().open_url(link.ok_or("Open T3 Code to see this one.")?, None::<&str>).map_err(|e| e.to_string())
}

fn link(server: &Value, environment: Option<&str>, id: &str) -> Option<String> {
    let (port, env) = (server["port"].as_u64()?, environment?.trim());
    (is_id(env) && is_id(id)).then(|| format!("http://127.0.0.1:{port}/{env}/{}", id.replace('%', "%25").replace(':', "%3A")))
}

// ---- Plan limits ----

/// One more window than the usual two has, like a model's own week.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Named {
    pub label: String,
    #[serde(flatten)]
    pub window: Window,
}

/// The plan limits of one of T3 Code's agents.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Plan {
    pub id: String,
    pub name: String,
    pub plan: Option<String>,
    pub windows: Vec<Named>,
    /// Unix seconds of the reading.
    pub read_at: i64,
    #[serde(skip)]
    usual: Limits,
}

/// Limits of every agent T3 Code may read them for. It writes none down for
/// the others, and then neither does Aru.
pub fn plans(dir: &Path, at: i64) -> Vec<Plan> {
    notes(dir).iter().filter(|v| v["enabled"] == true).filter_map(|v| plan(v, at)).collect()
}

fn plan(v: &Value, at: i64) -> Option<Plan> {
    let l = &v["usageLimits"];
    let read_at = epoch_of(&l["checkedAt"]).filter(|t| at - t < OLD)?;
    let (mut windows, mut usual) = (vec![], Limits { five_hour: None, weekly: None, read_at });
    for w in l["windows"].as_array()? {
        let Some(used) = w["usedPercent"].as_f64() else { continue };
        let window = settle(Window { used_percent: used.clamp(0.0, 100.0), resets_at: epoch_of(&w["resetsAt"]), window_minutes: w["windowDurationMins"].as_i64(), reset_passed: false }, at);
        let whole = w["modelIds"].as_array().is_none_or(Vec::is_empty);
        match w["kind"].as_str() {
            Some("session") if whole && usual.five_hour.is_none() => usual.five_hour = Some(window.clone()),
            Some("weekly") if whole && usual.weekly.is_none() => usual.weekly = Some(window.clone()),
            _ => {}
        }
        windows.push(Named { label: w["label"].as_str().unwrap_or("Limit").to_string(), window });
    }
    let text = |x: &Value| x.as_str().map(str::to_string);
    (!windows.is_empty()).then(|| Plan { id: v["instanceId"].as_str().unwrap_or_default().to_string(), name: called(v), plan: text(&v["auth"]["label"]), windows, read_at, usual })
}

/// Claude's and Codex's own limits stand on their own; T3 Code's reading only
/// fills in where Aru has none. What is left are its other agents.
pub fn share_out(plans: Vec<Plan>, claude: &mut Option<Limits>, codex: &mut Option<Limits>) -> Vec<Plan> {
    plans
        .into_iter()
        .filter(|p| {
            let own = match p.id.as_str() {
                "claudeAgent" => &mut *claude,
                "codex" => &mut *codex,
                _ => return true,
            };
            if own.is_none() && (p.usual.five_hour.is_some() || p.usual.weekly.is_some()) {
                *own = Some(p.usual.clone());
            }
            // Still none: its windows are others than these two, so list it.
            own.is_none()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lab(name: &str) -> PathBuf {
        let dir = crate::tools::temp_path(&format!("t3-{name}"), "d");
        std::fs::create_dir_all(dir.join("caches")).unwrap();
        std::fs::create_dir_all(dir.join("userdata")).unwrap();
        dir
    }

    fn note(dir: &Path, v: Value) {
        std::fs::write(dir.join("caches").join(format!("{}.json", v["instanceId"].as_str().unwrap())), v.to_string()).unwrap();
    }

    #[test]
    fn only_agents_that_can_start_and_their_usual_model_first() {
        let dir = lab("agents");
        let models = json!([{ "slug": "small", "name": "Small" }, { "slug": "big", "name": "Big", "isDefault": true }]);
        note(&dir, json!({ "instanceId": "codex", "driver": "codex", "displayName": "Codex", "enabled": true, "installed": false, "status": "error", "models": [] }));
        note(&dir, json!({ "instanceId": "antigravity", "driver": "antigravity", "displayName": "Antigravity", "enabled": true, "installed": true, "status": "ready", "models": models }));
        note(&dir, json!({ "instanceId": "claudeAgent", "driver": "claudeAgent", "displayName": "Claude", "enabled": true, "installed": true, "status": "ready", "auth": { "status": "authenticated" }, "models": models }));
        note(&dir, json!({ "instanceId": "pi", "driver": "pi", "enabled": false, "installed": true, "status": "disabled", "models": models }));
        std::fs::write(dir.join("caches/half.json"), "{\"insta").unwrap();
        let got = runners(&dir);
        assert_eq!(got.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["claudeAgent", "antigravity"]);
        assert_eq!(got[0].models[0], Model { id: "big".into(), name: "Big".into() });
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn projects_latest_first_without_the_scratch_folder() {
        let dir = lab("projects");
        let (shop, garden, scratch) = (dir.join("shop"), dir.join("garden"), dir.join(".t3/scratch"));
        [&shop, &garden, &scratch].iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
        let db = Connection::open(dir.join("userdata/statev2.sqlite")).unwrap();
        db.execute_batch(
            "CREATE TABLE projection_projects (project_id TEXT, title TEXT, workspace_root TEXT, updated_at TEXT, deleted_at TEXT);
             CREATE TABLE orchestration_v2_projection_threads (project_id TEXT, updated_at TEXT);
             INSERT INTO orchestration_v2_projection_threads VALUES ('g', '2027-01-02T10:00:00Z'), ('s', '2027-01-01T10:00:00Z');",
        )
        .unwrap();
        for (id, path, gone) in [("s", &shop, None), ("g", &garden, None), ("x", &scratch, None), ("d", &shop, Some("2027-01-01"))] {
            db.execute("INSERT INTO projection_projects VALUES (?1, ?1, ?2, '2027-01-01', ?3)", rusqlite::params![id, path.to_str(), gone]).unwrap();
        }
        let names = |db: &Connection| projects_of(db).into_iter().map(|p| p.name).collect::<Vec<_>>();
        assert_eq!(names(&db), ["g", "s"]);
        db.execute_batch("ALTER TABLE projection_projects ADD archived_at TEXT; UPDATE projection_projects SET archived_at = 'x' WHERE project_id = 'g';").unwrap();
        assert_eq!(names(&db), ["s"]);
        drop(db);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn how_a_task_stands() {
        let show = |status: &str, asks: u64, questions: &[&str], roles: &[(&str, &str)]| {
            standing(&json!({
                "thread": { "status": status, "pendingRequestCount": asks, "pendingQuestionRequestIds": questions },
                "messages": roles.iter().map(|(r, t)| json!({ "role": r, "text": t })).collect::<Vec<_>>(),
            }))
        };
        assert_eq!(show("completed", 0, &[], &[("user", "hi"), ("assistant", "one"), ("assistant", "Done\n")]), json!({ "state": "done", "answer": "Done" }));
        assert_eq!(show("running", 0, &[], &[("assistant", "old"), ("user", "more")]), json!({ "state": "working", "answer": null }), "not the answer before");
        assert_eq!(show("running", 1, &["q"], &[])["state"], "question");
        assert_eq!(show("running", 1, &[], &[])["state"], "approval");
        assert_eq!(show("interrupted", 0, &[], &[])["state"], "stopped");
    }

    #[test]
    fn errors_in_plain_words() {
        assert_eq!(why("No running T3 Code server uses /home/me/.t3. Start T3 Code, then retry."), NOT_RUNNING);
        assert_eq!(why("[16:25:03.550] ERROR (#1): DesktopAppUnreachableError: Could not reach the app.\n    at catch (file:///x.mjs:4:1646)"), "Could not reach the app.");
        assert_eq!(why("Thread nope is no longer available."), "Thread nope is no longer available.");
    }

    #[test]
    fn ids_and_links() {
        assert!(is_id("mcp:0ad3a1b3-f0cf") && !is_id("--base-dir") && !is_id("") && !is_id("a b"));
        let server = json!({ "port": 3773 });
        assert_eq!(link(&server, Some("4df1-95\n"), "mcp:0a").as_deref(), Some("http://127.0.0.1:3773/4df1-95/mcp%3A0a"));
        assert_eq!(link(&server, Some("../x"), "mcp:0a"), None);
        assert!(send("--json", "hi").is_err() && look("").is_err());
        assert!(start("  ", Path::new("/"), "codex", "x").is_err());
    }

    /// The shape T3 Code 0.1.18 wrote with a real Codex behind it.
    #[test]
    fn limits_fill_in_and_never_replace() {
        let dir = lab("limits");
        let at = epoch_of(&json!("2027-01-02T16:30:00.000Z")).unwrap();
        let limits = |windows: Value| json!({ "checkedAt": "2027-01-02T16:23:07.661Z", "windows": windows });
        let week = json!({ "id": "secondary", "kind": "weekly", "label": "Weekly", "usedPercent": 63, "windowDurationMins": 10080, "resetsAt": "2027-01-04T23:56:28.000Z" });
        note(&dir, json!({ "instanceId": "codex", "driver": "codex", "displayName": "Codex", "enabled": true, "auth": { "label": "ChatGPT Plus Subscription" }, "usageLimits": limits(json!([{ "id": "primary", "kind": "session", "label": "Session", "usedPercent": 41, "windowDurationMins": 300, "resetsAt": "2027-01-02T16:23:08.000Z" }, week])) }));
        note(&dir, json!({ "instanceId": "cursor", "driver": "cursor", "displayName": "Grok Build", "enabled": true, "usageLimits": limits(json!([{ "id": "m", "kind": "monthly", "label": "Monthly", "usedPercent": 12.5 }])) }));
        note(&dir, json!({ "instanceId": "opencode", "driver": "opencode", "enabled": true, "usageLimits": { "checkedAt": "2027-01-02T16:19:34.193Z", "windows": [], "needsUsageAccess": true } }));
        note(&dir, json!({ "instanceId": "old", "driver": "pi", "enabled": true, "usageLimits": { "checkedAt": "2026-12-01T00:00:00Z", "windows": [week] } }));

        let (mut claude, mut codex) = (None, None);
        let rest = share_out(plans(&dir, at), &mut claude, &mut codex);
        assert_eq!(rest.iter().map(|p| (p.name.as_str(), p.windows[0].label.as_str(), p.windows[0].window.used_percent)).collect::<Vec<_>>(), [("Grok Build", "Monthly", 12.5)]);
        let got = codex.clone().unwrap();
        assert_eq!(got.weekly.unwrap().used_percent, 63.0);
        assert!(got.five_hour.unwrap().reset_passed, "its reset went by after the reading");
        assert!(claude.is_none());

        let own = Limits { five_hour: None, weekly: None, read_at: 1 };
        let mut codex = Some(own.clone());
        share_out(plans(&dir, at), &mut claude, &mut codex);
        assert_eq!(codex, Some(own), "Aru's own reading stays");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
