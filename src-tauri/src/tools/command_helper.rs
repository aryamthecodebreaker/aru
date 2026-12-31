//! Command helper: suggests how to install a command that isn't found.
//! Called from the UI as `api.tool("command-helper", action, args)`. Owner: "Build window and keyboard tools".
//!
//! Type `rg` in a terminal without ripgrep installed and the terminal says
//! "rg isn't installed: winget install --id BurntSushi.ripgrep.MSVC -e" (or
//! `brew install ripgrep` on a Mac, `sudo pacman -S ripgrep` on Arch). It's a
//! short block Aru adds to your PowerShell profiles (Windows), ~/.zshrc (Mac)
//! or the files of the shells you have (Linux) between marker lines, so it
//! works with Aru closed and comes out cleanly when switched off.

use std::collections::HashSet;

use serde::Serialize;
use serde_json::{json, Value};
use tauri::AppHandle;

use super::wk;

/// (command, winget id, Homebrew formula). "npm:pkg" = an npm global
/// package on both; "-" = none there; "cask:x" = a Homebrew cask.
pub const KNOWN: &[(&str, &str, &str)] = &[
    ("git", "Git.Git", "git"), ("gh", "GitHub.cli", "gh"), ("node", "OpenJS.NodeJS.LTS", "node"), ("npm", "OpenJS.NodeJS.LTS", "node"),
    ("npx", "OpenJS.NodeJS.LTS", "node"), ("python", "Python.Python.3.13", "python"), ("python3", "Python.Python.3.13", "python"),
    ("pip", "Python.Python.3.13", "python"), ("pip3", "Python.Python.3.13", "python"), ("uv", "astral-sh.uv", "uv"), ("ruff", "astral-sh.ruff", "ruff"),
    ("rg", "BurntSushi.ripgrep.MSVC", "ripgrep"), ("fd", "sharkdp.fd", "fd"), ("bat", "sharkdp.bat", "bat"), ("jq", "jqlang.jq", "jq"),
    ("yq", "MikeFarah.yq", "yq"), ("fzf", "junegunn.fzf", "fzf"), ("eza", "eza-community.eza", "eza"), ("zoxide", "ajeetdsouza.zoxide", "zoxide"),
    ("delta", "dandavison.delta", "git-delta"), ("lazygit", "JesseDuffield.lazygit", "lazygit"), ("starship", "Starship.Starship", "starship"),
    ("tldr", "tldr-pages.tlrc", "tlrc"), ("btop", "aristocratos.btop4win", "btop"), ("htop", "-", "htop"), ("nvim", "Neovim.Neovim", "neovim"),
    ("vim", "vim.vim", "vim"), ("hx", "Helix.Helix", "helix"), ("code", "Microsoft.VisualStudioCode", "cask:visual-studio-code"),
    ("cursor", "Anysphere.Cursor", "cask:cursor"), ("docker", "Docker.DockerDesktop", "cask:docker"), ("kubectl", "Kubernetes.kubectl", "kubectl"),
    ("helm", "Helm.Helm", "helm"), ("k9s", "Derailed.k9s", "k9s"), ("minikube", "Kubernetes.minikube", "minikube"), ("terraform", "Hashicorp.Terraform", "terraform"),
    ("go", "GoLang.Go", "go"), ("cargo", "Rustlang.Rustup", "rustup"), ("rustc", "Rustlang.Rustup", "rustup"), ("rustup", "Rustlang.Rustup", "rustup"),
    ("java", "EclipseAdoptium.Temurin.21.JDK", "openjdk"), ("javac", "EclipseAdoptium.Temurin.21.JDK", "openjdk"), ("mvn", "Apache.Maven", "maven"),
    ("gradle", "Gradle.Gradle", "gradle"), ("kotlin", "JetBrains.Kotlin.Compiler", "kotlin"), ("dotnet", "Microsoft.DotNet.SDK.9", "cask:dotnet-sdk"),
    ("ffmpeg", "Gyan.FFmpeg", "ffmpeg"), ("ffprobe", "Gyan.FFmpeg", "ffmpeg"), ("magick", "ImageMagick.ImageMagick", "imagemagick"),
    ("7z", "7zip.7zip", "sevenzip"), ("curl", "cURL.cURL", "curl"), ("wget", "JernejSimoncic.Wget", "wget"), ("deno", "DenoLand.Deno", "deno"),
    ("bun", "Oven-sh.Bun", "oven-sh/bun/bun"), ("pnpm", "pnpm.pnpm", "pnpm"), ("yarn", "Yarn.Yarn", "yarn"), ("nvm", "CoreyButler.NVMforWindows", "nvm"),
    ("az", "Microsoft.AzureCLI", "azure-cli"), ("aws", "Amazon.AWSCLI", "awscli"), ("gcloud", "Google.CloudSDK", "cask:google-cloud-sdk"),
    ("php", "PHP.PHP.8.4", "php"), ("composer", "-", "composer"), ("ruby", "RubyInstallerTeam.Ruby.3.4", "ruby"), ("perl", "StrawberryPerl.StrawberryPerl", "perl"),
    ("lua", "DEVCOM.Lua", "lua"), ("zig", "zig.zig", "zig"), ("cmake", "Kitware.CMake", "cmake"), ("ninja", "Ninja-build.Ninja", "ninja"),
    ("make", "ezwinports.make", "make"), ("gcc", "BrechtSanders.WinLibs.POSIX.UCRT", "gcc"), ("clang", "LLVM.LLVM", "llvm"), ("nmap", "Insecure.Nmap", "nmap"),
    ("sqlite3", "SQLite.SQLite", "sqlite"), ("psql", "PostgreSQL.PostgreSQL.17", "libpq"), ("mysql", "Oracle.MySQL", "mysql"), ("mongosh", "MongoDB.Shell", "mongosh"),
    ("redis-cli", "-", "redis"), ("ollama", "Ollama.Ollama", "ollama"), ("pwsh", "Microsoft.PowerShell", "cask:powershell"), ("yt-dlp", "yt-dlp.yt-dlp", "yt-dlp"),
    ("hugo", "Hugo.Hugo.Extended", "hugo"), ("ngrok", "Ngrok.Ngrok", "ngrok"), ("flutter", "-", "cask:flutter"), ("pandoc", "JohnMacFarlane.Pandoc", "pandoc"),
    ("tree", "-", "tree"), ("watch", "-", "watch"), ("gpg", "GnuPG.GnuPG", "gnupg"), ("ssh-copy-id", "-", "ssh-copy-id"), ("rsync", "-", "rsync"),
    ("tmux", "-", "tmux"), ("http", "httpie.cli", "httpie"), ("micro", "zyedidia.micro", "micro"), ("nano", "GNU.Nano", "nano"), ("just", "Casey.Just", "just"),
    ("act", "nektos.act", "act"), ("tsc", "npm:typescript", "npm:typescript"), ("vercel", "npm:vercel", "npm:vercel"), ("netlify", "npm:netlify-cli", "npm:netlify-cli"),
    ("firebase", "npm:firebase-tools", "npm:firebase-tools"), ("claude", "npm:@anthropic-ai/claude-code", "npm:@anthropic-ai/claude-code"),
    ("codex", "npm:@openai/codex", "npm:@openai/codex"), ("supabase", "Supabase.CLI", "supabase/tap/supabase"), ("wrangler", "npm:wrangler", "npm:wrangler"),
];

