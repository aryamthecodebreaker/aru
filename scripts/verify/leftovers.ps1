# On a throwaway Windows machine, with Aru installed from $Setup: an update
# keeps the sign-ins, removing Aru clears them, and a new install asks before
# it opens what the last one left. Made-up accounts.
#
# Never run it on a computer you use: it removes Aru and its sign-ins.
param([Parameter(Mandatory)] [string] $Setup)
$ErrorActionPreference = "Stop"
$dir = "$env:LOCALAPPDATA\Aru"
$aru = "$dir\aru.exe"
$db = "$env:APPDATA\dev.aru.app\aru.db"
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Box {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr w, uint msg, IntPtr wp, IntPtr lp);
}
'@
function Stop-Aru { Get-Process aru -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 3 }
function Install {
  $p = Start-Process $Setup -ArgumentList "/S" -Wait -PassThru
  if ($p.ExitCode) { throw "installer exited $($p.ExitCode)" }
  Stop-Aru
}
function Remove-Aru {
  Start-Process "$dir\uninstall.exe" -ArgumentList "/S" -Wait
  foreach ($i in 1..60) { if (-not (Test-Path $aru)) { break }; Start-Sleep 1 }
  if (Test-Path $aru) { throw "still there" }
  Start-Sleep 2
}
function Signed-In { [bool]((cmdkey /list) -match "dev.aru.app/ical.sam@example.com") }
function Seed {
  @'
import sqlite3, sys
c = sqlite3.connect(sys.argv[1])
c.execute("INSERT OR IGNORE INTO accounts(email, added_at, color, kind) VALUES ('sam@example.com', 1, '#5aa9ff', 'imap')")
c.commit()
'@ | python - $db
  if ($LASTEXITCODE) { throw "no made-up account" }
  cmdkey "/generic:default.dev.aru.app/ical.sam@example.com" /user:default "/pass:http://127.0.0.1:1/sam.ics" | Out-Null
  if (-not (Signed-In)) { throw "no made-up sign-in" }
}
function Question {
  foreach ($i in 1..40) { $w = [Box]::FindWindow("#32770", "Aru"); if ($w -ne [IntPtr]::Zero) { return $w }; Start-Sleep -Milliseconds 500 }
  return [IntPtr]::Zero
}
# What Aru shows once open, or "asks" while its question is.
function Open-Aru([int] $Answer = 0) {
  Start-Process $aru
  if ($Answer) {
    $w = Question
    if ($w -eq [IntPtr]::Zero) { throw "it didn't ask" }
    if (Test-NetConnection 127.0.0.1 -Port 9222 -InformationLevel Quiet -WarningAction SilentlyContinue) { throw "Aru opened before the answer" }
    [Box]::PostMessage($w, 0x111, [IntPtr] $Answer, [IntPtr]::Zero) | Out-Null # WM_COMMAND
  }
  $who = node scripts/verify/leftovers.mjs
  if ($LASTEXITCODE) { if ((Question) -ne [IntPtr]::Zero) { throw "it asked" }; throw "Aru didn't open" }
  Stop-Aru
  return $who
}
$YES = 6; $NO = 7

Stop-Aru
Seed
Install
if (-not (Signed-In)) { throw "installing over it signed someone out" }
if ((Open-Aru) -ne "sam@example.com") { throw "installing over it lost the account" }
"PASS  the same installer run again keeps everything, without asking"

# What the installer's window does by default over an older version.
Start-Process "$dir\uninstall.exe" -ArgumentList "/S _?=$dir" -Wait
if (Test-Path $aru) { throw "the old version is still there" }
Install
if (-not (Signed-In)) { throw "an update by hand signed someone out" }
if ((Open-Aru) -ne "sam@example.com") { throw "an update by hand lost the account" }
"PASS  an update by hand keeps everything, without asking"

Remove-Aru
if (Signed-In) { throw "removing Aru left the sign-in" }
if (-not (Test-Path $db)) { throw "removing Aru deleted its data" }
"PASS  removing Aru clears the sign-ins"

Install
if ((Open-Aru $YES) -ne "sam@example.com") { throw "Yes didn't keep the data" }
if ((Open-Aru) -ne "sam@example.com") { throw "the second start" }
"PASS  a new install asks once, and Yes keeps the data"

Seed
Remove-Aru
Install
$who = Open-Aru $NO
if ($who) { throw "No still showed $who" }
if (Signed-In) { throw "No left a sign-in" }
"PASS  No starts new"
exit 0
