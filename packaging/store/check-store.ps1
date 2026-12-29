# Lives through a Store copy's life on a throwaway Windows machine: installs
# the package, connects Claude Code and Codex, updates it while it runs, and
# removes it. After each step the agents' hooks have to behave (hooks.mjs).
#
#   ./packaging/store/check-store.ps1 -Exe <path to aru.exe>
#
# It trusts a self-made certificate for the whole machine and rewrites the
# agents' settings, so never run it on a computer you use.
param([Parameter(Mandatory)] [string] $Exe)
$ErrorActionPreference = "Stop"

$publisher = "CN=Aru Test"
$out = Join-Path $env:RUNNER_TEMP "msix"
New-Item -ItemType Directory -Force $out | Out-Null
$cert = New-SelfSignedCertificate -Type Custom -Subject $publisher -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My `
  -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"
Export-Certificate -Cert $cert -FilePath "$out/test.cer" | Out-Null
Import-Certificate -FilePath "$out/test.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" | Sort-Object FullName -Descending | Select-Object -First 1

function New-Package($version) {
  ./packaging/make-msix.ps1 -IdentityName Aru.TestBuild -Publisher $publisher -PublisherDisplayName "Aru Test" -Exe $Exe -Out $out -Version $version | Out-Host
  $msix = "$out/Aru_${version}_x64.msix"
  & $signtool.FullName sign /fd SHA256 /sha1 $cert.Thumbprint $msix | Out-Host
  if ($LASTEXITCODE) { throw "signing failed" }
  $msix
}

# The one that listens for coding agents, once it does.
function Wait-Aru($what, $seconds = 90) {
  foreach ($i in 1..$seconds) {
    $c = Get-NetTCPConnection -LocalPort 47615 -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($c) { return Get-Process -Id $c.OwningProcess }
    Start-Sleep 1
  }
  Show-Log
  throw "$what : no Aru is listening after $seconds seconds"
}

function Show-Log {
  Get-ChildItem "$env:APPDATA\dev.aru.app\aru.log", "$env:LOCALAPPDATA\Packages\Aru.TestBuild_*\LocalCache\Roaming\dev.aru.app\aru.log" -ErrorAction SilentlyContinue |
    ForEach-Object { "--- $_"; Get-Content $_ } | Out-Host
}

function Stop-Aru {
  Get-Process aru -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep 2
}

function Test-Hooks($when, $how) {
  "== Hooks, $when"
  node packaging/store/hooks.mjs $how
  if ($LASTEXITCODE) { Show-Log; throw "hooks: $when" }
}

# As an Aru that was installed here before left them: this one takes them over.
$old = "C:\Gone\aru.exe"
New-Item -ItemType Directory -Force "$HOME\.claude", "$HOME\.codex" | Out-Null
@{
  statusLine = @{ type = "command"; command = "`"C:/Gone/aru.exe`" --aru-statusline" }
  hooks      = @{ SessionStart = @(@{ hooks = @(@{ type = "command"; command = $old; args = @("--aru-hook"); timeout = 10 }) }) }
} | ConvertTo-Json -Depth 9 | Set-Content "$HOME\.claude\settings.json"
# Codex's hooks are only written when someone connects it, so this is what Aru
# writes then (codex_command in agents.rs).
$alias = "$env:LOCALAPPDATA\Microsoft\WindowsApps\aru.exe"
@{ hooks = @{ SessionStart = @(@{ hooks = @(@{ type = "command"; command = "C:\Windows\System32\cmd.exe /d /c if exist $alias $alias --aru-codex-hook"; timeout = 10 }) }) } } |
  ConvertTo-Json -Depth 9 | Set-Content "$HOME\.codex\hooks.json"

"== Install"
Add-AppxPackage (New-Package "0.3.1")
$pkg = Get-AppxPackage Aru.TestBuild
Start-Process "shell:AppsFolder\$($pkg.PackageFamilyName)!Aru"
$first = Wait-Aru "first start"
"Running: $($first.Path)"
Start-Sleep 15
Stop-Aru
Test-Hooks "installed"

"== Update while it runs"
Start-Process "shell:AppsFolder\$($pkg.PackageFamilyName)!Aru"
$before = Wait-Aru "second start"
# Long enough for the watchdog to think it should bring the old one back.
Start-Sleep 70
Add-AppxPackage (New-Package "0.3.2") -ForceTargetApplicationShutdown
$after = Wait-Aru "after the update"
"Before: $($before.Path)`nAfter:  $($after.Path)"
if ($after.Path -notmatch '_1\.3\.2\.0_') { Show-Log; throw "the old version is still running" }
$line = (Get-CimInstance Win32_Process -Filter "ProcessId=$($after.Id)").CommandLine
"Started as: $line"
if ($line -notmatch '--background') { throw "it came back with its window open" }
Start-Sleep 15
Stop-Aru
Test-Hooks "updated"

"== Update without the alias"
# As if switched off in Settings > Apps > App execution aliases.
Remove-Item "$env:LOCALAPPDATA\Microsoft\WindowsApps\aru.exe" -Force
Start-Process "shell:AppsFolder\$($pkg.PackageFamilyName)!Aru"
Wait-Aru "third start" | Out-Null
Start-Sleep 70
Add-AppxPackage (New-Package "0.3.3") -ForceTargetApplicationShutdown
$after = Wait-Aru "after the update without the alias"
"After:  $($after.Path)"
if ($after.Path -notmatch '_1\.3\.3\.0_') { Show-Log; throw "the old version is still running" }
Stop-Aru

"== Remove"
Get-AppxPackage Aru.TestBuild | Remove-AppxPackage
Test-Hooks "removed" "gone"
Show-Log