/// The Linux package managers Aru knows, and how each installs.
pub const MANAGERS: &[(&str, &str, &str)] = &[
    ("apt", "apt-get", "sudo apt install"),
    ("dnf", "dnf", "sudo dnf install"),
    ("pacman", "pacman", "sudo pacman -S"),
    ("zypper", "zypper", "sudo zypper install"),
    ("xbps", "xbps-install", "sudo xbps-install -S"),
    ("apk", "apk", "sudo apk add"),
];

/// Linux packages: the command, the name most distributions give its package,
/// and where that's another one ("-" = not in that distribution). Commands in
/// `KNOWN` that npm installs aren't repeated here. "a|b" is a, or b where the
/// distribution's version has no a yet; "a%b" is both.
/// scripts/verify/package-names.sh asks each distribution about all of them.
pub const LINUX: &[(&str, &str, &str)] = &[
    ("git", "git", ""),
    ("gh", "gh", "pacman:github-cli xbps:github-cli apk:github-cli"),
    ("node", "nodejs", "zypper:nodejs-default"),
    ("npm", "npm", "dnf:nodejs-npm zypper:npm-default xbps:nodejs"),
    ("npx", "npm", "dnf:nodejs-npm zypper:npm-default xbps:nodejs"),
    ("python", "python3", "apt:python-is-python3 dnf:python-unversioned-command pacman:python zypper:- xbps:-"),
    ("python3", "python3", "pacman:python zypper:python313-base"),
    ("pip", "python3-pip", "pacman:python-pip zypper:python313-pip apk:py3-pip"),
    ("pip3", "python3-pip", "pacman:python-pip zypper:python313-pip apk:py3-pip"),
    ("uv", "uv", "apt:- zypper:-"),
    ("ruff", "ruff", "apt:- zypper:-"),
    ("rg", "ripgrep", ""),
    ("fd", "fd", "apt:- dnf:fd-find"),
    ("bat", "bat", "apt:-"),
    ("jq", "jq", ""),
    ("yq", "yq", "pacman:go-yq apk:yq-go"),
    ("fzf", "fzf", ""),
    ("eza", "eza", "dnf:-"),
    ("zoxide", "zoxide", ""),
    ("delta", "git-delta", "xbps:delta apk:delta"),
    ("lazygit", "lazygit", "apt:- dnf:-"),
    ("starship", "starship", "apt:- dnf:-"),
    ("tldr", "tealdeer", "dnf:tldr apk:-"),
    ("btop", "btop", ""),
    ("htop", "htop", ""),
    ("nvim", "neovim", ""),
    ("vim", "vim", "dnf:vim-enhanced"),
    ("hx", "helix", "apt:-"),
    ("docker", "docker", "apt:docker.io dnf:docker-cli"),
    ("kubectl", "kubectl", "apt:- dnf:- zypper:kubernetes-client xbps:-"),
    ("helm", "helm", "apt:-"),
    ("k9s", "k9s", "apt:- dnf:-"),
    ("minikube", "minikube", "apt:- dnf:- apk:-"),
    ("terraform", "terraform", "apt:- dnf:- zypper:- xbps:- apk:-"),
    ("go", "go", "apt:golang-go dnf:golang"),
    ("cargo", "rustup", "apt:rustup|cargo dnf:cargo"),
    ("rustc", "rustup", "apt:rustup|rustc dnf:rust"),
    ("rustup", "rustup", ""),
    ("java", "default-jdk", "dnf:java-latest-openjdk pacman:jdk-openjdk zypper:java-21-openjdk xbps:openjdk21 apk:openjdk21"),
    ("javac", "default-jdk", "dnf:java-latest-openjdk-devel pacman:jdk-openjdk zypper:java-21-openjdk-devel xbps:openjdk21 apk:openjdk21"),
    ("mvn", "maven", "xbps:apache-maven"),
    ("gradle", "gradle", "dnf:- zypper:-"),
    ("kotlin", "kotlin", "dnf:- zypper:- xbps:kotlin-bin apk:-"),
    ("ffmpeg", "ffmpeg", "dnf:ffmpeg-free zypper:ffmpeg-7"),
    ("ffprobe", "ffmpeg", "dnf:ffmpeg-free zypper:ffmpeg-7"),
    ("magick", "imagemagick", "apt:- dnf:ImageMagick zypper:ImageMagick xbps:ImageMagick"),
    ("7z", "7zip", ""),
    ("curl", "curl", ""),
    ("wget", "wget", "dnf:wget2-wget"),
    ("deno", "deno", "apt:- dnf:- zypper:- xbps:-"),
    ("pnpm", "pnpm", "apt:- zypper:-"),
    ("yarn", "yarn", "apt:- dnf:yarnpkg"),
    ("az", "azure-cli", "apt:- xbps:- apk:-"),
    ("aws", "aws-cli", "apt:- dnf:awscli2"),
    ("php", "php-cli", "pacman:php zypper:php8-cli xbps:php apk:php84|php85|php83|php82"),
    ("composer", "composer", "zypper:php-composer2"),
    ("ruby", "ruby", ""),
    ("perl", "perl", ""),
    ("lua", "lua", "apt:lua5.4 zypper:lua54 xbps:- apk:-"),
    ("zig", "zig", "apt:-"),
    ("cmake", "cmake", ""),
    ("ninja", "ninja", "apt:ninja-build dnf:ninja-build apk:samurai"),
    ("make", "make", ""),
    ("gcc", "gcc", ""),
    ("clang", "clang", ""),
    ("nmap", "nmap", "xbps:-"),
    ("sqlite3", "sqlite", "apt:sqlite3 zypper:sqlite3"),
    ("psql", "postgresql", "apt:postgresql-client pacman:postgresql-libs apk:postgresql17-client|postgresql18-client|postgresql16-client|postgresql15-client xbps:postgresql17-client"),
    ("mysql", "mariadb", "apt:mariadb-client pacman:mariadb-clients zypper:mariadb-client xbps:mariadb-client apk:mariadb-client"),
    ("redis-cli", "redis", "apt:redis-tools dnf:valkey-compat-redis pacman:valkey"),
    ("ollama", "ollama", "apt:- dnf:- xbps:-"),
    ("yt-dlp", "yt-dlp", ""),
    ("hugo", "hugo", ""),
    ("pandoc", "pandoc", "dnf:pandoc-cli pacman:pandoc-cli zypper:- apk:pandoc-cli"),
    ("tree", "tree", ""),
    ("watch", "procps", "dnf:procps-ng pacman:procps-ng xbps:procps-ng apk:procps-ng"),
    ("gpg", "gnupg", "apt:gpg dnf:gnupg2 zypper:gpg2"),
    ("ssh-copy-id", "openssh", "apt:openssh-client dnf:openssh-clients zypper:openssh-clients"),
    ("rsync", "rsync", ""),
    ("tmux", "tmux", ""),
    ("http", "httpie", "zypper:-"),
    ("micro", "micro", "zypper:micro-editor"),
    ("nano", "nano", ""),
    ("just", "just", ""),
    ("act", "act", "apt:- dnf:-"),
    // Not a command people type: Text grab reads with it.
    ("tesseract", "tesseract-ocr", "dnf:tesseract pacman:tesseract%tesseract-data-eng xbps:tesseract-ocr%tesseract-ocr-eng apk:tesseract-ocr%tesseract-ocr-data-eng"),
];

