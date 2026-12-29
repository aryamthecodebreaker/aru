//! "What's running": every program on this computer in plain words, who made
//! it, what starts by itself, and what is using the microphone, camera or
//! internet. It only reads, only while its panel is open, and sends nothing
//! anywhere: signatures are checked with what Windows already has on disk.
//!
//! It points at odd things ("worth a look"). It can't tell whether a program
//! is safe, and nothing here may say so. Windows only for now.

// Elsewhere only the tests use the rules, until those systems have a side too.
#![cfg_attr(not(windows), allow(dead_code))]

use serde::Serialize;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{look, open_security, starters};

/// What Windows knows about who made a file.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Trust {
    /// Not looked at yet; ask again in a moment.
    Checking,
    /// Signed by `name`, and unchanged since.
    Signed,
    /// Came as a Windows app package, which Windows checks when installing.
    Package,
    /// Part of Windows itself, with no file to check (the "System" process).
    Windows,
    /// No signature: anyone could have made it.
    Unsigned,
    /// Signed, but the file is not what its maker signed.
    Changed,
    /// Signed by someone Windows can't vouch for.
    Untrusted,
    /// The file couldn't be read.
    Unreadable,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Maker {
    pub trust: Trust,
    /// Who signed it, or for a file without a signature, who it says made it.
    pub name: Option<String>,
}

impl Maker {
    fn only(trust: Trust) -> Self {
        Maker { trust, name: None }
    }
}

/// Why something is worth a look. The panel has the words for each.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Flag {
    /// Has the name of a part of Windows, but isn't in Windows' folder.
    Pretends,
    Changed,
    Untrusted,
    Unsigned,
    /// Runs from a folder for temporary files, or another nobody installs to.
    Temp,
    /// "invoice.pdf.exe"
    Disguised,
    /// A script told to stay out of sight, or scrambled.
    Hidden,
    /// Starts a script by itself, and scripts don't say who made them.
    Script,
}

#[derive(Serialize, Clone, Debug)]
pub struct Program {
    pub key: String,
    pub name: String,
    /// The file's own name, "chrome.exe".
    pub file: String,
    pub exe: Option<String>,
    pub pids: Vec<u32>,
    /// Has a window you can switch to.
    pub app: bool,
    /// Its file is in Windows' own folder.
    pub in_windows: bool,
    /// This is Aru.
    pub me: bool,
    pub maker: Maker,
    pub flags: Vec<Flag>,
    /// What it was started with, each one once, the first few.
    pub commands: Vec<String>,
    /// Unix seconds: running since, and when its file came to this computer.
    pub since: u64,
    pub added: Option<u64>,
    pub mic: bool,
    pub camera: bool,
    /// Internet addresses it's connected to right now.
    pub servers: Vec<String>,
}

/// A use of the microphone or camera, from Windows' own record.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Use {
    /// "mic" or "camera"
    pub what: &'static str,
    pub name: String,
    pub exe: Option<String>,
    /// Unix seconds. `to` is None while it's still using it.
    pub from: u64,
    pub to: Option<u64>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Look {
    pub programs: Vec<Program>,
    pub uses: Vec<Use>,
    /// Files whose maker is still being checked.
    pub checking: usize,
}

/// Something that starts without being opened.
#[derive(Serialize, Clone, Debug)]
pub struct Starter {
    pub id: String,
    pub name: String,
    /// "signin", "service" or "task"
    pub how: &'static str,
    /// What sets a task off: "boot", "signin", "time", "event" or "idle".
    pub when: Vec<&'static str>,
    pub command: String,
    pub exe: Option<String>,
    pub me: bool,
    pub maker: Maker,
    pub flags: Vec<Flag>,
    pub added: Option<u64>,
}

#[cfg(not(windows))]
pub fn look() -> Result<Look, String> {
    Err("What's running works on Windows for now.".into())
}
#[cfg(not(windows))]
pub fn starters(_fresh: bool) -> Result<Vec<Starter>, String> {
    Err("What's running works on Windows for now.".into())
}
#[cfg(not(windows))]
pub fn open_security() -> Result<(), String> {
    Err("What's running works on Windows for now.".into())
}

