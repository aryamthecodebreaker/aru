# Long-run check: starts Aru as at login, leaves it running, and samples it
# every minute: committed memory and handles of Aru.exe, GDI/USER objects,
# threads, and the committed memory of its WebView2 processes. Fails when
# Aru.exe keeps growing at a rate that would add up over a day (the laptop
# crashes of 14-15 Dec 2026 came after ~24 hours of running).
#
#   powershell -File scripts/soak-app.ps1 -Exe path\to\aru.exe [-Minutes 30]
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [int]$Minutes = 30,
  # Growth allowed per hour, fitted over the samples after warm-up.
  [double]$MaxMBPerHour = 8,
  [double]$MaxHandlesPerHour = 120,
  [double]$MaxGdiPerHour = 20
)
$ErrorActionPreference = "Stop"

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class G {
  [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr p, uint flags);
}
"@

function Kids([int]$root) {
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId
  $ids = @($root); $grew = $true
  while ($grew) {
    $grew = $false
    foreach ($p in $all) { if ($ids -notcontains $p.ProcessId -and $ids -contains $p.ParentProcessId) { $ids += $p.ProcessId; $grew = $true } }
  }
  return $ids | Where-Object { $_ -ne $root }
}

function Slope($xs, $ys) {
  $n = $xs.Count; if ($n -lt 3) { return 0 }
  $mx = ($xs | Measure-Object -Average).Average; $my = ($ys | Measure-Object -Average).Average
  $num = 0.0; $den = 0.0
  for ($i = 0; $i -lt $n; $i++) { $num += ($xs[$i] - $mx) * ($ys[$i] - $my); $den += ($xs[$i] - $mx) * ($xs[$i] - $mx) }
  if ($den -eq 0) { return 0 }
  return $num / $den
}

Get-Process -Name Aru -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 2
Start-Process -FilePath $Exe -ArgumentList "--background"
Start-Sleep 20
$aru = Get-Process -Name Aru | Sort-Object StartTime | Select-Object -First 1
$t0 = Get-Date
$rows = @()
for ($m = 0; $m -le $Minutes; $m++) {
  # A little life: copies (the clipboard loop reads them), like a real day.
  Set-Clipboard "aru soak $m https://example.com/?utm_source=soak&x=$m"
  $p = Get-Process -Id $aru.Id -ErrorAction SilentlyContinue
  if (-not $p) { throw "Aru exited during the soak (minute $m)" }
  $p.Refresh()
  $web = 0.0
  foreach ($k in (Kids $aru.Id)) { $g = Get-Process -Id $k -ErrorAction SilentlyContinue; if ($g) { $web += $g.PrivateMemorySize64 } }
  $row = [pscustomobject]@{
    Min = [math]::Round(((Get-Date) - $t0).TotalMinutes, 1)
    AruMB = [math]::Round($p.PrivateMemorySize64 / 1MB, 1)
    WebMB = [math]::Round($web / 1MB, 1)
    Handles = $p.HandleCount
    Threads = $p.Threads.Count
    Gdi = [G]::GetGuiResources($p.Handle, 0)
    User = [G]::GetGuiResources($p.Handle, 1)
  }
  $rows += $row
  Write-Host ($row | Format-Table -HideTableHeaders | Out-String).Trim()
  if ($m -lt $Minutes) { Start-Sleep 60 }
}
Get-Process -Name Aru -ErrorAction SilentlyContinue | Stop-Process -Force

# Fit after the first third (start-up caches, first sync).
$skip = [math]::Floor($rows.Count / 3)
$tail = $rows[$skip..($rows.Count - 1)]
$x = $tail | ForEach-Object { $_.Min / 60.0 }
$res = [ordered]@{
  "Aru.exe MB/h"   = [math]::Round((Slope $x ($tail | ForEach-Object { $_.AruMB })), 2)
  "WebView2 MB/h"  = [math]::Round((Slope $x ($tail | ForEach-Object { $_.WebMB })), 2)
  "Handles/h"      = [math]::Round((Slope $x ($tail | ForEach-Object { $_.Handles })), 1)
  "GDI/h"          = [math]::Round((Slope $x ($tail | ForEach-Object { $_.Gdi })), 1)
  "USER/h"         = [math]::Round((Slope $x ($tail | ForEach-Object { $_.User })), 1)
  "Threads/h"      = [math]::Round((Slope $x ($tail | ForEach-Object { $_.Threads })), 1)
}
$md = "### Long-run soak ($Minutes min)`n`n| Minute | Aru.exe MB | WebView2 MB | Handles | Threads | GDI | USER |`n|---|---|---|---|---|---|---|`n"
foreach ($r in $rows) { $md += "| $($r.Min) | $($r.AruMB) | $($r.WebMB) | $($r.Handles) | $($r.Threads) | $($r.Gdi) | $($r.User) |`n" }
$md += "`n| Trend | Per hour |`n|---|---|`n"
foreach ($k in $res.Keys) { $md += "| $k | $($res[$k]) |`n" }
Write-Host $md
if ($env:GITHUB_STEP_SUMMARY) { Add-Content $env:GITHUB_STEP_SUMMARY $md }

$bad = @()
if ($res["Aru.exe MB/h"] -gt $MaxMBPerHour) { $bad += "Aru.exe grows $($res['Aru.exe MB/h']) MB/h (> $MaxMBPerHour)" }
if ($res["Handles/h"] -gt $MaxHandlesPerHour) { $bad += "handles grow $($res['Handles/h'])/h (> $MaxHandlesPerHour)" }
if ($res["GDI/h"] -gt $MaxGdiPerHour) { $bad += "GDI objects grow $($res['GDI/h'])/h (> $MaxGdiPerHour)" }
if ($bad.Count) { throw "Long-run leak: $($bad -join '; ')" }