/// The packages a command can come in, for one Linux package manager, best
/// first.
fn linux_packages(cmd: &str, manager: &str) -> Vec<&'static str> {
    let Some((_, usual, others)) = LINUX.iter().find(|k| k.0 == cmd) else { return Vec::new() };
    let pkg = others.split(' ').find_map(|o| o.strip_prefix(manager)?.strip_prefix(':')).unwrap_or(usual);
    pkg.split('|').filter(|p| *p != "-").collect()
}

/// The install line for a command here ("windows", "mac" or a Linux package manager).
pub fn suggestion(cmd: &str, os: &str) -> Option<String> {
    suggestion_from(cmd, os, None)
}

/// `there`: the packages this version of the distribution has, if known.
fn suggestion_from(cmd: &str, os: &str, there: Option<&HashSet<String>>) -> Option<String> {
    let c = cmd.trim().to_lowercase();
    let c = c.strip_suffix(".exe").unwrap_or(&c);
    if !matches!(os, "windows" | "mac") {
        if let Some(n) = KNOWN.iter().find(|k| k.0 == c).and_then(|k| k.2.strip_prefix("npm:")) {
            return Some(format!("npm install -g {n}"));
        }
        let (_, _, install) = MANAGERS.iter().find(|m| m.0 == os)?;
        let pkg = linux_packages(c, os).into_iter().find(|p| there.is_none_or(|t| p.split('%').all(|one| t.contains(one))))?;
        return Some(format!("{install} {}", pkg.replace('%', " ")));
    }
    let (_, win, brew) = KNOWN.iter().find(|k| k.0 == c)?;
    let pkg = if os == "mac" { brew } else { win };
    if *pkg == "-" {
        return None;
    }
    Some(if let Some(n) = pkg.strip_prefix("npm:") {
        format!("npm install -g {n}")
    } else if let Some(c) = pkg.strip_prefix("cask:") {
        format!("brew install --cask {c}")
    } else if os == "mac" {
        format!("brew install {pkg}")
    } else {
        format!("winget install --id {pkg} -e")
    })
}

