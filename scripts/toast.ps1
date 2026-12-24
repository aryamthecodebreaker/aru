# Sends a notification, or switches Do not disturb, for notifications_smoke.mjs.
#   toast.ps1 -Title "Maya" -Body "Hello"
#   toast.ps1 -Title "Maya" -Body "Second" -Tag chat   (replaces the last with that tag)
#   toast.ps1 -Title "Maya" -Body "Hello" -Layout old   (the layout of Windows 8)
#   toast.ps1 -Title "Maya" -Body "Hello" -App Some.Id  (as another app)
#   toast.ps1 -Dnd on|off
# There is no public way to switch Do not disturb, so this uses the interface
# Windows' own settings use. For tests only: Aru never does this.
param([string]$Title, [string]$Body, [string]$Tag, [ValidateSet("", "old")][string]$Layout = "", [string]$App = "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe", [ValidateSet("", "on", "off")][string]$Dnd = "")
$ErrorActionPreference = "Stop"
if ($Dnd) {
  Add-Type @"
using System; using System.Runtime.InteropServices;
[ComImport, Guid("6bff4732-81ec-4ffb-ae67-b6c1bc29631f"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IQuietHoursSettings { [return: MarshalAs(UnmanagedType.LPWStr)] string Get(); void Set([MarshalAs(UnmanagedType.LPWStr)] string profile); }
[ComImport, Guid("f53321fa-34f8-4b7f-b9a3-361877cb94cf")] public class QuietHoursSettings {}
public static class Quiet { public static void Set(string p) { ((IQuietHoursSettings)new QuietHoursSettings()).Set(p); } }
"@
  [Quiet]::Set("Microsoft.QuietHoursProfile." + $(if ($Dnd -eq "on") { "PriorityOnly" } else { "Unrestricted" }))
}
if ($Title) {
  [void][Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
  [void][Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom, ContentType = WindowsRuntime]
  $x = New-Object Windows.Data.Xml.Dom.XmlDocument
  $esc = { param($s) [Security.SecurityElement]::Escape($s) }
  $x.LoadXml("<toast><visual><binding template='$(if ($Layout) { 'ToastText02' } else { 'ToastGeneric' })'><text id='1'>$(& $esc $Title)</text><text id='2'>$(& $esc $Body)</text></binding></visual></toast>")
  $toast = New-Object Windows.UI.Notifications.ToastNotification $x
  if ($Tag) { $toast.Tag = $Tag }
  [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($App).Show($toast)
}
