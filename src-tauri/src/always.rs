//! "Always allow": Claude Code sends its own suggestion for a rule with each
//! permission request (`permission_suggestions`). Handing it back with the
//! answer (`updatedPermissions`) makes Claude Code save the rule, so the same
//! kind of request stops asking.
//!
//! The rule is often wider than the request ("npm run build" suggests
//! "npm run *"), so each rule is put in plain words for the user to read
//! first. A suggestion Aru can't put fully into words isn't offered.
//! Format: code.claude.com/docs/en/hooks, "Permission update entries".

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::agents::REVIEW_MAX;

/// What pressing "Always allow" would let Claude do from then on.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Always {
    pub rules: Vec<Rule>,
    pub scope: Scope,
}

/// One rule in words: "Any command that starts with" + "npm run".
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Rule {
    pub what: &'static str,
    pub value: String,
}

/// Where the rule counts, by the settings file Claude Code saves it in.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Until the session ends; not saved.
    Session,
    /// This project, only for this user.
    Project,
    /// This project, for everyone who works on it.
    Team,
    /// Every project of this user.
    Everywhere,
}

#[derive(Deserialize)]
struct Update {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    behavior: String,
    #[serde(default)]
    destination: String,
    #[serde(default)]
    rules: Vec<RawRule>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawRule {
    tool_name: String,
    #[serde(default)]
    rule_content: Option<String>,
}

/// Claude Code's suggestion in plain words. None unless every part of it
/// only adds "allow" rules, all in one place, that Aru can describe and that
/// don't open the door to running anything at all.
pub fn read(suggestions: Option<&Value>) -> Option<Always> {
    let updates: Vec<Update> = serde_json::from_value(suggestions?.clone()).ok()?;
    let to = updates.first()?.destination.as_str();
    let scope = match to {
        "session" => Scope::Session,
        "localSettings" => Scope::Project,
        "projectSettings" => Scope::Team,
        "userSettings" => Scope::Everywhere,
        _ => return None,
    };
    // Changing the permission mode or adding folders allows more than the
    // request at hand; that stays a choice for the terminal.
    if updates.iter().any(|u| u.kind != "addRules" || u.behavior != "allow" || u.destination != to) {
        return None;
    }
    let rules: Vec<Rule> = updates.iter().flat_map(|u| &u.rules).map(words).collect::<Option<_>>()?;
    let length: usize = rules.iter().map(|r| r.value.chars().count()).sum();
    (!rules.is_empty() && length <= REVIEW_MAX).then_some(Always { rules, scope })
}

fn words(rule: &RawRule) -> Option<Rule> {
    let tool = rule.tool_name.as_str();
    let content = rule.rule_content.as_deref().map(str::trim).filter(|c| !c.is_empty());
    let say = |what, value: &str| Some(Rule { what, value: value.to_string() });
    match (tool, content) {
        ("Bash" | "PowerShell" | "Cmd" | "CMD", None) => None,
        ("Bash" | "PowerShell" | "Cmd" | "CMD", Some(c)) => {
            // "npm run *" and the older "npm run:*" mean the same.
            let start = c.strip_suffix(" *").or_else(|| c.strip_suffix(":*"));
            let body = start.unwrap_or(c);
            if runs_anything(body, start.is_some()) {
                return None;
            }
            match start {
                _ if body.contains('*') => say("Commands that match", c),
                Some(s) => say("Any command that starts with", s),
                None => say("Exactly this command", c),
            }
        }
        ("Read" | "Edit" | "Write" | "MultiEdit" | "NotebookEdit", Some(c)) if everywhere(c) => None,
        ("Read", Some(c)) => match folder(c) {
            Some(f) => say("Reading any file in", &f),
            None => say("Reading files that match", c),
        },
        ("Edit" | "Write" | "MultiEdit" | "NotebookEdit", Some(c)) => match folder(c) {
            Some(f) => say("Changing any file in", &f),
            None => say("Changing files that match", c),
        },
        ("WebFetch", Some(c)) => say("Opening any page on", c.strip_prefix("domain:")?),
        ("WebSearch", None) => say("Any web search", ""),
        (t, None) if t.starts_with("mcp__") => say("Any use of the tool", t),
        (t, Some(c)) => say("Requests that match", &format!("{t}({c})")),
        // A whole built-in tool, such as every edit anywhere.
        (_, None) => None,
    }
}

/// "**", "/**", "~/**" or "//c/**": every file of a project, a user or a
/// drive, with no name in it to judge the rule by.
fn everywhere(pattern: &str) -> bool {
    let drive = |p: &str| p.strip_suffix(':').unwrap_or(p).len() == 1 && p.as_bytes()[0].is_ascii_alphabetic();
    let mut names = pattern.split(['/', '\\']).filter(|p| !p.chars().all(|c| "*?.~".contains(c)));
    match names.next() {
        None => true,
        Some(first) => drive(first) && (pattern.starts_with("//") || first.ends_with(':')) && names.next().is_none(),
    }
}

/// "//etc/**" is everything in /etc. Anything else with a pattern in it, or
/// a path from the project's own folder, is shown as Claude Code wrote it.
fn folder(pattern: &str) -> Option<String> {
    let f = pattern.strip_suffix("/**")?;
    let path = match f.strip_prefix("//") {
        Some(rest) if !rest.is_empty() => format!("/{rest}"),
        _ if f.starts_with("~/") => f.to_string(),
        _ => return None,
    };
    (!path.contains('*')).then_some(path)
}

/// Programs that run whatever they are given, or delete it. A rule for all
/// uses of one would leave nothing to ask about. Without version numbers:
/// "python" is also "python3.12".
const OPEN_ENDED: &[&str] = &[
    "sh", "bash", "zsh", "dash", "fish", "ksh", "pwsh", "powershell", "cmd", "eval", "exec", "python", "py", "node", "deno", "bun", "npx", "bunx", "uvx", "ruby", "perl", "php", "rm", "del",
    "erase", "rd", "rmdir", "remove-item", "ri", "iex", "invoke-expression", "nodejs", "osascript", "source", "tsx", "ts-node", "lua", "rscript", "julia", "busybox", "start-process", "saps",
    "parallel",
];
/// Programs whose options run or delete anything, wherever they are in the
/// line: "find . -delete", "awk 'BEGIN { system(...) }'".
const HIDES_A_COMMAND: &[&str] = &["find", "awk", "gawk", "mawk", "nawk"];
/// Programs that run others with full rights.
const ELEVATED: &[&str] = &["sudo", "su", "doas", "runas", "gsudo"];
/// Commands that run the command written after them, and how many names (a
/// computer, a container) come in between.
const RUNNERS: &[(&[&str], usize)] = &[
    (&["docker", "compose", "exec"], 1),
    (&["docker", "compose", "run"], 1),
    (&["docker", "exec"], 1),
    (&["docker", "run"], 1),
    (&["podman", "exec"], 1),
    (&["podman", "run"], 1),
    (&["kubectl", "exec"], 1),
    (&["uv", "run"], 0),
    (&["poetry", "run"], 0),
    (&["pipx", "run"], 0),
    (&["npm", "exec"], 0),
    (&["pnpm", "exec"], 0),
    (&["pnpm", "dlx"], 0),
    (&["yarn", "exec"], 0),
    (&["yarn", "dlx"], 0),
    (&["bun", "x"], 0),
    (&["deno", "run"], 0),
    (&["ssh"], 1),
    (&["env"], 0),
    (&["xargs"], 0),
    (&["command"], 0),
    (&["builtin"], 0),
    (&["setsid"], 0),
    (&["stdbuf"], 0),
    (&["watch"], 0),
    (&["npm", "x"], 0),
    (&["bundle", "exec"], 0),
    (&["mise", "exec"], 0),
    (&["timeout"], 0),
    (&["nohup"], 0),
    (&["nice"], 0),
    (&["time"], 0),
    (&["wsl"], 0),
];

/// "/usr/bin/Python3.12" and "python.exe" are both "python", also at the start
/// of a command in quotes: cmd /c "python x.py".
fn program(word: &str) -> String {
    let word = word.trim_matches(['"', '\'']).to_lowercase();
    let name = word.rsplit(['/', '\\']).next().unwrap_or("");
    name.strip_suffix(".exe").unwrap_or(name).trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').to_string()
}

/// Whether a rule for `command` would allow anything at all. `open`: for
/// everything that starts with it, not just for it.
fn runs_anything(command: &str, open: bool) -> bool {
    let words: Vec<&str> = command.split_whitespace().collect();
    let mut rest = &words[..];
    // Each turn looks behind one runner: "env A=1 timeout 5 npm test".
    loop {
        rest = &rest[rest.iter().take_while(|w| is_assignment(w)).count()..];
        let Some((first, args)) = rest.split_first() else { return true };
        let name = program(first);
        if open && HIDES_A_COMMAND.contains(&name.as_str()) {
            return true;
        }
        if name.is_empty() || first.contains('*') || ELEVATED.contains(&name.as_str()) {
            return true;
        }
        let mut wide = false;
        let runner = RUNNERS.iter().filter(|(r, _)| r[0] == name).find_map(|(r, names)| match sub_command(args, &r[1..]) {
            Sub::Given(rest) => Some((rest, *names)),
            Sub::Open => {
                wide = true;
                None
            }
            Sub::Other => None,
        });
        if runner.is_none() && OPEN_ENDED.contains(&name.as_str()) {
            // A bare "sh" is the end of "curl ... | sh".
            // Windows writes options as "/c", "/s" and "/a:h".
            let option = |w: &&str| w.starts_with('-') || (w.starts_with('/') && (name == "cmd" || w.len() == 2 || w.get(2..).is_some_and(|v| v.starts_with(':'))));
            // "cmd /c del ..." is what it runs.
            if let Some(at) = args.iter().position(|w| !option(w)).filter(|_| name == "cmd") {
                rest = &args[at..];
                continue;
            }
            // "bash -c '*'" is as open as "bash -c *".
            return args.is_empty() || args.iter().any(|w| w.contains('*')) || (open && args.iter().all(option));
        }
        let Some((given, names)) = runner else {
            // All of "docker compose" takes in "docker compose exec".
            return open && wide;
        };
        rest = skip_options(given);
        if names > 0 {
            rest = skip_options(rest.get(names..).unwrap_or_default());
        }
        if rest.is_empty() {
            // Nothing after it: open to any command. On its own it's fixed.
            return open || given.is_empty();
        }
    }
}

/// Where a runner's own command ("compose exec") is in what follows its name.
enum Sub<'a, 'b> {
    /// It's there; what comes after it.
    Given(&'a [&'b str]),
    /// The words end before they say, so it could still be that one.
    Open,
    Other,
}