pub const BEGIN: &str = "# >>> Aru command helper >>>";
pub const END: &str = "# <<< Aru command helper <<<";

/// The PowerShell block: a CommandNotFoundAction with the known list.
pub fn powershell_block() -> String {
    let map: Vec<String> =
        KNOWN.iter().filter_map(|(c, _, _)| suggestion(c, "windows").map(|s| format!("'{c}'='{}'", s.replace('\'', "''")))).collect();
    format!(
        r#"{BEGIN}
# Added by Aru (Tools > Command helper). Switch it off there to remove it.
$global:AruCmdHelp = @{{ {map} }}
$ExecutionContext.InvokeCommand.CommandNotFoundAction = {{
  param($Name, $EventArgs)
  if ($EventArgs.CommandOrigin -ne 'Runspace' -or $Name -like 'get-*' -or $Name -like '*\*') {{ return }}
  $n = ($Name -replace '\.exe$', '').ToLower()
  if ($global:AruCmdHelpLast -eq $n) {{ return }}
  $global:AruCmdHelpLast = $n
  $tip = $global:AruCmdHelp[$n]
  if ($tip) {{ Write-Host "`n  '$Name' isn't installed. To get it:`n    $tip`n" -ForegroundColor Yellow }}
  else {{ Write-Host "`n  '$Name' isn't installed. Look for it with:`n    winget search $n`n" -ForegroundColor DarkYellow }}
}}
{END}"#,
        map = map.join("; ")
    )
}

/// The zsh block: a command_not_found_handler with the known list.
pub fn zsh_block() -> String {
    let cases: Vec<String> = KNOWN.iter().filter_map(|(c, _, _)| suggestion(c, "mac").map(|s| format!("    {c}) tip='{s}' ;;"))).collect();
    format!(
        r#"{BEGIN}
# Added by Aru (Tools > Command helper). Switch it off there to remove it.
command_not_found_handler() {{
  local tip=''
  case "$1" in
{cases}
  esac
  if [ -n "$tip" ]; then
    printf "\n  %s isn't installed. To get it:\n    %s\n\n" "$1" "$tip" >&2
  else
    printf "\nzsh: command not found: %s\n" "$1" >&2
  fi
  return 127
}}
{END}"#,
        cases = cases.join("\n")
    )
}

/// Which of these packages the computer's own lists have: an older Ubuntu or
/// Alpine lacks some. None where that can't be told quickly, or the lists
/// were never fetched.
#[cfg(target_os = "linux")]
fn packages_there(manager: &str, names: &[&str]) -> Option<HashSet<String>> {
    use crate::system::linux::run_in_english;
    let ask = |program: &str, first: &[&str]| run_in_english(program, &[first, names].concat()).ok();
    let found = match manager {
        "apt" => named_by_apt(&ask("apt-cache", &["policy"])?),
        "apk" => named_by_apk(&ask("apk", &["search", "-x"])?, names),
        _ => return None,
    };
    (!found.is_empty()).then_some(found)
}

#[cfg(not(target_os = "linux"))]
fn packages_there(_manager: &str, _names: &[&str]) -> Option<HashSet<String>> {
    None
}

/// `apt-cache policy`: "rustup:" and then "  Candidate: 1.26" or "(none)".
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn named_by_apt(out: &str) -> HashSet<String> {
    let (mut found, mut name) = (HashSet::new(), "");
    for l in out.lines() {
        if !l.starts_with(' ') {
            name = l.trim_end_matches(':');
        } else if l.trim().strip_prefix("Candidate:").is_some_and(|c| c.trim() != "(none)") {
            found.insert(name.to_string());
        }
    }
    found
}

/// `apk search -x`: "php84-8.4.1-r0".
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn named_by_apk(out: &str, names: &[&str]) -> HashSet<String> {
    let is = |l: &str, n: &str| l.strip_prefix(n).is_some_and(|v| v.is_empty() || v.strip_prefix('-').is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit())));
    names.iter().filter(|n| out.lines().any(|l| is(l.trim(), n))).map(|n| n.to_string()).collect()
}

/// The install line for a command on this very computer.
pub fn suggestion_here(cmd: &str) -> Option<String> {
    let os = here()?;
    let c = cmd.trim().to_lowercase();
    let names: Vec<&str> = linux_packages(&c, os).iter().flat_map(|p| p.split('%')).collect();
    // (With an answer for a package everybody has, no answer means no.)
    let there = if names.is_empty() { None } else { packages_there(os, &[names, vec!["curl"]].concat()) };
    suggestion_from(&c, os, there.as_ref())
}

/// Every command with an install line for one Linux package manager.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn linux_tips(manager: &str, there: Option<&HashSet<String>>) -> Vec<(&'static str, String)> {
    let npm = KNOWN.iter().filter(|k| k.2.starts_with("npm:")).map(|k| k.0);
    LINUX.iter().map(|k| k.0).chain(npm).filter_map(|c| Some((c, suggestion_from(c, manager, there)?))).collect()
}

