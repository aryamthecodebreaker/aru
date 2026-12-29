# Measures how much memory Aru uses on Windows, the way Task Manager counts
# it: the private working set of Aru.exe plus every WebView2 process it owns.
#
#   powershell -File scripts/mem-check.ps1 -Exe path\to\Aru.exe [-Label name] [-Budget path\to\budget.json]
#
# Phases:
#   idle      started with --background (as at login), pill only, after settling
#   main      second launch opens the main window (single instance)
#   closed    main window closed, after Aru has had time to let it go
# With -Running <name>, measures the Aru that is running now and stops there.
# Writes a Markdown table to $env:GITHUB_STEP_SUMMARY when set, and fails if a
# phase is over its budget (MB) in the budget file.
param(
  [string]$Exe,
  [string]$Label = "Aru",
  [string]$Budget = "",
  [int]$Settle = 45,
  [int]$AfterClose = 100,
  # Only measure the Aru that is already running, and leave it alone.
  [string]$Running = ""
)
$ErrorActionPreference = "Stop"

Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class W {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
}
"@

function Tree([int]$root) {
  $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, CommandLine, CreationDate
  $started = @{}
  foreach ($p in $all) { $started[[int]$p.ProcessId] = $p.CreationDate }
  $ids = @($root)
  $grew = $true
  while ($grew) {
    $grew = $false
    foreach ($p in $all) {
      # Windows reuses process numbers: something older than its "parent" isn't its child.
      if ($ids -notcontains $p.ProcessId -and $ids -contains $p.ParentProcessId -and $p.CreationDate -ge $started[[int]$p.ParentProcessId]) { $ids += $p.ProcessId; $grew = $true }
    }
  }
  return $all | Where-Object { $ids -contains $_.ProcessId }
}

function Get-Mem([string]$phase) {
  $aru = Get-Process -Name Aru -ErrorAction Stop | Sort-Object StartTime | Select-Object -First 1
  $procs = Tree $aru.Id
  # Private working set = Task Manager's "Memory" column.
  $pws = @{}
  foreach ($s in (Get-CimInstance Win32_PerfRawData_PerfProc_Process)) { $pws[[int]$s.IDProcess] = [int64]$s.WorkingSetPrivate }
  $rows = foreach ($p in $procs) {
    $gp = Get-Process -Id $p.ProcessId -ErrorAction SilentlyContinue
    # Gone, or started since the counters were read.
    if (-not $gp -or -not $pws.ContainsKey([int]$p.ProcessId)) { continue }
    # What a WebView2 process is for: gpu-process, renderer, network, ...
    $role = if ($p.CommandLine -match "--utility-sub-type=(\S+)") { $Matches[1] } elseif ($p.CommandLine -match "--type=(\S+)") { $Matches[1] } elseif ($p.CommandLine -match "--watchdog") { "watchdog" } else { "" }
    [pscustomobject]@{
      Name = $p.Name; Role = $role; Id = $p.ProcessId
      PrivateMB = [math]::Round($pws[[int]$p.ProcessId] / 1MB, 1)
      CommitMB = [math]::Round($gp.PrivateMemorySize64 / 1MB, 1)
    }
  }
  $rows | Sort-Object PrivateMB -Descending | Format-Table -AutoSize | Out-String | Write-Host
  $total = [math]::Round(($rows | Measure-Object PrivateMB -Sum).Sum, 1)
  $commit = [math]::Round(($rows | Measure-Object CommitMB -Sum).Sum, 1)
  Write-Host "$Label / ${phase}: $total MB private working set, $commit MB committed, $(@($rows).Count) processes"
  return [pscustomobject]@{ Phase = $phase; MB = $total; Commit = $commit; Procs = @($rows).Count }
}

if ($Running) {
  [void](Get-Mem $Running)
  return
}

Get-Process -Name Aru -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 2
$results = @()

Start-Process -FilePath $Exe -ArgumentList "--background"
Start-Sleep $Settle
$results += Get-Mem "idle"

# CPU time the untouched pill costs, as a share of one core. Printed, not
# judged: a runner has no GPU, so drawing costs more here than on a real PC.
function Get-Cpu {
  $aru = Get-Process -Name Aru | Sort-Object StartTime | Select-Object -First 1
  $sum = 0.0
  foreach ($p in (Tree $aru.Id)) { $sum += (Get-Process -Id $p.ProcessId -ErrorAction SilentlyContinue).CPU }
  return $sum
}
$before = Get-Cpu
Start-Sleep 60
$cpu = [math]::Round(((Get-Cpu) - $before) / 60 * 100, 1)
Write-Host "$Label / idle CPU: $cpu% of one core"

Start-Process -FilePath $Exe
Start-Sleep 20
$results += Get-Mem "main"

$h = [W]::FindWindow([NullString]::Value, "Aru")
if ($h -eq [IntPtr]::Zero) { throw "main window not found, so there is nothing to close and measure" }
[void][W]::PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)
Start-Sleep $AfterClose
$results += Get-Mem "closed"

Get-Process -Name Aru -ErrorAction SilentlyContinue | Stop-Process -Force
# Only Aru's own: other apps have WebView2 processes too.
Get-CimInstance Win32_Process -Filter "Name='msedgewebview2.exe'" | Where-Object { $_.CommandLine -like "*dev.aru.app*EBWebView*" } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }

$over = @()
$limits = $null
if ($Budget) { $limits = Get-Content $Budget -Raw | ConvertFrom-Json }
$md = "### Memory: $Label`n`n| Phase | Private working set | Committed | Processes | Budget |`n|---|---|---|---|---|`n"
foreach ($r in $results) {
  $b = if ($limits) { $limits.($r.Phase) } else { $null }
  $mark = ""
  if ($b -and $r.MB -gt $b) { $over += "$($r.Phase) $($r.MB) MB > $b MB"; $mark = " (over)" }
  $md += "| $($r.Phase) | $($r.MB) MB$mark | $($r.Commit) MB | $($r.Procs) | $(if ($b) { "$b MB" } else { "-" }) |`n"
}
$md += "`nIdle CPU: $cpu% of one core over a minute`n"
Write-Host $md
if ($env:GITHUB_STEP_SUMMARY) { Add-Content $env:GITHUB_STEP_SUMMARY $md }
if ($over.Count) { throw "Over memory budget: $($over -join '; ')" }
