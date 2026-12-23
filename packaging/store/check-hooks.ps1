# Installs Aru from its Store package on this throwaway machine, then checks
# that Claude Code and Codex could reach it: both start aru.exe by its full
# path, from outside the package, and it has to find the token the app wrote.
#
#   ./packaging/store/check-hooks.ps1 -Exe <path to aru.exe>
#
# It trusts a self-made certificate for the whole machine, so never run it on
# a computer you use.
param([Parameter(Mandatory)] [string] $Exe)
$ErrorActionPreference = "Stop"

$publisher = "CN=Aru Test"
$out = Join-Path $env:RUNNER_TEMP "msix"
./packaging/make-msix.ps1 -IdentityName Aru.TestBuild -Publisher $publisher -PublisherDisplayName "Aru Test" -Exe $Exe -Out $out
$msix = Get-ChildItem "$out/*.msix" | Select-Object -First 1

$cert = New-SelfSignedCertificate -Type Custom -Subject $publisher -KeyUsage DigitalSignature -CertStoreLocation Cert:\CurrentUser\My `
  -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"
Export-Certificate -Cert $cert -FilePath "$out/test.cer" | Out-Null
Import-Certificate -FilePath "$out/test.cer" -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
$signtool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\signtool.exe" | Sort-Object FullName -Descending | Select-Object -First 1
& $signtool.FullName sign /fd SHA256 /sha1 $cert.Thumbprint $msix.FullName
if ($LASTEXITCODE) { throw "signing failed" }
Add-AppxPackage $msix.FullName

$pkg = Get-AppxPackage Aru.TestBuild
$aru = Join-Path $pkg.InstallLocation "aru.exe"
"Installed: $aru"
Start-Process "shell:AppsFolder\$($pkg.PackageFamilyName)!Aru"
$running = $null
foreach ($i in 1..60) {
  $running = Get-NetTCPConnection -LocalPort 47615 -State Listen -ErrorAction SilentlyContinue
  if ($running) { break }
  Start-Sleep 1
}
if (-not $running) { throw "Aru didn't start listening for coding agents within a minute" }
"Aru is running from the package"
Start-Sleep 3
Get-Process aru | Stop-Process -Force
Start-Sleep 2

# Stand in for Aru and see what its hook command sends.
$ok = $true
foreach ($flag in "--aru-hook", "--aru-codex-hook") {
  $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, 47615)
  $listener.Start()
  try {
    $start = [System.Diagnostics.ProcessStartInfo]::new($aru, $flag)
    $start.UseShellExecute = $false
    $start.RedirectStandardInput = $true
    $hook = [System.Diagnostics.Process]::Start($start)
    $hook.StandardInput.Write('{"hook_event_name":"SessionStart","session_id":"store-check","cwd":"C:\\"}')
    $hook.StandardInput.Close()
    $wait = $listener.AcceptTcpClientAsync()
    if (-not $wait.Wait(10000)) { "$flag : started, but never reached Aru"; $ok = $false; continue }
    $client = $wait.Result
    $reader = [System.IO.StreamReader]::new($client.GetStream())
    $lines = while ($line = $reader.ReadLine()) { $line }
    $client.Close()
    if ($lines -match '^X-Aru-Token: \S{8,}') { "$flag : reached Aru with its token" } else { "$flag : no token"; $ok = $false }
  } catch {
    "$flag : $($_.Exception.Message)"; $ok = $false
  } finally { $listener.Stop() }
}
if (-not $ok) { throw "coding agents can't reach Aru from the Store package" }
