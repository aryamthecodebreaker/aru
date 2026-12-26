# Uses the Aru that is installed and running on this Windows PC, the way its
# owner does: opens the notch with the mouse, goes through the panels, and
# checks that Aru answers quickly, that its parts agree with each other and
# with Windows, and that its log has no crash or freeze.
#
#   powershell -ExecutionPolicy Bypass -File scripts\verify\installed.ps1
#       -Pictures C:\some\folder   also save a picture of each panel
#       -Words                     also print what each panel says
#       -Wait 600                  wait up to 10 min for the PC to be left alone
#
# It moves the mouse for about half a minute, so it first waits until nobody
# has touched the PC for 20 s. It changes no setting and starts nothing. By
# itself it prints counts and verdicts, never mail, names or what anyone
# typed; -Words and -Pictures do show those, so keep their output private.
# What Aru shows is read through Windows' own accessibility service.
# Exit code 1 when something is wrong.
param([string]$Pictures = "", [switch]$Words, [int]$Wait = 0)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class Pc {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(IntPtr c, string n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr r);
  [DllImport("user32.dll")] static extern bool GetLastInputInfo(ref LAST l);
  [DllImport("kernel32.dll")] static extern uint GetTickCount();
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] struct LAST { public uint size, time; }
  public static uint Idle() { var l = new LAST { size = 8 }; GetLastInputInfo(ref l); return (GetTickCount() - l.time) / 1000; }
}
"@
[void][Pc]::SetProcessDPIAware()
$script:bad = 0
function Say($ok, $what) { if (-not $ok) { $script:bad++ }; Write-Host ("{0}  {1}" -f $(if ($ok) { "PASS" } else { "FAIL" }), $what) }
function Until($secs, $test) { $end = (Get-Date).AddSeconds($secs); while ((Get-Date) -lt $end) { $v = & $test; if ($v) { return $v }; Start-Sleep -Milliseconds 100 }; $null }

$main = Get-CimInstance Win32_Process -Filter "Name='aru.exe'" | Where-Object { $_.CommandLine -notmatch '--watchdog' } | Select-Object -First 1
if (-not $main) { Say $false "Aru isn't running"; exit 1 }
$version = (Get-Item $main.ExecutablePath).VersionInfo.ProductVersion
Write-Host "Aru $version, running since $($main.CreationDate)"
$notch = [Pc]::FindWindow([IntPtr]::Zero, "Aru notch")
if ($notch -eq [IntPtr]::Zero) { Say $false "no notch window"; exit 1 }

# ---- answering at all: what a freeze after sleep breaks first
$r = [IntPtr]::Zero
$watch = [Diagnostics.Stopwatch]::StartNew()
$alive = [Pc]::SendMessageTimeout($notch, 0, [IntPtr]::Zero, [IntPtr]::Zero, 2, 5000, [ref]$r) -ne [IntPtr]::Zero
Say $alive "the notch window answers Windows ($($watch.ElapsedMilliseconds) ms)"
if (-not $alive) { exit 1 }

# ---- the log since this start
$log = Join-Path $env:APPDATA "dev.aru.app\aru.log"
$lines = @(Get-Content $log -ErrorAction SilentlyContinue | Where-Object { $_ -match "\[$($main.ProcessId)\]" })
$worry = @($lines | Where-Object { $_ -match "panic|stalled|not answering|didn't answer|was slow" })
Say ($worry.Count -eq 0) "nothing bad in $($lines.Count) log lines since it started"
$worry | Select-Object -Last 5 | ForEach-Object { Write-Host "      $_" }

