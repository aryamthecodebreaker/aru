/** Program names the system reports that don't say which app they are. */
const KNOWN: Record<string, string> = {
  applicationframehost: "Windows app",
  chrome: "Google Chrome",
  code: "VS Code",
  "code-oss": "VS Code",
  devenv: "Visual Studio",
  excel: "Excel",
  explorer: "File Explorer",
  msedge: "Microsoft Edge",
  "gnome-terminal-server": "Terminal",
  "ms-teams": "Teams",
  olk: "Outlook",
  onenote: "OneNote",
  outlook: "Outlook",
  powerpnt: "PowerPoint",
  "soffice.bin": "LibreOffice",
  windowsterminal: "Terminal",
  winword: "Word",
};

/** "msedge" -> "Microsoft Edge", "firefox" -> "Firefox". */
export function appName(exe: string): string {
  const name = exe.trim();
  return KNOWN[name.toLowerCase()] ?? (name ? name[0].toUpperCase() + name.slice(1) : "Other");
}