/// The bash and zsh blocks for Linux. Distributions often have a handler of
/// their own: it still answers for the commands Aru doesn't know.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn linux_block(shell: &str, manager: &str) -> String {
    let names: Vec<&str> = LINUX.iter().flat_map(|k| linux_packages(k.0, manager)).flat_map(|p| p.split('%')).collect();
    linux_block_from(shell, manager, packages_there(manager, &names).as_ref())
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn linux_block_from(shell: &str, manager: &str, there: Option<&HashSet<String>>) -> String {
    let tips = linux_tips(manager, there);
    if shell == "fish" {
        let cases: Vec<String> = tips.iter().map(|(c, s)| format!("    case {c}\n      set tip '{s}'")).collect();
        return format!(
            r#"{BEGIN}
# Added by Aru (Tools > Command helper). Switch it off there to remove it.
if functions -q fish_command_not_found; and not functions fish_command_not_found | string match -q '*aru_before*'
  functions -c fish_command_not_found aru_before_not_found
end
function fish_command_not_found
  set -l tip
  switch $argv[1]
{cases}
  end
  if test -n "$tip"
    printf "\n  %s isn't installed. To get it:\n    %s\n\n" $argv[1] $tip >&2
  else if functions -q aru_before_not_found
    aru_before_not_found $argv
  else
    printf "fish: Unknown command: %s\n" $argv[1] >&2
  end
end
{END}"#,
            cases = cases.join("\n")
        );
    }
    let cases: Vec<String> = tips.iter().map(|(c, s)| format!("    {c}) tip='{s}' ;;")).collect();
    // The two shells differ in the function's name and how it's copied.
    let (name, keep) = if shell == "zsh" {
        ("command_not_found_handler", "functions[aru_before_not_found]=$functions[command_not_found_handler]")
    } else {
        ("command_not_found_handle", r#"eval "aru_before_not_found ${{aru_was#command_not_found_handle}}""#)
    };
    let keep = keep.replace("{{", "{").replace("}}", "}");
    let show = if shell == "zsh" { "${functions[command_not_found_handler]-}" } else { "$(declare -f command_not_found_handle || :)" };
    format!(
        r#"{BEGIN}
# Added by Aru (Tools > Command helper). Switch it off there to remove it.
aru_was="{show}"
case "$aru_was" in
  '' | *aru_before_not_found*) ;;
  *) {keep} ;;
esac
unset aru_was
{name}() {{
  local tip=''
  case "$1" in
{cases}
  esac
  if [ -n "$tip" ]; then
    printf "\n  %s isn't installed. To get it:\n    %s\n\n" "$1" "$tip" >&2
  elif typeset -f aru_before_not_found >/dev/null; then
    aru_before_not_found "$@"
    return
  else
    printf "%s: command not found\n" "$1" >&2
  fi
  return 127
}}
{END}"#,
        cases = cases.join("\n")
    )
}

/// `text` with Aru's block removed (and the blank line before it).
pub fn without_block(text: &str) -> String {
    without(text, (BEGIN, END))
}

/// The same for any block between two marker lines (env_vars has one too).
/// Only whole marker lines count, and only a pair of them: a marker somebody
/// quotes, or one whose other half is gone, is left with the lines around it.
pub fn without(text: &str, marks: (&str, &str)) -> String {
    let mut text = text.to_string();
    while let Some((a, b)) = find_block(&text, marks) {
        let before = text[..a].trim_end_matches(['\n', '\r']);
        let after = text[b..].trim_start_matches(['\n', '\r']);
        text = match (before.is_empty(), after.is_empty()) {
            (true, _) => after.to_string(),
            (false, true) => format!("{before}\n"),
            (false, false) => format!("{before}\n{after}"),
        };
    }
    text
}

/// Where the first whole block starts and ends.
fn find_block(text: &str, (begin, end): (&str, &str)) -> Option<(usize, usize)> {
    let (mut start, mut at) = (None, 0);
    for line in text.split_inclusive('\n') {
        // (A byte order mark can stand before the first line.)
        let mark = line.trim_start_matches('\u{feff}');
        let from = at + line.len() - mark.len();
        at += line.len();
        if mark.trim() == begin {
            start = Some(from);
        } else if mark.trim() == end {
            if let Some(s) = start {
                return Some((s, at));
            }
        }
    }
    None
}

/// `text` with Aru's block added at the end (replacing an older one).
fn with(text: &str, block: &str, marks: (&str, &str)) -> String {
    let base = without(text, marks);
    let base = base.trim_end_matches(['\n', '\r']);
    if base.is_empty() {
        format!("{block}\n")
    } else {
        format!("{base}\n\n{block}\n")
    }
}

/// How a profile is saved, so it goes back the same way.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Encoding {
    Utf8,
    Utf16Le,
    Utf16Be,
}

/// A profile's text. Windows PowerShell 5 (`>`, Out-File, older editors)
/// saves UTF-16. Anything else that isn't UTF-8 is refused: guessing would
/// damage the file.
fn decode(bytes: &[u8]) -> Result<(String, Encoding), String> {
    let wide = |b: &[u8], one: fn([u8; 2]) -> u16| {
        let (pairs, odd) = b.as_chunks::<2>();
        if !odd.is_empty() {
            return Err("the file is damaged, so Aru left it alone".to_string());
        }
        let units: Vec<u16> = pairs.iter().map(|c| one(*c)).collect();
        String::from_utf16(&units).map_err(|_| "the file is damaged, so Aru left it alone".to_string())
    };
    match bytes {
        [0xFF, 0xFE, rest @ ..] => Ok((wide(rest, u16::from_le_bytes)?, Encoding::Utf16Le)),
        [0xFE, 0xFF, rest @ ..] => Ok((wide(rest, u16::from_be_bytes)?, Encoding::Utf16Be)),
        // (A UTF-8 byte order mark stays in the text and is written back.)
        _ => String::from_utf8(bytes.to_vec())
            .map(|t| (t, Encoding::Utf8))
            .map_err(|_| "the file isn't saved as UTF-8, so Aru left it alone. Save it as UTF-8 and try again".to_string()),
    }
}