/// Looks past options in between: "-f dev.yml", "-n prod". Which options take
/// a value isn't known here, so a word after one can be either.
fn sub_command<'a, 'b>(args: &'a [&'b str], wanted: &[&str]) -> Sub<'a, 'b> {
    let mut rest = args;
    for want in wanted {
        let Some(first) = rest.first() else { return Sub::Open };
        let at = if first.starts_with('-') { rest.iter().position(|w| w == want) } else { (first == want).then_some(0) };
        match at {
            Some(at) => rest = &rest[at + 1..],
            None => return if only_options(rest) { Sub::Open } else { Sub::Other },
        }
    }
    Sub::Given(rest)
}

/// Options, each with at most one value.
fn only_options(words: &[&str]) -> bool {
    words.iter().enumerate().all(|(i, w)| w.starts_with('-') || (i > 0 && words[i - 1].starts_with('-') && !words[i - 1].contains('=')))
}

fn is_assignment(word: &str) -> bool {
    word.split_once('=').is_some_and(|(k, _)| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

/// Past a runner's own options, and the numbers and times that go with them:
/// "-p 22", "-k 5s 10".
fn skip_options<'a, 'b>(words: &'a [&'b str]) -> &'a [&'b str] {
    let number = |w: &str| w.strip_suffix(['s', 'm', 'h', 'd']).unwrap_or(w).parse::<f64>().is_ok();
    &words[words.iter().take_while(|w| w.starts_with('-') || number(w) || **w == "{}").count()..]
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn add(rules: Value) -> Value {
        json!([{ "type": "addRules", "rules": rules, "behavior": "allow", "destination": "localSettings" }])
    }

    fn told(rules: Value) -> Option<Vec<String>> {
        read(Some(&add(rules))).map(|a| a.rules.iter().map(|r| format!("{} {}", r.what, r.value).trim().to_string()).collect())
    }

    // The suggestions below are what Claude Code 2.1.357 sent.
    #[test]
    fn says_how_far_each_rule_reaches() {
        let bash = |c: &str| json!({ "toolName": "Bash", "ruleContent": c });
        assert_eq!(told(json!([bash("npm run *"), bash("git push *")])).unwrap(), ["Any command that starts with npm run", "Any command that starts with git push"]);
        assert_eq!(told(json!([bash("npm run:*")])).unwrap(), ["Any command that starts with npm run"]);
        assert_eq!(told(json!([bash("python3 -c 'print(1)'")])).unwrap(), ["Exactly this command python3 -c 'print(1)'"]);
        assert_eq!(told(json!([bash("git * main")])).unwrap(), ["Commands that match git * main"]);
        assert_eq!(told(json!([{ "toolName": "Read", "ruleContent": "//tmp/**" }])).unwrap(), ["Reading any file in /tmp"]);
        assert_eq!(told(json!([{ "toolName": "Read", "ruleContent": "src/**" }])).unwrap(), ["Reading files that match src/**"]);
        assert_eq!(told(json!([{ "toolName": "WebFetch", "ruleContent": "domain:example.com" }])).unwrap(), ["Opening any page on example.com"]);
        assert_eq!(told(json!([{ "toolName": "WebSearch" }])).unwrap(), ["Any web search"]);
        assert_eq!(told(json!([{ "toolName": "mcp__github__get_issue" }])).unwrap(), ["Any use of the tool mcp__github__get_issue"]);
    }

    #[test]
    fn never_offers_a_rule_that_allows_everything() {
        for c in ["sh", "bash *", "bash -c *", "/bin/sh", "python3:*", "sudo apt install jq", "rm -rf *", "*", "* --version", "powershell.exe *"] {
            assert_eq!(told(json!([{ "toolName": "Bash", "ruleContent": c }])), None, "{c}");
        }
        // Claude Code 2.1.357 suggested the first eight of these itself.
        for c in [
            "uv run *", "npm exec *", "pnpm dlx *", "docker run *", "docker exec *", "docker compose *", "kubectl exec *", "ssh box *", "ssh -p 22 box:*", "python3.12 *", "cmd /c *",
            "env FOO=1 *", "FOO=1 *", "timeout 10 *", "timeout -k 5 10 *", "xargs rm *", "env FOO=1 sudo ls", "wsl -e *", "docker run --rm *", "npm exec -- *",
        ] {
            assert_eq!(told(json!([{ "toolName": "Bash", "ruleContent": c }])), None, "{c}");
        }
        // The same with options in between, and rules wide enough to take those in.
        for c in [
            "docker compose -f dev.yml exec web *", "docker --context box run *", "kubectl -n prod exec *", "kubectl -n prod *", "kubectl *", "npm *", "npm --silent exec *", "uv *", "podman *",
            "docker compose -f dev.yml *", "npm --prefix web *",
        ] {
            assert_eq!(told(json!([{ "toolName": "Bash", "ruleContent": c }])), None, "{c}");
        }
        for c in ["kubectl -n prod get *", "docker compose -f dev.yml logs *", "npm --silent test", "npm test", "kubectl", "npm --version"] {
            assert!(told(json!([{ "toolName": "Bash", "ruleContent": c }])).is_some(), "{c}");
        }
        for c in ["npm run *", "npx lighthouse *", "docker ps *", "docker compose ps *", "kubectl get *", "uv sync *", "uv run pytest *", "env FOO=1 make *", "timeout 10 npm test *", "ssh box uptime", "7z x *"] {
            assert!(told(json!([{ "toolName": "Bash", "ruleContent": c }])).is_some(), "{c}");
        }
        for c in ["del /f /s /q *", "rmdir /s /q *", "del /a:h *", "bash -c '*'", "python3 -c \"*\"", "A=1 sudo *", "node * --eval x", "ssh box '*'", "cmd /c del *", "cmd /c \"del *\"", "ssh box \"rm *\"", "cmd /c powershell -Command *", "erase *", "del /é*"] {
            assert_eq!(told(json!([{ "toolName": "Bash", "ruleContent": c }])), None, "{c}");
        }
        for c in ["find *", "find . *", "find . -name x *", "awk *", "nodejs *", "osascript *", "source *", ". *", "command *", "setsid *", "npm x *", "bundle exec *", "tsx *"] {
            assert_eq!(told(json!([{ "toolName": "Bash", "ruleContent": c }])), None, "{c}");
        }
        for c in ["find . -name x", "awk '{print $1}' a.txt", "source .venv/bin/activate", "bundle exec rspec *", "bundle install *"] {
            assert!(told(json!([{ "toolName": "Bash", "ruleContent": c }])).is_some(), "{c}");
        }
        assert_eq!(told(json!([{ "toolName": "Cmd", "ruleContent": "bash *" }])), None);
        assert!(told(json!([{ "toolName": "Bash", "ruleContent": "bash /opt/build.sh *" }, { "toolName": "Bash", "ruleContent": "cmd /c npm run *" }])).is_some());
        for tool in ["Read", "Edit", "Write", "NotebookEdit"] {
            for c in ["*", "**", "/**", "//**", "./**", "~/**", "**/*", "**/*.*", "//c/**", "C:\\**", "C:/**"] {
                assert_eq!(told(json!([{ "toolName": tool, "ruleContent": c }])), None, "{tool} {c}");
            }
            for c in ["src/**", "*.rs", "**/*.ts", "//tmp/**", "~/work/**", "//c/work/**", "a/**"] {
                assert!(told(json!([{ "toolName": tool, "ruleContent": c }])).is_some(), "{tool} {c}");
            }
        }
        assert_eq!(told(json!([{ "toolName": "Bash" }])), None);
        assert_eq!(told(json!([{ "toolName": "Edit" }])), None);
        // One bad rule spoils the lot: they are only sent together.
        assert_eq!(told(json!([{ "toolName": "Bash", "ruleContent": "curl -s https://x.dev" }, { "toolName": "Bash", "ruleContent": "sh" }])), None);
        // A named script is one thing, not anything.
        assert!(told(json!([{ "toolName": "Bash", "ruleContent": "bash scripts/test.sh" }])).is_some());
    }

    #[test]
    fn offers_nothing_but_added_allow_rules() {
        let rule = json!([{ "toolName": "Bash", "ruleContent": "npm test *" }]);
        assert_eq!(read(None), None);
        assert_eq!(read(Some(&json!([]))), None);
        assert_eq!(read(Some(&add(json!([])))), None);
        assert_eq!(read(Some(&json!([{ "type": "setMode", "mode": "acceptEdits", "destination": "session" }]))), None);
        assert_eq!(read(Some(&json!([{ "type": "addDirectories", "directories": ["/tmp"], "destination": "session" }]))), None);
        assert_eq!(read(Some(&json!([{ "type": "replaceRules", "rules": rule, "behavior": "allow", "destination": "session" }]))), None);
        assert_eq!(read(Some(&json!([{ "type": "addRules", "rules": rule, "behavior": "deny", "destination": "session" }]))), None);
        assert_eq!(read(Some(&json!([{ "type": "addRules", "rules": rule, "behavior": "allow", "destination": "cliArg" }]))), None);
        let mixed = json!([
            { "type": "addRules", "rules": rule, "behavior": "allow", "destination": "session" },
            { "type": "addRules", "rules": rule, "behavior": "allow", "destination": "userSettings" }
        ]);
        assert_eq!(read(Some(&mixed)), None);
        assert_eq!(read(Some(&json!([{ "type": "addRules", "rules": rule, "behavior": "allow", "destination": "session" }]))).unwrap().scope, Scope::Session);
        let long = json!([{ "toolName": "Bash", "ruleContent": format!("echo {}", "x".repeat(REVIEW_MAX)) }]);
        assert_eq!(told(long), None);
    }
}
