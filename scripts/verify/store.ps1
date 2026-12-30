# Installs Aru from the public Microsoft Store on a throwaway Windows machine,
# with the same small Microsoft installer that tryaru.app's Download button
# gives, uses it (store.mjs) and removes it again.
#
#   ./scripts/verify/store.ps1 [-Product <Store ID>]
#
# Never run it on a computer you use: it connects and disconnects Claude Code,
# and removes the Store copy of Aru.
param([string] $Product = "9PJCL7JTPXL7", [string] $Name = "aryamthecodebreaker.Aru", [switch] $InstallOnly)
$ErrorActionPreference = "Stop"
$out = "store-check"
New-Item -ItemType Directory -Force $out | Out-Null
function Shot($n) { python scripts/desktop_win.py shot "$out/$n.jpg" }

# A new machine's own welcome screen covers everything else.
Get-Process WWAHost, UserOOBEBroker, CloudExperienceHostBroker -ErrorAction SilentlyContinue | Stop-Process -Force

"== Is it public?"
$c = Invoke-RestMethod "https://displaycatalog.mp.microsoft.com/v7.0/products/${Product}?market=US&languages=en-us" -SkipHttpErrorCheck
if (-not $c.Product) { "NOT PUBLIC YET: the Store doesn't know $Product"; exit 3 }
"Yes: $($c.Product.LocalizedProperties[0].ProductTitle)"
$c.Product.DisplaySkuAvailabilities[0].Sku.Properties.Packages | ForEach-Object { "  $($_.PackageFullName)  $($_.Architectures)" }

"== The installer"
$exe = Join-Path $env:RUNNER_TEMP "Aru Installer.exe"
$r = Invoke-WebRequest "https://get.microsoft.com/installer/download/$Product" -OutFile $exe -PassThru
"$($r.Headers['Content-Disposition'])  $((Get-Item $exe).Length) bytes"
$sig = Get-AuthenticodeSignature $exe
"$($sig.Status)  $($sig.SignerCertificate.Subject)"
if ($sig.Status -ne "Valid") { throw "the installer isn't signed" }

"== Run it"
$began = Get-Date
$p = Start-Process $exe -PassThru
$pkg = $null
foreach ($i in 1..60) {
  Start-Sleep 2
  if ($i -in 1, 3, 6, 12, 25, 55) { Shot "install-$i" }
  if ($p.HasExited -and -not $gone) { $gone = $i; "The installer closed after $($i * 2) s, exit code $($p.ExitCode)"; Shot "closed" }
  $pkg = Get-AppxPackage $Name
  if ($pkg) { break }
}
Shot "installed"
if (-not $pkg) { 
  "installer still running: $(-not $p.HasExited)"
  "== Why not: what the Store says to winget"
  $m = Invoke-WebRequest "https://storeedgefd.dsx.mp.microsoft.com/v9.0/packageManifests/$Product" -SkipHttpErrorCheck
  "$($m.StatusCode) $($m.Content)"
  winget install --id $Product --source msstore --accept-package-agreements --accept-source-agreements --disable-interactivity | Out-Host
  "winget: $LASTEXITCODE"
  Shot "winget"
  Get-AppxPackage $Name | Out-Host
  Get-WinEvent -LogName Microsoft-Windows-AppXDeploymentServer/Operational -MaxEvents 40 -ErrorAction SilentlyContinue | Where-Object Message -match "Aru" | Select-Object -First 8 | Format-List TimeCreated, Message | Out-Host
  throw "nothing was installed in 2 minutes"
}
"Installed $($pkg.PackageFullName) in $([int]((Get-Date) - $began).TotalSeconds) s, signed as $($pkg.SignatureKind)"
if ($InstallOnly) { exit 0 }

"== Use it"
Start-Sleep 10
"Opened by the installer itself: $([bool](Get-Process aru -ErrorAction SilentlyContinue))"
Get-Process aru -ErrorAction SilentlyContinue | Stop-Process -Force
node scripts/verify/store.mjs "$($pkg.PackageFamilyName)!Aru"
if ($LASTEXITCODE) { throw "using it failed" }

"== Remove it"
Get-Process aru -ErrorAction SilentlyContinue | Stop-Process -Force
Get-AppxPackage $Name | Remove-AppxPackage
Start-Sleep 3
if (Get-AppxPackage $Name) { throw "still installed" }
if (Get-Process aru -ErrorAction SilentlyContinue) { throw "still running" }
"Removed. Left behind: $((Get-ChildItem "$env:LOCALAPPDATA\Packages" -Filter "$Name*" -ErrorAction SilentlyContinue).Name)"
