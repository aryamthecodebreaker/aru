# 0.3.51 as people have it, with made-up accounts, then 0.3.52.
param([string] $Mode, [string] $Old, [string] $New)
$ErrorActionPreference = "Stop"
$dir = "$env:LOCALAPPDATA\Aru"; $aru = "$dir\aru.exe"; $db = "$env:APPDATA\dev.aru.app\aru.db"
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Box {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint msg, IntPtr wp, IntPtr lp);
}
'@
function Asking { [Box]::FindWindow("#32770", "Aru") }
function Stop-Aru { Get-Process aru -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 3 }
function Version { (Get-Item $aru).VersionInfo.ProductVersion }
function Setup($f) { $p = Start-Process $f -ArgumentList "/S" -Wait -PassThru; if ($p.ExitCode) { throw "installer exited $($p.ExitCode)" }; Stop-Aru }
function Read-Db($q) { $q | python -c "import sqlite3,sys;print(*[r[0] for r in sqlite3.connect(r'$db').execute(sys.stdin.read())],sep=',')" }
function Signed-In { [bool]((cmdkey /list) -match "dev.aru.app/ical.sam@example.com") }
function Check($how) {
  if (-not (Signed-In)) { throw "$how signed someone out" }
  $who = Read-Db "SELECT email FROM accounts"; $note = Read-Db "SELECT COUNT(*) FROM settings WHERE key='hop.kept'"
  $money = Read-Db "SELECT account FROM transactions"
  "accounts: $who; kept setting: $note; money of: $money; version $(Version)"
  if ($who -ne "sam@example.com" -or $note -ne "1") { throw "$how lost something" }
  if ($money -ne "sam@example.com") { throw "money should be only sam's: $money" }
  if (-not "$(Version)".StartsWith("0.3.52")) { throw "still $(Version)" }
}
Setup $Old
if (-not (Version).StartsWith("0.3.51")) { throw "not 0.3.51" }
Start-Process $aru; Start-Sleep 25; Stop-Aru
@'
import sqlite3, sys
c = sqlite3.connect(sys.argv[1])
c.execute("INSERT INTO accounts(email, added_at, color, kind) VALUES ('sam@example.com', 1, '#5aa9ff', 'imap')")
c.execute("INSERT INTO settings(key, value) VALUES ('hop.kept', '1')")
cols = c.execute("PRAGMA table_info(transactions)").fetchall()
print(cols)
for who in ("sam@example.com", "gone@example.com"):
    row = {}
    for _, name, kind, notnull, default, pk in cols:
        if name == "account": row[name] = who
        elif name == "msg_id": row[name] = "m-" + who
        elif notnull and default is None and not (pk and name == "id"): row[name] = 1 if "INT" in kind.upper() else "x"
    c.execute(f"INSERT INTO transactions({','.join(row)}) VALUES ({','.join('?' * len(row))})", list(row.values()))
c.commit()
'@ | python - $db
if ($LASTEXITCODE) { throw "no made-up data" }
cmdkey "/generic:default.dev.aru.app/ical.sam@example.com" /user:default "/pass:http://127.0.0.1:1/sam.ics" | Out-Null
if (-not (Signed-In)) { throw "no made-up sign-in" }

if ($Mode -eq "self") {
  # Nobody is at this computer, so Aru installs it by itself after 15 idle minutes.
  Start-Process $aru
  foreach ($i in 1..1500) {
    if ((Asking) -ne [IntPtr]::Zero) { throw "Aru asked something" }
    if ((Test-Path $aru) -and "$(Version)".StartsWith("0.3.52")) { break }
    Start-Sleep 1
  }
  foreach ($i in 1..40) { if ((Asking) -ne [IntPtr]::Zero) { throw "Aru asked something" }; Start-Sleep 1 }
  if (-not (Get-Process aru -ErrorAction SilentlyContinue)) { throw "Aru isn't running after the update" }
  Check "Aru's own update"
  "PASS  0.3.51 updated itself: nothing asked, nothing lost"
} elseif ($Mode -eq "quiet") {
  Setup $New
  Start-Process $aru; Start-Sleep 25
  if ((Asking) -ne [IntPtr]::Zero) { throw "it asked" }
  Check "the silent installer"
  "PASS  the new installer run silently over 0.3.51 keeps everything"
} else {
  # What the installer's window does by default over an older version.
  Start-Process "$dir\uninstall.exe" -ArgumentList "/S _?=$dir" -Wait
  if (Test-Path $aru) { throw "0.3.51 is still there" }
  Setup $New
  Start-Process $aru; Start-Sleep 15
  $w = Asking
  if ($w -eq [IntPtr]::Zero) { "it didn't ask" } else { "it asked once"; [Box]::PostMessage($w, 0x111, [IntPtr] 6, [IntPtr]::Zero) | Out-Null }
  Start-Sleep 25
  Check "the installer's window"
  Stop-Aru; Start-Process $aru; Start-Sleep 15
  if ((Asking) -ne [IntPtr]::Zero) { throw "it asked twice" }
  "PASS  the new installer by hand over 0.3.51, Yes keeps everything"
}
exit 0