# ---- light enough to leave on all day: everything Aru runs, for 15 s. Before
# anything below reads its screen, so the figure is Aru's own.
function Family($id) { $id; Get-CimInstance Win32_Process -Filter "ParentProcessId=$id" | ForEach-Object { Family $_.ProcessId } }
function Cost($when) {
  $ids = @(Family $main.ProcessId | Sort-Object -Unique)
  $cpu = { (Get-Process -Id $ids -ErrorAction SilentlyContinue | Measure-Object CPU -Sum).Sum }
  $c0 = & $cpu; Start-Sleep 15; $c1 = & $cpu
  $mb = [int]((Get-Process -Id $ids -ErrorAction SilentlyContinue | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB)
  Write-Host ("      {0}: {1:n1}% of one processor core, {2} MB" -f $when, (($c1 - $c0) / 15 * 100), $mb)
}
Cost "before being read"

# ---- hands off while someone is using the PC
$idle = Until ([Math]::Max($Wait, 1)) { [Pc]::Idle() -ge 20 }
if (-not $idle -and -not $env:CI) { Write-Host "SKIP  someone is using this PC: the notch wasn't opened (-Wait 600 waits for a quiet moment)"; exit [int]($bad -gt 0) }

$AE = [System.Windows.Automation.AutomationElement]
$every = [System.Windows.Automation.Condition]::TrueCondition
$window = $AE::FromHandle($notch)
function All { try { @($window.FindAll("Descendants", $every) | ForEach-Object { $c = $_.Current; if ($c.Name) { [pscustomobject]@{ Name = $c.Name.Trim(); Kind = $c.ControlType.ProgrammaticName -replace "ControlType\.", ""; Box = $c.BoundingRectangle } } }) } catch { @() } }
function Named($name) { All | Where-Object { $_.Name -eq $name -and $_.Kind -eq "Button" -and $_.Box.Width -gt 0 } | Select-Object -First 1 }
function Glide($x, $y) { $p = New-Object Pc+POINT; [void][Pc]::GetCursorPos([ref]$p); foreach ($i in 1..10) { [void][Pc]::SetCursorPos([int]($p.X + ($x - $p.X) * $i / 10), [int]($p.Y + ($y - $p.Y) * $i / 10)); Start-Sleep -Milliseconds 15 } }
function Press($e) { Glide ($e.Box.X + $e.Box.Width / 2) ($e.Box.Y + $e.Box.Height / 2); Start-Sleep -Milliseconds 120; [Pc]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 50; [Pc]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero) }
function Number($t) { if ($t -match "\d+") { [int]$Matches[0] } }

$from = New-Object Pc+POINT; [void][Pc]::GetCursorPos([ref]$from)
$box = New-Object Pc+RECT; [void][Pc]::GetWindowRect($notch, [ref]$box)
$pillX = [int](($box.L + $box.R) / 2)
[void](All) # the first look makes the page build its accessibility tree
Glide ($box.L + 40) ($box.B + 200)
Glide $pillX ($box.T + 12)
$watch.Restart()
$opened = Until 8 { Named "Pin open" }
if (-not $opened) { [Pc]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [Pc]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); $opened = Until 5 { Named "Pin open" } } # "Open on click"
Say ([bool]$opened) "the notch opens under the mouse ($($watch.ElapsedMilliseconds) ms, reading it included)"
# It slides as it opens: wait until it stands still, or a press lands beside it.
$was = ""; [void](Until 3 { $now = "$((Named "Apps").Box)"; $still = $now -and $now -eq $was; $script:was = $now; Start-Sleep -Milliseconds 100; $still })

