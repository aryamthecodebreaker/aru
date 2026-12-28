# Packs the release build of Aru into an MSIX for the Microsoft Store.
# The Store signs the package itself, so this one is left unsigned.
#
#   ./packaging/make-msix.ps1 -IdentityName <Package/Identity/Name> `
#     -Publisher "CN=..." -PublisherDisplayName "<your name>"
#
# The three values are in Partner Center > Aru > Product management >
# Product identity. Run after `npm run tauri build`.
param(
  [Parameter(Mandatory)] [string] $IdentityName,
  [Parameter(Mandatory)] [string] $Publisher,
  [Parameter(Mandatory)] [string] $PublisherDisplayName,
  # For trying out an update: pack as this version instead.
  [string] $Version,
  [string] $Exe = "src-tauri/target/release/aru.exe",
  [string] $Out = "src-tauri/target/release/msix"
)
$ErrorActionPreference = "Stop"

$conf = Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json
# MSIX wants four numbers, and the last one must stay 0 for the Store. A test
# version such as 0.4.0-beta.1 keeps only its numbers.
if (-not $Version) { $Version = $conf.version }
$four = "$($Version -replace '[-+].*$').0"
if ($four -notmatch '^\d+\.\d+\.\d+\.0$') { throw "can't make an MSIX version from $Version" }

$stage = Join-Path $Out "stage"
Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force (Join-Path $stage "Assets") | Out-Null
Copy-Item $Exe (Join-Path $stage "aru.exe")
foreach ($a in "Square44x44Logo", "Square150x150Logo", "StoreLogo") {
  Copy-Item "src-tauri/icons/$a.png" (Join-Path $stage "Assets/$a.png")
}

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

$msix = Join-Path $Out "Aru_${Version}_x64.msix"
& $sdk.FullName pack /o /d $stage /p $msix
if ($LASTEXITCODE -ne 0) { throw "makeappx failed ($LASTEXITCODE)" }
Write-Host "MSIX: $msix"
