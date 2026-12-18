# Installs Aru on Windows.
#
#   powershell -c "irm https://tryaru.app/install.ps1|iex"
#
# Paste that into the Run box (Win+R), PowerShell or Command Prompt. Inside
# PowerShell, `irm https://tryaru.app/install.ps1 | iex` works too.
#
# What it does, step by step (read it first, it's short):
#   1. Asks GitHub for the latest Aru release:
#      https://github.com/aryamthecodebreaker/aru/releases/latest
#   2. Downloads the Windows installer and checks it against the SHA-256
#      published with that release.
#   3. Installs Aru just for you (no admin) and opens it.
#
# Why a PowerShell command and not just the .exe: Aru isn't code-signed yet, so
# browsers and SmartScreen warn about any new unsigned download. A file fetched
# by PowerShell doesn't get the "came from the internet" mark, so it installs
# without those warnings. Aru updates itself after this.
#
# Remove Aru any time: Settings > Apps > Installed apps > Aru > Uninstall.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # makes Invoke-WebRequest much faster
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$repo = 'aryamthecodebreaker/aru'

# Started from the Run box (Win+R), this window closes as soon as the script
# ends, so keep it open long enough to read the last line.
$script:ownWindow = $false
try {
  # Only the `powershell -c "irm .../install.ps1 | iex"` form names this
  # script on its own command line; an open PowerShell window doesn't.
  $script:ownWindow = (Get-CimInstance Win32_Process -Filter "ProcessId=$PID" -ErrorAction Stop).CommandLine -match 'install\.ps1' -and -not $env:CI
} catch {}

function Say($msg) { Write-Host "==> $msg" -ForegroundColor Yellow }
function Fail($msg) {
  Write-Host "Error: $msg" -ForegroundColor Red
  if ($script:ownWindow) {
    Write-Host 'Need help? https://tryaru.app/#install-help'
    Read-Host 'Press Enter to close' | Out-Null
  }
  throw $msg
}

# Every running piece of Aru: the app, its watchdog (`aru.exe --watchdog`,
# which starts Aru again if it's killed) and the WebView2 processes that draw
# its windows. Only Aru's own WebView2 processes are matched, never Edge's or
# another app's.
function Get-AruProcesses {
  @(Get-CimInstance Win32_Process -Filter "Name='aru.exe' OR Name='msedgewebview2.exe'" -ErrorAction SilentlyContinue | Where-Object {
    $_.Name -eq 'aru.exe' -or $_.CommandLine -match 'webview-exe-name=aru\.exe|dev\.aru\.app'
  })
}

# Stop Aru and wait until it has really gone. A killed process takes a moment
# to let go of its files, and the watchdog can start Aru again in that moment,
# so keep going until nothing is left (up to ~20 s).
function Stop-Aru {
  for ($i = 0; $i -lt 20; $i++) {
    $procs = Get-AruProcesses
    if ($procs.Count -eq 0) { return $true }
    # Watchdogs first, so they can't bring the app back.
    $ordered = @($procs | Where-Object { $_.CommandLine -match '--watchdog' }) + @($procs | Where-Object { $_.CommandLine -notmatch '--watchdog' })
    foreach ($p in $ordered) { Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue }
    foreach ($p in $ordered) { Wait-Process -Id $p.ProcessId -Timeout 2 -ErrorAction SilentlyContinue }
    Start-Sleep -Milliseconds 500
  }
  (Get-AruProcesses).Count -eq 0
}

# Wait (up to ~10 s) until Windows lets go of the installed aru.exe, so the
# installer can replace it.
function Wait-AruFileFree {
  $dirs = @((Join-Path $env:LOCALAPPDATA 'Aru'), (Join-Path $env:LOCALAPPDATA 'Programs\Aru'))
  foreach ($dir in $dirs) {
    $f = Join-Path $dir 'aru.exe'
    if (-not (Test-Path $f)) { continue }
    for ($i = 0; $i -lt 20; $i++) {
      try { $h = [IO.File]::Open($f, 'Open', 'ReadWrite', 'None'); $h.Close(); break } catch { Start-Sleep -Milliseconds 500 }
    }
  }
}

function Install-Aru($setup) {
  if (-not (Stop-Aru)) { Say 'Aru is still running; trying anyway...' }
  Wait-AruFileFree
  (Start-Process -FilePath $setup -ArgumentList '/S' -Wait -PassThru).ExitCode
}

if ($env:OS -ne 'Windows_NT') { Fail 'this installer is for Windows. On a Mac use: curl -fsSL https://tryaru.app/install.sh | bash' }

Say "Finding the latest Aru release on GitHub ($repo)..."
$rel = Invoke-RestMethod -UseBasicParsing -Headers @{ 'User-Agent' = 'aru-installer' } "https://api.github.com/repos/$repo/releases/latest"
$exe = $rel.assets | Where-Object { $_.name -like '*_x64-setup.exe' } | Select-Object -First 1
$sums = $rel.assets | Where-Object { $_.name -eq 'SHA256SUMS.txt' } | Select-Object -First 1
if (-not $exe) { Fail 'the latest release has no Windows installer.' }

$tmp = Join-Path ([IO.Path]::GetTempPath()) ("aru-" + [Guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $tmp | Out-Null
try {
  $file = Join-Path $tmp $exe.name
  Say "Downloading $($exe.name) ($([math]::Round($exe.size / 1MB, 1)) MB)..."
  Invoke-WebRequest -UseBasicParsing -Uri $exe.browser_download_url -OutFile $file

  Say 'Checking the download...'
  $want = $null
  if ($sums) {
    $text = (Invoke-WebRequest -UseBasicParsing -Uri $sums.browser_download_url).Content
    if ($text -is [byte[]]) { $text = [Text.Encoding]::UTF8.GetString($text) }
    foreach ($line in $text -split "`n") {
      $parts = $line.Trim() -split '\s+'
      if ($parts.Count -ge 2 -and $parts[1] -eq $exe.name) { $want = $parts[0] }
    }
  }
  if (-not $want -and $exe.digest -like 'sha256:*') { $want = $exe.digest.Substring(7) }
  if (-not $want) { Fail 'the release has no checksum for the installer.' }
  $got = (Get-FileHash -Algorithm SHA256 $file).Hash
  if ($got -ne $want.ToUpper()) { Fail "checksum mismatch (expected $want, got $got). Nothing was installed." }

  Say 'Installing Aru (just for you, no admin needed)...'
  $code = Install-Aru $file
  if ($code -ne 0) {
    # Usually a file Windows hadn't let go of yet. Stop everything again,
    # give it a few seconds and try once more.
    Say "The installer stopped with code $code. Trying once more..."
    Start-Sleep -Seconds 3
    $code = Install-Aru $file
  }
  if ($code -ne 0) { Fail "the installer stopped with code $code. Quit Aru from its tray icon (right-click > Quit), then run the line again." }

  $app = @(
    (Join-Path $env:LOCALAPPDATA 'Aru\Aru.exe'),
    (Join-Path $env:LOCALAPPDATA 'Aru\aru.exe'),
    (Join-Path $env:LOCALAPPDATA 'Programs\Aru\Aru.exe')
  ) | Where-Object { Test-Path $_ } | Select-Object -First 1
  if ($app) {
    Say 'Opening Aru. Look for the notch at the top of your screen.'
    Start-Process -FilePath $app
  } else {
    Say 'Installed. Open Aru from the Start menu.'
  }
  Write-Host ''
  Write-Host 'Done. Aru updates itself from now on.'
  if ($script:ownWindow) { Start-Sleep -Seconds 4 }
} finally {
  Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
}
