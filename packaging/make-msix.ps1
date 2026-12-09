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
  [string] $Exe = "src-tauri/target/release/aru.exe",
  [string] $Out = "src-tauri/target/release/msix"
)
$ErrorActionPreference = "Stop"

$conf = Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json
# MSIX wants four parts, and the last one must stay 0 for the Store.
$version = "$($conf.version).0"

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
  Replace("{{VERSION}}", $version)
Set-Content (Join-Path $stage "AppxManifest.xml") $xml -Encoding utf8

$sdk = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
  Sort-Object FullName -Descending | Select-Object -First 1
if (-not $sdk) { throw "makeappx.exe not found: install the Windows 10/11 SDK." }

$msix = Join-Path $Out "Aru_$($conf.version)_x64.msix"
& $sdk.FullName pack /o /d $stage /p $msix
if ($LASTEXITCODE -ne 0) { throw "makeappx failed ($LASTEXITCODE)" }
Write-Host "MSIX: $msix"
