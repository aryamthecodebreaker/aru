# Packs the release build of Aru into an MSIX for the Microsoft Store.
# The Store signs the package itself, so this one is left unsigned.
#
#   ./packaging/make-msix.ps1
#
# The identity is the one Partner Center gave Aru (Product management >
# Product identity). Every package carries it, so it's no secret; only that
# account can submit it. Run after `npx tauri build --no-bundle`.
param(
  [string] $IdentityName = "aryamthecodebreaker.Aru",
  [string] $Publisher = "CN=0CEE2778-454A-42F7-BB95-52213848A746",
  [string] $PublisherDisplayName = "aryamthecodebreaker",
  # For trying out an update: pack as this version instead.
  [string] $Version,
  [string] $Exe = "src-tauri/target/release/aru.exe",
  [string] $Out = "src-tauri/target/release/msix"
)
$ErrorActionPreference = "Stop"

$conf = Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json
# The Store takes no version that begins with 0, so its first number is one
# more than Aru's: 0.3.45 goes in as 1.3.45.0. The last has to stay 0. A test
# version such as 0.4.0-beta.1 keeps only its numbers.
if (-not $Version) { $Version = $conf.version }
if ($Version -notmatch '^(\d+)\.(\d+\.\d+)([-+]|$)') { throw "can't make an MSIX version from $Version" }
$four = "$([int]$Matches[1] + 1).$($Matches[2]).0"

$stage = Join-Path $Out "stage"
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $stage "Assets") | Out-Null
Copy-Item $Exe (Join-Path $stage "aru.exe")
foreach ($a in "Square44x44Logo", "Square150x150Logo", "StoreLogo") {
  Copy-Item "src-tauri/icons/$a.png" (Join-Path $stage "Assets/$a.png")
}
# Sharp on every screen, and without a coloured plate behind it on the taskbar.
Add-Type -AssemblyName System.Drawing
$icon = [System.Drawing.Image]::FromFile((Resolve-Path "src-tauri/icons/icon.png"))
$sizes = [ordered]@{}
foreach ($n in 16, 20, 24, 30, 32, 40, 48, 64, 256) {
  $sizes["Square44x44Logo.targetsize-$n"] = $n
  $sizes["Square44x44Logo.targetsize-${n}_altform-unplated"] = $n
}
foreach ($scale in 150, 200, 400) {
  foreach ($logo in @{ Square44x44Logo = 44; Square150x150Logo = 150; StoreLogo = 50 }.GetEnumerator()) {
    $sizes["$($logo.Key).scale-$scale"] = $logo.Value * $scale / 100
  }
}
foreach ($s in $sizes.GetEnumerator()) {
  $bmp = [System.Drawing.Bitmap]::new([int]$s.Value, [int]$s.Value)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.InterpolationMode = "HighQualityBicubic"
  $g.PixelOffsetMode = "HighQuality"
  $g.DrawImage($icon, 0, 0, $bmp.Width, $bmp.Height)
  $bmp.Save((Join-Path (Resolve-Path $stage) "Assets/$($s.Key).png"), [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
}
$icon.Dispose()

$xml = Get-Content packaging/AppxManifest.xml -Raw
$esc = { param($v) [System.Security.SecurityElement]::Escape($v) }
$xml = $xml.Replace("{{IDENTITY_NAME}}", (& $esc $IdentityName)).
  Replace("{{PUBLISHER}}", (& $esc $Publisher)).
  Replace("{{PUBLISHER_DISPLAY_NAME}}", (& $esc $PublisherDisplayName)).
  Replace("{{VERSION}}", $four)
Set-Content (Join-Path $stage "AppxManifest.xml") $xml -Encoding utf8

$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
  Sort-Object FullName -Descending | Select-Object -First 1
if (-not $sdk) { throw "makeappx.exe not found: install the Windows 10/11 SDK." }

# Windows finds the right size through this index.
$makepri = Join-Path $sdk.DirectoryName "makepri.exe"
$config = Join-Path $Out "priconfig.xml"
& $makepri createconfig /cf $config /dq en-US /o | Out-Null
& $makepri new /pr $stage /cf $config /of (Join-Path $stage "resources.pri") /mn (Join-Path $stage "AppxManifest.xml") /o | Out-Null
if ($LASTEXITCODE -ne 0) { throw "makepri failed ($LASTEXITCODE)" }

$msix = Join-Path $Out "Aru_${Version}_x64.msix"
& $sdk.FullName pack /o /d $stage /p $msix
if ($LASTEXITCODE -ne 0) { throw "makeappx failed ($LASTEXITCODE)" }
Write-Host "MSIX: $msix"
