# Made-up toasts, then Do not disturb on, then more, then off.
[void][Windows.UI.Notifications.ToastNotificationManager,Windows.UI.Notifications,ContentType=WindowsRuntime]
[void][Windows.Data.Xml.Dom.XmlDocument,Windows.Data.Xml.Dom,ContentType=WindowsRuntime]
$id='{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
$t0=Get-Date
function Say($s){ Write-Host ("[sender {0:n0}] {1}" -f ((Get-Date)-$t0).TotalMilliseconds,$s) }
function Toast($a,$b){ $x=New-Object Windows.Data.Xml.Dom.XmlDocument
 $x.LoadXml("<toast><visual><binding template='ToastGeneric'><text>$a</text><text>$b</text></binding></visual></toast>")
 [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($id).Show((New-Object Windows.UI.Notifications.ToastNotification $x)); Say "sent $a" }
Add-Type @"
using System; using System.Runtime.InteropServices;
[ComImport, Guid("6bff4732-81ec-4ffb-ae67-b6c1bc29631f"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IQHS { [return: MarshalAs(UnmanagedType.LPWStr)] string Get(); void Set([MarshalAs(UnmanagedType.LPWStr)] string p); }
[ComImport, Guid("f53321fa-34f8-4b7f-b9a3-361877cb94cf")] public class QHS {}
public static class Q { public static string G(){return ((IQHS)new QHS()).Get();} public static void S(string p){((IQHS)new QHS()).Set(p);} }
"@
function Dnd($p){ try { [Q]::S("Microsoft.QuietHoursProfile.$p"); Say ("dnd now " + [Q]::G()) } catch { Say "dnd: $_" } }
Dnd Unrestricted; Start-Sleep 2; Toast One a; Start-Sleep 9; Toast Two b; Start-Sleep -Milliseconds 400; Toast Three c; Start-Sleep 14
Dnd PriorityOnly; Start-Sleep 2; Toast Four d; Start-Sleep 5; Dnd Unrestricted
Get-ChildItem HKCU:\Software\Microsoft\Windows\CurrentVersion\Notifications\Settings | ForEach-Object { Write-Host ("[sender key] " + $_.PSChildName + " " + (($_.Property | ForEach-Object { "$_=" + $args }) -join ",")) ; $_.Property | ForEach-Object { Write-Host "[sender val]   $_" } }