$seen = @{}
if ($opened) {
  foreach ($panel in "Home", "Mail", "Calendar", "Agents", "System") {
    $apps = Named "Apps"; if (-not $apps) { Say $false "${panel}: the Apps button is gone"; continue }
    Press $apps
    $tile = Until 3 { Named $panel }
    if (-not $tile) { Write-Host "SKIP  ${panel}: switched off on this PC"; Press $apps; continue }
    Press $tile
    # The heading at the top changes to the panel's name.
    $there = Until 5 { All | Where-Object { $_.Name -eq $panel -and $_.Kind -in "Text", "Header", "Group" } | Select-Object -First 1 }
    if ($panel -eq "System") { $perf = Until 3 { Named "Performance" }; if ($perf) { Press $perf } }
    Start-Sleep -Milliseconds 900
    $seen[$panel] = All
    Say ([bool]$there) "$panel opens and shows $($seen[$panel].Count) things"
    if ($Words) { $seen[$panel] | ForEach-Object { Write-Host "      $($_.Kind): $($_.Name)" } }
    if ($Pictures) {
      [void](New-Item -ItemType Directory -Force $Pictures)
      $w = $box.R - $box.L; $h = $box.B - $box.T
      $bmp = New-Object Drawing.Bitmap $w, $h; $g = [Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen($box.L, $box.T, 0, 0, $bmp.Size); $bmp.Save((Join-Path $Pictures "$panel.png")); $g.Dispose(); $bmp.Dispose()
    }
  }

  # ---- do the parts agree?
  $home1 = $seen["Home"] | Where-Object { $_.Name -match "^Mail: \d+ unread" } | Select-Object -First 1
  $mail1 = $seen["Mail"] | Where-Object { $_.Name -match "^\d+ unread" } | Select-Object -First 1
  if ($home1 -and $mail1) { $a = Number $home1.Name; $b = Number $mail1.Name; Say ($a -eq $b) "unread mail: Home says $a, Mail says $b" } else { Write-Host "SKIP  unread mail: not shown on both Home and Mail" }

  $charge = (Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue | Select-Object -First 1).EstimatedChargeRemaining
  $led = $seen["System"] | Where-Object { $_.Kind -eq "Image" -and $_.Name -match "^\d+%$" } | ForEach-Object { Number $_.Name }
  if ($null -ne $charge -and $led) { Say (@($led | Where-Object { [Math]::Abs($_ - $charge) -le 2 }).Count -gt 0) "battery: Windows says $charge%, the System panel shows $($led -join '%, ')%" } else { Write-Host "SKIP  battery: this PC has none" }

  # Bluetooth levels as Windows' own Settings app reads them.
  $level = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2"; $connected = "{83DA6326-97A6-4088-9453-A1923F573B29} 15"
  $shown = @($seen["System"] | Where-Object { $_.Name -match " battery$" })
  if ($shown.Count) {
    $real = @(Get-PnpDevice -Class Bluetooth -Status OK -ErrorAction SilentlyContinue | ForEach-Object {
        $on = (Get-PnpDeviceProperty $_.InstanceId $connected -ErrorAction SilentlyContinue).Data
        $n = (Get-PnpDeviceProperty $_.InstanceId $level -ErrorAction SilentlyContinue).Data
        if ($null -ne $n -and $on -ne $false) { [int]$n } })
    $says = @($seen["System"] | Where-Object { $_.Kind -eq "Text" -and $_.Name -match "^\d+%$" } | ForEach-Object { Number $_.Name })
    if ($real.Count) { Say (@($real | Where-Object { $says -notcontains $_ }).Count -eq 0) "Bluetooth: Windows says $($real -join '%, ')%, the panel shows $($says -join '%, ')%" }
  } else { Write-Host "SKIP  Bluetooth: nothing connected that says how full it is" }

  $rows = @($seen["Agents"] | Where-Object { $_.Kind -eq "ListItem" } | ForEach-Object { $_.Name -replace "\s*\b\d+[smhd]\b", "" })
  if ($rows.Count) { Say (@($rows | Sort-Object -Unique).Count -eq $rows.Count) "agents: $($rows.Count) in the list, all told apart" } else { Write-Host "SKIP  agents: none running" }

  Glide ($box.L + 40) ($box.B + 200)
  Say ([bool](Until 5 { -not (Named "Pin open") })) "the notch closes when the mouse leaves"
}
Glide $from.X $from.Y

# Reading Aru's screen makes the page keep an accessibility tree, which may cost
# something by itself: compare this with the first figure.
Start-Sleep 3
Cost "after being read"

Write-Host $(if ($bad) { "$bad problem(s)" } else { "All good" })
exit [int]($bad -gt 0)
