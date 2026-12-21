//! Command helper: suggests how to install a command that isn't found.
//! Called from the UI as `api.tool("command-helper", action, args)`. Owner: "Build window and keyboard tools".
//!
//! Type `rg` in a terminal without ripgrep installed and the terminal says
//! "rg isn't installed: winget install --id BurntSushi.ripgrep.MSVC -e" (or
//! `brew install ripgrep` on a Mac). It's a short block Aru adds to your
//! PowerShell profiles (Windows), ~/.zshrc (macOS), or the detected shell's
//! profile (Linux) between marker lines, so it works with Aru closed and comes
//! out cleanly when switched off.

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

/// The install line for a command on this platform ("windows" / "mac").
pub fn suggestion(cmd: &str, os: &str) -> Option<String> {
    let c = cmd.trim().to_lowercase();
    let c = c.strip_suffix(".exe").unwrap_or(&c);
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

/// The bash block: command_not_found_handle with the known list.
pub fn bash_block() -> String {
    let cases: Vec<String> = KNOWN.iter().filter_map(|(c, _, _)| suggestion(c, "mac").map(|s| format!("    {c}) tip='{s}' ;;"))).collect();
    format!(
        r#"{BEGIN}
# Added by Aru (Tools > Command helper). Switch it off there to remove it.
command_not_found_handle() {{
  local tip=''
  case "$1" in
{cases}
  esac
  if [ -n "$tip" ]; then
    printf "\n  %s isn't installed. To get it:\n    %s\n\n" "$1" "$tip" >&2
  else
    printf "\nbash: command not found: %s\n" "$1" >&2
  fi
  return 127
}}
{END}"#,
        cases = cases.join("\n")
    )
}

/// The fish block: fish_command_not_found with the known list.
pub fn fish_block() -> String {
    let cases: Vec<String> = KNOWN
        .iter()
        .filter_map(|(c, _, _)| suggestion(c, "mac").map(|s| format!("    case {c}\n      set tip '{}'", s.replace('\'', "\\'"))))
        .collect();
    format!(
        r#"{BEGIN}
# Added by Aru (Tools > Command helper). Switch it off there to remove it.
function fish_command_not_found
  set -l cmd $argv[1]
  set -l tip ''
  switch $cmd
{cases}
  end
  if test -n "$tip"
    printf "\n  %s isn't installed. To get it:\n    %s\n\n" "$cmd" "$tip" >&2
  else
    printf "\nfish: command not found: %s\n" "$cmd" >&2
  end
  return 127
end
{END}"#,
        cases = cases.join("\n")
    )
}

/// `text` with Aru's block removed (and the blank line before it).
pub fn without_block(text: &str) -> String {
    let (Some(a), Some(b)) = (text.find(BEGIN), text.find(END)) else { return text.to_string() };
    if b < a {
        return text.to_string();
    }
    let before = text[..a].trim_end_matches(['\n', '\r']);
    let after = text[b + END.len()..].trim_start_matches(['\n', '\r']);
    match (before.is_empty(), after.is_empty()) {
        (true, _) => after.to_string(),
        (false, true) => format!("{before}\n"),
        (false, false) => format!("{before}\n{after}"),
    }
}

/// `text` with Aru's block added at the end (replacing an older one).
pub fn with_block(text: &str, block: &str) -> String {
    let base = without_block(text);
    let base = base.trim_end_matches(['\n', '\r']);
    if base.is_empty() {
        format!("{block}\n")
    } else {
        format!("{base}\n\n{block}\n")
    }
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
}

fn status() -> Status {
    let shells = imp::profiles()
        .into_iter()
        .map(|(name, path)| {
            let on = std::fs::read_to_string(&path).map(|t| t.contains(BEGIN)).unwrap_or(false);
            Shell { name, path: path.to_string_lossy().into(), on }
        })
        .collect();
    Status { shells, blocked: imp::blocked() }
}

fn set(on: bool) -> Result<(), String> {
    let block = imp::block();
    let mut errors = Vec::new();
    for (name, path) in imp::profiles() {
        let old = std::fs::read_to_string(&path).unwrap_or_default();
        let new = if on { with_block(&old, &block) } else { without_block(&old) };
        if new == old {
            continue;
        }
        if !on && !path.exists() {
            continue;
        }
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(&path, new) {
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
            Ok(json!({ "tip": suggestion(&cmd, if cfg!(target_os = "macos") { "mac" } else { "windows" }) }))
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

    pub fn block() -> String {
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

#[cfg(not(windows))]
mod imp {
    use super::*;
    use std::path::PathBuf;

    fn shell_name() -> String {
        std::env::var("SHELL")
            .ok()
            .and_then(|s| PathBuf::from(s).file_name().map(|n| n.to_string_lossy().into_owned()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| if cfg!(target_os = "macos") { "zsh".into() } else { "bash".into() })
    }

    pub fn profiles() -> Vec<(String, PathBuf)> {
        let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
        if cfg!(target_os = "macos") {
            return vec![("zsh".into(), home.join(".zshrc"))];
        }
        match shell_name().as_str() {
            "fish" => vec![("fish".into(), home.join(".config/fish/config.fish"))],
            "zsh" => vec![("zsh".into(), home.join(".zshrc"))],
            _ => vec![("bash".into(), home.join(".bashrc"))],
        }
    }
    pub fn block() -> String {
        if cfg!(target_os = "macos") {
            return zsh_block();
        }
        match shell_name().as_str() {
            "fish" => fish_block(),
            "zsh" => zsh_block(),
            _ => bash_block(),
        }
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
    fn blocks_hold_the_list() {
        let ps = powershell_block();
        assert!(ps.starts_with(BEGIN) && ps.ends_with(END));
        assert!(ps.contains("'rg'='winget install --id BurntSushi.ripgrep.MSVC -e'"));
        assert!(ps.contains("CommandNotFoundAction"));
        let z = zsh_block();
        assert!(z.contains("rg) tip='brew install ripgrep' ;;"));
        assert!(z.contains("return 127"));
        assert!(!z.contains("htop) tip=''"));
        let b = bash_block();
        assert!(b.contains("command_not_found_handle()"));
        assert!(b.contains("rg) tip='brew install ripgrep' ;;"));
        assert!(b.contains("return 127"));
        let f = fish_block();
        assert!(f.contains("function fish_command_not_found"));
        assert!(f.contains("case rg\n      set tip 'brew install ripgrep'"));
        assert!(f.contains("return 127"));
    }
}