// ------------------------------------------------------------------ the rules
// Kept apart from Windows, so they are tested on every system.

/// Folders the rules know, in lower case and without a last backslash.
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub windows: String,
    /// Where temporary files go.
    pub temp: Vec<String>,
}

fn inside(path: &str, dir: &str) -> bool {
    !dir.is_empty() && path.strip_prefix(dir).is_some_and(|r| r.starts_with('\\'))
}

fn base(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Parts of Windows that something bad likes to be mistaken for. Every one
/// lives in Windows' own folder.
const WINDOWS_NAMES: &[&str] = &[
    "svchost.exe", "csrss.exe", "smss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "lsaiso.exe", "dwm.exe", "fontdrvhost.exe",
    "explorer.exe", "sihost.exe", "taskhostw.exe", "spoolsv.exe", "audiodg.exe", "conhost.exe", "dllhost.exe", "rundll32.exe", "runtimebroker.exe", "ctfmon.exe",
    "taskmgr.exe", "searchindexer.exe", "wmiprvse.exe", "userinit.exe", "logonui.exe", "smartscreen.exe",
];

fn pretends(exe: &str, windows: &str) -> bool {
    let e = exe.to_lowercase();
    e.contains(":\\") && WINDOWS_NAMES.contains(&base(&e)) && !windows.is_empty() && !inside(&e, windows)
}

/// A program with a Windows name whose file is somewhere else.
pub fn borrows_name(exe: &str) -> bool {
    #[cfg(windows)]
    return pretends(exe, &win::places().windows);
    #[cfg(not(windows))]
    pretends(exe, "")
}

fn disguised(file: &str) -> bool {
    const SEEN: &[&str] = &["pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "txt", "jpg", "jpeg", "png", "gif", "mp3", "mp4", "zip"];
    let mut parts = file.trim().rsplit('.').map(str::trim);
    matches!(parts.next(), Some("exe" | "scr" | "com" | "bat" | "cmd")) && parts.next().is_some_and(|p| SEEN.contains(&p)) && parts.next().is_some()
}

/// What a file's place, name and signature say.
pub fn file_flags(exe: &str, trust: Trust, at: &Places) -> Vec<Flag> {
    let e = exe.to_lowercase();
    let mut out = vec![];
    if pretends(&e, &at.windows) {
        out.push(Flag::Pretends);
    }
    match trust {
        Trust::Changed => out.push(Flag::Changed),
        Trust::Untrusted => out.push(Flag::Untrusted),
        Trust::Unsigned => out.push(Flag::Unsigned),
        _ => {}
    }
    if at.temp.iter().any(|t| inside(&e, t)) || e.contains("\\$recycle.bin\\") {
        out.push(Flag::Temp);
    }
    if disguised(base(&e)) {
        out.push(Flag::Disguised);
    }
    out
}

/// Programs that run whatever they are handed, so their own maker says
/// nothing about what they are doing.
fn is_host(file: &str) -> bool {
    matches!(
        file.strip_suffix(".exe").unwrap_or(file),
        "powershell" | "pwsh" | "cmd" | "wscript" | "cscript" | "mshta" | "rundll32" | "regsvr32" | "conhost" | "python" | "pythonw" | "node"
    )
}

/// Whether a program running since `since` can be the one that started using
/// the microphone at `from`. If it only opened later, the one that did crashed.
/// 0: nobody knows since when. The two clocks may differ by a second.
pub fn was_running(since: u64, from: u64) -> bool {
    since <= from.saturating_add(2)
}

/// A command line in pieces, the way Windows splits it, near enough.
fn words(cmd: &str) -> Vec<String> {
    let (mut out, mut cur, mut quoted, mut any) = (vec![], String::new(), false, false);
    for c in cmd.chars() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

/// A script that hides its window or what it says. PowerShell takes any
/// shortened option, "-w hidden" and "-enc" too.
pub fn hidden_script(file: &str, cmd: &str) -> bool {
    let file = file.to_lowercase();
    let file = file.strip_suffix(".exe").unwrap_or(&file);
    let cmd = cmd.to_lowercase();
    match file {
        "powershell" | "pwsh" => {
            let w = words(&cmd);
            // Options end where the script or command starts.
            for (i, x) in w.iter().enumerate().skip(1) {
                let Some(o) = x.strip_prefix(['-', '/']) else { continue };
                let short = |full: &str, least: usize| o.len() >= least && full.starts_with(o);
                if short("command", 1) || short("file", 1) {
                    return false;
                }
                if short("encodedcommand", 1) || o == "ec" {
                    return true;
                }
                if short("windowstyle", 1) && w.get(i + 1).is_some_and(|v| v == "hidden" || v == "1") {
                    return true;
                }
            }
            false
        }
        // Web pages and scripts typed straight into the command.
        "mshta" => ["javascript:", "vbscript:", "http:", "https:"].iter().any(|p| cmd.contains(p)),
        "rundll32" => cmd.contains("javascript:"),
        "regsvr32" => cmd.contains("/i:http"),
        _ => false,
    }
}

/// The first file named in what a host was handed, with one of these endings.
/// Paths with spaces aren't always in quotes.
fn file_in(args: &str, ends: &[&str]) -> Option<String> {
    let low = args.to_ascii_lowercase();
    let mut best: Option<(usize, usize)> = None;
    for end in ends {
        for (i, _) in low.match_indices(end) {
            let stop = i + end.len();
            // ".js" must not match ".json".
            if low[stop..].chars().next().is_some_and(|c| c.is_alphanumeric()) {
                continue;
            }
            let from = low[..i].rfind(['"', '\'']).map_or(0, |q| q + 1);
            let start = low[from..i].find(":\\").and_then(|c| c.checked_sub(1)).map(|c| from + c);
            let start = start.unwrap_or_else(|| low[from..i].char_indices().rfind(|(_, c)| c.is_whitespace()).map_or(from, |(s, c)| from + s + c.len_utf8()));
            if best.is_none_or(|(b, _)| start < b) {
                best = Some((start, stop));
            }
        }
    }
    best.map(|(a, b)| args[a..b].trim().to_string()).filter(|s| !s.is_empty())
}

/// What a starter really runs: `cmd /c "C:\App\x.exe"` is about x.exe.
#[derive(Debug, PartialEq)]
pub enum Runs {
    /// The program itself.
    Itself,
    /// Another file with a signature to check.
    File(String),
    Script(String),
}

pub fn really_runs(exe: &str, args: &str) -> Runs {
    let low = exe.to_lowercase();
    let file = base(&low);
    const SCRIPTS: &[&str] = &[".ps1", ".bat", ".cmd", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".hta", ".py", ".pyw"];
    if SCRIPTS.iter().any(|s| file.ends_with(s)) {
        return Runs::Script(exe.to_string());
    }
    if !is_host(file) {
        return Runs::Itself;
    }
    let script = file_in(args, SCRIPTS);
    match file_in(args, &[".exe", ".dll"]) {
        Some(f) if script.is_none() && f.contains(":\\") => Runs::File(f),
        _ => script.map_or(Runs::Itself, Runs::Script),
    }
}

/// `\??\C:\x.exe`, `\SystemRoot\x.exe` and `system32\x.exe`, as services
/// write them, made ordinary.
fn service_path(raw: &str, windows: &str) -> String {
    let p = raw.trim();
    let p = p.strip_prefix("\\??\\").unwrap_or(p);
    let low = p.to_ascii_lowercase();
    if low.starts_with("\\systemroot\\") {
        return format!("{windows}{}", &p[11..]);
    }
    if low.starts_with("system32\\") || low.starts_with("syswow64\\") {
        return format!("{windows}\\{p}");
    }
    p.to_string()
}

/// A scheduled task, from the XML Windows keeps it as.
#[derive(Debug, Default, PartialEq)]
struct Task {
    enabled: bool,
    when: Vec<&'static str>,
    /// Program and what it's given. Tasks may have several.
    runs: Vec<(String, String)>,
}

fn read_task(xml: &str) -> Option<Task> {
    use quick_xml::events::Event;
    let mut r = quick_xml::Reader::from_str(xml);
    let mut at: Vec<String> = vec![];
    let mut t = Task { enabled: true, ..Default::default() };
    let mut text = String::new();
    // A trigger can be off on its own.
    let mut trigger: Option<(&'static str, bool)> = None;
    loop {
        match r.read_event().ok()? {
            Event::Start(e) => {
                let name = e.local_name().as_ref().to_string();
                if at.last().is_some_and(|p| p == "Triggers") {
                    trigger = Some((trigger_kind(&name), true));
                }
                if name == "Exec" {
                    t.runs.push(Default::default());
                }
                at.push(name);
                text.clear();
            }
            Event::Empty(e) if at.last().is_some_and(|p| p == "Triggers") => {
                let kind = trigger_kind(e.local_name().as_ref());
                if !t.when.contains(&kind) {
                    t.when.push(kind);
                }
            }
            Event::Text(e) => text.push_str(&e),
            Event::GeneralRef(e) => match e.resolve_char_ref().ok()? {
                Some(c) => text.push(c),
                None => text.push_str(quick_xml::escape::resolve_predefined_entity(&e).unwrap_or_default()),
            },
            Event::End(_) => {
                let name = at.pop()?;
                let parent = at.last().map(String::as_str).unwrap_or_default();
                let said = text.trim().to_string();
                match (parent, name.as_str()) {
                    ("Settings", "Enabled") => t.enabled = said != "false",
                    ("Exec", "Command") => t.runs.last_mut()?.0 = said,
                    ("Exec", "Arguments") => t.runs.last_mut()?.1 = said,
                    ("Triggers", _) => {
                        if let Some((kind, true)) = trigger.take() {
                            if !t.when.contains(&kind) {
                                t.when.push(kind);
                            }
                        }
                    }
                    (_, "Enabled") if at.len() >= 2 && at[at.len() - 2] == "Triggers" => {
                        if let Some(x) = &mut trigger {
                            x.1 = said != "false";
                        }
                    }
                    _ => {}
                }
                text.clear();
            }
            Event::Eof => return Some(t),
            _ => {}
        }
    }
}

fn trigger_kind(tag: &str) -> &'static str {
    match tag {
        "BootTrigger" => "boot",
        "LogonTrigger" | "SessionStateChangeTrigger" => "signin",
        "TimeTrigger" | "CalendarTrigger" => "time",
        "IdleTrigger" => "idle",
        _ => "event",
    }
}

/// An address out on the internet, rather than this computer or the home network.
fn on_internet(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            // 100.64/10 is shared between a provider's customers, or a VPN's.
            !(a.is_private() || a.is_loopback() || a.is_link_local() || a.is_unspecified() || a.is_broadcast() || a.is_multicast() || (o[0] == 100 && o[1] & 0xc0 == 64))
        }
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(v4) => on_internet(IpAddr::V4(v4)),
            None => !(a.is_loopback() || a.is_unspecified() || a.is_multicast() || a.is_unique_local() || a.is_unicast_link_local()),
        },
    }
}

