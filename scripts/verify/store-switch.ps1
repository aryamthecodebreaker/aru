# On a throwaway Windows machine: the published Aru from GitHub with made-up
# accounts, removed, then the public Store copy. Prints what is left after each
# step and what the Store copy opens (store-switch.mjs).
#
# Never run it on a computer you use: it removes Aru and its sign-ins.
param([string] $Version = "v0.3.51")
$ErrorActionPreference = "Stop"
$name = "aryamthecodebreaker.Aru"
$data = "$env:APPDATA\dev.aru.app"
function Left($when) {
  "== Left, $when"
  Get-ChildItem $data, "$env:LOCALAPPDATA\dev.aru.app" -ErrorAction SilentlyContinue | ForEach-Object { "  $($_.FullName)  $($_.Length)" }
  Get-ChildItem "$env:LOCALAPPDATA\Packages\$name*" -Recurse -Filter "aru*" -File -ErrorAction SilentlyContinue | ForEach-Object { "  $($_.FullName)  $($_.Length)" }
  (cmdkey /list) -match "dev.aru.app" | ForEach-Object { "  $($_.Trim())" }
  if (Test-Path "$data\aru.db") { python scripts/verify/store-switch.py rows "$data\aru.db" }
}
function Stop-Aru { Get-Process aru -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 3 }

"== The Aru from GitHub, $Version"
gh release download $Version -R $env:GITHUB_REPOSITORY -p "*_x64-setup.exe" -D old
Start-Process (Get-Item old/*.exe) -ArgumentList "/S" -Wait
$aru = "$env:LOCALAPPDATA\Aru\aru.exe"
Start-Process $aru
foreach ($i in 1..60) { if (Test-Path "$data\aru.db") { break }; Start-Sleep 1 }
Start-Sleep 15
Stop-Aru
$feed = Start-Process python -ArgumentList "scripts/verify/store-switch.py", "serve" -PassThru -WindowStyle Hidden
python scripts/verify/store-switch.py seed "$data\aru.db"
if ($LASTEXITCODE) { throw "no made-up accounts" }
cmdkey "/generic:default.dev.aru.app/ical.sam@example.com" /user:default "/pass:http://127.0.0.1:8123/sam.ics" | Out-Null
cmdkey "/generic:default.dev.aru.app/ical.alex@example.com" /user:default "/pass:http://127.0.0.1:8123/alex.ics" | Out-Null
"-- it shows:"
node scripts/verify/store-switch.mjs exe $aru
if ($LASTEXITCODE) { throw "the first Aru" }
Stop-Aru
Left "before it is removed"

"== Remove it, as Windows does"
Start-Process cmd.exe -ArgumentList "/s /c `"$((Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Aru).QuietUninstallString)`"" -Wait
foreach ($i in 1..60) { if (-not (Test-Path $aru)) { break }; Start-Sleep 1 }
if (Test-Path $aru) { throw "still there" }
Start-Sleep 3
Left "after it is removed"

foreach ($round in 1, 2) {
  "== The Store copy, time $round"
  ./scripts/verify/store.ps1 -InstallOnly
  $pkg = Get-AppxPackage $name
  if (-not $pkg) { throw "no Store copy" }
  Start-Sleep 10
  Stop-Aru
  "-- $($pkg.PackageFullName) shows:"
  node scripts/verify/store-switch.mjs store "$($pkg.PackageFamilyName)!Aru" $round
  if ($LASTEXITCODE) { throw "the Store copy" }
  Stop-Aru
  Left "with the Store copy"
  $pkg | Remove-AppxPackage
  Start-Sleep 5
  Left "after the Store copy is removed"
}
Stop-Process $feed -ErrorAction SilentlyContinue
exit 0