fn encode(text: &str, enc: Encoding) -> Vec<u8> {
    match enc {
        Encoding::Utf8 => text.as_bytes().to_vec(),
        Encoding::Utf16Le => [0xFF, 0xFE].into_iter().chain(text.encode_utf16().flat_map(u16::to_le_bytes)).collect(),
        Encoding::Utf16Be => [0xFE, 0xFF].into_iter().chain(text.encode_utf16().flat_map(u16::to_be_bytes)).collect(),
    }
}

/// None when there's no profile yet. Any other trouble is an error, so a
/// profile Aru can't read is never overwritten.
fn read_profile(path: &std::path::Path) -> Result<Option<(String, Encoding)>, String> {
    match std::fs::read(path) {
        Ok(b) => decode(&b).map(Some),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Add or remove Aru's block in one profile.
fn update_profile(path: &std::path::Path, on: bool, block: &str) -> Result<(), String> {
    update_marked(path, on, block, (BEGIN, END))
}

pub fn update_marked(path: &std::path::Path, on: bool, block: &str, marks: (&str, &str)) -> Result<(), String> {
    let found = read_profile(path)?;
    if found.is_none() && !on {
        return Ok(());
    }
    let (old, enc) = found.unwrap_or((String::new(), Encoding::Utf8));
    let new = if on { with(&old, block, marks) } else { without(&old, marks) };
    if new == old {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    crate::usage::write_whole(path, &encode(&new, enc)).map_err(|e| e.to_string())
}

#[derive(Serialize)]
struct Shell {
    name: String,
    path: String,
    on: bool,
}

#[derive(Serialize)]
struct Status {
    shells: Vec<Shell>,
    /// Why PowerShell won't load profiles, if it won't.
    blocked: Option<String>,
    /// What installs things here: "windows", "mac" or a Linux package manager.
    manager: Option<&'static str>,
}

fn status() -> Status {
    let shells = imp::profiles()
        .into_iter()
        .map(|(name, path)| {
            let on = matches!(read_profile(&path), Ok(Some((t, _))) if find_block(&t, (BEGIN, END)).is_some());
            Shell { name, path: path.to_string_lossy().into(), on }
        })
        .collect();
    Status { shells, blocked: imp::blocked(), manager: here() }
}

/// What installs programs on this computer.
pub fn here() -> Option<&'static str> {
    #[cfg(target_os = "linux")]
    return MANAGERS.iter().find(|m| crate::system::linux::has(m.1)).map(|m| m.0);
    #[cfg(not(target_os = "linux"))]
    Some(if cfg!(target_os = "macos") { "mac" } else { "windows" })
}

const NO_SHELL: &str = "Aru can help in bash, zsh and fish, and none of them is installed here";

fn set(on: bool) -> Result<(), String> {
    if on && here().is_none() {
        return Err("Aru doesn't know this system's package manager yet".into());
    }
    let profiles = imp::profiles();
    if on && profiles.is_empty() {
        return Err(NO_SHELL.into());
    }
    let mut errors = Vec::new();
    for (name, path) in profiles {
        if let Err(e) = update_profile(&path, on, &imp::block(&name)) {
            errors.push(format!("{name}: {e}"));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}

pub fn call(_app: &AppHandle, action: &str, args: Value) -> Result<Value, String> {
    match action {
        "status" => wk::json(status()),
        "set" => {
            let on: bool = wk::arg(&args, "on")?;
            set(on)?;
            wk::json(status())
        }
        "allow_scripts" => {
            imp::allow_scripts()?;
            wk::json(status())
        }
        "lookup" => {
            let cmd: String = wk::arg(&args, "command")?;
            Ok(json!({ "tip": suggestion_here(&cmd) }))
        }
        _ => Err(super::unknown("command-helper", action)),
    }
}

pub fn start(_app: &AppHandle) {}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::path::PathBuf;

    fn documents() -> Option<PathBuf> {
        use windows::Win32::System::Com::CoTaskMemFree;
        use windows::Win32::UI::Shell::{SHGetKnownFolderPath, FOLDERID_Documents, KNOWN_FOLDER_FLAG};
        unsafe {
            let p = SHGetKnownFolderPath(&FOLDERID_Documents, KNOWN_FOLDER_FLAG(0), None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s.map(PathBuf::from)
        }
    }

    /// Windows PowerShell 5 and PowerShell 7 profiles (OneDrive-moved
    /// Documents folders included).
    pub fn profiles() -> Vec<(String, PathBuf)> {
        let Some(docs) = documents() else { return Vec::new() };
        vec![
            ("Windows PowerShell".into(), docs.join("WindowsPowerShell").join("Microsoft.PowerShell_profile.ps1")),
            ("PowerShell 7".into(), docs.join("PowerShell").join("Microsoft.PowerShell_profile.ps1")),
        ]
    }

    pub fn block(_shell: &str) -> String {
        powershell_block()
    }

    fn ps(cmd: &str) -> Option<String> {
        let out = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", cmd])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// Windows PowerShell refuses to run any profile under the "Restricted"
    /// (default on many PCs) or "AllSigned" policies.
    pub fn blocked() -> Option<String> {
        let p = ps("Get-ExecutionPolicy")?;
        matches!(p.as_str(), "Restricted" | "AllSigned" | "Undefined")
            .then(|| format!("Windows PowerShell's script policy is \"{p}\", so it won't load profiles. Allow your own scripts to use the helper there."))
    }

    pub fn allow_scripts() -> Result<(), String> {
        ps("Set-ExecutionPolicy -Scope CurrentUser -ExecutionPolicy RemoteSigned -Force").ok_or("PowerShell didn't start")?;
        match blocked() {
            None => Ok(()),
            Some(_) => Err("A policy set by your organisation keeps scripts off on this PC".into()),
        }
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::*;
    use crate::system::linux::{has, home};
    use std::path::PathBuf;

    /// The shells that are installed.
    pub fn profiles() -> Vec<(String, PathBuf)> {
        let Some(h) = home() else { return Vec::new() };
        let dir = |var: &str, usual: PathBuf| std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or(usual);
        [
            ("bash", h.join(".bashrc")),
            ("zsh", dir("ZDOTDIR", h.clone()).join(".zshrc")),
            ("fish", dir("XDG_CONFIG_HOME", h.join(".config")).join("fish/config.fish")),
        ]
        .into_iter()
        .filter(|(name, _)| has(name))
        .map(|(name, path)| (name.into(), path))
        .collect()
    }
    pub fn block(shell: &str) -> String {
        linux_block(shell, here().unwrap_or(""))
    }
    pub fn blocked() -> Option<String> {
        None
    }
    pub fn allow_scripts() -> Result<(), String> {
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::path::PathBuf;

    pub fn profiles() -> Vec<(String, PathBuf)> {
        match crate::tools::env_vars::unix::Place::here() {
            Ok(p) => vec![("zsh".into(), p.zsh.join(".zshrc"))],
            Err(_) => Vec::new(),
        }
    }
    pub fn block(_shell: &str) -> String {
        zsh_block()
    }
    pub fn blocked() -> Option<String> {
        None
    }
    pub fn allow_scripts() -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_block(text: &str, block: &str) -> String {
        with(text, block, (BEGIN, END))
    }

    #[test]
    fn linux_packages() {
        assert_eq!(suggestion("rg", "pacman").as_deref(), Some("sudo pacman -S ripgrep"));
        assert_eq!(suggestion("gh", "xbps").as_deref(), Some("sudo xbps-install -S github-cli"));
        assert_eq!(suggestion("gh", "apt").as_deref(), Some("sudo apt install gh"));
        assert_eq!(suggestion("lazygit", "apt"), None);
        assert_eq!(suggestion("vercel", "dnf").as_deref(), Some("npm install -g vercel"));
        assert_eq!(suggestion("tesseract", "pacman").as_deref(), Some("sudo pacman -S tesseract tesseract-data-eng"));
        let managers: Vec<&str> = MANAGERS.iter().map(|m| m.0).collect();
        let mut seen = std::collections::HashSet::new();
        for (c, usual, others) in LINUX {
            assert!(seen.insert(*c), "{c} twice");
            assert!(!usual.is_empty() && !c.contains(' '));
            assert!(!others.split(' ').any(|o| o.contains('|') && o.contains('%')));
            for o in others.split_whitespace() {
                let (m, p) = o.split_once(':').unwrap();
                assert!(managers.contains(&m) && !p.is_empty(), "{c}: {o}");
            }
        }
    }

    #[test]
    fn older_distributions_get_what_they_have() {
        let set = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<HashSet<_>>();
        let jammy = set(&["cargo", "rustc", "ripgrep"]);
        let tip = |c: &str, m: &str, there: &HashSet<String>| suggestion_from(c, m, Some(there));
        assert_eq!(tip("cargo", "apt", &jammy).as_deref(), Some("sudo apt install cargo"));
        assert_eq!(tip("rg", "apt", &jammy).as_deref(), Some("sudo apt install ripgrep"));
        assert_eq!((tip("just", "apt", &jammy), tip("delta", "apt", &jammy)), (None, None));
        assert_eq!(suggestion("cargo", "apt").as_deref(), Some("sudo apt install rustup"), "when nobody can say");
        assert_eq!(tip("php", "apk", &set(&["php83"])).as_deref(), Some("sudo apk add php83"));
        assert!(!linux_block_from("bash", "apt", Some(&jammy)).contains("rustup"));
        assert_eq!(named_by_apt("jq:\n  Installed: (none)\n  Candidate: 1.6-2\n  Version table:\n     1.6-2 500\nold:\n  Installed: (none)\n  Candidate: (none)\n"), set(&["jq"]));
        assert_eq!(named_by_apk("php83-8.3.1-r0\nphp83-cli-8.3-r0\ncurl\n", &["php83", "php8", "curl", "php84"]), set(&["php83", "curl"]));
    }

    /// Runs the block in each shell that's here, twice over as a re-read
    /// profile would, with a handler of the distribution's own before it.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_linux_blocks_work_in_real_shells() {
        for (shell, before) in [
            ("bash", "command_not_found_handle() { echo \"distro: $1\" >&2; return 5; }"),
            ("zsh", "command_not_found_handler() { echo \"distro: $1\" >&2; return 5; }"),
            ("fish", "function fish_command_not_found; echo \"distro: $argv[1]\" >&2; end"),
        ] {
            if !crate::system::linux::has(shell) {
                continue;
            }
            let block = linux_block(shell, "xbps");
            // A name no computer has, in place of one that may be installed.
            let block = block.replace("gradle", "aru-gradle-test");
            let run = |script: String| {
                let out = std::process::Command::new(shell).args(["-c", &script]).output().unwrap();
                String::from_utf8_lossy(&out.stderr).into_owned()
            };
            let err = run(format!("{before}\n{block}\n{block}\naru-gradle-test x\naru-nobody-has-this"));
            assert!(err.contains("aru-gradle-test isn't installed. To get it:\n    sudo xbps-install -S aru-gradle-test"), "{shell}: {err}");
            assert_eq!(err.matches("distro: aru-nobody-has-this").count(), 1, "{shell}: {err}");
            let err = run(format!("{block}\naru-nobody-has-this"));
            assert!(err.contains("aru-nobody-has-this") && !err.contains("isn't installed"), "{shell}: {err}");
            // A profile that stops at the first failure goes on after it.
            if shell != "fish" {
                let err = run(format!("unset -f command_not_found_handle 2>/dev/null || :\nset -eu\n{block}\necho reached >&2"));
                assert!(err.contains("reached"), "{shell}: {err}");
            }
        }
    }

    #[test]
    fn suggests_per_platform() {
        assert_eq!(suggestion("rg", "windows").as_deref(), Some("winget install --id BurntSushi.ripgrep.MSVC -e"));
        assert_eq!(suggestion("RG.exe", "windows").as_deref(), Some("winget install --id BurntSushi.ripgrep.MSVC -e"));
        assert_eq!(suggestion("rg", "mac").as_deref(), Some("brew install ripgrep"));
        assert_eq!(suggestion("code", "mac").as_deref(), Some("brew install --cask visual-studio-code"));
        assert_eq!(suggestion("vercel", "windows").as_deref(), Some("npm install -g vercel"));
        assert_eq!(suggestion("htop", "windows"), None);
        assert_eq!(suggestion("nonsense", "mac"), None);
    }

    #[test]
    fn table_has_no_repeats() {
        let mut seen = std::collections::HashSet::new();
        for (c, w, b) in KNOWN {
            assert!(seen.insert(*c), "{c} twice");
            assert!(!w.is_empty() && !b.is_empty());
            assert!(!c.contains(' ') && !c.contains('\''));
        }
    }

    #[test]
    fn adds_and_removes_the_block_cleanly() {
        let mine = "Set-Alias ll ls\n";
        let on = with_block(mine, "# >>> Aru command helper >>>\nX\n# <<< Aru command helper <<<");
        assert!(on.starts_with("Set-Alias ll ls\n\n# >>> Aru"));
        assert_eq!(with_block(&on, "# >>> Aru command helper >>>\nX\n# <<< Aru command helper <<<"), on, "adding twice changes nothing");
        assert_eq!(without_block(&on), mine);
        let middle = format!("a\n{BEGIN}\nold\n{END}\nb\n");
        assert_eq!(without_block(&middle), "a\nb\n");
        assert_eq!(without_block("nothing here"), "nothing here");
        assert_eq!(with_block("", "B"), "B\n");
    }

    #[test]
    fn only_whole_blocks_are_taken_out() {
        let block = format!("{BEGIN}\nX\n{END}");
        let quoted = format!("echo \"{BEGIN}\"\nexport IMPORTANT=1\n");
        assert_eq!(without_block(&format!("{quoted}\n{block}\n")), quoted);
        let half = format!("{BEGIN}\nexport IMPORTANT=1\n");
        assert_eq!(without_block(&format!("{half}\n{block}\n")), half, "one that lost its end");
        assert_eq!(without_block(&half), half);
        assert_eq!(without_block(&format!("a\n{block}\nb\n{block}\nc\n")), "a\nb\nc\n", "both of two");
        assert_eq!(without_block(&format!("a\r\n  {BEGIN}  \r\nX\r\n{END}\r\n")), "a\n");
    }

    #[test]
    fn never_loses_a_profile_it_cannot_read() {
        let dir = std::env::temp_dir().join(format!("aru-command-helper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("PowerShell").join("profile.ps1");
        let block = format!("{BEGIN}\nX\n{END}");

        // No profile: switching off makes none, switching on does.
        update_profile(&path, false, &block).unwrap();
        assert!(!path.exists());
        update_profile(&path, true, &block).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("{block}\n"));

        // UTF-16 stays UTF-16, with the text kept.
        for enc in [Encoding::Utf16Le, Encoding::Utf16Be, Encoding::Utf8] {
            let mine = encode("Set-Alias ll ls # caf\u{e9}\r\n", enc);
            std::fs::write(&path, &mine).unwrap();
            update_profile(&path, true, &block).unwrap();
            let (text, got) = decode(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(got, enc);
            assert!(text.starts_with("Set-Alias ll ls # caf\u{e9}") && text.contains(BEGIN));
            update_profile(&path, false, &block).unwrap();
            assert!(decode(&std::fs::read(&path).unwrap()).unwrap().0.starts_with("Set-Alias ll ls # caf\u{e9}"));
        }

        // Latin-1: refused, untouched.
        std::fs::write(&path, b"# caf\xe9\n").unwrap();
        assert!(update_profile(&path, true, &block).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"# caf\xe9\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn blocks_hold_the_list() {
        let ps = powershell_block();
        assert!(ps.starts_with(BEGIN) && ps.ends_with(END));
        assert!(ps.contains("'rg'='winget install --id BurntSushi.ripgrep.MSVC -e'"));
        assert!(ps.contains("CommandNotFoundAction"));
        let z = zsh_block();
        assert!(z.contains("rg) tip='brew install ripgrep' ;;"));
        assert!(z.contains("return 127"));
        assert!(!z.contains("htop) tip=''"));
    }
}