/// Windows' record of microphone use names programs with # for each \.
fn same_program(recorded: &str, exe: &str) -> bool {
    recorded.to_lowercase() == exe.to_lowercase().replace('\\', "#")
}

/// "Maker.App_8wekyb3d8bbwe" runs from ...\WindowsApps\Maker.App_1.2_x64__8wekyb3d8bbwe\.
fn in_package(family: &str, exe: &str) -> bool {
    let family = family.to_lowercase();
    let Some((name, id)) = family.rsplit_once('_') else { return false };
    exe.to_lowercase().split('\\').any(|d| d.starts_with(&format!("{name}_")) && d.ends_with(&format!("_{id}")))
}

/// Unix seconds from Windows' clock (100 ns steps since 1601). 0 stays 0.
fn unix_from(filetime: u64) -> u64 {
    (filetime / 10_000_000).saturating_sub(11_644_473_600)
}

/// Long commands are cut: a whole script can be on one line.
fn cut(s: &str) -> String {
    const MOST: usize = 400;
    match s.char_indices().nth(MOST) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at() -> Places {
        Places { windows: "c:\\windows".into(), temp: vec!["c:\\users\\alex\\appdata\\local\\temp".into(), "c:\\windows\\temp".into()] }
    }

    #[test]
    fn an_ordinary_program_is_not_flagged() {
        assert!(file_flags("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe", Trust::Signed, &at()).is_empty());
        assert!(file_flags("C:\\Windows\\System32\\svchost.exe", Trust::Signed, &at()).is_empty());
        assert!(file_flags("C:\\Windows\\explorer.exe", Trust::Signed, &at()).is_empty());
        // Not known yet isn't a reason.
        assert!(file_flags("C:\\App\\x.exe", Trust::Checking, &at()).is_empty());
        assert!(file_flags("C:\\App\\x.exe", Trust::Unreadable, &at()).is_empty());
        // A folder that only starts the same.
        assert!(file_flags("C:\\Users\\Alex\\AppData\\Local\\Temporary\\x.exe", Trust::Signed, &at()).is_empty());
    }

    #[test]
    fn odd_files_are_flagged() {
        assert_eq!(file_flags("C:\\Users\\Alex\\svchost.exe", Trust::Signed, &at()), [Flag::Pretends]);
        assert_eq!(file_flags("C:\\WindowsX\\lsass.exe", Trust::Signed, &at()), [Flag::Pretends]);
        assert_eq!(file_flags("C:\\Users\\Alex\\AppData\\Local\\Temp\\a\\Setup.exe", Trust::Unsigned, &at()), [Flag::Unsigned, Flag::Temp]);
        assert_eq!(file_flags("C:\\Windows\\Temp\\x.exe", Trust::Changed, &at()), [Flag::Changed, Flag::Temp]);
        assert_eq!(file_flags("C:\\d\\Invoice.PDF.exe", Trust::Signed, &at()), [Flag::Disguised]);
        assert!(file_flags("C:\\d\\zip.exe", Trust::Signed, &at()).is_empty());
        assert!(file_flags("C:\\d\\node.js.exe", Trust::Signed, &at()).is_empty());
    }

    #[test]
    fn hidden_scripts() {
        for c in [
            "powershell.exe -NoProfile -EncodedCommand SQBFAFgA",
            "powershell -nop -w hidden -c iex",
            "\"C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe\" -WindowStyle Hidden -File a.ps1",
            "powershell -e SQBFAFgA",
            "powershell /enc SQBFAFgA",
        ] {
            assert!(hidden_script("PowerShell.exe", c), "{c}");
        }
        for c in ["powershell.exe", "powershell -NoProfile -ExecutionPolicy Bypass -File build.ps1", "powershell -Command \"Write-Host -e hidden\"", "powershell -WindowStyle Normal"] {
            assert!(!hidden_script("powershell.exe", c), "{c}");
        }
        assert!(hidden_script("mshta.exe", "mshta https://example.com/a.hta"));
        assert!(!hidden_script("notepad.exe", "notepad -enc x"));
    }

    #[test]
    fn finds_what_a_starter_really_runs() {
        assert_eq!(really_runs("C:\\App\\x.exe", "--y C:\\z.ps1"), Runs::Itself);
        assert_eq!(really_runs("C:\\Windows\\System32\\cmd.exe", "/c \"C:\\My App\\x.exe\" --quiet"), Runs::File("C:\\My App\\x.exe".into()));
        assert_eq!(really_runs("cmd.exe", "/c start C:\\My App\\x.exe -a"), Runs::File("C:\\My App\\x.exe".into()));
        assert_eq!(really_runs("rundll32.exe", "C:\\Tools\\a.dll,Start"), Runs::File("C:\\Tools\\a.dll".into()));
        // By name only: Windows' own.
        assert_eq!(really_runs("rundll32.exe", "shell32.dll,Control"), Runs::Itself);
        assert_eq!(really_runs("wscript.exe", "\"C:\\Users\\Alex\\go now.vbs\" /b"), Runs::Script("C:\\Users\\Alex\\go now.vbs".into()));
        assert_eq!(really_runs("powershell.exe", "-File run.ps1"), Runs::Script("run.ps1".into()));
        assert_eq!(really_runs("node.exe", "C:\\a\\settings.json"), Runs::Itself);
        assert_eq!(really_runs("C:\\Startup\\hello.bat", ""), Runs::Script("C:\\Startup\\hello.bat".into()));
        // Some spaces take more than one byte.
        assert_eq!(really_runs("node.exe", "\"daily\u{00a0}report.js\""), Runs::Script("report.js".into()));
        assert_eq!(really_runs("node.exe", "\u{3000}report.js"), Runs::Script("report.js".into()));
        // Letters that take more room must not split a path in half.
        assert_eq!(really_runs("cmd.exe", "/c C:\\İé\\x.bat"), Runs::Script("C:\\İé\\x.bat".into()));
    }

    #[test]
    fn a_reopened_program_is_not_still_listening() {
        assert!(was_running(1000, 4600));
        assert!(was_running(1001, 1000));
        assert!(was_running(0, 1000));
        assert!(!was_running(4590, 1000));
    }

    #[test]
    fn service_paths() {
        assert_eq!(service_path("\\SystemRoot\\System32\\a.exe", "C:\\Windows"), "C:\\Windows\\System32\\a.exe");
        assert_eq!(service_path("system32\\a.exe -k", "C:\\Windows"), "C:\\Windows\\system32\\a.exe -k");
        assert_eq!(service_path("\\??\\D:\\a.exe", "C:\\Windows"), "D:\\a.exe");
        assert_eq!(service_path("\"C:\\a b\\c.exe\" -x", "C:\\Windows"), "\"C:\\a b\\c.exe\" -x");
    }

    #[test]
    fn reads_a_task() {
        let xml = r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers><LogonTrigger><Enabled>true</Enabled></LogonTrigger><BootTrigger /><CalendarTrigger><Enabled>false</Enabled></CalendarTrigger></Triggers>
  <Settings><Enabled>true</Enabled><IdleSettings><StopOnIdleEnd>true</StopOnIdleEnd></IdleSettings></Settings>
  <Actions Context="Author"><Exec><Command>"C:\A &amp; B\x.exe"</Command><Arguments>/a &quot;b&quot;</Arguments></Exec><Exec><Command>y.exe</Command></Exec></Actions>
</Task>"#;
        let t = read_task(xml).unwrap();
        assert!(t.enabled);
        assert_eq!(t.when, ["signin", "boot"]);
        assert_eq!(t.runs, [("\"C:\\A & B\\x.exe\"".to_string(), "/a \"b\"".to_string()), ("y.exe".to_string(), String::new())]);
        assert!(!read_task("<Task><Settings><Enabled>false</Enabled></Settings></Task>").unwrap().enabled);
    }

    #[test]
    fn internet_or_home() {
        for a in ["8.8.8.8", "2606:4700::1", "::ffff:8.8.8.8"] {
            assert!(on_internet(a.parse().unwrap()), "{a}");
        }
        for a in ["127.0.0.1", "192.168.1.4", "10.0.0.1", "0.0.0.0", "100.100.1.1", "::1", "fe80::1", "fd00::1", "::ffff:192.168.0.2"] {
            assert!(!on_internet(a.parse().unwrap()), "{a}");
        }
    }

    #[test]
    fn matches_windows_record_of_use() {
        assert!(same_program("C:#Program Files#Zoom#bin#Zoom.exe", "c:\\program files\\Zoom\\bin\\zoom.exe"));
        assert!(in_package("Microsoft.WindowsCamera_8wekyb3d8bbwe", "C:\\Program Files\\WindowsApps\\Microsoft.WindowsCamera_2025.1.2.0_x64__8wekyb3d8bbwe\\WindowsCamera.exe"));
        assert!(!in_package("Microsoft.Windows_8wekyb3d8bbwe", "C:\\Program Files\\WindowsApps\\Microsoft.WindowsCamera_2025.1.2.0_x64__8wekyb3d8bbwe\\WindowsCamera.exe"));
        assert_eq!(unix_from(0), 0);
        assert_eq!(unix_from(133_485_408_000_000_000), 1_704_067_200);
    }
}
