//! Command helper: suggests how to install a command that isn't found.
//! Called from the UI as `api.tool("command-helper", action, args)`. Owner: "Build window and keyboard tools".
//!
//! Type `rg` in a terminal without ripgrep installed and the terminal says
//! "rg isn't installed: winget install --id BurntSushi.ripgrep.MSVC -e" (or
//! `brew install ripgrep` on a Mac). It's a short block Aru adds to your
//! PowerShell profiles (Windows) or ~/.zshrc (Mac) between marker lines, so
//! it works with Aru closed and comes out cleanly when switched off.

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
    let found = read_profile(path)?;
    if found.is_none() && !on {
        return Ok(());
    }
    let (old, enc) = found.unwrap_or((String::new(), Encoding::Utf8));
    let new = if on { with_block(&old, block) } else { without_block(&old) };
    if new == old {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(path, encode(&new, enc)).map_err(|e| e.to_string())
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
            let on = matches!(read_profile(&path), Ok(Some((t, _))) if t.contains(BEGIN));
            Shell { name, path: path.to_string_lossy().into(), on }
        })
        .collect();
    Status { shells, blocked: imp::blocked() }
}

fn set(on: bool) -> Result<(), String> {
    let block = imp::block();
    let mut errors = Vec::new();
    for (name, path) in imp::profiles() {
        if let Err(e) = update_profile(&path, on, &block) {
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

    pub fn profiles() -> Vec<(String, PathBuf)> {
        match std::env::var_os("HOME") {
            Some(h) => vec![("zsh".into(), PathBuf::from(h).join(".zshrc"))],
            None => Vec::new(),
        }
    }
    pub fn block() -> String {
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
